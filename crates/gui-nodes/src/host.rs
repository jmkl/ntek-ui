//! A scheduler for graphs the **app** evaluates: on its own threads, on the GPU, over time.
//!
//! The built-in [`Evaluator`](crate::flow::Evaluator) computes everything inline, which suits
//! small values. An image-processing node can take seconds, so the app wants to run it elsewhere,
//! show that it is pending, cancel it when the user keeps editing, skip what depends on a failure,
//! and compute a fast low-resolution preview first and the exact result when the user pauses.
//! The [`Scheduler`] does the bookkeeping of that and nothing else: it has **no threads and no
//! evaluation**. The app asks it for [`Job`]s, runs them however it likes, and reports back.
//!
//! ```ignore
//! // when the editor says something changed
//! sched.apply(canvas.graph(), &event, Quality::Preview);
//! // every frame / after any report
//! for job in sched.ready(canvas.graph()) {
//!     let inputs = to_my_payloads(&job.inputs);               // `Value` is not `Send`
//!     let (id, generation, scale) = (job.node, job.generation, job.scale);
//!     pool.spawn(move || {
//!         let result = run_node(&job_spec, inputs, scale);     // on a worker thread
//!         proxy.send(Msg::Done(id, generation, result));       // back to the UI thread
//!     });
//! }
//! // in update, on the UI thread:
//! Msg::Done(id, generation, r) => { sched.complete(id, generation, r.map(to_values)); }
//! // show it
//! canvas.set_statuses(sched.statuses());
//! // after the user has been idle for a moment
//! sched.refine(canvas.graph());                                // preview -> exact
//! ```
//!
//! # What it guarantees
//!
//! - **Order.** A job is handed out only when every node feeding it is done.
//! - **Staleness.** Each node has a generation number that goes up whenever it is invalidated or
//!   cancelled. A [`complete`](Scheduler::complete) with an old generation is ignored, so a slow
//!   worker that was overtaken by a newer edit cannot overwrite the new result.
//! - **Failure.** When a node fails, everything downstream is marked [`Status::Blocked`] and
//!   never handed out. Fix the node and [`retry`](Scheduler::retry) it.
//! - **Cancel.** [`cancel`](Scheduler::cancel) forgets a running node (its late completion is
//!   dropped) and blocks what depends on it. Stopping the worker itself is the app's business.
//! - **Quality.** Edits are scheduled as [`Quality::Preview`] (`job.scale` is the preview scale,
//!   default 0.25, so the app can process a smaller picture); [`refine`](Scheduler::refine)
//!   reschedules finished previews as [`Quality::Exact`]. Old results stay readable while a node
//!   is pending.
//! - **Manual nodes** (see [`manual`](Scheduler::manual)) wait for [`press`](Scheduler::press)
//!   and show [`Status::Stale`] meanwhile, and what is downstream of them is not recomputed.
//!
//! Limits: group nodes are not entered (groups are not scheduled; evaluate their contents with
//! the app's own logic), and `Value` holds `Rc`s, so a [`Job`] stays on the UI thread: convert
//! its inputs to what your workers use.

use std::collections::{HashMap, HashSet};

use crate::canvas::Event;
use crate::flow::{DataType, Value};
use crate::graph::{Dir, Graph, Node, NodeId, Port, Role};
use crate::status::Status;

/// How exact a result should be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// fast and rough: process a reduced picture while the user is still editing
    Preview,
    /// the real thing
    Exact,
}

/// One node to compute. Hand it to a worker, then report with [`Scheduler::complete`].
#[derive(Clone, Debug)]
pub struct Job {
    /// the node
    pub node: NodeId,
    /// give this back to `complete`: a stale one is ignored
    pub generation: u64,
    /// preview or exact
    pub quality: Quality,
    /// `1.0` for exact, the scheduler's preview scale for a preview
    pub scale: f32,
    /// the node as it is now: its kind, fields and sockets
    pub node_spec: Node,
    /// what arrives on each input (every link's value, converted to the socket's type; the
    /// socket's default when unlinked)
    pub inputs: Vec<Vec<Value>>,
}

struct Entry {
    generation: u64,
    status: Status,
    quality: Quality,
    result: Option<Vec<Value>>,
    running_gen: Option<u64>,
}

