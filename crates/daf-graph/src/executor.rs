//! Graph execution engine.
//!
//! Drives the full lifecycle of an execution graph: plans waves via the
//! scheduler, spawns tokio tasks for parallel execution within each wave,
//! tracks progress, handles failures, and supports cancellation.

use crate::dag::ExecutionGraph;
use crate::error::GraphError;
use crate::node::{NodeId, NodeState};
use crate::scheduler::WaveScheduler;

use parking_lot::RwLock;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, instrument, warn};

// ---------------------------------------------------------------------------
// Callback types
// ---------------------------------------------------------------------------

/// Boxed async callback for node lifecycle events.
pub type NodeCallback =
    Box<dyn Fn(NodeId) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// Boxed async callback for node failure events (includes error message).
pub type NodeFailCallback =
    Box<dyn Fn(NodeId, String) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// Boxed async callback for wave completion events.
pub type WaveCallback =
    Box<dyn Fn(usize) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// Task handler: given a node ID, execute the node's work.
/// Returns `Ok(())` on success or `Err(message)` on failure.
pub type TaskHandler =
    Arc<dyn Fn(NodeId) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> + Send + Sync>;

// ---------------------------------------------------------------------------
// Progress
// ---------------------------------------------------------------------------

/// Real-time progress snapshot of graph execution.
#[derive(Debug, Clone)]
pub struct ExecutionProgress {
    /// Number of nodes that have reached a terminal state.
    pub nodes_completed: usize,
    /// Total number of nodes in the graph.
    pub nodes_total: usize,
    /// Current wave being executed (0-indexed).
    pub current_wave: usize,
    /// Total number of waves in the plan.
    pub total_waves: usize,
    /// Wall-clock time since execution started.
    pub elapsed: Duration,
    /// Number of nodes currently running.
    pub nodes_running: usize,
    /// Number of nodes that failed.
    pub nodes_failed: usize,
    /// Number of nodes that were skipped.
    pub nodes_skipped: usize,
}

impl ExecutionProgress {
    /// Completion percentage (0.0 to 1.0).
    pub fn completion_ratio(&self) -> f64 {
        if self.nodes_total == 0 {
            1.0
        } else {
            self.nodes_completed as f64 / self.nodes_total as f64
        }
    }
}

// ---------------------------------------------------------------------------
// GraphExecutor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct ExecutionTiming {
    start: Instant,
    wave: usize,
    total: usize,
    elapsed: Option<Duration>,
}

/// Executes an `ExecutionGraph` by driving waves of parallel tasks.
///
/// The executor owns the graph (wrapped in `Arc<RwLock>` for shared access
/// from spawned tasks) and a task handler that maps node IDs to actual work.
pub struct GraphExecutor {
    /// The execution graph, shared with spawned tasks.
    graph: Arc<RwLock<ExecutionGraph>>,
    execution_lock: tokio::sync::Mutex<()>,
    timing: RwLock<Option<ExecutionTiming>>,
    /// The function that executes a node's work.
    task_handler: TaskHandler,
    /// Cancellation token for cooperative shutdown.
    cancel_token: CancellationToken,
    /// Maximum concurrency (limits how many tasks run in parallel).
    max_concurrency: Option<usize>,
    /// Per-node timeout. If `None`, nodes can run indefinitely.
    node_timeout: Option<Duration>,
    /// Global execution timeout. If `None`, execution can run indefinitely.
    global_timeout: Option<Duration>,

    // Callbacks — all optional.
    on_node_start: Option<NodeCallback>,
    on_node_complete: Option<NodeCallback>,
    on_node_fail: Option<NodeFailCallback>,
    on_wave_complete: Option<WaveCallback>,
}

impl GraphExecutor {
    /// Create a new executor for the given graph and task handler.
    pub fn new(graph: ExecutionGraph, task_handler: TaskHandler) -> Self {
        Self {
            graph: Arc::new(RwLock::new(graph)),
            execution_lock: tokio::sync::Mutex::new(()),
            timing: RwLock::new(None),
            task_handler,
            cancel_token: CancellationToken::new(),
            max_concurrency: None,
            node_timeout: None,
            global_timeout: None,
            on_node_start: None,
            on_node_complete: None,
            on_node_fail: None,
            on_wave_complete: None,
        }
    }

    /// Set the cancellation token (allows external cancellation).
    pub fn with_cancel_token(mut self, token: CancellationToken) -> Self {
        self.cancel_token = token;
        self
    }

    /// Set maximum concurrency.
    pub fn with_max_concurrency(mut self, max: usize) -> Self {
        self.max_concurrency = Some(max);
        self
    }

