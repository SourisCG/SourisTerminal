use criterion::{Criterion, criterion_group, criterion_main};
use souris_command_history::PrefixIndex;
use std::hint::black_box;

fn bench_prefix_ranking_50k(c: &mut Criterion) {
    let mut idx = PrefixIndex::new(60_000);
    for i in 0..50_000_i64 {
        let cmd = match i % 5 {
            0 => format!("git commit -m 'change {i}'"),
            1 => format!("cargo test --package crate_{i}"),
            2 => format!("docker compose up service_{i}"),
            3 => format!("python3 scripts/job_{i}.py"),
            _ => format!("kubectl get pods -n ns-{i}"),
        };
        idx.record(&cmd, i * 10);
        if i % 100 == 0 {
            idx.record(&cmd, i * 10 + 1);
            idx.record(&cmd, i * 10 + 2);
        }
    }

    c.bench_function("history_prefix_lookup_50k_entries", |b| {
        b.iter(|| {
            let res = idx.search_prefix(black_box("git c"), 20);
            black_box(res);
        });
    });

    c.bench_function("history_recency_top_100_from_50k", |b| {
        b.iter(|| {
            let res = idx.recent_commands(black_box(100));
            black_box(res);
        });
    });
}

criterion_group!(benches, bench_prefix_ranking_50k);
criterion_main!(benches);
