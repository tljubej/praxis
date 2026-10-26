//! The graph walks behind §6.5's prelude helpers (ADR-060).
//!
//! §6.5 asks for "closure-based algorithms that do not require materializing a
//! graph object": the caller supplies a start state and a function from a state
//! to its neighbours, and the helper walks whatever that function describes.
//! There is no graph value, no adjacency table and no node type — the graph is
//! the closure.
//!
//! # Why the walks do not call the closures themselves
//!
//! Calling a Praxis closure means transmuting a JIT'd function pointer and
//! passing it a live `RuntimeContext`, which no unit test can supply. So the
//! walks below never touch a closure: they ask a [`GraphOracle`], and
//! `praxis_runtime::abi` supplies the one implementation that calls closures.
//! A test supplies one backed by an adjacency table, which is what makes
//! "`dijkstra` relaxes an edge it has already settled" a question that can be
//! asked without a compiler in the room.
//!
//! # States are values, and the walks hold them
//!
//! A state is a `GcRef` and the walks keep every state they have seen — in a
//! visited set, in a queue, in a cost table, in a parent table. Those are Rust
//! structures the collector cannot see, so **the caller must root every state
//! it hands in and every state an oracle hands back** before the next call that
//! may allocate.
//! [`GraphOracle::retain`] is where that happens: the walks call it once per
//! newly discovered state, immediately, and the ABI implementation roots it in
//! its [`NativeScope`](crate::roots::NativeScope).
//!
//! # Identity
//!
//! Two states are the same state when [`DynamicKey`] says so — the same
//! descriptor and a structural `equals` — which is exactly the rule a `Set`
//! element and a `Map` key follow. That is why inference requires
//! `CapKind::HashStable` of the state type at every call site: a state that can
//! change after the walk has stored it cannot be found again, and the walk
//! would revisit it forever.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::GcRef;
use crate::context::FaultKind;
use crate::dynamic_key::{DynamicKey, KeyMap, KeySet};

/// A walk stopped before it had an answer, because a fault is pending.
///
/// Never constructed by a walk directly: it comes back from an oracle call that
/// faulted, or from [`GraphOracle::abort`], so "a walk returned `Err` and left
/// no fault behind" is not a state a walk can produce.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Aborted;

/// What a walk asks about the graph it is walking.
///
/// Every method may fault — the closures are arbitrary Praxis code — so every
/// answer is a `Result`. An `Err(Aborted)` means a fault is already pending on
/// the context and the walk must stop; it never means "no answer".
pub trait GraphOracle {
    /// The states reachable in one step from `state`.
    fn neighbours(&mut self, state: GcRef) -> Result<Vec<GcRef>, Aborted>;

    /// The cost of the edge from `from` to `to`. Only called for a pair the
    /// oracle itself reported adjacent.
    fn weight(&mut self, from: GcRef, to: GcRef) -> Result<i64, Aborted>;

    /// The estimated remaining cost from `state` to a goal.
    fn heuristic(&mut self, state: GcRef) -> Result<i64, Aborted>;

    /// Whether `state` is a goal.
    fn is_goal(&mut self, state: GcRef) -> Result<bool, Aborted>;

    /// Keep `state` alive for the rest of the walk. Called once per state, the
    /// moment the walk decides to remember it.
    fn retain(&mut self, state: GcRef);

    /// Raise `kind` and stop the walk. The `Aborted` it returns is the only way
    /// a walk reports a fault of its own.
    fn abort(&mut self, kind: FaultKind) -> Aborted;
}

/// Remembered states, in the order they were first seen.
///
/// The visited set and the visit order are one structure because every walk
/// needs both and keeping them apart is how a state ends up in one and not the
/// other. `insert` answers whether the state was new, which is the only
/// question the walks ask.
struct Seen {
    keys: KeySet,
    order: Vec<GcRef>,
}

impl Seen {
    fn new() -> Seen {
        Seen {
            keys: KeySet::default(),
            order: Vec::new(),
        }
    }

    /// Record `state` if it is new. Returns whether it was.
    fn insert(&mut self, state: GcRef) -> bool {
        if self.keys.insert(DynamicKey::new(state)) {
            self.order.push(state);
            true
        } else {
            false
        }
    }
}

/// What a goal-directed search found: the route from the start to the goal it
/// stopped at, and what that route cost.
///
/// One answer for both halves of a goal-directed family. `X_distance` projects
/// `cost` and `X_path` projects `states`, so the number and the route are
/// always the *same* route's — two searches, one run apart, could disagree
/// about which goal they stopped at, and this makes that unrepresentable.
///
/// `states` runs from the start to the goal, both included, so a start that is
/// itself a goal is a one-element route at cost 0. `cost` is the route's own
/// price in the units the search counts: edges for the unweighted walks, the
/// sum of the weights for the weighted ones.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Route {
    /// What the route cost, in the search's own units.
    pub cost: i64,
    /// The states from the start to the goal, in order, inclusive of both.
    pub states: Vec<GcRef>,
}

/// Where each state was first reached from, for the states a route can pass
/// through. The start is absent: it was reached from nowhere, which is what
/// terminates [`route_to`].
type Parents = KeyMap<GcRef>;

/// The route to `goal`, walked back through `parents` and reversed.
///
/// Every state on the way is a key whose value is one step closer to the start,
/// and the start has no entry — so the walk back is finite and ends exactly
/// there.
fn route_to(parents: &Parents, goal: GcRef) -> Vec<GcRef> {
    let mut states = vec![goal];
    let mut at = goal;
    while let Some(parent) = parents.get(&DynamicKey::new(at)) {
        states.push(*parent);
        at = *parent;
    }
    states.reverse();
    states
}

