use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Arc;

use criterion::{Criterion, criterion_group, criterion_main};
use souris_command_history::{HistoryConfig, HistoryStore};
use souris_completion::{
    CompletionEngine, CompletionRequest, DEFAULT_COMPLETION_LIMIT, ShellContext, SpecRegistry,
};

fn bench_completion_query(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let history = Arc::new(
        HistoryStore::open(HistoryConfig {
            enabled: true,
            db_path: Some(dir.path().join("bench.sqlite")),
            max_entries: 50_000,
        })
        .unwrap(),
    );
    for i in 0..10_000_i64 {
        history.record_at(&format!("git checkout feature-{i}"), i);
    }
    let engine = CompletionEngine::new(history, SpecRegistry::with_bundled(), vec![]);

    c.bench_function("completion_in_memory_fast_path", |b| {
        b.iter(|| {
            let resp = engine.query_in_memory(black_box("git c"), 5, DEFAULT_COMPLETION_LIMIT);
            black_box(resp);
        });
    });

    let req = CompletionRequest {
        generation: 1,
        line: "git commit --a".to_owned(),
        cursor_byte: 14,
        cwd: PathBuf::from(dir.path()),
        limit: DEFAULT_COMPLETION_LIMIT,
        shell: ShellContext::any(),
    };
    c.bench_function("completion_full_sync_query", |b| {
        b.iter(|| {
            let resp = engine.query_sync(black_box(&req));
            black_box(resp);
        });
    });
}

criterion_group!(benches, bench_completion_query);
criterion_main!(benches);