/// See the [module documentation](self).
pub struct Scheduler {
    entries: HashMap<NodeId, Entry>,
    preview_scale: f32,
    manual: Option<Box<dyn Fn(&Node) -> bool>>,
    pressed: HashSet<NodeId>,
}

impl Default for Scheduler {
    fn default() -> Self {
        Scheduler::new()
    }
}

fn scheduled(n: &Node) -> bool {
    n.role == Role::Normal && !n.reroute
}

impl Scheduler {
    /// A scheduler with nothing known yet: every node is scheduled by the first
    /// [`Scheduler::ready`].
    pub fn new() -> Scheduler {
        Scheduler {
            entries: HashMap::new(),
            preview_scale: 0.25,
            manual: None,
            pressed: HashSet::new(),
        }
    }

    /// The scale a [`Quality::Preview`] job carries (default 0.25).
    pub fn preview_scale(mut self, s: f32) -> Self {
        self.preview_scale = s.clamp(0.01, 1.0);
        self
    }

    /// Which nodes wait for [`Scheduler::press`] instead of running when their inputs change.
    pub fn manual(mut self, f: impl Fn(&Node) -> bool + 'static) -> Self {
        self.manual = Some(Box::new(f));
        self
    }

    fn is_manual(&self, n: &Node) -> bool {
        self.manual.as_ref().is_some_and(|f| f(n))
    }

    fn entry(&mut self, id: NodeId) -> &mut Entry {
        self.entries.entry(id).or_insert(Entry {
            generation: 0,
            status: Status::Pending,
            quality: Quality::Preview,
            result: None,
            running_gen: None,
        })
    }

    /// `ids` and everything fed by them, stopping at a manual node that has not been pressed
    /// (it becomes stale and holds back what is after it).
    fn downstream(&self, graph: &Graph, ids: &[NodeId]) -> Vec<NodeId> {
        let mut seen: Vec<NodeId> = Vec::new();
        let mut todo: Vec<NodeId> = ids.to_vec();
        while let Some(id) = todo.pop() {
            if seen.contains(&id) || graph.node(id).is_none() {
                continue;
            }
            seen.push(id);
            let waits = graph
                .node(id)
                .is_some_and(|n| self.is_manual(n) && !self.pressed.contains(&id));
            if waits {
                continue;
            }
            todo.extend(
                graph
                    .links()
                    .iter()
                    .filter(|l| l.from.node == id)
                    .map(|l| l.to.node),
            );
        }
        seen
    }

    /// Mark `ids` and what depends on them as out of date, to be handed out by
    /// [`Scheduler::ready`] at `quality`. Anything of theirs that is running is overtaken.
    pub fn invalidate(&mut self, graph: &Graph, ids: &[NodeId], quality: Quality) {
        for id in self.downstream(graph, ids) {
            let Some(node) = graph.node(id) else { continue };
            if !scheduled(node) {
                continue;
            }
            let waits = self.is_manual(node) && !self.pressed.contains(&id);
            let e = self.entry(id);
            e.generation += 1;
            e.quality = quality;
            e.running_gen = None;
            e.status = if waits {
                Status::Stale
            } else {
                Status::Pending
            };
        }
    }

    /// Recompute everything.
    pub fn invalidate_all(&mut self, graph: &Graph, quality: Quality) {
        let ids: Vec<NodeId> = graph.nodes().map(|n| n.id).collect();
        self.invalidate(graph, &ids, quality);
    }

    /// Run manual node `id` (the user pressed its button) at full quality.
    pub fn press(&mut self, graph: &Graph, id: NodeId) {
        self.pressed.insert(id);
        self.invalidate(graph, &[id], Quality::Exact);
    }

    /// Schedule again a node that failed, was cancelled, or is blocked, and what depends on it.
    pub fn retry(&mut self, graph: &Graph, id: NodeId) {
        self.invalidate(graph, &[id], Quality::Exact);
    }

