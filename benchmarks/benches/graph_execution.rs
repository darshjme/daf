//! Public daf-graph operations. For full executor timings see examples/paired_graph.rs.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use daf_benchmarks::Shape;
use daf_graph::{BreadthFirst, WaveScheduler};

fn graph_operations(c: &mut Criterion) {
    for shape in [Shape::Chain, Shape::ForkJoin] {
        let mut group = c.benchmark_group(format!("daf_graph/{}", shape.label()));
        for size in [10, 100, 1_000] {
            let graph = shape.build(size);
            let scheduler = WaveScheduler::with_max_concurrency(4);
            let plan = scheduler.plan_waves(&graph).unwrap();
            let expected_waves = match shape {
                Shape::Chain => size,
                Shape::ForkJoin => 2 + (size - 2).div_ceil(4),
            };
            assert_eq!(plan.total_nodes(), size);
            assert_eq!(plan.waves.len(), expected_waves);
            assert_eq!(BreadthFirst::from_roots(&graph).count(), size);
            group.bench_function(BenchmarkId::new("build", size), |b| {
                b.iter(|| shape.build(size))
            });
            group.bench_function(BenchmarkId::new("topological_sort", size), |b| {
                b.iter(|| graph.topological_sort().unwrap())
            });
            group.bench_function(BenchmarkId::new("plan_waves_cap_4", size), |b| {
                b.iter(|| scheduler.plan_waves(&graph).unwrap())
            });
            group.bench_function(BenchmarkId::new("critical_path", size), |b| {
                b.iter(|| graph.critical_path().unwrap())
            });
            group.bench_function(BenchmarkId::new("bfs_full", size), |b| {
                b.iter(|| BreadthFirst::from_roots(&graph).count())
            });
        }
        group.finish();
    }
}

criterion_group!(benches, graph_operations);
criterion_main!(benches);
