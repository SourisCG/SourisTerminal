use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use souris_terminal_core::engine::{RioAdapter, TerminalEngine};
use souris_terminal_core::protocol::OscTap;
use std::hint::black_box;

fn bench_parse_streams(c: &mut Criterion) {
    let colored_line = "\x1b[38;2;106;168;255m2026-12-15 INFO\x1b[0m \x1b[1mworker\x1b[0m processed 1024 records in 1.2ms\r\n";
    let bulk_payload: Vec<u8> = colored_line.as_bytes().repeat(1000);

    let mut group = c.benchmark_group("terminal_parse");
    group.throughput(Throughput::Bytes(bulk_payload.len() as u64));

    group.bench_function("rio_vt_colored_flood_1000_lines", |b| {
        let mut engine = RioAdapter::new(120, 40, 10_000);
        b.iter(|| {
            engine.advance(black_box(&bulk_payload));
            black_box(engine.snapshot());
        });
    });

    group.bench_function("osc_tap_scan_1000_lines", |b| {
        let mut tap = OscTap::new();
        b.iter(|| {
            let markers = tap.feed(black_box(&bulk_payload));
            black_box(markers);
        });
    });

    group.finish();
}

criterion_group!(benches, bench_parse_streams);
criterion_main!(benches);
