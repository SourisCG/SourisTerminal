//! Asynchronous, generation-cancelled autocompletion engine combining Git
//! branches, JSON v1 specs, filesystem paths, and cached `PATH` executables.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use flume::{Receiver, Sender};

use crate::candidate::CompletionCandidate;
use crate::context::CompletionContext;
use crate::ranking::combine_and_rank;
use crate::shell::ShellContext;
use crate::sources::branches::BranchCompleter;
use crate::sources::executables::ExecutableIndex;
use crate::sources::paths::PathCompleter;
use crate::sources::specs::query_specs_for;
use crate::spec::loader::SpecLoadError;
use crate::spec::registry::SpecRegistry;
use crate::wsl::WslHostContext;

/// Default maximum completion candidates returned per query.
pub const DEFAULT_COMPLETION_LIMIT: usize = 32;
/// Filesystem debounce window on background worker to coalesce rapid typing.
const FILESYSTEM_DEBOUNCE: Duration = Duration::from_millis(20);

/// Input request sent to [`CompletionEngine`].
#[derive(Debug, Clone)]
pub struct CompletionRequest {
    pub generation: u64,
    pub line: String,
    pub cursor_byte: usize,
    pub cwd: PathBuf,
    pub limit: usize,
    pub shell: ShellContext,
    /// WSL host metadata when completing inside a WSL distro on Windows.
    pub wsl: Option<WslHostContext>,
}

/// Completed suggestion batch tagged with its request generation.
#[derive(Debug, Clone)]
pub struct CompletionResponse {
    pub generation: u64,
    pub raw_prefix: String,
    pub candidates: Vec<CompletionCandidate>,
    pub ghost_suffix: Option<String>,
}

enum WorkerMsg {
    Query {
        req: CompletionRequest,
        reply: Sender<CompletionResponse>,
    },
    Shutdown,
}

/// Thread-safe completion engine serving both fast synchronous queries (specs)
/// and cancellable background queries (including branches, paths, and PATH).
pub struct CompletionEngine {
    registry: Arc<SpecRegistry>,
    spec_errors: Vec<SpecLoadError>,
    latest_generation: Arc<AtomicU64>,
    worker_tx: Option<Sender<WorkerMsg>>,
    worker_thread: Option<JoinHandle<()>>,
    // Shared fallback for direct synchronous evaluation (tests & benches).
    sync_state: Mutex<(PathCompleter, ExecutableIndex, BranchCompleter)>,
}

impl std::fmt::Debug for CompletionEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompletionEngine")
            .field("specs", &self.registry.len())
            .field("spec_errors", &self.spec_errors.len())
            .finish_non_exhaustive()
    }
}

impl CompletionEngine {
    /// Creates a new [`CompletionEngine`] with a dedicated background worker thread.
    pub fn new(registry: SpecRegistry, spec_errors: Vec<SpecLoadError>) -> Self {
        let registry = Arc::new(registry);
        let latest_generation = Arc::new(AtomicU64::new(0));
        let (tx, rx) = flume::unbounded::<WorkerMsg>();

        let worker_thread = spawn_worker(Arc::clone(&registry), Arc::clone(&latest_generation), rx);

        Self {
            registry,
            spec_errors,
            latest_generation,
            worker_tx: Some(tx),
            worker_thread: Some(worker_thread),
            sync_state: Mutex::new((
                PathCompleter::new(),
                ExecutableIndex::new(),
                BranchCompleter::new(),
            )),
        }
    }

    /// Returns any non-fatal validation errors encountered while loading user JSON specs.
    pub fn spec_errors(&self) -> &[SpecLoadError] {
        &self.spec_errors
    }

    /// Returns a reference to the loaded [`SpecRegistry`].
    pub fn registry(&self) -> &SpecRegistry {
        &self.registry
    }