    /// Mark what an editor event changed, like [`Evaluator::apply`](crate::flow::Evaluator::apply):
    /// values, links, mutes, removals, undo. A button press runs a manual node.
    pub fn apply(&mut self, graph: &Graph, e: &Event, quality: Quality) {
        match e {
            Event::Button { node, .. } => self.press(graph, *node),
            Event::Value { node, .. }
            | Event::Text { node, .. }
            | Event::Choice { node, .. }
            | Event::Color { node, .. }
            | Event::Number { node, .. }
            | Event::Toggled { node, .. }
            | Event::Custom { node, .. } => self.invalidate(graph, &[*node], quality),
            Event::Linked { link, replaced } => {
                self.invalidate(graph, &[link.to.node], quality);
                if let Some(r) = replaced {
                    self.invalidate(graph, &[r.to.node], quality);
                }
            }
            Event::Unlinked(l) => self.invalidate(graph, &[l.to.node], quality),
            Event::Muted(ids) | Event::Added(ids) => self.invalidate(graph, ids, quality),
            Event::Removed { .. }
            | Event::Replaced
            | Event::RerouteAdded { .. }
            | Event::Grouped { .. }
            | Event::Ungrouped { .. } => self.invalidate_all(graph, quality),
            _ => {}
        }
    }

    /// Reschedule every finished preview at [`Quality::Exact`]. Call it when the user has been
    /// idle for a moment. Returns how many nodes were queued.
    pub fn refine(&mut self, graph: &Graph) -> usize {
        let mut n = 0;
        for (id, e) in self.entries.iter_mut() {
            if e.status == Status::Done
                && e.quality == Quality::Preview
                && graph.node(*id).is_some()
            {
                e.generation += 1;
                e.quality = Quality::Exact;
                e.status = Status::Pending;
                n += 1;
            }
        }
        n
    }

    /// The jobs that can start now: pending nodes whose inputs are all done. Each is marked
    /// running. Nodes whose upstream failed or was cancelled become [`Status::Blocked`] instead.
    /// Muted nodes pass their inputs through without a job.
    pub fn ready(&mut self, graph: &Graph) -> Vec<Job> {
        let Ok(order) = graph.topo_order() else {
            return Vec::new();
        };
        let live: HashSet<NodeId> = order.iter().copied().collect();
        self.entries.retain(|k, _| live.contains(k));
        let mut jobs = Vec::new();
        for id in order {
            let Some(node) = graph.node(id) else { continue };
            if !scheduled(node) {
                continue;
            }
            if !self.entries.contains_key(&id) {
                // a node the scheduler has not seen: it is new, so it is out of date
                let waits = self.is_manual(node);
                let e = self.entry(id);
                e.generation = 1;
                e.status = if waits {
                    Status::Stale
                } else {
                    Status::Pending
                };
            }
            if self.entries[&id].status != Status::Pending {
                continue;
            }
            // what feeds it
            let mut blocked = None;
            let mut waiting = false;
            let mut starved = false;
            for l in graph.links().iter().filter(|l| l.to.node == id) {
                if let Some(up) = self.entries.get(&l.from.node) {
                    match up.status {
                        Status::Failed(_) | Status::Blocked(_) | Status::Cancelled => {
                            blocked.get_or_insert(l.from.node);
                        }
                        Status::Pending | Status::Running(_) => waiting = true,
                        // a manual node that never ran has nothing to give: wait for it
                        Status::Stale if up.result.is_none() => starved = true,
                        Status::Done | Status::Stale => {}
                    }
                }
            }
            if let Some(by) = blocked {
                self.entry(id).status = Status::Blocked(by);
                continue;
            }
            if starved {
                self.entry(id).status = Status::Stale;
                continue;
            }
            if waiting {
                continue;
            }
            let inputs = self.inputs_of(graph, node);
            let (generation, quality) = {
                let e = self.entry(id);
                (e.generation, e.quality)
            };
            if node.muted {
                let out = passthrough(node, &inputs);
                let e = self.entry(id);
                e.result = Some(out);
                e.status = Status::Done;
                continue;
            }
            let e = self.entry(id);
            e.status = Status::Running(None);
            e.running_gen = Some(generation);
            jobs.push(Job {
                node: id,
                generation,
                quality,
                scale: if quality == Quality::Exact {
                    1.0
                } else {
                    self.preview_scale
                },
                node_spec: node.clone(),
                inputs,
            });
        }
        jobs
    }

