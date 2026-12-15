use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use souris_completion::ranking::fuzzy_score;

fn bench_fuzzy_ranking(c: &mut Criterion) {
    let candidates: Vec<String> = (0..1_000)
        .map(|i| format!("--enable-feature-option-{i:04}"))
        .collect();

    c.bench_function("nucleo_fuzzy_score_1000_candidates", |b| {
        b.iter(|| {
            let mut matched = 0u64;
            for item in &candidates {
                if let Some(score) = fuzzy_score(black_box("enopt42"), item) {
                    matched = matched.saturating_add(u64::from(score));
                }
            }
            black_box(matched);
        });
    });
}

criterion_group!(benches, bench_fuzzy_ranking);
criterion_main!(benches);