    /// Allocates a new monotonically increasing request generation (automatically
    /// cancelling any older in-flight background queries).
    pub fn next_generation(&self) -> u64 {
        self.latest_generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Fast synchronous path using ONLY in-memory specs for immediate next-frame
    /// ghost text with zero disk I/O on the UI thread.
    pub fn query_in_memory(
        &self,
        line: &str,
        cursor_byte: usize,
        limit: usize,
    ) -> CompletionResponse {
        self.query_in_memory_for(line, cursor_byte, limit, ShellContext::any())
    }

    /// Shell-aware synchronous in-memory query (applicable specs only).
    pub fn query_in_memory_for(
        &self,
        line: &str,
        cursor_byte: usize,
        limit: usize,
        shell: ShellContext,
    ) -> CompletionResponse {
        let generation = self.latest_generation.load(Ordering::Acquire);
        let ctx = CompletionContext::parse_for_shell(line, cursor_byte, shell);
        let (specs, _) = query_specs_for(&self.registry, &ctx, shell);
        let candidates = combine_and_rank(&ctx, Vec::new(), specs, Vec::new(), Vec::new(), limit);
        let ghost_suffix = candidates
            .first()
            .and_then(|c| c.ghost_suffix(&ctx.raw_prefix));
        CompletionResponse {
            generation,
            raw_prefix: ctx.raw_prefix,
            candidates,
            ghost_suffix,
        }
    }

    /// Full synchronous evaluation across all sources (used in tests and benchmarks).
    pub fn query_sync(&self, req: &CompletionRequest) -> CompletionResponse {
        let mut guard = self
            .sync_state
            .lock()
            .expect("completion sync lock poisoned");
        let (paths, execs, branches) = &mut *guard;
        evaluate_full(&self.registry, paths, execs, branches, req)
    }

    /// Submits a cancellable background query (including debounced filesystem & PATH scan).
    ///
    /// Returns `(generation, receiver)`. If a newer generation is submitted before this
    /// request executes, the worker skips it cleanly without wasting disk I/O.
    pub fn query_async(
        &self,
        line: String,
        cursor_byte: usize,
        cwd: PathBuf,
        limit: usize,
    ) -> (u64, Receiver<CompletionResponse>) {
        self.query_async_for(line, cursor_byte, cwd, limit, ShellContext::any())
    }

    /// Shell-aware cancellable background query.
    pub fn query_async_for(
        &self,
        line: String,
        cursor_byte: usize,
        cwd: PathBuf,
        limit: usize,
        shell: ShellContext,
    ) -> (u64, Receiver<CompletionResponse>) {
        self.query_async_for_wsl(line, cursor_byte, cwd, limit, shell, None)
    }

    /// Shell- and WSL-aware cancellable background query.
    pub fn query_async_for_wsl(
        &self,
        line: String,
        cursor_byte: usize,
        cwd: PathBuf,
        limit: usize,
        shell: ShellContext,
        wsl: Option<WslHostContext>,
    ) -> (u64, Receiver<CompletionResponse>) {
        let generation = self.next_generation();
        let (reply_tx, reply_rx) = flume::bounded(1);
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(WorkerMsg::Query {
                req: CompletionRequest {
                    generation,
                    line,
                    cursor_byte,
                    cwd,
                    limit: limit.max(1),
                    shell,
                    wsl,
                },
                reply: reply_tx,
            });
        }
        (generation, reply_rx)
    }
}

impl Drop for CompletionEngine {
    fn drop(&mut self) {
        if let Some(tx) = self.worker_tx.take() {
            let _ = tx.send(WorkerMsg::Shutdown);
        }
        if let Some(handle) = self.worker_thread.take() {
            let _ = handle.join();
        }
    }
}