    fn inputs_of(&self, graph: &Graph, node: &Node) -> Vec<Vec<Value>> {
        node.inputs
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let port = Port {
                    node: node.id,
                    dir: Dir::In,
                    index: i as u16,
                };
                let ty = DataType::from_socket(s.ty);
                let mut vals: Vec<Value> = graph
                    .links_into(port)
                    .filter_map(|l| {
                        self.entries
                            .get(&l.from.node)?
                            .result
                            .as_ref()?
                            .get(l.from.index as usize)
                            .cloned()
                    })
                    .map(|v| v.convert(ty))
                    .collect();
                if vals.is_empty() {
                    if let Some(d) = s.value {
                        vals.push(match ty {
                            DataType::Int => Value::Int(d.round() as i64),
                            _ => Value::Float(d),
                        });
                    }
                }
                vals
            })
            .collect()
    }

    /// A worker finished `node`'s job number `generation`. `Ok` holds one value per output.
    /// Returns whether the result was taken: it is ignored when the node was invalidated or
    /// cancelled since the job was handed out.
    pub fn complete(
        &mut self,
        node: NodeId,
        generation: u64,
        result: Result<Vec<Value>, String>,
    ) -> bool {
        let Some(e) = self.entries.get_mut(&node) else {
            return false;
        };
        if e.running_gen != Some(generation) || e.generation != generation {
            return false;
        }
        e.running_gen = None;
        match result {
            Ok(v) => {
                e.result = Some(v);
                e.status = Status::Done;
            }
            Err(msg) => e.status = Status::Failed(msg),
        }
        true
    }

    /// Report progress of a running job (`None`: unknown). Ignored for a stale generation.
    pub fn progress(&mut self, node: NodeId, generation: u64, p: Option<f32>) {
        if let Some(e) = self.entries.get_mut(&node) {
            if e.running_gen == Some(generation) {
                e.status = Status::Running(p.map(|v| v.clamp(0.0, 1.0)));
            }
        }
    }

    /// Give up on `node`: its late completion is dropped, it shows [`Status::Cancelled`], and what
    /// depends on it is blocked until it is [retried](Scheduler::retry).
    pub fn cancel(&mut self, graph: &Graph, node: NodeId) {
        let down = self.downstream(graph, &[node]);
        for id in down {
            let Some(e) = self.entries.get_mut(&id) else {
                continue;
            };
            e.generation += 1;
            e.running_gen = None;
            if id == node {
                e.status = Status::Cancelled;
            } else if e.status.busy() || e.status == Status::Done {
                e.status = Status::Blocked(node);
            }
        }
    }

    /// Cancel everything pending or running.
    pub fn cancel_all(&mut self) {
        for e in self.entries.values_mut() {
            if e.status.busy() {
                e.generation += 1;
                e.running_gen = None;
                e.status = Status::Cancelled;
            }
        }
    }

    /// Where a node is. `None` for a node the scheduler has not seen (before the first
    /// [`Scheduler::ready`]) or that is not scheduled (reroutes, groups).
    pub fn status(&self, node: NodeId) -> Option<&Status> {
        self.entries.get(&node).map(|e| &e.status)
    }

    /// Every known node's status, for [`Canvas::set_statuses`](crate::Canvas::set_statuses).
    pub fn statuses(&self) -> impl Iterator<Item = (NodeId, Status)> + '_ {
        self.entries.iter().map(|(id, e)| (*id, e.status.clone()))
    }

    /// Output `o` of `node` from its last finished computation. It stays readable while the node
    /// is pending again (the picture is out of date, not gone).
    pub fn output(&self, node: NodeId, o: usize) -> Option<&Value> {
        self.entries.get(&node)?.result.as_ref()?.get(o)
    }

    /// The message of a failed node.
    pub fn error(&self, node: NodeId) -> Option<&str> {
        match &self.entries.get(&node)?.status {
            Status::Failed(m) => Some(m),
            _ => None,
        }
    }

    /// Whether anything is waiting or running (to keep a progress indicator up).
    pub fn busy(&self) -> bool {
        self.entries.values().any(|e| e.status.busy())
    }
}

