//! Follow-up to paired_graph. Vary only the length of a dependency chain.
use daf_benchmarks::Shape;
use daf_graph::{ExecutionGraph, GraphExecutor, TaskHandler};
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const CAP: usize = 4;
const WARMUPS: usize = 2;
const ROUNDS: usize = 8;

async fn timed_chain(graph: &ExecutionGraph) -> u128 {
    let order = graph.topological_sort().unwrap();
    let trace = Arc::new(Mutex::new(Vec::with_capacity(order.len())));
    let events = trace.clone();
    let handler: TaskHandler = Arc::new(move |id| {
        let events = events.clone();
        Box::pin(async move {
            events.lock().unwrap().push(id);
            Ok(())
        })
    });
    let executor = GraphExecutor::new(graph.clone(), handler).with_max_concurrency(CAP);
    let start = Instant::now();
    let result = executor.execute().await;
    let ns = start.elapsed().as_nanos();

    let progress = result.unwrap();
    assert!(ns > 0);
    assert_eq!(progress.total_waves, order.len());
    assert_eq!(progress.nodes_completed, order.len());
    assert_eq!(progress.nodes_failed + progress.nodes_skipped, 0);
    assert_eq!(*trace.lock().unwrap(), order);
    ns
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut graphs = [10, 50, 100, 200].map(|n| Shape::Chain.build(n));
    let mut samples = Vec::new();
    for round in 0..WARMUPS + ROUNDS {
        for graph in &graphs {
            let ns = timed_chain(graph).await;
            if round >= WARMUPS {
                samples.push(json!({
                    "nodes": graph.node_count(),
                    "round": round - WARMUPS + 1,
                    "elapsed_ns": ns,
                }));
            }
        }
        graphs.rotate_left(1);
    }
    let report = json!({
        "schema": "daf.chain_scaling.v1",
        "runtime": "tokio_current_thread",
        "cap": CAP,
        "warmups": WARMUPS,
        "rounds": ROUNDS,
        "samples": samples,
    });
    println!("{report:#}");
}
