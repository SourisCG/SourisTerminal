use criterion::{Criterion, criterion_group, criterion_main};
use souris_terminal_core::engine::{RioAdapter, TerminalEngine};
use std::hint::black_box;

fn bench_resize_reflow(c: &mut Criterion) {
    let mut engine = RioAdapter::new(120, 40, 10_000);
    let line = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789\r\n";
    for _ in 0..500 {
        engine.advance(line.as_bytes());
    }

    c.bench_function("rio_vt_resize_reflow_120x40_to_80x24", |b| {
        b.iter(|| {
            engine.resize(black_box(80), black_box(24));
            black_box(engine.snapshot());
            engine.resize(black_box(120), black_box(40));
            black_box(engine.snapshot());
        });
    });
}

criterion_group!(benches, bench_resize_reflow);
criterion_main!(benches);