/// A muted node passes through: each output takes the first input of its type.
fn passthrough(node: &Node, inputs: &[Vec<Value>]) -> Vec<Value> {
    node.outputs
        .iter()
        .map(|o| {
            let want = DataType::from_socket(o.ty);
            node.inputs
                .iter()
                .enumerate()
                .find(|(_, s)| DataType::from_socket(s.ty) == want)
                .and_then(|(i, _)| inputs[i].first().cloned())
                .unwrap_or(Value::None)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{NodeSpec, Socket, SocketType, same_or_any};

    const F: SocketType = SocketType(0);

    fn chain(n: usize) -> (Graph, Vec<NodeId>) {
        let mut g = Graph::new();
        let ids: Vec<NodeId> = (0..n)
            .map(|i| {
                g.add(
                    NodeSpec::new(format!("n{i}"))
                        .input(Socket::new("in", F))
                        .output(Socket::new("out", F)),
                )
            })
            .collect();
        for w in ids.windows(2) {
            g.link(
                Port {
                    node: w[0],
                    dir: Dir::Out,
                    index: 0,
                },
                Port {
                    node: w[1],
                    dir: Dir::In,
                    index: 0,
                },
                &same_or_any,
            )
            .unwrap();
        }
        (g, ids)
    }

    /// Run every job that is ready, each returning its node's index as a float.
    fn drain(s: &mut Scheduler, g: &Graph) -> Vec<NodeId> {
        let mut done = Vec::new();
        loop {
            let jobs = s.ready(g);
            if jobs.is_empty() {
                return done;
            }
            for j in jobs {
                done.push(j.node);
                s.complete(
                    j.node,
                    j.generation,
                    Ok(vec![Value::Float(j.node.0 as f32)]),
                );
            }
        }
    }

    #[test]
    fn jobs_come_in_dependency_order_and_only_when_inputs_are_done() {
        let (g, ids) = chain(3);
        let mut s = Scheduler::new();
        let first = s.ready(&g);
        assert_eq!(first.len(), 1, "only the head can start");
        assert_eq!(first[0].node, ids[0]);
        assert_eq!(s.status(ids[0]), Some(&Status::Running(None)));
        assert_eq!(s.status(ids[1]), Some(&Status::Pending));
        assert!(
            s.ready(&g).is_empty(),
            "nothing else until the head completes"
        );
        s.complete(ids[0], first[0].generation, Ok(vec![Value::Float(7.0)]));
        let next = s.ready(&g);
        assert_eq!(next[0].node, ids[1]);
        // the job carries what the previous node produced
        assert_eq!(next[0].inputs[0][0].float(), Some(7.0));
    }

    #[test]
    fn an_edit_invalidates_the_node_and_what_is_downstream_only() {
        let (g, ids) = chain(3);
        let mut s = Scheduler::new();
        drain(&mut s, &g);
        assert!(!s.busy());
        s.invalidate(&g, &[ids[1]], Quality::Preview);
        assert_eq!(s.status(ids[0]), Some(&Status::Done));
        assert_eq!(s.status(ids[1]), Some(&Status::Pending));
        assert_eq!(s.status(ids[2]), Some(&Status::Pending));
        // the old result stays readable while it is pending
        assert_eq!(
            s.output(ids[2], 0).and_then(Value::float),
            Some(ids[2].0 as f32)
        );
        assert_eq!(drain(&mut s, &g), vec![ids[1], ids[2]]);
    }

    #[test]
    fn a_late_result_of_an_overtaken_job_is_ignored() {
        let (g, ids) = chain(1);
        let mut s = Scheduler::new();
        let old = s.ready(&g).remove(0);
        // the user edits while the worker is busy
        s.invalidate(&g, &[ids[0]], Quality::Preview);
        let fresh = s.ready(&g).remove(0);
        assert!(fresh.generation > old.generation);
        assert!(!s.complete(ids[0], old.generation, Ok(vec![Value::Float(1.0)])));
        assert_eq!(s.status(ids[0]), Some(&Status::Running(None)));
        assert!(s.complete(ids[0], fresh.generation, Ok(vec![Value::Float(2.0)])));
        assert_eq!(s.output(ids[0], 0).and_then(Value::float), Some(2.0));
    }

    #[test]
    fn a_failure_blocks_everything_downstream_until_retried() {
        let (g, ids) = chain(3);
        let mut s = Scheduler::new();
        let j = s.ready(&g).remove(0);
        s.complete(ids[0], j.generation, Err("boom".into()));
        assert_eq!(s.error(ids[0]), Some("boom"));
        assert!(s.ready(&g).is_empty());
        assert_eq!(s.status(ids[1]), Some(&Status::Blocked(ids[0])));
        // the one after it is blocked by the one before it, in turn
        s.ready(&g);
        assert_eq!(s.status(ids[2]), Some(&Status::Blocked(ids[1])));
        s.retry(&g, ids[0]);
        assert_eq!(drain(&mut s, &g), vec![ids[0], ids[1], ids[2]]);
        assert!(!s.busy());
    }

    #[test]
    fn cancel_drops_the_late_result_and_blocks_what_follows() {
        let (g, ids) = chain(3);
        let mut s = Scheduler::new();
        let j = s.ready(&g).remove(0);
        s.cancel(&g, ids[0]);
        assert_eq!(s.status(ids[0]), Some(&Status::Cancelled));
        assert_eq!(s.status(ids[1]), Some(&Status::Blocked(ids[0])));
        assert!(!s.complete(ids[0], j.generation, Ok(vec![Value::Float(1.0)])));
        assert!(s.ready(&g).is_empty());
        s.retry(&g, ids[0]);
        assert_eq!(drain(&mut s, &g).len(), 3);
    }

    #[test]
    fn previews_run_small_and_refine_reschedules_them_exact() {
        let (g, ids) = chain(2);
        let mut s = Scheduler::new().preview_scale(0.5);
        let j = s.ready(&g).remove(0);
        assert_eq!((j.quality, j.scale), (Quality::Preview, 0.5));
        s.complete(ids[0], j.generation, Ok(vec![Value::Float(1.0)]));
        let j = s.ready(&g).remove(0);
        s.complete(ids[1], j.generation, Ok(vec![Value::Float(1.0)]));
        assert_eq!(s.refine(&g), 2);
        let j = s.ready(&g).remove(0);
        assert_eq!((j.node, j.quality, j.scale), (ids[0], Quality::Exact, 1.0));
        s.complete(ids[0], j.generation, Ok(vec![Value::Float(1.0)]));
        let j = s.ready(&g).remove(0);
        s.complete(ids[1], j.generation, Ok(vec![Value::Float(1.0)]));
        assert_eq!(s.refine(&g), 0, "nothing left to refine");
    }

    #[test]
    fn a_manual_node_waits_for_its_button_and_holds_back_what_follows() {
        let (g, ids) = chain(3);
        let manual = ids[1];
        let mut s = Scheduler::new().manual(move |n| n.id == manual);
        let done = drain(&mut s, &g);
        assert_eq!(
            done,
            vec![ids[0]],
            "the manual node and what follows it wait"
        );
        assert_eq!(s.status(ids[1]), Some(&Status::Stale));
        s.press(&g, ids[1]);
        assert_eq!(drain(&mut s, &g), vec![ids[1], ids[2]]);
        // an edit upstream makes it stale again and does not run it
        s.pressed.clear();
        s.invalidate(&g, &[ids[0]], Quality::Preview);
        assert_eq!(drain(&mut s, &g), vec![ids[0]]);
        assert_eq!(s.status(ids[1]), Some(&Status::Stale));
    }

    #[test]
    fn progress_shows_while_running_and_a_stale_report_is_ignored() {
        let (g, ids) = chain(1);
        let mut s = Scheduler::new();
        let j = s.ready(&g).remove(0);
        s.progress(ids[0], j.generation, Some(0.4));
        assert_eq!(s.status(ids[0]), Some(&Status::Running(Some(0.4))));
        s.progress(ids[0], j.generation + 9, Some(0.9));
        assert_eq!(s.status(ids[0]), Some(&Status::Running(Some(0.4))));
    }

    #[test]
    fn a_muted_node_passes_its_input_through_without_a_job() {
        let (mut g, ids) = chain(2);
        g.node_mut(ids[1]).unwrap().muted = true;
        let mut s = Scheduler::new();
        let j = s.ready(&g).remove(0);
        s.complete(ids[0], j.generation, Ok(vec![Value::Float(5.0)]));
        assert!(s.ready(&g).is_empty());
        assert_eq!(s.status(ids[1]), Some(&Status::Done));
        assert_eq!(s.output(ids[1], 0).and_then(Value::float), Some(5.0));
    }

    #[test]
    fn removed_nodes_are_forgotten_and_events_map_to_invalidation() {
        let (mut g, ids) = chain(2);
        let mut s = Scheduler::new();
        drain(&mut s, &g);
        s.apply(
            &g,
            &Event::Number {
                node: ids[0],
                index: 0,
                value: 1.0,
            },
            Quality::Preview,
        );
        assert_eq!(s.status(ids[1]), Some(&Status::Pending));
        drain(&mut s, &g);
        g.remove(ids[1]);
        s.apply(
            &g,
            &Event::Removed {
                nodes: vec![ids[1]],
                links: vec![],
            },
            Quality::Preview,
        );
        s.ready(&g);
        assert!(s.status(ids[1]).is_none());
    }
}
