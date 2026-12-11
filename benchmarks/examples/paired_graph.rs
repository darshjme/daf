//! Paired executor experiment. See benchmarks/README.md for interpretation.

use daf_benchmarks::Shape;
use daf_graph::{ExecutionGraph, GraphExecutor, NodeId, TaskHandler};
use serde_json::json;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NODES: usize = 10;
const CAP: usize = 4;
const WARMUPS: usize = 2;

#[derive(Clone, Copy)]
enum Event {
    Start(NodeId),
    Finish(NodeId),
}

fn verify(graph: &ExecutionGraph, events: &[Event], cap: usize) -> usize {
    let mut active = HashSet::new();
    let mut finished = HashSet::new();
    let mut peak = 0;
    for &event in events {
        match event {
            Event::Start(id) => {
                assert!(
                    !finished.contains(&id) && active.insert(id),
                    "duplicate start"
                );
                for edge in graph.incoming_edges(id) {
                    assert!(finished.contains(&edge.source), "unfinished dependency");
                }
                peak = peak.max(active.len());
                assert!(peak <= cap, "concurrency limit exceeded");
            }
            Event::Finish(id) => {
                assert!(active.remove(&id) && finished.insert(id), "invalid finish");
            }
        }
    }
    assert!(active.is_empty());
    assert_eq!(finished.len(), NODES);
    assert!(graph.nodes().all(|n| finished.contains(&n.id)));
    peak
}

struct Run {
    ns: u128,
    peak: usize,
    waves: usize,
}

async fn measure(graph: &ExecutionGraph, delay_ms: u64, cap: usize) -> Run {
    let trace = Arc::new(Mutex::new(Vec::with_capacity(2 * NODES)));
    let events = trace.clone();
    let handler: TaskHandler = Arc::new(move |id| {
        let events = events.clone();
        Box::pin(async move {
            events.lock().unwrap().push(Event::Start(id));
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            events.lock().unwrap().push(Event::Finish(id));
            Ok(())
        })
    });
    let executor = GraphExecutor::new(graph.clone(), handler).with_max_concurrency(cap);

    let start = Instant::now();
    let result = executor.execute().await;
    let ns = start.elapsed().as_nanos();

    let progress = result.expect("executor failed");
    assert!(ns > 0);
    assert_eq!(progress.nodes_completed, NODES);
    assert_eq!(progress.nodes_failed + progress.nodes_skipped, 0);
    let peak = verify(graph, &trace.lock().unwrap(), cap);
    Run {
        ns,
        peak,
        waves: progress.total_waves,
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut args = std::env::args().skip(1);
    let count = args.next().unwrap_or_else(|| "30".into());
    let Ok(pairs @ 1..=1000) = count.parse::<usize>() else {
        eprintln!("usage: paired_graph [pairs_per_cell=30] (1..1000)");
        std::process::exit(2);
    };
    if args.next().is_some() {
        eprintln!("expected only a pair count");
        std::process::exit(2);
    }

    let chain = Shape::Chain.build(NODES);
    let fork = Shape::ForkJoin.build(NODES);
    let mut cells = [(&chain, 0), (&fork, 0), (&chain, 10), (&fork, 10)];
    let mut samples = Vec::with_capacity(cells.len() * pairs);
    for round in 0..WARMUPS + pairs {
        let serial_first = round % 2 == 0;
        for (graph, delay_ms) in cells {
            let (serial, bounded) = if serial_first {
                (
                    measure(graph, delay_ms, 1).await,
                    measure(graph, delay_ms, CAP).await,
                )
            } else {
                let bounded = measure(graph, delay_ms, CAP).await;
                (measure(graph, delay_ms, 1).await, bounded)
            };
            if round >= WARMUPS {
                samples.push(json!({
                    "shape": graph.name,
                    "delay_ms": delay_ms,
                    "pair": round - WARMUPS + 1,
                    "first_cap": if serial_first { 1 } else { CAP },
                    "serial_ns": serial.ns,
                    "bounded_ns": bounded.ns,
                    "serial_peak": serial.peak,
                    "bounded_peak": bounded.peak,
                    "serial_waves": serial.waves,
                    "bounded_waves": bounded.waves,
                }));
            }
        }
        // Both orders see each position in a full eight-round cycle.
        if !serial_first {
            cells.rotate_left(1);
        }
    }

    let report = json!({
        "schema": "daf.paired_graph.v1",
        "runtime": "tokio_current_thread",
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "pairs_per_cell": pairs,
        "warmup_pairs_per_cell": WARMUPS,
        "nodes": NODES,
        "serial_cap": 1,
        "bounded_cap": CAP,
        "samples": samples,
    });
    println!("{report:#}");
}