fn spawn_worker(
    registry: Arc<SpecRegistry>,
    latest_generation: Arc<AtomicU64>,
    rx: Receiver<WorkerMsg>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("souris-completion-worker".to_owned())
        .spawn(move || {
            let mut paths = PathCompleter::new();
            let mut execs = ExecutableIndex::new();
            let mut branches = BranchCompleter::new();

            while let Ok(msg) = rx.recv() {
                let (mut req, mut reply) = match msg {
                    WorkerMsg::Query { req, reply } => (req, reply),
                    WorkerMsg::Shutdown => break,
                };

                // Coalesce burst keystrokes for a brief debounce window so disk I/O only
                // runs on the latest keystroke.
                let deadline = std::time::Instant::now() + FILESYSTEM_DEBOUNCE;
                loop {
                    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    match rx.recv_timeout(remaining) {
                        Ok(WorkerMsg::Query {
                            req: newer,
                            reply: newer_reply,
                        }) => {
                            req = newer;
                            reply = newer_reply;
                        }
                        Ok(WorkerMsg::Shutdown) => return,
                        Err(_) => break,
                    }
                }

                if req.generation < latest_generation.load(Ordering::Acquire) {
                    continue;
                }

                let response =
                    evaluate_full(&registry, &mut paths, &mut execs, &mut branches, &req);
                if req.generation == latest_generation.load(Ordering::Acquire) {
                    let _ = reply.send(response);
                }
            }
        })
        .expect("failed to spawn completion worker thread")
}

fn evaluate_full(
    registry: &SpecRegistry,
    path_completer: &mut PathCompleter,
    exec_index: &mut ExecutableIndex,
    branch_completer: &mut BranchCompleter,
    req: &CompletionRequest,
) -> CompletionResponse {
    let ctx = CompletionContext::parse_for_shell(&req.line, req.cursor_byte, req.shell);
    let (spec_items, hint) = query_specs_for(registry, &ctx, req.shell);
    let branch_cwd = if let Some(wsl) = &req.wsl {
        let raw = req.cwd.to_string_lossy();
        if raw.starts_with('/') {
            wsl.host_path(&raw)
        } else {
            req.cwd.clone()
        }
    } else {
        req.cwd.clone()
    };
    let branch_result = branch_completer.query_for_shell(&branch_cwd, &ctx, req.limit, req.shell);

    let looks_like_url = ctx.current_word.contains("://");
    let word_bytes = ctx.current_word.as_bytes();
    let has_windows_drive_prefix =
        word_bytes.len() >= 2 && word_bytes[0].is_ascii_alphabetic() && word_bytes[1] == b':';
    let explicit_path = ctx.current_word.contains('/')
        || ctx.current_word.contains('\\')
        || ctx.current_word.starts_with('.')
        || ctx.current_word.starts_with("~/")
        || has_windows_drive_prefix;
    let wants_paths = !looks_like_url
        && !branch_result.branch_position
        && (hint.files || hint.directories_only || explicit_path);

    let path_items = if wants_paths {
        match &req.wsl {
            Some(wsl) => {
                path_completer.query_for_wsl(&req.cwd, wsl, &ctx, hint.directories_only, req.shell)
            }
            None => {
                path_completer.query_for_shell(&req.cwd, &ctx, hint.directories_only, req.shell)
            }
        }
    } else {
        Vec::new()
    };

    let exec_items =
        if (ctx.is_command_position || hint.executables) && !ctx.current_word.is_empty() {
            match &req.wsl {
                Some(wsl) => exec_index.query_for_wsl(&ctx, req.limit, req.shell, wsl),
                None => exec_index.query_for_shell(&ctx, req.limit, req.shell),
            }
        } else {
            Vec::new()
        };

    let candidates = combine_and_rank(
        &ctx,
        branch_result.candidates,
        spec_items,
        path_items,
        exec_items,
        req.limit,
    );
    let ghost_suffix = candidates
        .first()
        .and_then(|c| c.ghost_suffix(&ctx.raw_prefix));

    CompletionResponse {
        generation: req.generation,
        raw_prefix: ctx.raw_prefix,
        candidates,
        ghost_suffix,
    }
}