    /// Set the per-attempt timeout. If a task also declares a timeout, the
    /// shorter limit applies. Retried handlers must tolerate repeated execution.
    pub fn with_node_timeout(mut self, timeout: Duration) -> Self {
        self.node_timeout = Some(timeout);
        self
    }

    /// Set global execution timeout.
    pub fn with_global_timeout(mut self, timeout: Duration) -> Self {
        self.global_timeout = Some(timeout);
        self
    }

    /// Set callback for node start events.
    pub fn on_node_start(mut self, cb: NodeCallback) -> Self {
        self.on_node_start = Some(cb);
        self
    }

    /// Set callback for node completion events.
    pub fn on_node_complete(mut self, cb: NodeCallback) -> Self {
        self.on_node_complete = Some(cb);
        self
    }

    /// Set callback for node failure events.
    pub fn on_node_fail(mut self, cb: NodeFailCallback) -> Self {
        self.on_node_fail = Some(cb);
        self
    }

    /// Set callback for wave completion events.
    pub fn on_wave_complete(mut self, cb: WaveCallback) -> Self {
        self.on_wave_complete = Some(cb);
        self
    }

    /// Get the cancellation token (for external code to trigger cancellation).
    pub fn cancel_token(&self) -> CancellationToken {
        self.cancel_token.clone()
    }

    /// Get a snapshot of current execution progress.
    pub fn progress(&self) -> ExecutionProgress {
        let graph = self.graph.read();
        let mut completed = 0;
        let mut running = 0;
        let mut failed = 0;
        let mut skipped = 0;
        let total = graph.node_count();

        for node in graph.nodes() {
            match node.state {
                NodeState::Succeeded => completed += 1,
                NodeState::Failed => {
                    completed += 1;
                    failed += 1;
                }
                NodeState::Skipped => {
                    completed += 1;
                    skipped += 1;
                }
                NodeState::Cancelled => {
                    completed += 1;
                }
                NodeState::Running => running += 1,
                _ => {}
            }
        }

        let timing = *self.timing.read();
        ExecutionProgress {
            nodes_completed: completed,
            nodes_total: total,
            current_wave: timing.map(|t| t.wave).unwrap_or(0),
            total_waves: timing.map(|t| t.total).unwrap_or(0),
            elapsed: timing
                .map(|t| t.elapsed.unwrap_or_else(|| t.start.elapsed()))
                .unwrap_or_default(),
            nodes_running: running,
            nodes_failed: failed,
            nodes_skipped: skipped,
        }
    }

