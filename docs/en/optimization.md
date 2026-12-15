# Optimization & Performance Budgets

> [Versión en español](../es/optimization.md)

## Target Budgets vs. Measured Benchmark Results

Measured on Linux (`x86_64-unknown-linux-gnu`, Rust `1.100.1`, `--bench` optimized profile via `criterion 0.8`):

| Benchmark | Workload | Target Budget | Measured Mean | Status |
| --- | --- | --- | --- | --- |
| `terminal_parse/rio_vt_colored_flood_1000_lines` | 1,000 truecolor + bold ANSI lines + grid snapshot | Smooth 60/120 fps (< 16 ms) | **762.7 µs** (~**108.8 MiB/s**) | Pass |
| `terminal_parse/osc_tap_scan_1000_lines` | Streaming OSC 133/7/7337 scan across 1,000 lines | Minimal parser overhead | **167.8 µs** (~**494.4 MiB/s**) | Pass |
| `rio_vt_resize_reflow_120x40_to_80x24` | Shrink + expand reflow over 500 lines | < 2 ms | **174.8 µs** | Pass |
| `history_prefix_lookup_50k_entries` | Literal prefix search (`"git c"`) across **50,000** entries | **< 1 ms** | **477.4 µs** (0.48 ms) | Pass |
| `history_recency_top_100_from_50k` | Top-100 Up/Down recency selection across **50,000** entries (`select_nth_unstable_by`) | **< 1 ms** | **966.4 µs** (0.97 ms) | Pass |
| `completion_in_memory_fast_path` | History (10k entries) + bundled JSON specs (zero disk I/O) | Next frame (< 16 ms) | **491.1 µs** (0.49 ms) | Pass |
| `completion_full_sync_query` | Full spec + path completion (`git commit --a`) | Next frame (< 16 ms) | **35.2 µs** | Pass |
| `nucleo_fuzzy_score_1000_candidates` | Fuzzy matching 1,000 CLI flags via `nucleo-matcher` | < 8 ms | **2.72 ms** | Pass |

## Architectural Optimizations

1. **Off-UI PTY & parsing**: Dedicated `souris-pty-reader` (16 KiB batched reads) and `souris-pty-writer` (4 KiB chunked pastes) OS threads with `flume` channels (**zero `tokio`**).
2. **Zero idle CPU (~0%)**: GPUI waits asynchronously on a `flume::bounded(1)` coalescing wake channel; no polling timers or idle repaint loops exist.
3. **Synchronized output & dirty tracking**: Honors DEC 2026 (`synchronized_output`) with expiry timeout and `rio-vt`'s per-row dirty tracking.
4. **GPU grid & glyph shaping cache**: `TerminalGridElement` paints visible cells only, coalesces adjacent uniform background cells into single quads, and caches shaped text runs in `GlyphRunCache` (`lru`, 4,096 entries) keyed by `(text, font, size, scale, colors, style)`.
5. **Non-blocking completion & history**: SQLite writes happen on `souris-history-writer`; completion disk/PATH scans run on `souris-completion-worker` with `AtomicU64` generation cancellation and 20 ms debounce; `PrefixIndex::recent_commands` uses linear-time partial selection (`select_nth_unstable_by`).
6. **Coalesced live resize**: `ResizeCoalescer` (32 ms minimum interval) gives instant visual reflow while throttling PTY `TIOCSWINSZ`/ConPTY ioctls.
7. **Build profiles**:
   - `[profile.dev]` uses `debug = "line-tables-only"` and `[profile.dev.package."*"] debug = false`, reducing `target/` size by ~80% (~3 GB vs ~15 GB) and cutting incremental test-link time to ~4 seconds.
   - `[profile.release]` uses `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `panic = "abort"`.

## How to Reproduce Benchmarks & Profiling

```bash
# Run all criterion benchmarks (quick mode or full statistical run)
cargo bench --bench parse --bench resize --bench prefix_ranking --bench completion --bench ranking -- --quick
cargo bench --bench parse --bench resize --bench prefix_ranking --bench completion --bench ranking

# Linux CPU profiling with perf (optional)
perf record --call-graph dwarf cargo bench --bench parse -- --profile-time 5
perf report
```


## Latest Hardening Notes

- The unified Warp-style surface renders the native grid as the only terminal view, avoiding duplicate output-row snapshots/cards and keeping selection/scrollback faithful.
- Coalesced PTY resizes now schedule a 40 ms deferred flush so the final drag size is always applied even when no further frames arrive.
- Completion queries carry a lightweight per-pane `ShellContext`; filtering happens in-memory over a once-parsed 240+ spec registry, and background path/PATH scans still run off the UI thread with generation cancellation.
- User tool directories (`~/.local/bin`, `~/.cargo/bin`, pnpm/go/deno/bun locations, `%APPDATA%\npm`) are included in executable indexing so GUI-launched instances see profile-installed CLIs.
