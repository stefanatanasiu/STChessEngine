use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use stchess_core::{legal_moves, perft, Position};
use stchess_search::{evaluate, Engine, SearchLimits};

const KIWIPETE: &str = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";

fn bench_movegen(c: &mut Criterion) {
    let positions = [
        ("startpos", Position::from_fen("startpos").unwrap()),
        ("kiwipete", Position::from_fen(KIWIPETE).unwrap()),
    ];
    let mut group = c.benchmark_group("movegen");
    group.sample_size(20);
    for (name, position) in positions {
        group.bench_with_input(
            BenchmarkId::from_parameter(name),
            &position,
            |bench, position| {
                bench.iter(|| black_box(legal_moves(black_box(position))).len());
            },
        );
    }
    group.finish();
}

fn bench_perft(c: &mut Criterion) {
    let startpos = Position::from_fen("startpos").unwrap();
    let kiwipete = Position::from_fen(KIWIPETE).unwrap();
    let mut group = c.benchmark_group("perft");
    group.sample_size(10);
    group.bench_function("startpos_depth_4", |bench| {
        bench.iter(|| black_box(perft(black_box(&startpos), 4)));
    });
    group.bench_function("kiwipete_depth_3", |bench| {
        bench.iter(|| black_box(perft(black_box(&kiwipete), 3)));
    });
    group.finish();
}

fn bench_eval(c: &mut Criterion) {
    let position = Position::from_fen(KIWIPETE).unwrap();
    c.bench_function("eval/kiwipete", |bench| {
        bench.iter(|| black_box(evaluate(black_box(&position))));
    });
}

fn bench_search(c: &mut Criterion) {
    let position = Position::from_fen(KIWIPETE).unwrap();
    let engine = Engine::new();
    let mut group = c.benchmark_group("search");
    group.sample_size(10);
    group.bench_function("kiwipete_depth_3_nps", |bench| {
        bench.iter(|| {
            let result = engine.search(
                black_box(&position),
                SearchLimits {
                    depth: Some(3),
                    ..SearchLimits::default()
                },
            );
            black_box(result.nps)
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_movegen,
    bench_perft,
    bench_eval,
    bench_search
);
criterion_main!(benches);