    /// Execute the full graph, respecting dependencies, concurrency limits,
    /// timeouts, and cancellation.
    ///
    /// Returns the final execution progress on success, or a `GraphError`
    /// if the execution failed fatally (timeout, cancellation, etc.).
    #[instrument(skip(self), fields(graph_name))]
    pub async fn execute(&self) -> Result<ExecutionProgress, GraphError> {
        let _execution_lock = self
            .execution_lock
            .try_lock()
            .map_err(|_| GraphError::InvalidConfiguration("graph is already executing".into()))?;
        if self.graph.read().edges().any(|edge| {
            matches!(
                edge.effective_condition(),
                crate::edge::EdgeCondition::OnOutput(_)
            )
        }) {
            return Err(GraphError::UnsupportedOutputCondition);
        }
        struct Cleanup<'a>(&'a GraphExecutor);
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                self.0.cancel_remaining_nodes();
                if let Some(timing) = self.0.timing.write().as_mut() {
                    timing.elapsed = Some(timing.start.elapsed());
                }
            }
        }
        // Declared before JoinSet: task futures are aborted first on caller drop.
        let _cleanup = Cleanup(self);
        // Own spawned tasks outside the timed future: dropping a JoinHandle
        // detaches it, whereas timeout must stop and join every active worker.
        let mut tasks = JoinSet::new();
        let work = async {
            if let Some(limit) = self.global_timeout {
                match tokio::time::timeout(limit, self.execute_inner(&mut tasks)).await {
                    Ok(result) => result,
                    Err(_) => Err(GraphError::GlobalTimeout(limit)),
                }
            } else {
                self.execute_inner(&mut tasks).await
            }
        };
        let result = tokio::select! {
            biased;
            _ = self.cancel_token.cancelled() => Err(GraphError::Cancelled),
            result = work => result,
        };
        tasks.abort_all();
        while tasks.join_next().await.is_some() {}
        if result.is_err() {
            // Aborted handlers can no longer race with these state updates.
            self.cancel_remaining_nodes();
        }
        result
    }

    async fn execute_inner(
        &self,
        tasks: &mut JoinSet<(NodeId, Result<(), String>, Duration)>,
    ) -> Result<ExecutionProgress, GraphError> {
        let start = Instant::now();
        let graph_name = self.graph.read().name.clone();
        info!(graph = %graph_name, "starting graph execution");

        // Estimate progress once. Real outcomes may unlock different branches.
        let scheduler = match self.max_concurrency {
            Some(max) => WaveScheduler::with_max_concurrency(max),
            None => WaveScheduler::new(),
        };

        let plan = {
            let graph = self.graph.read();
            scheduler.plan_waves(&graph)?
        };

        info!(
            waves = plan.waves.len(),
            nodes = plan.total_nodes(),
            estimated = ?plan.total_estimated_duration,
            parallelism = plan.parallelism_factor,
            "execution plan ready"
        );

        let planned_waves = plan.waves.len();
        drop(plan);

        *self.timing.write() = Some(ExecutionTiming {
            start,
            wave: 0,
            total: planned_waves,
            elapsed: None,
        });
        let concurrency_semaphore = self
            .max_concurrency
            .map(|max| Arc::new(Semaphore::new(max)));

        // Execute wave by wave.
        let mut wave_number = 0;
        loop {
            // Select only the current wave so failure recovery follows live state.
            let wave = {
                let mut graph = self.graph.write();
                graph.skip_impossible_nodes();
                scheduler.next_wave(&graph, wave_number)?
            };
            let Some(wave) = wave else {
                break;
            };
            *self.timing.write() = Some(ExecutionTiming {
                start,
                wave: wave_number,
                total: planned_waves.max(wave_number + 1),
                elapsed: None,
            });
            // Check cancellation.
            if self.cancel_token.is_cancelled() {
                warn!("execution cancelled before wave {}", wave.wave_number);
                self.cancel_remaining_nodes();
                return Err(GraphError::Cancelled);
            }

            // Check global timeout.
            if let Some(global_timeout) = self.global_timeout {
                if start.elapsed() > global_timeout {
                    warn!("global timeout exceeded");
                    self.cancel_remaining_nodes();
                    return Err(GraphError::GlobalTimeout(global_timeout));
                }
            }

            debug!(
                wave = wave.wave_number,
                nodes = wave.nodes.len(),
                "executing wave"
            );

            // Mark all wave nodes as Running.
            {
                let mut graph = self.graph.write();
                for &node_id in &wave.nodes {
                    if let Some(node) = graph.get_node_mut(node_id) {
                        // Only run nodes that are still Pending (skip already-skipped ones).
                        if node.state == NodeState::Pending {
                            node.state = NodeState::Ready;
                        }
                    }
                }
            }

            // Filter to only nodes that are Ready (not skipped by cascade).
            let runnable: Vec<NodeId> = {
                let graph = self.graph.read();
                wave.nodes
                    .iter()
                    .copied()
                    .filter(|id| {
                        graph
                            .get_node(*id)
                            .is_some_and(|n| n.state == NodeState::Ready)
                    })
                    .collect()
            };

            // Spawn tasks for all runnable nodes in this wave.
            let mut task_nodes = HashMap::with_capacity(runnable.len());
            for node_id in runnable {
                let graph = Arc::clone(&self.graph);
                let handler = Arc::clone(&self.task_handler);
                let cancel = self.cancel_token.clone();
                let (max_retries, task_timeout) = {
                    let g = graph.read();
                    g.get_node(node_id)
                        .and_then(|node| node.task_spec.as_ref())
                        .map(|spec| (spec.max_retries, spec.timeout))
                        .unwrap_or((0, None))
                };
                let node_timeout = match (self.node_timeout, task_timeout) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                let semaphore = concurrency_semaphore.clone();

                // Fire on_node_start callback.
                if let Some(ref cb) = self.on_node_start {
                    cb(node_id).await;
                }

                // Mark as Running.
                {
                    let mut g = graph.write();
                    if let Some(node) = g.get_node_mut(node_id) {
                        node.state = NodeState::Running;
                    }
                }

                let handle = tasks.spawn(async move {
                    // Acquire semaphore permit if concurrency-limited.
                    let _permit = if let Some(ref sem) = semaphore {
                        Some(sem.acquire().await.expect("semaphore closed"))
                    } else {
                        None
                    };

                    let node_start = Instant::now();

                    // Keep the node Running until the final attempt, so a
                    // transient failure cannot cascade to dependent nodes.
                    let mut retries_remaining = max_retries;
                    let mut cancelled = false;
                    let result = loop {
                        let attempt = tokio::select! {
                            biased;
                            _ = cancel.cancelled() => {
                                cancelled = true;
                                Err("cancelled".to_string())
                            }
                            result = async {
                                if let Some(timeout) = node_timeout {
                                    match tokio::time::timeout(timeout, handler(node_id)).await {
                                        Ok(r) => r,
                                        Err(_) => Err(format!("timed out after {timeout:?}")),
                                    }
                                } else {
                                    handler(node_id).await
                                }
                            } => result,
                        };
                        if attempt.is_ok() || cancelled || retries_remaining == 0 {
                            break attempt;
                        }
                        retries_remaining -= 1;
                        // Cooperate even when a handler fails synchronously.
                        tokio::task::yield_now().await;
                    };

                    let elapsed = node_start.elapsed();

                    // Update node state.
                    let mut g = graph.write();
                    if g.get_node(node_id)
                        .is_some_and(|node| node.state == NodeState::Cancelled)
                    {
                        return (node_id, Err("cancelled".into()), elapsed);
                    }
                    match &result {
                        Ok(()) => {
                            let _ = g.mark_complete(node_id, NodeState::Succeeded, Some(elapsed));
                        }
                        Err(_) => {
                            if cancelled {
                                let _ =
                                    g.mark_complete(node_id, NodeState::Cancelled, Some(elapsed));
                            } else {
                                let _ = g.mark_complete(node_id, NodeState::Failed, Some(elapsed));
                            }
                        }
                    }

                    (node_id, result, elapsed)
                });

                task_nodes.insert(handle.id(), node_id);
            }

            // Wait for all tasks in this wave to complete.
            while let Some(joined) = tasks.join_next_with_id().await {
                match joined {
                    Ok((task_id, (node_id, result, _elapsed))) => {
                        task_nodes.remove(&task_id);
                        match result {
                            Ok(()) => {
                                if let Some(ref cb) = self.on_node_complete {
                                    cb(node_id).await;
                                }
                            }
                            Err(msg) => {
                                if let Some(ref cb) = self.on_node_fail {
                                    cb(node_id, msg).await;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        error!("task panicked: {e}");
                        if let Some(node_id) = task_nodes.remove(&e.id()) {
                            self.graph
                                .write()
                                .mark_complete(node_id, NodeState::Failed, None)?;
                            if let Some(ref cb) = self.on_node_fail {
                                cb(node_id, format!("task join failed: {e}")).await;
                            }
                        }
                    }
                }
            }

            // Fire on_wave_complete callback.
            if let Some(ref cb) = self.on_wave_complete {
                cb(wave.wave_number).await;
            }
            wave_number += 1;
        }
        if self.cancel_token.is_cancelled() {
            return Err(GraphError::Cancelled);
        }

        let elapsed = start.elapsed();
        info!(elapsed = ?elapsed, "graph execution complete");

        let mut progress = self.progress();
        progress.elapsed = elapsed;
        progress.total_waves = wave_number;
        progress.current_wave = wave_number.saturating_sub(1);
        *self.timing.write() = Some(ExecutionTiming {
            start,
            wave: progress.current_wave,
            total: wave_number,
            elapsed: Some(elapsed),
        });
        Ok(progress)
    }

    /// Mark all non-terminal nodes as Cancelled.
    fn cancel_remaining_nodes(&self) {
        let mut graph = self.graph.write();
        let ids: Vec<NodeId> = graph
            .nodes()
            .filter(|n| !n.state.is_terminal())
            .map(|n| n.id)
            .collect();
        for id in ids {
            if let Some(node) = graph.get_node_mut(id) {
                node.state = NodeState::Cancelled;
            }
        }
    }

    /// Get a read-only reference to the underlying graph.
    pub fn graph(&self) -> &Arc<RwLock<ExecutionGraph>> {
        &self.graph
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edge::{Edge, EdgeKind};
    use crate::node::{Node, NodeKind};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn noop_handler() -> TaskHandler {
        Arc::new(|_| Box::pin(async { Ok(()) }))
    }

    fn counting_handler(counter: Arc<AtomicUsize>) -> TaskHandler {
        Arc::new(move |_| {
            let c = counter.clone();
            Box::pin(async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok(())
            })
        })
    }

    fn make_task(name: &str) -> Node {
        Node::new(NodeKind::Task, name)
    }

    fn retry_task(name: &str, retries: u32, timeout: Option<Duration>) -> Node {
        make_task(name).with_task_spec(crate::node::TaskSpec {
            task_type: "test".into(),
            params: serde_json::Value::Null,
            timeout,
            max_retries: retries,
        })
    }

    #[tokio::test]
    async fn cancellation_interrupts_hanging_lifecycle_callback() {
        let mut graph = ExecutionGraph::new("callback-cancellation");
        graph.add_node(make_task("a"));
        let token = CancellationToken::new();
        let executor = GraphExecutor::new(graph, noop_handler())
            .with_cancel_token(token.clone())
            .on_node_start(Box::new(|_| Box::pin(std::future::pending())));
        let cancelling = async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            token.cancel();
        };
        let (result, _) = tokio::join!(executor.execute(), cancelling);
        assert!(matches!(result, Err(GraphError::Cancelled)));
        assert_eq!(executor.progress().nodes_completed, 1);
    }

    #[tokio::test]
    async fn caller_drop_cancels_nodes_and_rejects_overlapping_execution() {
        let mut graph = ExecutionGraph::new("caller-drop");
        graph.add_node(make_task("a"));
        let handler: TaskHandler = Arc::new(|_| Box::pin(std::future::pending()));
        let executor = GraphExecutor::new(graph, handler);
        {
            let work = executor.execute();
            tokio::pin!(work);
            tokio::select! {
                _ = &mut work => panic!("handler must hang"),
                _ = tokio::time::sleep(Duration::from_millis(5)) => {}
            }
            assert_eq!(executor.progress().nodes_running, 1);
            assert!(executor.progress().elapsed > Duration::ZERO);
            assert!(matches!(
                executor.execute().await,
                Err(GraphError::InvalidConfiguration(_))
            ));
        }
        assert_eq!(executor.progress().nodes_running, 0);
        assert_eq!(executor.progress().nodes_completed, 1);
        assert!(
            executor
                .graph()
                .read()
                .nodes()
                .all(|node| node.state == NodeState::Cancelled)
        );
    }

    #[tokio::test]
    async fn failure_routes_recovery_and_always_cleanup() {
        let mut graph = ExecutionGraph::new("recovery");
        let failed = graph.add_node(make_task("failed"));
        let recovery = graph.add_node(make_task("recovery"));
        let cleanup = graph.add_node(make_task("cleanup"));
        let success_only = graph.add_node(make_task("success-only"));
        graph
            .add_edge(
                Edge::new(failed, recovery, EdgeKind::Conditional)
                    .with_condition(crate::edge::EdgeCondition::OnFailure),
            )
            .unwrap();
        graph
            .add_edge(
                Edge::new(failed, cleanup, EdgeKind::DependsOn)
                    .with_condition(crate::edge::EdgeCondition::Always),
            )
            .unwrap();
        graph
            .add_edge(Edge::new(failed, success_only, EdgeKind::DependsOn))
            .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let handler: TaskHandler = Arc::new(move |id| {
            let observed = observed.clone();
            Box::pin(async move {
                assert_ne!(id, success_only);
                observed.fetch_add(1, Ordering::SeqCst);
                if id == failed {
                    Err("failed".into())
                } else {
                    Ok(())
                }
            })
        });
        let executor = GraphExecutor::new(graph, handler);
        let progress = executor.execute().await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!((progress.nodes_completed, progress.nodes_skipped), (4, 1));
        assert_eq!(
            executor.graph().read().get_node(recovery).unwrap().state,
            NodeState::Succeeded
        );
        assert_eq!(
            executor.graph().read().get_node(cleanup).unwrap().state,
            NodeState::Succeeded
        );
    }

    #[tokio::test]
    async fn recovery_extends_the_initial_wave_estimate() {
        let mut graph = ExecutionGraph::new("extra-wave");
        let root = graph.add_node(make_task("root"));
        let recovery = graph.add_node(make_task("recovery"));
        graph
            .add_edge(
                Edge::new(root, recovery, EdgeKind::Conditional)
                    .with_condition(crate::edge::EdgeCondition::OnFailure),
            )
            .unwrap();
        assert_eq!(
            WaveScheduler::new().plan_waves(&graph).unwrap().waves.len(),
            1
        );

        let handler: TaskHandler = Arc::new(move |id| {
            Box::pin(async move {
                if id == root {
                    Err("failed".into())
                } else {
                    Ok(())
                }
            })
        });
        let waves = Arc::new(RwLock::new(Vec::new()));
        let observed = waves.clone();
        let executor = GraphExecutor::new(graph, handler).on_wave_complete(Box::new(move |wave| {
            observed.write().push(wave);
            Box::pin(async {})
        }));
        let progress = executor.execute().await.unwrap();
        assert_eq!(*waves.read(), [0, 1]);
        assert_eq!((progress.current_wave, progress.total_waves), (1, 2));
        assert_eq!(
            executor.graph().read().get_node(recovery).unwrap().state,
            NodeState::Succeeded
        );
    }

    #[tokio::test]
    async fn success_skips_failure_branch_but_runs_its_cleanup() {
        let mut graph = ExecutionGraph::new("success-branch");
        let success = graph.add_node(make_task("success"));
        let recovery = graph.add_node(make_task("recovery"));
        let cleanup = graph.add_node(make_task("cleanup"));
        graph
            .add_edge(
                Edge::new(success, recovery, EdgeKind::Conditional)
                    .with_condition(crate::edge::EdgeCondition::OnFailure),
            )
            .unwrap();
        graph
            .add_edge(
                Edge::new(recovery, cleanup, EdgeKind::Conditional)
                    .with_condition(crate::edge::EdgeCondition::Always),
            )
            .unwrap();
        let executor = GraphExecutor::new(graph, noop_handler());
        let progress = executor.execute().await.unwrap();
        assert_eq!((progress.nodes_completed, progress.nodes_skipped), (3, 1));
        assert_eq!(
            executor.graph().read().get_node(cleanup).unwrap().state,
            NodeState::Succeeded
        );
    }

    #[tokio::test]
    async fn unsupported_output_route_is_rejected_before_work() {
        let mut graph = ExecutionGraph::new("output");
        let a = graph.add_node(make_task("a"));
        let b = graph.add_node(make_task("b"));
        graph
            .add_edge(
                Edge::new(a, b, EdgeKind::Conditional)
                    .with_condition(crate::edge::EdgeCondition::OnOutput("classified".into())),
            )
            .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let executor = GraphExecutor::new(graph, counting_handler(calls.clone()));
        assert!(matches!(
            executor.execute().await,
            Err(GraphError::UnsupportedOutputCondition)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn zero_concurrency_is_rejected() {
        let mut graph = ExecutionGraph::new("zero");
        graph.add_node(make_task("a"));
        let executor = GraphExecutor::new(graph, noop_handler()).with_max_concurrency(0);
        assert!(matches!(
            executor.execute().await,
            Err(GraphError::InvalidConfiguration(_))
        ));
    }

    #[tokio::test]
    async fn global_deadline_drops_and_joins_active_wave() {
        let mut graph = ExecutionGraph::new("deadline-wave");
        for name in ["a", "b", "c"] {
            graph.add_node(make_task(name));
        }
        let calls = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));
        struct Guard(Arc<AtomicUsize>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let entered = calls.clone();
        let finished = drops.clone();
        let handler: TaskHandler = Arc::new(move |_| {
            let entered = entered.clone();
            let finished = finished.clone();
            Box::pin(async move {
                entered.fetch_add(1, Ordering::SeqCst);
                let _guard = Guard(finished);
                std::future::pending::<()>().await;
                Ok(())
            })
        });
        let executor = GraphExecutor::new(graph, handler)
            .with_max_concurrency(2)
            .with_global_timeout(Duration::from_millis(20));
        let result = tokio::time::timeout(Duration::from_secs(2), executor.execute())
            .await
            .unwrap();
        assert!(matches!(result, Err(GraphError::GlobalTimeout(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            drops.load(Ordering::SeqCst),
            2,
            "must join cleanup before returning"
        );
        assert!(
            executor
                .graph()
                .read()
                .nodes()
                .all(|n| n.state == NodeState::Cancelled)
        );
    }

    #[tokio::test]
    async fn global_deadline_bounds_retry_loop() {
        let mut graph = ExecutionGraph::new("deadline-retry");
        graph.add_node(retry_task("a", u32::MAX, None));
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let handler: TaskHandler = Arc::new(move |_| {
            let calls = observed.clone();
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Err("retryable failure".into())
            })
        });
        let executor =
            GraphExecutor::new(graph, handler).with_global_timeout(Duration::from_millis(20));
        let result = tokio::time::timeout(Duration::from_secs(2), executor.execute())
            .await
            .unwrap();
        assert!(matches!(result, Err(GraphError::GlobalTimeout(_))));
        let count = calls.load(Ordering::SeqCst);
        assert!(count > 1);
        tokio::task::yield_now().await;
        assert_eq!(calls.load(Ordering::SeqCst), count, "no detached retries");
        assert_eq!(executor.progress().nodes_running, 0);
    }

    #[tokio::test]
    async fn panic_skips_dependents_and_preserves_independent_work() {
        let mut graph = ExecutionGraph::new("panic-containment");
        let a = graph.add_node(make_task("a"));
        let b = graph.add_node(make_task("b"));
        let c = graph.add_node(make_task("c"));
        graph
            .add_edge(Edge::new(a, b, EdgeKind::DependsOn))
            .unwrap();
        let independent = Arc::new(AtomicUsize::new(0));
        let observed = independent.clone();
        let handler: TaskHandler = Arc::new(move |id| {
            let observed = observed.clone();
            Box::pin(async move {
                assert_ne!(id, b, "dependent must never execute");
                if id == a {
                    panic!("controlled handler panic");
                }
                assert_eq!(id, c);
                observed.fetch_add(1, Ordering::SeqCst);
                Ok(())
            })
        });
        let failures = Arc::new(AtomicUsize::new(0));
        let reported = failures.clone();
        let executor = GraphExecutor::new(graph, handler).on_node_fail(Box::new(move |id, _| {
            assert_eq!(id, a);
            reported.fetch_add(1, Ordering::SeqCst);
            Box::pin(async {})
        }));
        let p = executor.execute().await.unwrap();
        assert_eq!(
            (p.nodes_failed, p.nodes_skipped, p.nodes_running),
            (1, 1, 0)
        );
        assert_eq!(independent.load(Ordering::SeqCst), 1);
        assert_eq!(failures.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn transient_failure_retries_before_releasing_dependent() {
        let mut graph = ExecutionGraph::new("retry-success");
        let a = graph.add_node(retry_task("a", 1, None));
        let b = graph.add_node(make_task("b"));
        graph
            .add_edge(Edge::new(a, b, EdgeKind::DependsOn))
            .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let handler: TaskHandler = Arc::new(move |id| {
            let calls = observed.clone();
            Box::pin(async move {
                if id == a {
                    if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                        return Err("transient".into());
                    }
                } else {
                    assert_eq!(calls.load(Ordering::SeqCst), 2);
                }
                Ok(())
            })
        });
        let executor = GraphExecutor::new(graph, handler);
        let p = executor.execute().await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            (p.nodes_completed, p.nodes_failed, p.nodes_skipped),
            (2, 0, 0)
        );
    }

    #[tokio::test]
    async fn exhausted_retries_skip_dependent_and_preserve_independent_work() {
        let mut graph = ExecutionGraph::new("retry-exhausted");
        let a = graph.add_node(retry_task("a", 2, None));
        let b = graph.add_node(make_task("b"));
        let c = graph.add_node(make_task("c"));
        graph
            .add_edge(Edge::new(a, b, EdgeKind::DependsOn))
            .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let handler: TaskHandler = Arc::new(move |id| {
            let calls = observed.clone();
            Box::pin(async move {
                assert_ne!(id, b, "failed dependency must prevent invocation");
                if id == a {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Err("persistent".into())
                } else {
                    Ok(())
                }
            })
        });
        let executor = GraphExecutor::new(graph, handler);
        let p = executor.execute().await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!((p.nodes_failed, p.nodes_skipped), (1, 1));
        assert_eq!(
            executor.graph().read().get_node(c).unwrap().state,
            NodeState::Succeeded
        );
    }

    #[tokio::test]
    async fn task_timeout_retries_and_drops_each_attempt() {
        let mut graph = ExecutionGraph::new("retry-timeout");
        let a = graph.add_node(retry_task("a", 1, Some(Duration::from_millis(1))));
        let b = graph.add_node(make_task("b"));
        graph
            .add_edge(Edge::new(a, b, EdgeKind::DependsOn))
            .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));
        struct DropCounter(Arc<AtomicUsize>);
        impl Drop for DropCounter {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let observed = calls.clone();
        let dropped = drops.clone();
        let handler: TaskHandler = Arc::new(move |id| {
            let calls = observed.clone();
            let drops = dropped.clone();
            Box::pin(async move {
                assert_eq!(id, a);
                calls.fetch_add(1, Ordering::SeqCst);
                let _guard = DropCounter(drops);
                std::future::pending::<()>().await;
                Ok(())
            })
        });
        let executor = GraphExecutor::new(graph, handler).with_node_timeout(Duration::from_secs(5));
        let p = tokio::time::timeout(Duration::from_secs(1), executor.execute())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(drops.load(Ordering::SeqCst), 2);
        assert_eq!((p.nodes_failed, p.nodes_skipped), (1, 1));
    }

    #[tokio::test]
    async fn cancellation_does_not_retry() {
        let mut graph = ExecutionGraph::new("retry-cancel");
        let a = graph.add_node(retry_task("a", 10, None));
        let token = CancellationToken::new();
        let cancel = token.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let handler: TaskHandler = Arc::new(move |_| {
            let cancel = cancel.clone();
            let calls = observed.clone();
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                cancel.cancel();
                std::future::pending::<()>().await;
                Ok(())
            })
        });
        let executor = GraphExecutor::new(graph, handler).with_cancel_token(token);
        assert!(matches!(
            executor.execute().await,
            Err(GraphError::Cancelled)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            executor.graph().read().get_node(a).unwrap().state,
            NodeState::Cancelled
        );
    }

    #[tokio::test]
    async fn execute_empty_graph() {
        let g = ExecutionGraph::new("empty");
        let executor = GraphExecutor::new(g, noop_handler());
        let progress = executor.execute().await.unwrap();
        assert_eq!(progress.nodes_total, 0);
    }

    #[tokio::test]
    async fn execute_single_node() {
        let mut g = ExecutionGraph::new("single");
        g.add_node(make_task("only"));
        let counter = Arc::new(AtomicUsize::new(0));
        let executor = GraphExecutor::new(g, counting_handler(counter.clone()));
        let progress = executor.execute().await.unwrap();
        assert_eq!(counter.load(Ordering::SeqCst), 1);
        assert_eq!(progress.nodes_completed, 1);
    }

    #[tokio::test]
    async fn execute_linear_chain() {
        let mut g = ExecutionGraph::new("chain");
        let a = g.add_node(make_task("a"));
        let b = g.add_node(make_task("b"));
        let c = g.add_node(make_task("c"));
        g.add_edge(Edge::new(a, b, EdgeKind::DependsOn)).unwrap();
        g.add_edge(Edge::new(b, c, EdgeKind::DependsOn)).unwrap();

        let counter = Arc::new(AtomicUsize::new(0));
        let executor = GraphExecutor::new(g, counting_handler(counter.clone()));
        let progress = executor.execute().await.unwrap();
        assert_eq!(counter.load(Ordering::SeqCst), 3);
        assert_eq!(progress.nodes_completed, 3);
    }

    #[tokio::test]
    async fn execute_with_failure() {
        let mut g = ExecutionGraph::new("fail");
        let a = g.add_node(make_task("a"));
        let b = g.add_node(make_task("b"));
        g.add_edge(Edge::new(a, b, EdgeKind::DependsOn)).unwrap();

        // Handler that fails on "a".
        let fail_a = a;
        let handler: TaskHandler = Arc::new(move |id| {
            Box::pin(async move {
                if id == fail_a {
                    Err("boom".into())
                } else {
                    Ok(())
                }
            })
        });

        let executor = GraphExecutor::new(g, handler);
        let progress = executor.execute().await.unwrap();
        // a failed, b should be skipped.
        assert_eq!(progress.nodes_failed, 1);
        assert_eq!(progress.nodes_skipped, 1);
    }

    #[tokio::test]
    async fn execute_cancellation() {
        let mut g = ExecutionGraph::new("cancel");
        g.add_node(make_task("slow"));

        // Handler that sleeps forever.
        let handler: TaskHandler = Arc::new(|_| {
            Box::pin(async {
                tokio::time::sleep(Duration::from_secs(3600)).await;
                Ok(())
            })
        });

        let token = CancellationToken::new();
        let executor = GraphExecutor::new(g, handler).with_cancel_token(token.clone());

        // Cancel after a short delay.
        let cancel_token = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_token.cancel();
        });

        let result = executor.execute().await;
        // The node itself may have been cancelled or the wave loop caught it.
        // Either way, we should not hang.
        assert!(
            result.is_ok() || matches!(result, Err(GraphError::Cancelled)),
            "expected ok or cancelled, got {result:?}"
        );
    }

    #[tokio::test]
    async fn execute_with_node_timeout() {
        let mut g = ExecutionGraph::new("timeout");
        g.add_node(make_task("slow"));

        let handler: TaskHandler = Arc::new(|_| {
            Box::pin(async {
                tokio::time::sleep(Duration::from_secs(10)).await;
                Ok(())
            })
        });

        let executor = GraphExecutor::new(g, handler).with_node_timeout(Duration::from_millis(50));

        let progress = executor.execute().await.unwrap();
        assert_eq!(progress.nodes_failed, 1);
    }

    #[tokio::test]
    async fn progress_completion_ratio() {
        let progress = ExecutionProgress {
            nodes_completed: 3,
            nodes_total: 10,
            current_wave: 1,
            total_waves: 3,
            elapsed: Duration::from_secs(5),
            nodes_running: 2,
            nodes_failed: 0,
            nodes_skipped: 0,
        };
        assert!((progress.completion_ratio() - 0.3).abs() < f64::EPSILON);
    }
}