/// `bfs(start, neighbours)` — every reachable state, in breadth-first order.
///
/// The start is the first element: a walk always reaches where it began, which
/// is why this result needs no `Option`.
pub fn bfs_order(oracle: &mut dyn GraphOracle, start: GcRef) -> Result<Vec<GcRef>, Aborted> {
    let mut seen = Seen::new();
    oracle.retain(start);
    seen.insert(start);
    let mut queue = VecDeque::new();
    queue.push_back(start);
    while let Some(state) = queue.pop_front() {
        for next in oracle.neighbours(state)? {
            oracle.retain(next);
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    Ok(seen.order)
}

/// `dfs(start, neighbours)` — every reachable state, in depth-first pre-order.
///
/// The neighbours are pushed in reverse so the *first* neighbour a state
/// reports is the first one descended into. Without that the order is the
/// mirror image of the one the program wrote, which is the kind of difference
/// only an end-to-end test sees.
pub fn dfs_order(oracle: &mut dyn GraphOracle, start: GcRef) -> Result<Vec<GcRef>, Aborted> {
    let mut seen = Seen::new();
    oracle.retain(start);
    let mut stack = vec![start];
    while let Some(state) = stack.pop() {
        if !seen.insert(state) {
            continue;
        }
        let next = oracle.neighbours(state)?;
        for n in next.into_iter().rev() {
            oracle.retain(n);
            stack.push(n);
        }
    }
    Ok(seen.order)
}

/// `flood_fill(start, neighbours)` — every reachable state.
///
/// The same walk as [`bfs_order`]; only the result type differs, and the ABI
/// wrapper is what turns the states into a `Set` rather than a `Vec`. Sharing
/// the walk is deliberate: "which states are reachable" has one answer, and two
/// implementations of it would eventually disagree.
pub fn reachable(oracle: &mut dyn GraphOracle, start: GcRef) -> Result<Vec<GcRef>, Aborted> {
    bfs_order(oracle, start)
}

/// `components(nodes, neighbours)` — the connected groups of `nodes`, in list
/// order (ADR-182).
///
/// A flood from each listed node no earlier group took: the group is what
/// [`bfs_order`] reaches from it, so its members are in the order that flood
/// reached them, and a node reached by an earlier flood starts nothing. With
/// symmetric neighbours that is the connected components; with asymmetric ones
/// it is still a partition of everything reached, each group "what its first
/// node reaches that no earlier group did".
pub fn components(
    oracle: &mut dyn GraphOracle,
    nodes: &[GcRef],
) -> Result<Vec<Vec<GcRef>>, Aborted> {
    let mut seen = Seen::new();
    let mut groups = Vec::new();
    for &root in nodes {
        oracle.retain(root);
        if !seen.insert(root) {
            continue;
        }
        let mut group = vec![root];
        let mut queue = VecDeque::from([root]);
        while let Some(state) = queue.pop_front() {
            for next in oracle.neighbours(state)? {
                oracle.retain(next);
                if seen.insert(next) {
                    group.push(next);
                    queue.push_back(next);
                }
            }
        }
        groups.push(group);
    }
    Ok(groups)
}

/// `topo_sort(nodes, successors)` — the listed nodes, each after every node
/// that points at it (ADR-182).
///
/// Kahn's algorithm, with the ready nodes taken **earliest-listed first**: a
/// min-heap of list positions, so a sorted list gives the smallest order and
/// AoC 2018 day 7's "alphabetically first" is the list's order. A node listed
/// twice is one node at its first position. Each node's successors are asked
/// for once.
///
/// Faults `NoAnswer` on a cycle, which has no order, and on an edge to a node
/// the list does not have, because the order would have to place a node the
/// program never named.
pub fn topo_order(oracle: &mut dyn GraphOracle, nodes: &[GcRef]) -> Result<Vec<GcRef>, Aborted> {
    // Each distinct node, in first-listed order, and its position.
    let mut position: KeyMap<usize> = KeyMap::default();
    let mut order_of: Vec<GcRef> = Vec::new();
    for &node in nodes {
        oracle.retain(node);
        if let std::collections::hash_map::Entry::Vacant(slot) =
            position.entry(DynamicKey::new(node))
        {
            slot.insert(order_of.len());
            order_of.push(node);
        }
    }
    let mut successors: Vec<Vec<usize>> = Vec::with_capacity(order_of.len());
    let mut in_degree = vec![0_usize; order_of.len()];
    for &node in &order_of {
        let mut out = Vec::new();
        for next in oracle.neighbours(node)? {
            oracle.retain(next);
            let Some(&j) = position.get(&DynamicKey::new(next)) else {
                return Err(oracle.abort(FaultKind::NoAnswer));
            };
            in_degree[j] += 1;
            out.push(j);
        }
        successors.push(out);
    }
    let mut ready: BinaryHeap<Reverse<usize>> = (0..order_of.len())
        .filter(|&i| in_degree[i] == 0)
        .map(Reverse)
        .collect();
    let mut sorted = Vec::with_capacity(order_of.len());
    while let Some(Reverse(i)) = ready.pop() {
        sorted.push(order_of[i]);
        for &j in &successors[i] {
            in_degree[j] -= 1;
            if in_degree[j] == 0 {
                ready.push(Reverse(j));
            }
        }
    }
    if sorted.len() < order_of.len() {
        // Every node left over sits on or behind a cycle.
        return Err(oracle.abort(FaultKind::NoAnswer));
    }
    Ok(sorted)
}

/// `bfs_distance`/`bfs_path`'s one walk: the shortest route from `start` to a
/// state satisfying `is_goal`, or `None` when no such state is reachable.
///
/// Every edge counts one, so the first time the walk *dequeues* a goal it has
/// reached it by a shortest route, and the [`Route::cost`] is that route's edge
/// count. `is_goal` is asked on dequeue rather than on discovery, which is what
/// makes a start that is already a goal zero steps rather than one.
///
/// A state's parent is recorded the moment [`Seen::insert`] first accepts it,
/// and breadth-first order means that first sighting is along a shortest route
/// — so the parent chain is final as soon as it is written.
pub fn bfs_route(oracle: &mut dyn GraphOracle, start: GcRef) -> Result<Option<Route>, Aborted> {
    let mut seen = Seen::new();
    let mut parents = Parents::default();
    oracle.retain(start);
    seen.insert(start);
    let mut queue = VecDeque::new();
    queue.push_back((start, 0_i64));
    while let Some((state, steps)) = queue.pop_front() {
        if oracle.is_goal(state)? {
            return Ok(Some(Route {
                cost: steps,
                states: route_to(&parents, state),
            }));
        }
        // A step count cannot overflow before the visited set exhausts memory,
        // but the addition is still checked: `saturating_add` would report a
        // distance nobody walked.
        let Some(next_steps) = steps.checked_add(1) else {
            return Err(oracle.abort(FaultKind::IntOverflow));
        };
        for next in oracle.neighbours(state)? {
            oracle.retain(next);
            if seen.insert(next) {
                parents.insert(DynamicKey::new(next), state);
                queue.push_back((next, next_steps));
            }
        }
    }
    Ok(None)
}

/// `dfs_distance`/`dfs_path`'s one walk: the route depth-first search found to
/// a state satisfying `is_goal`, or `None` when no such state is reachable.
///
/// **The route is the one the descent happened to reach first, which need not
/// be a shortest one** — that is the whole difference from [`bfs_route`], and
/// the reason both families exist rather than one.
///
/// The stack carries each entry's parent, because the parent that counts is the
/// one on the entry that was *popped and accepted*: a state can be pushed from
/// several predecessors before it is first visited, and only the push the walk
/// actually descended from is on its route.
pub fn dfs_route(oracle: &mut dyn GraphOracle, start: GcRef) -> Result<Option<Route>, Aborted> {
    let mut seen = Seen::new();
    let mut parents = Parents::default();
    oracle.retain(start);
    let mut stack: Vec<(GcRef, Option<GcRef>)> = vec![(start, None)];
    while let Some((state, parent)) = stack.pop() {
        if !seen.insert(state) {
            continue;
        }
        if let Some(parent) = parent {
            parents.insert(DynamicKey::new(state), parent);
        }
        if oracle.is_goal(state)? {
            let states = route_to(&parents, state);
            // A route through `n` states crosses `n - 1` edges, and a route
            // always holds at least its own goal.
            let cost = (states.len() - 1) as i64;
            return Ok(Some(Route { cost, states }));
        }
        let next = oracle.neighbours(state)?;
        for n in next.into_iter().rev() {
            oracle.retain(n);
            stack.push((n, Some(state)));
        }
    }
    Ok(None)
}

/// How a search turns the cost of reaching a state into the priority its
/// frontier entry is filed under: the cost itself for Dijkstra
/// ([`cost_itself`]), `g + h` for A\* ([`estimate`]).
///
/// It takes the oracle because A\*'s half of the answer comes from the
/// program's heuristic closure, and returns a `Result` because that closure can
/// fault like any other.
type PriorityOf = fn(&mut dyn GraphOracle, GcRef, i64) -> Result<i64, Aborted>;

/// The priority queue Dijkstra and A\* share, with the three tables that make a
/// pop mean something: the least cost known per state, the states already
/// settled, and the insertion counter that breaks ties.
///
/// The two searches differ in one expression — the priority an entry is filed
/// under — and in what they do with a state once it settles. Everything else is
/// here, both refusals included, because written twice they would eventually
/// disagree and two searches that fault differently on the same graph is the
/// bug this shape prevents. It is the argument [`Seen`] was factored out for,
/// and the one [`reachable`] delegates to [`bfs_order`] for.
struct Frontier {
    /// Ordered by `(priority, sequence)`, carrying the state alongside: a state
    /// is not orderable — nothing requires it to be — so the tie-break is
    /// insertion order, which also makes the walk deterministic.
    heap: BinaryHeap<Reverse<(i64, usize, StateEntry)>>,
    /// The least cost known to reach each state so far.
    best: KeyMap<i64>,
    /// The states already settled; nothing relaxes into one again.
    done: KeySet,
    /// The predecessor on the cheapest route known to each state.
    ///
    /// **A settled state's parent is final.** [`Frontier::push`] writes here
    /// only for an entry that improved on what was known, and
    /// [`Frontier::relax`] skips a state already in `done` — so nothing can
    /// push a settled state again, and nothing overwrites its parent. What
    /// settles a state is its cheapest entry (a lower `g` is a lower priority
    /// under both [`cost_itself`] and [`estimate`], because `h` is a property
    /// of the state alone), and that entry's push is the one that wrote the
    /// parent. So the chain from a settled goal is the chain of the route the
    /// cost belongs to.
    parents: Parents,
    /// Pushes so far — the heap's tie-break.
    seq: usize,
}

impl Frontier {
    fn new() -> Frontier {
        Frontier {
            heap: BinaryHeap::new(),
            best: KeyMap::default(),
            done: KeySet::default(),
            parents: Parents::default(),
            seq: 0,
        }
    }

    /// Record that `state` is reachable at `cost` by way of `parent` and queue
    /// it under `priority`. For Dijkstra the cost and the priority are one
    /// number; for A\* the priority is `g + h` and the cost is `g`.
    ///
    /// `parent` is `None` only for the start, which is reached from nowhere.
    fn push(&mut self, state: GcRef, parent: Option<GcRef>, cost: i64, priority: i64) {
        let key = DynamicKey::new(state);
        self.best.insert(key, cost);
        if let Some(parent) = parent {
            self.parents.insert(key, parent);
        }
        self.heap
            .push(Reverse((priority, self.seq, StateEntry(state))));
        self.seq += 1;
    }

    /// The next state to settle and the cost it settled at, or `None` when the
    /// frontier is spent.
    ///
    /// A state queued again at a lower cost leaves its old entry behind, so a
    /// pop is a loop: the later entries for a settled state are stale.
    fn settle(&mut self) -> Option<(GcRef, i64)> {
        while let Some(Reverse((_, _, StateEntry(state)))) = self.heap.pop() {
            let key = DynamicKey::new(state);
            if !self.done.insert(key) {
                // Already settled by a cheaper entry; this one is stale.
                continue;
            }
            // `best` is the settled cost: the entry that popped is the cheapest
            // one for this state, and nothing lowers it after it is settled.
            // The number in the entry is not it — for A\* that is `g + h`.
            let cost = *self
                .best
                .get(&key)
                .expect("a popped state has a known cost");
            return Some((state, cost));
        }
        None
    }

    /// Relax every edge out of `state`, which settled at `cost`, queueing each
    /// neighbour the edge improves under `priority_of`.
    ///
    /// Both refusals [`dijkstra_costs`] and [`best_route`] document are made
    /// here, once: a negative edge weight is a [`FaultKind::NoAnswer`], because
    /// a settled state is never reconsidered and a cost nobody paid is worse
    /// than a stop; a cost that leaves the `Int` range is a
    /// [`FaultKind::IntOverflow`] rather than a wrap, which is the same rule
    /// ADR-058 applied to `abs(Int::MIN)`.
    fn relax(
        &mut self,
        oracle: &mut dyn GraphOracle,
        state: GcRef,
        cost: i64,
        priority_of: PriorityOf,
    ) -> Result<(), Aborted> {
        for next in oracle.neighbours(state)? {
            oracle.retain(next);
            let step = oracle.weight(state, next)?;
            if step < 0 {
                return Err(oracle.abort(FaultKind::NoAnswer));
            }
            let Some(through) = cost.checked_add(step) else {
                return Err(oracle.abort(FaultKind::IntOverflow));
            };
            let next_key = DynamicKey::new(next);
            if self.done.contains(&next_key) {
                continue;
            }
            let improved = match self.best.get(&next_key) {
                Some(known) => through < *known,
                None => true,
            };
            if improved {
                let priority = priority_of(oracle, next, through)?;
                self.push(next, Some(state), through, priority);
            }
        }
        Ok(())
    }
}

/// `dijkstra(start, neighbours, weight)` — the least cost from `start` to every
/// reachable state, as `(state, cost)` pairs.
///
/// The start is present at cost 0. An unreachable state is simply absent, which
/// is why this answers with a table rather than with an `Option` per state.
///
/// A **negative edge weight faults**. Dijkstra settles a state the first time it
/// pops it and never reconsiders, so a negative edge makes the answer quietly
/// too large — and a cost nobody paid is worse than a stop (the rule ADR-058
/// applied to `abs(Int::MIN)`). The refusal itself lives in `Frontier::relax`,
/// which is why A\* makes it identically.
pub fn dijkstra_costs(
    oracle: &mut dyn GraphOracle,
    start: GcRef,
) -> Result<Vec<(GcRef, i64)>, Aborted> {
    let mut frontier = Frontier::new();
    let mut settled: Vec<(GcRef, i64)> = Vec::new();

    oracle.retain(start);
    frontier.push(start, None, 0, 0);

    while let Some((state, cost)) = frontier.settle() {
        settled.push((state, cost));
        frontier.relax(oracle, state, cost, cost_itself)?;
    }
    Ok(settled)
}

/// The priority Dijkstra files an entry under: the cost, with nothing added. It
/// takes the oracle it never asks so that it and [`estimate`] are one shape.
fn cost_itself(_oracle: &mut dyn GraphOracle, _state: GcRef, cost: i64) -> Result<i64, Aborted> {
    Ok(cost)
}

/// The one weighted goal-directed search, filed under `priority_of`: the
/// cheapest route from `start` to a goal, or `None` when no goal is reachable.
///
/// Dijkstra and A\* are this loop under [`cost_itself`] and [`estimate`]
/// respectively — the same argument [`Frontier`] itself is made for, at the one
/// remaining seam. A search stops at the first goal it *settles*, and a settled
/// state's cost is final, so that goal is the cheapest reachable one.
///
/// Both refusals live in `Frontier::relax`, and A\*'s third — a negative
/// heuristic — in [`estimate`], so a distance and a path fault on exactly the
/// same graphs.
fn best_route(
    oracle: &mut dyn GraphOracle,
    start: GcRef,
    priority_of: PriorityOf,
) -> Result<Option<Route>, Aborted> {
    let mut frontier = Frontier::new();

    oracle.retain(start);
    let start_priority = priority_of(oracle, start, 0)?;
    frontier.push(start, None, 0, start_priority);

    while let Some((state, cost)) = frontier.settle() {
        if oracle.is_goal(state)? {
            return Ok(Some(Route {
                cost,
                states: route_to(&frontier.parents, state),
            }));
        }
        frontier.relax(oracle, state, cost, priority_of)?;
    }
    Ok(None)
}

/// `dijkstra_distance`/`dijkstra_path`'s one walk: the cheapest route from
/// `start` to a goal, or `None` when no goal is reachable.
///
/// The same search [`dijkstra_costs`] runs, stopped at the first goal it
/// settles instead of run to exhaustion — so it makes the same two refusals, a
/// negative edge weight and a cost with no `Int`, through the same code.
pub fn dijkstra_route(
    oracle: &mut dyn GraphOracle,
    start: GcRef,
) -> Result<Option<Route>, Aborted> {
    best_route(oracle, start, cost_itself)
}

/// `a_star_distance`/`a_star_path`'s one walk: the cheapest route from `start`
/// to a goal, or `None` when no goal is reachable.
///
/// The frontier is ordered by `g + h`; a state is settled when it is popped, and
/// the first goal popped is the cheapest one **provided the heuristic never
/// overestimates**. A heuristic that does is the caller's error and the search
/// cannot detect it — but a *negative* one can be detected, and is, for the same
/// reason a negative weight is: it makes `f` decrease along a path, which is the
/// condition the ordering relies on.
pub fn a_star_route(oracle: &mut dyn GraphOracle, start: GcRef) -> Result<Option<Route>, Aborted> {
    best_route(oracle, start, estimate)
}

/// `g + h` for a state, with the two refusals A\*'s ordering depends on: a
/// negative estimate, and a sum with no `Int`.
fn estimate(oracle: &mut dyn GraphOracle, state: GcRef, cost: i64) -> Result<i64, Aborted> {
    let h = oracle.heuristic(state)?;
    if h < 0 {
        return Err(oracle.abort(FaultKind::NoAnswer));
    }
    match cost.checked_add(h) {
        Some(f) => Ok(f),
        None => Err(oracle.abort(FaultKind::IntOverflow)),
    }
}

/// A state in a priority-queue entry, ordered as **equal to every other state**.
///
/// The queue's real key is the `(cost, sequence)` pair in front of this; a state
/// has no order of its own and requiring one would exclude every type that is a
/// legal `Map` key but not orderable — tuples and records, which is what a grid
/// position is. Making the comparison total-and-constant here is what lets the
/// tuple derive its `Ord` from the two fields that do order.
#[derive(Clone, Copy)]
struct StateEntry(GcRef);

impl PartialEq for StateEntry {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for StateEntry {}
impl PartialOrd for StateEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for StateEntry {
    fn cmp(&self, _other: &Self) -> std::cmp::Ordering {
        std::cmp::Ordering::Equal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{praxis_alloc_int, praxis_int_load};
    use crate::context::{Runtime, RuntimeContext};

    /// A graph written down as a table, so a walk can be tested without a JIT.
    ///
    /// States are boxed `Int`s allocated from a real runtime — real `GcRef`s
    /// with real descriptors, so `DynamicKey` does the same structural
    /// comparison it does for a program's own states. The adjacency, weights,
    /// heuristic and goals are all keyed on the integer the state holds.
    struct Table {
        ctx: *mut RuntimeContext,
        edges: Vec<(i64, Vec<i64>)>,
        weights: Vec<((i64, i64), i64)>,
        heuristics: Vec<(i64, i64)>,
        goals: Vec<i64>,
        /// Set by `abort`; the fault the walk raised, which a real context
        /// would carry on its fault slot.
        raised: Option<FaultKind>,
        /// Every state handed to `retain`, in order — the rooting the ABI
        /// implementation performs.
        retained: Vec<i64>,
    }

    impl Table {
        fn value(&self, state: GcRef) -> i64 {
            // SAFETY: every state in these tests is an `Int` allocated below.
            unsafe { praxis_int_load(self.ctx, state) }
        }

        fn state(&self, n: i64) -> GcRef {
            // SAFETY: `ctx` is wired for the test's lifetime.
            unsafe { praxis_alloc_int(self.ctx, n) }
        }
    }

    impl GraphOracle for Table {
        fn neighbours(&mut self, state: GcRef) -> Result<Vec<GcRef>, Aborted> {
            let n = self.value(state);
            let out = self
                .edges
                .iter()
                .find(|(from, _)| *from == n)
                .map(|(_, to)| to.clone())
                .unwrap_or_default();
            Ok(out.into_iter().map(|m| self.state(m)).collect())
        }

        fn weight(&mut self, from: GcRef, to: GcRef) -> Result<i64, Aborted> {
            let pair = (self.value(from), self.value(to));
            Ok(self
                .weights
                .iter()
                .find(|(p, _)| *p == pair)
                .map(|(_, w)| *w)
                .unwrap_or(1))
        }

        fn heuristic(&mut self, state: GcRef) -> Result<i64, Aborted> {
            let n = self.value(state);
            Ok(self
                .heuristics
                .iter()
                .find(|(s, _)| *s == n)
                .map(|(_, h)| *h)
                .unwrap_or(0))
        }

        fn is_goal(&mut self, state: GcRef) -> Result<bool, Aborted> {
            Ok(self.goals.contains(&self.value(state)))
        }

        fn retain(&mut self, state: GcRef) {
            let n = self.value(state);
            self.retained.push(n);
        }

        fn abort(&mut self, kind: FaultKind) -> Aborted {
            self.raised = Some(kind);
            Aborted
        }
    }

    /// A runtime plus a leaked context, and the table over it. The runtime has
    /// to outlive every state, so both are returned together.
    ///
    /// The `Runtime` is **boxed**, and that is load-bearing: a context holds
    /// `&mut rt.heap` as a raw pointer, so returning an unboxed `Runtime` by
    /// value moves the heap out from under every context already minted from
    /// it. Boxing keeps the address stable across the move.
    fn table(edges: &[(i64, &[i64])]) -> (Box<Runtime>, Table) {
        let mut rt = Box::new(Runtime::new());
        let ctx: *mut RuntimeContext = Box::leak(Box::new(rt.context()));
        let t = Table {
            ctx,
            edges: edges
                .iter()
                .map(|(from, to)| (*from, to.to_vec()))
                .collect(),
            weights: Vec::new(),
            heuristics: Vec::new(),
            goals: Vec::new(),
            raised: None,
            retained: Vec::new(),
        };
        (rt, t)
    }

    fn values(t: &Table, states: &[GcRef]) -> Vec<i64> {
        states.iter().map(|s| t.value(*s)).collect()
    }

    /// **ADR-182.** `components` is a partition of everything reached, in list
    /// order: a listed node an earlier flood took starts nothing, a node listed
    /// twice is one node, and with an asymmetric edge the group is what its
    /// first node reaches that no earlier group did.
    #[test]
    fn components_partition_what_the_listed_nodes_reach_in_list_order() {
        let (_rt, mut t) = table(&[
            (1, &[2]),
            (2, &[1, 3]),
            (3, &[2]),
            (4, &[5]),
            (5, &[]),
            (6, &[]),
        ]);
        let nodes: Vec<GcRef> = [6, 3, 1, 5, 4, 6].iter().map(|&n| t.state(n)).collect();
        let groups = components(&mut t, &nodes).expect("no closure faults");
        let groups: Vec<Vec<i64>> = groups.iter().map(|g| values(&t, g)).collect();
        // 6 alone; 3's flood is 3, 2, 1; 5 reaches nothing (its edge to 4 is one
        // way, from 4); 4 reaches 5, which 5's group already took.
        assert_eq!(groups, vec![vec![6], vec![3, 2, 1], vec![5], vec![4]]);
        assert!(components(&mut t, &[]).expect("empty").is_empty());
    }

    /// **ADR-182.** `topo_order` puts every node after its predecessors, takes
    /// the earliest-listed ready node first, treats a node listed twice as one
    /// and counts a doubled edge twice — and refuses a cycle and an edge out of
    /// the list with `NoAnswer`.
    #[test]
    fn a_topological_order_takes_the_earliest_listed_ready_node() {
        // 3 -> 1, 3 -> 2, 2 -> 1 (twice); 4 is free.
        let (_rt, mut t) = table(&[(3, &[1, 2]), (2, &[1, 1]), (1, &[]), (4, &[])]);
        let nodes: Vec<GcRef> = [4, 1, 2, 3, 2].iter().map(|&n| t.state(n)).collect();
        let order = topo_order(&mut t, &nodes).expect("acyclic");
        assert_eq!(values(&t, &order), vec![4, 3, 2, 1]);
        assert_eq!(t.raised, None);

        let (_rt, mut t) = table(&[(1, &[2]), (2, &[3]), (3, &[1]), (4, &[])]);
        let nodes: Vec<GcRef> = [4, 1, 2, 3].iter().map(|&n| t.state(n)).collect();
        assert_eq!(topo_order(&mut t, &nodes), Err(Aborted));
        assert_eq!(t.raised, Some(FaultKind::NoAnswer), "a cycle");

        let (_rt, mut t) = table(&[(1, &[9])]);
        let nodes = vec![t.state(1)];
        assert_eq!(topo_order(&mut t, &nodes), Err(Aborted));
        assert_eq!(t.raised, Some(FaultKind::NoAnswer), "an unlisted node");
    }

    /// The two orders are different walks over the same graph, and each one has
    /// to be the order it names. A diamond `1 -> {2, 3}`, both to `4`,
    /// distinguishes them: breadth-first is `1 2 3 4`, depth-first is
    /// `1 2 4 3`.
    #[test]
    fn breadth_first_and_depth_first_visit_in_the_orders_they_name() {
        let (_rt, mut t) = table(&[(1, &[2, 3]), (2, &[4]), (3, &[4]), (4, &[])]);
        let start = t.state(1);
        let bfs = bfs_order(&mut t, start).expect("no fault");
        assert_eq!(values(&t, &bfs), vec![1, 2, 3, 4]);

        let (_rt2, mut t2) = table(&[(1, &[2, 3]), (2, &[4]), (3, &[4]), (4, &[])]);
        let start2 = t2.state(1);
        let dfs = dfs_order(&mut t2, start2).expect("no fault");
        assert_eq!(values(&t2, &dfs), vec![1, 2, 4, 3]);
    }

    /// A depth-first walk descends into the *first* neighbour a state reports.
    /// The stack reverses the neighbour list, so a walk that pushed them in
    /// order would visit the last one first and still look plausible on a
    /// symmetric graph.
    #[test]
    fn a_depth_first_walk_takes_the_first_neighbour_first() {
        let (_rt, mut t) = table(&[(1, &[2, 3]), (2, &[]), (3, &[])]);
        let start = t.state(1);
        let order = dfs_order(&mut t, start).expect("no fault");
        assert_eq!(values(&t, &order), vec![1, 2, 3]);
    }

    /// A cycle terminates, and every state appears once. Without the visited
    /// set both walks run forever; with a set that is consulted but not
    /// *updated* on the queue path, a diamond enqueues its join twice.
    #[test]
    fn a_cycle_is_walked_once_and_terminates() {
        let (_rt, mut t) = table(&[(1, &[2]), (2, &[3]), (3, &[1, 2])]);
        let start = t.state(1);
        let bfs = bfs_order(&mut t, start).expect("no fault");
        assert_eq!(values(&t, &bfs), vec![1, 2, 3]);

        let (_rt2, mut t2) = table(&[(1, &[2]), (2, &[3]), (3, &[1, 2])]);
        let start2 = t2.state(1);
        let dfs = dfs_order(&mut t2, start2).expect("no fault");
        assert_eq!(values(&t2, &dfs), vec![1, 2, 3]);
    }

    /// A state with no neighbours is still reached: the walk answers with the
    /// start alone rather than with nothing.
    #[test]
    fn a_lone_state_is_its_own_walk() {
        let (_rt, mut t) = table(&[(1, &[])]);
        let start = t.state(1);
        let order = bfs_order(&mut t, start).unwrap();
        assert_eq!(values(&t, &order), vec![1]);

        let (_rt2, mut t2) = table(&[(1, &[])]);
        let start2 = t2.state(1);
        let reached = reachable(&mut t2, start2).unwrap();
        assert_eq!(values(&t2, &reached), vec![1]);
    }

    /// Identity is structural, not by pointer. Two separately allocated `Int`s
    /// holding `2` are the same state, so a graph whose neighbour function
    /// mints a fresh object per call still terminates — which is what every
    /// real neighbour closure does (`|p| [(p.0 + 1, p.1), …]` allocates).
    #[test]
    fn two_equal_states_are_one_state_however_they_were_allocated() {
        let (_rt, mut t) = table(&[(1, &[2]), (2, &[1])]);
        let start = t.state(1);
        let order = bfs_order(&mut t, start).expect("no fault");
        assert_eq!(values(&t, &order), vec![1, 2]);
        // The neighbour function allocated a fresh `1` on the second step, and
        // the walk recognized it as the state it started from.
        assert!(t.retained.len() >= 3, "the fresh states were retained");
    }

    /// Every state the walk remembers was handed to `retain` first. This is the
    /// rooting contract: a state in the visited set that the collector cannot
    /// see is a dangling reference the next allocation creates.
    #[test]
    fn every_remembered_state_was_retained_first() {
        let (_rt, mut t) = table(&[(1, &[2, 3]), (2, &[4]), (3, &[]), (4, &[])]);
        let start = t.state(1);
        let order = bfs_order(&mut t, start).expect("no fault");
        for state in &order {
            assert!(
                t.retained.contains(&t.value(*state)),
                "a visited state was never retained"
            );
        }
    }

    /// The cost of a route, which is what a `_distance` helper projects out of
    /// it. Written once because every distance assertion below is this.
    fn cost(found: Result<Option<Route>, Aborted>) -> Option<i64> {
        found.expect("no fault").map(|r| r.cost)
    }

    /// The distance is the number of *steps*, the start is zero steps away, and
    /// an unreachable goal is `None` rather than a sentinel.
    #[test]
    fn a_distance_counts_steps_and_absence_is_none() {
        let (_rt, mut t) = table(&[(1, &[2]), (2, &[3]), (3, &[]), (9, &[])]);
        t.goals = vec![3];
        let start = t.state(1);
        assert_eq!(cost(bfs_route(&mut t, start)), Some(2));

        let (_rt2, mut t2) = table(&[(1, &[2]), (2, &[3]), (3, &[])]);
        t2.goals = vec![1];
        let start2 = t2.state(1);
        assert_eq!(
            cost(bfs_route(&mut t2, start2)),
            Some(0),
            "a start that is already a goal is zero steps, not one"
        );

        let (_rt3, mut t3) = table(&[(1, &[2]), (2, &[])]);
        t3.goals = vec![99];
        let start3 = t3.state(1);
        assert_eq!(cost(bfs_route(&mut t3, start3)), None);
    }

    /// A breadth-first distance is the *shortest* one. The long way round is
    /// enqueued first, so a walk that returned the first goal it enqueued
    /// rather than the first it dequeued would answer 3 here.
    #[test]
    fn a_distance_is_the_shortest_path_not_the_first_found() {
        let (_rt, mut t) = table(&[(1, &[2, 5]), (2, &[3]), (3, &[4]), (4, &[]), (5, &[4])]);
        t.goals = vec![4];
        let start = t.state(1);
        assert_eq!(cost(bfs_route(&mut t, start)), Some(2));
    }

    /// The cost table holds the least cost to every reachable state, the start
    /// at zero, and nothing for what cannot be reached. The cheap three-hop
    /// path has to beat the expensive one-hop edge, which is the whole of
    /// Dijkstra and the half a step-counting BFS gets wrong.
    #[test]
    fn a_cost_table_prefers_a_cheap_long_path_to_an_expensive_short_one() {
        let (_rt, mut t) = table(&[(1, &[2, 4]), (2, &[3]), (3, &[4]), (4, &[]), (7, &[])]);
        t.weights = vec![((1, 4), 10), ((1, 2), 1), ((2, 3), 1), ((3, 4), 1)];
        let start = t.state(1);
        let costs = dijkstra_costs(&mut t, start).expect("no fault");
        let mut by_state: Vec<(i64, i64)> = costs.iter().map(|(s, c)| (t.value(*s), *c)).collect();
        by_state.sort_unstable();
        assert_eq!(by_state, vec![(1, 0), (2, 1), (3, 2), (4, 3)]);
        assert!(
            !by_state.iter().any(|(s, _)| *s == 7),
            "an unreachable state is absent, not present at some cost"
        );
    }

    /// A settled state is settled: a later, longer route to it does not add a
    /// second entry to the table.
    #[test]
    fn each_state_is_settled_once() {
        let (_rt, mut t) = table(&[(1, &[2, 3]), (2, &[4]), (3, &[4]), (4, &[])]);
        let start = t.state(1);
        let costs = dijkstra_costs(&mut t, start).expect("no fault");
        assert_eq!(costs.len(), 4, "one entry per reachable state");
    }

    /// A negative edge weight faults rather than answering. Dijkstra never
    /// reconsiders a settled state, so a negative edge makes the answer quietly
    /// too large — and the same refusal covers A\*, which settles the same way.
    #[test]
    fn a_negative_edge_weight_faults_rather_than_answering() {
        let (_rt, mut t) = table(&[(1, &[2]), (2, &[])]);
        t.weights = vec![((1, 2), -1)];
        let start = t.state(1);
        assert_eq!(dijkstra_costs(&mut t, start), Err(Aborted));
        assert_eq!(t.raised, Some(FaultKind::NoAnswer));

        let (_rt2, mut t2) = table(&[(1, &[2]), (2, &[])]);
        t2.weights = vec![((1, 2), -1)];
        t2.goals = vec![2];
        let start2 = t2.state(1);
        assert_eq!(a_star_route(&mut t2, start2), Err(Aborted));
        assert_eq!(t2.raised, Some(FaultKind::NoAnswer));
    }

    /// A path whose cost leaves the `Int` range faults rather than wrapping —
    /// the rule ADR-058 applied to `abs(Int::MIN)`, at the one place a walk
    /// does arithmetic the program did not write.
    #[test]
    fn a_cost_with_no_int_faults_rather_than_wrapping() {
        let (_rt, mut t) = table(&[(1, &[2]), (2, &[3]), (3, &[])]);
        t.weights = vec![((1, 2), i64::MAX), ((2, 3), 1)];
        let start = t.state(1);
        assert_eq!(dijkstra_costs(&mut t, start), Err(Aborted));
        assert_eq!(t.raised, Some(FaultKind::IntOverflow));
    }

    /// A\* answers the cheapest cost to a goal, and the heuristic only changes
    /// the order states are examined in — not the answer. The same graph is
    /// searched twice, once with a zero heuristic (which is Dijkstra) and once
    /// with an exact one.
    #[test]
    fn a_star_finds_the_cheapest_goal_whatever_the_heuristic_estimates() {
        let edges: &[(i64, &[i64])] = &[(1, &[2, 4]), (2, &[3]), (3, &[4]), (4, &[])];
        let weights = vec![((1, 4), 10), ((1, 2), 1), ((2, 3), 1), ((3, 4), 1)];

        let (_rt, mut t) = table(edges);
        t.weights = weights.clone();
        t.goals = vec![4];
        let start = t.state(1);
        assert_eq!(cost(a_star_route(&mut t, start)), Some(3));

        let (_rt2, mut t2) = table(edges);
        t2.weights = weights;
        t2.goals = vec![4];
        // An exact remaining-cost estimate: still admissible, so still 3.
        t2.heuristics = vec![(1, 3), (2, 2), (3, 1), (4, 0)];
        let start2 = t2.state(1);
        assert_eq!(cost(a_star_route(&mut t2, start2)), Some(3));
    }

    /// An unreachable goal is `None`, and a start that is already a goal costs
    /// nothing.
    #[test]
    fn a_star_answers_nothing_for_an_unreachable_goal() {
        let (_rt, mut t) = table(&[(1, &[2]), (2, &[])]);
        t.goals = vec![99];
        let start = t.state(1);
        assert_eq!(cost(a_star_route(&mut t, start)), None);

        let (_rt2, mut t2) = table(&[(1, &[2]), (2, &[])]);
        t2.goals = vec![1];
        let start2 = t2.state(1);
        assert_eq!(cost(a_star_route(&mut t2, start2)), Some(0));
    }

    /// A negative heuristic faults. It is the one caller error A\* *can* see:
    /// an inadmissible-but-positive estimate produces a wrong answer nothing
    /// can detect, while a negative one breaks the ordering the search is built
    /// on and is one comparison away.
    #[test]
    fn a_negative_heuristic_faults_rather_than_misordering_the_search() {
        let (_rt, mut t) = table(&[(1, &[2]), (2, &[])]);
        t.goals = vec![2];
        t.heuristics = vec![(1, -5)];
        let start = t.state(1);
        assert_eq!(a_star_route(&mut t, start), Err(Aborted));
        assert_eq!(t.raised, Some(FaultKind::NoAnswer));
    }

    // --- the route the distance is the cost of ------------------------------

    /// A route runs from the start to the goal, both included, and its cost is
    /// the price of *that* route: the edge count for a step-counting walk, the
    /// weight sum for a weighted one. Three families, one shape.
    #[test]
    fn a_route_is_start_to_goal_inclusive_and_its_cost_is_its_own() {
        let edges: &[(i64, &[i64])] = &[(1, &[2]), (2, &[3]), (3, &[])];
        let weights = vec![((1, 2), 4), ((2, 3), 6)];

        let (_rt, mut t) = table(edges);
        t.goals = vec![3];
        let start = t.state(1);
        let route = bfs_route(&mut t, start).expect("no fault").expect("a goal");
        assert_eq!(values(&t, &route.states), vec![1, 2, 3]);
        assert_eq!(route.cost, 2, "a breadth-first cost counts edges");

        let (_rt2, mut t2) = table(edges);
        t2.weights = weights.clone();
        t2.goals = vec![3];
        let start2 = t2.state(1);
        let route = dijkstra_route(&mut t2, start2)
            .expect("no fault")
            .expect("a goal");
        assert_eq!(values(&t2, &route.states), vec![1, 2, 3]);
        assert_eq!(route.cost, 10, "a weighted cost sums the weights");

        let (_rt3, mut t3) = table(edges);
        t3.weights = weights;
        t3.goals = vec![3];
        let start3 = t3.state(1);
        let route = a_star_route(&mut t3, start3)
            .expect("no fault")
            .expect("a goal");
        assert_eq!(values(&t3, &route.states), vec![1, 2, 3]);
        assert_eq!(route.cost, 10);
    }

    /// A start that is already a goal is a route of one state at cost zero, not
    /// an empty route and not `None`. All four searches agree, because "the
    /// route to where I already am" has one answer.
    #[test]
    fn a_start_that_is_the_goal_is_a_route_of_one_state() {
        for search in [bfs_route, dfs_route, dijkstra_route, a_star_route] {
            let (_rt, mut t) = table(&[(1, &[2]), (2, &[])]);
            t.goals = vec![1];
            let start = t.state(1);
            let route = search(&mut t, start).expect("no fault").expect("a goal");
            assert_eq!(values(&t, &route.states), vec![1]);
            assert_eq!(route.cost, 0);
        }
    }

    /// An unreachable goal is `None` from every one of the four. A route the
    /// search never found has no states *and* no cost, which is the whole
    /// reason both forms answer an `Option`.
    #[test]
    fn an_unreachable_goal_is_nothing_from_every_search() {
        for search in [bfs_route, dfs_route, dijkstra_route, a_star_route] {
            let (_rt, mut t) = table(&[(1, &[2]), (2, &[])]);
            t.goals = vec![99];
            let start = t.state(1);
            assert!(search(&mut t, start).expect("no fault").is_none());
        }
    }

    /// The breadth-first route is *a* shortest one, and its length agrees with
    /// the cost the same call reports. The long way round is discovered first,
    /// so a walk that recorded a parent on every sighting rather than on the
    /// first would reconstruct the three-hop route here.
    #[test]
    fn a_breadth_first_route_is_a_shortest_one() {
        let (_rt, mut t) = table(&[(1, &[2, 5]), (2, &[3]), (3, &[4]), (4, &[]), (5, &[4])]);
        t.goals = vec![4];
        let start = t.state(1);
        let route = bfs_route(&mut t, start).expect("no fault").expect("a goal");
        assert_eq!(values(&t, &route.states), vec![1, 5, 4]);
        assert_eq!(route.states.len() as i64 - 1, route.cost);
    }

    /// **The two families ask different questions.** On a graph whose cheapest
    /// route is not its shortest, Dijkstra takes the cheap three-hop one and
    /// breadth-first takes the dear one-hop one — and each is right about the
    /// question it was asked.
    #[test]
    fn the_cheapest_route_and_the_shortest_route_are_different_routes() {
        let edges: &[(i64, &[i64])] = &[(1, &[2, 4]), (2, &[3]), (3, &[4]), (4, &[])];
        let weights = vec![((1, 4), 10), ((1, 2), 1), ((2, 3), 1), ((3, 4), 1)];

        let (_rt, mut t) = table(edges);
        t.weights = weights.clone();
        t.goals = vec![4];
        let start = t.state(1);
        let cheap = dijkstra_route(&mut t, start)
            .expect("no fault")
            .expect("a goal");
        assert_eq!(values(&t, &cheap.states), vec![1, 2, 3, 4]);
        assert_eq!(cheap.cost, 3);

        let (_rt2, mut t2) = table(edges);
        t2.weights = weights;
        t2.goals = vec![4];
        let start2 = t2.state(1);
        let short = bfs_route(&mut t2, start2)
            .expect("no fault")
            .expect("a goal");
        assert_eq!(values(&t2, &short.states), vec![1, 4]);
        assert_eq!(short.cost, 1, "one edge, whatever it costs");
    }

    /// A state first queued expensively and then relaxed to a lower cost ends
    /// up with the **cheap** route's parent. `4` is reached from `1` at 10 and
    /// then from `3` at 3; the route has to go through `3`, which is only true
    /// if the improving push overwrote the first one's parent.
    #[test]
    fn a_relaxed_state_keeps_the_cheap_routes_parent() {
        let (_rt, mut t) = table(&[(1, &[4, 2]), (2, &[3]), (3, &[4]), (4, &[])]);
        t.weights = vec![((1, 4), 10), ((1, 2), 1), ((2, 3), 1), ((3, 4), 1)];
        t.goals = vec![4];
        let start = t.state(1);
        let route = dijkstra_route(&mut t, start)
            .expect("no fault")
            .expect("a goal");
        assert_eq!(values(&t, &route.states), vec![1, 2, 3, 4]);
        assert_eq!(route.cost, 3);
    }

    /// A depth-first route is the one the descent found, **not** a shortest
    /// one. `1 -> 4` is one edge, and depth-first descends into `2` first and
    /// arrives at `4` three edges later — which is the honest reason
    /// `dfs_path` exists beside `bfs_path` rather than being the same helper.
    #[test]
    fn a_depth_first_route_need_not_be_a_short_one() {
        let edges: &[(i64, &[i64])] = &[(1, &[2, 4]), (2, &[3]), (3, &[4]), (4, &[])];

        let (_rt, mut t) = table(edges);
        t.goals = vec![4];
        let start = t.state(1);
        let deep = dfs_route(&mut t, start).expect("no fault").expect("a goal");
        assert_eq!(values(&t, &deep.states), vec![1, 2, 3, 4]);
        assert_eq!(deep.cost, 3);

        let (_rt2, mut t2) = table(edges);
        t2.goals = vec![4];
        let start2 = t2.state(1);
        let wide = bfs_route(&mut t2, start2)
            .expect("no fault")
            .expect("a goal");
        assert_eq!(values(&t2, &wide.states), vec![1, 4]);
        assert!(wide.cost < deep.cost);
    }

    /// The refusals are the search's, not the wrapper's: a negative weight and
    /// a negative heuristic fault the route-answering forms too, because there
    /// is one search behind both the number and the route.
    #[test]
    fn a_route_refuses_the_graphs_a_cost_refuses() {
        let (_rt, mut t) = table(&[(1, &[2]), (2, &[])]);
        t.weights = vec![((1, 2), -1)];
        t.goals = vec![2];
        let start = t.state(1);
        assert_eq!(dijkstra_route(&mut t, start), Err(Aborted));
        assert_eq!(t.raised, Some(FaultKind::NoAnswer));

        let (_rt2, mut t2) = table(&[(1, &[2]), (2, &[3]), (3, &[])]);
        t2.weights = vec![((1, 2), i64::MAX), ((2, 3), 1)];
        t2.goals = vec![99];
        let start2 = t2.state(1);
        assert_eq!(dijkstra_route(&mut t2, start2), Err(Aborted));
        assert_eq!(t2.raised, Some(FaultKind::IntOverflow));

        let (_rt3, mut t3) = table(&[(1, &[2]), (2, &[])]);
        t3.goals = vec![2];
        t3.heuristics = vec![(1, -5)];
        let start3 = t3.state(1);
        assert_eq!(a_star_route(&mut t3, start3), Err(Aborted));
        assert_eq!(t3.raised, Some(FaultKind::NoAnswer));
    }

    /// Every state on a route was handed to `retain` first. The parent table is
    /// a Rust structure like the visited set, and a state reachable only
    /// through it is one the collector would otherwise reclaim while the walk
    /// is still going to answer with it.
    #[test]
    fn every_state_on_a_route_was_retained_first() {
        let (_rt, mut t) = table(&[(1, &[2, 3]), (2, &[4]), (3, &[]), (4, &[])]);
        t.goals = vec![4];
        let start = t.state(1);
        let route = bfs_route(&mut t, start).expect("no fault").expect("a goal");
        for state in &route.states {
            assert!(
                t.retained.contains(&t.value(*state)),
                "a state on the route was never retained"
            );
        }
    }
}
