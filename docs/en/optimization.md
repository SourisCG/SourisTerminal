# Optimization & Performance Budgets

> [Versión en español](../es/optimization.md)

## Target Budgets

- **Perceived key echo latency under load**: < 16 ms (single frame at 60 Hz).
- **Frame pacing**: 60 / 120 fps steady during continuous terminal output (`cat`, `yes`, full-screen TUI redraws).
- **Idle CPU**: ~0% (zero idle repaint loops; frame notifications driven solely by coalesced PTY/input events).
- **History prefix lookup (tens of thousands of entries)**: < 1 ms via in-memory literal prefix index.
- **Cached completion popup render**: next frame (< 16 ms) with zero disk I/O on the UI thread.

## Design Techniques

1. **Off-UI PTY & parsing**: Dedicated reader thread + non-blocking write queue (`flume`); batched byte reads; chunked large pastes (`4 KiB` chunks).
2. **Coalesced frames & synchronized output**: At most one GPUI repaint notification per frame; honor DEC 2026 (`synchronized_output`) until end marker or timeout.
3. **Dirty-row rendering & glyph shaping cache**: Draw visible rows only; leverage `rio-vt` per-row dirty tracking; LRU cache shaped text runs keyed by `(text, style, font, scale)`.
4. **Cancellable background completion**: Generation-counter cancellation on every keystroke, debounced filesystem listing, cached `PATH` executable index.
5. **Release profile**: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`.

## Benchmarks

Benchmarks use `criterion` and live under `crates/*/benches/`. They will be populated in Phases 2 and 5 and measured results recorded here in Phase 6.

```bash
cargo bench --workspace
```
