//! Shared graph fixtures for Criterion and the paired execution example.

use daf_graph::{Edge, EdgeKind, ExecutionGraph, Node, NodeKind};

#[derive(Clone, Copy)]
pub enum Shape {
    Chain,
    ForkJoin,
}

impl Shape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chain => "chain",
            Self::ForkJoin => "fork_join",
        }
    }

    /// Use identical task names for both shapes. Only the dependencies change.
    pub fn build(self, size: usize) -> ExecutionGraph {
        assert!(size >= 3);
        let mut graph = ExecutionGraph::new(self.label());
        let nodes: Vec<_> = (0..size)
            .map(|i| graph.add_node(Node::new(NodeKind::Task, format!("task-{i}"))))
            .collect();
        let mut connect = |from: usize, to: usize| {
            graph
                .add_edge(Edge::new(nodes[from], nodes[to], EdgeKind::DependsOn))
                .expect("fixture must be acyclic");
        };
        match self {
            Self::Chain => {
                for i in 1..size {
                    connect(i - 1, i);
                }
            }
            Self::ForkJoin => {
                for i in 1..size - 1 {
                    connect(0, i);
                    connect(i, size - 1);
                }
            }
        }
        graph
    }
}
