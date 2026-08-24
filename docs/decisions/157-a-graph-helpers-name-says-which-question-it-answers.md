# ADR-157: A graph helper's name says which question it answers, and a distance and a route are one search

**Date:** 2026-08-24 · **Status:** accepted
**Amends:** [ADR-060](./060-the-graph-helpers-are-closure-driven-walks.md)'s
helper table — `a_star` is renamed and every goal-directed search gains a
`_path` form. Its Decisions 2 to 5 are untouched, and Decision 2's `Option` rule
now covers two result shapes rather than one.

## Context

ADR-060 gave §6.5 six names, and the six were chosen one at a time:

| Name | Answers |
|---|---|
| `bfs` | `Vec[T]` — the whole walk |
| `dfs` | `Vec[T]` — the whole walk |
| `flood_fill` | `Set[T]` — the whole walk, unordered |
| `bfs_distance` | `Option[Int]` — a number |
| `dijkstra` | `Map[T, Int]` — a table |
| `a_star` | `Option[Int]` — a number |

Six names, five distinct signatures and four answer shapes, with nothing in a
name to say which one you would get. `bfs` and `bfs_distance` differ by a suffix
that means "the number"; `dijkstra` has no suffix and answers a table, so it is
not the weighted `bfs` but the weighted *nothing in particular*; the weighted
analogue of `bfs_distance` was `a_star`, a different word at a different arity.
`dfs` had no goal-directed form at all, so "is there any route from here to
there" had to be asked with `bfs_distance` and its answer thrown away.

And nothing answered a **route**. That is the one that hurt, because the search
had already computed it:

```praxis
var steps = bfs_distance(start, step, |p| p == exit)
```

answers `Some(11)`, and a program that wants to draw those eleven steps on the
maze has all of the search and none of the answer. The only way to the route was
to write breadth-first search by hand — a `Deque`, a visited `Set`, a
`Map[(Int, Int), (Int, Int)]` of parents and the walk back — which is the
algorithm `praxis_runtime::graph` already contains, reimplemented in the source
language because the runtime kept its parents privately and dropped them on
return.

The near-miss made it worse rather than better. `dijkstra` answers a whole cost
table, so "what does the cheapest route to the exit cost" was spelled
`dijkstra(start, step, weight).get(exit)` — which settles every reachable state whether
or not the goal was settled third, and which stops being expressible at all the
moment the goal is a **predicate** rather than a value, since a `Map` cannot be
asked for the first key satisfying something. §6.5's own example passes a
predicate.

## Decision 1: the suffix is the question

**The bare name is the whole walk, `_distance` is the number, and `_path` is the
route.** Three questions, one naming rule, and a reader who has learned one
family has learned all of them.

| Name | Scheme |
|---|---|
| `bfs` | `forall T. (T, (T) -> Vec[T]) -> Vec[T]` |
| `bfs_distance` | `forall T. (T, (T) -> Vec[T], (T) -> Bool) -> Option[Int]` |
| `bfs_path` | `forall T. (T, (T) -> Vec[T], (T) -> Bool) -> Option[Vec[T]]` |
| `dfs` | `forall T. (T, (T) -> Vec[T]) -> Vec[T]` |
| `dfs_distance` | `forall T. (T, (T) -> Vec[T], (T) -> Bool) -> Option[Int]` |
| `dfs_path` | `forall T. (T, (T) -> Vec[T], (T) -> Bool) -> Option[Vec[T]]` |
| `dijkstra` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int) -> Map[T, Int]` |
| `dijkstra_distance` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int, (T) -> Bool) -> Option[Int]` |
| `dijkstra_path` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int, (T) -> Bool) -> Option[Vec[T]]` |
| `a_star_distance` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int, (T) -> Int, (T) -> Bool) -> Option[Int]` |
| `a_star_path` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int, (T) -> Int, (T) -> Bool) -> Option[Vec[T]]` |
| `flood_fill` | `forall T. (T, (T) -> Vec[T]) -> Set[T]` |

Two invariants over `GRAPH_HELPERS` make the rule a property of the table rather
than of the author's memory, and both are unit tests in
`praxis-stdlib::prelude`:

- `a_goal_directed_helper_answers_both_the_number_and_the_route` — for every
  `X_distance` there is an `X_path` and for every `X_path` an `X_distance`, over
  **the same parameter list**. Two forms of one search that disagreed about
  their arguments would be two searches sharing a prefix.
- `only_a_goal_directed_helper_can_answer_with_nothing` — a helper takes a goal
  if and only if it answers an `Option`. It was already true of ADR-060's six
  and now reads `Distance | Path`. The biconditional is the whole rule: a
  goal-directed helper whose result was not optional would have to invent an
  answer for "no goal", and a helper with no goal that answered `None` would be
  claiming an absence nothing can produce.

`GraphResult` gains one variant, `Path`. The match on it in `seed_builtin_schemes`
is exhaustive, so the type a new answer shape builds is decided in the one place
ADR-060 put it.

An empty `Vec` is not what "no route" answers, for the reason the `Option` exists
at all: a route that *was* found always holds at least its own start, so the two
would be the same value.

## Decision 2: `a_star` is renamed, because A\* has no whole walk

There is no `a_star`. The family is `a_star_distance` and `a_star_path`, and
`graph_helper("a_star").is_none()` is asserted so it stays that way.

"Every state A\* reaches" is not a question anyone asks. Breadth-first, depth-first
and flood fill each enumerate a graph, and the enumeration is a property of the
graph; A\* enumerates whatever its **heuristic** happened to make it settle before
it found the goal, so the same graph with a sharper estimate answers a smaller
set. That is a diagnostic of the heuristic, not a fact about the problem, and a
prelude name for it would be a name for an implementation detail.

Keeping `a_star` as an alias for `a_star_distance` was the alternative, and it is
the cheap one: nothing breaks, and the name a program already wrote keeps
working. It was refused because **one name outside the rule is the whole cost of
having a rule.** A reader who has learned that `_distance` is the number then has
to learn that one search spells it without the suffix; the next reader has to
learn why; and the rule stops being something you can apply and becomes something
you have to look up — which is the state the six names were already in.

## Decision 3: a distance and a route are two projections of one `Route`

`praxis_runtime::graph::Route` is `{ cost: i64, states: Vec<GcRef> }`, and the
four goal-directed searches — `bfs_route`, `dfs_route`, `dijkstra_route`,
`a_star_route` — each answer one. `praxis_bfs_distance` projects `route.cost`
and `praxis_bfs_path` projects `route.states`; the other three pairs are the
same two lines. `best_route` is Dijkstra's and A\*'s single loop, filed under a
`PriorityOf` — `cost_itself` or `estimate`.

Two searches, one per form, would have been less machinery. Three things go
wrong with it:

**They can disagree about which goal.** The goal is a predicate, so several
states can satisfy it, and which one a search stops at is decided by tie-breaks
inside the frontier. Two implementations — one recording parents, one not — can
settle different goals on the same graph, and then the number is one route's
price and the states are another route's. One `Route` makes that unrepresentable
rather than untested.

**Two copies of one algorithm drift.** Every refusal ADR-060 Decision 5 lists is
made in one place: a negative weight and an out-of-range cost in
`Frontier::relax`, a negative heuristic in `estimate`. Because both forms run
that code, `a_star_distance` and `a_star_path` fault on exactly the same graphs —
`a_route_refuses_the_graphs_a_cost_refuses` is that assertion — and there is no
second list to keep in step when a sixth refusal is added.

**The cost is not recoverable from the route.** For the step-counting walks it
is — `states.len() - 1` is what `dfs_route` computes — but a weighted route's
price would mean calling the caller's weight closure again, once per edge. Those
calls are observable: a closure can mutate what it captured, which is why
[ADR-034](./034-read-only-purity-gate.md)'s debugger gate refuses one outright
rather than trying to prove it pure — so a second pass can answer a different
number from the one the search settled on. The reverse direction is not merely
expensive but impossible: nothing recovers a route from an integer.

The cost, stated: **every goal-directed search now keeps a parent table it may
never be asked for.** `Parents` is a `HashMap<DynamicKey, GcRef>` beside the
visited set, one entry per state first discovered, so it is a constant factor on
a structure the walk already keeps and nothing asymptotic. `bfs_distance` builds
a route and discards it.

For the two weighted searches the table is `Frontier::parents`, and it is correct
for the same reason the cost is: `Frontier::push` writes a parent only for an
entry that improved on what was known, `relax` skips a settled state, so the push
that settled a state is the push that wrote its parent, and a settled state's
parent is final. `a_relaxed_state_keeps_the_cheap_routes_parent` is the gate on
the case that would otherwise be silent: a state reached twice, whose route is
the second one.

## Decision 4: `dfs_path` is offered, and it does not claim a shortest route

Depth-first search reaches a goal by the branch it descended into first, which
need not be a short one. `dfs_path` answers that route, and `dfs_distance` the
number of edges on **that same route** — so the pair is one `Route`'s projections
like every other pair, not a distance computed some other way.

It is offered for two reasons.

The rule is the first. Every goal-directed search comes in both forms; a
`dfs_distance` with no `dfs_path` would be the exception, and Decision 2 has
already spent the argument against exceptions.

The question is the second, and it is a real one: *a* route, not *the shortest*
route. When any route will do, depth-first finds one without expanding the
breadth-first frontier, and it is the natural shape for the problem where the
route itself is the answer and its length is not scored.

What the family must never do is promise a shortest route it cannot deliver, and
the naming rule is what keeps that honest: `bfs_path` is the shortest route,
`dfs_path` is a route, and both the prelude line and the runtime doc say so in
those words. A caller who wanted the shortest and reached for `dfs_path` was
reaching for depth-first search, which is the thing they had to name.

## Decision 5: `flood_fill` gains neither form

`flood_fill` takes no goal, so by Decision 1's biconditional it can answer
neither a distance nor a route, and the machine-checked invariant refuses to let
it.

That is not a gap. A `Set[T]` is the shape whose point is that it does not record
how the walk got anywhere — an ordering would make it a `bfs` — and a route to a
goal a search was never given is not a question. `flood_fill_path` would mean
giving flood fill a goal, and a goal-directed flood fill with a route is
`bfs_path` with a `Set` nobody reads.

`bfs`, `dfs` and `dijkstra` are refused the two forms by the same rule and for
the same reason. `dijkstra`'s table is its whole walk: an unreachable state is
absent from it, which is the `Option` it does not need.

## Consequences

- **`a_star` is a breaking change with no deprecation.** A program that calls it
  gets the ordinary unresolved-name diagnostic and has to write
  `a_star_distance`. The crates are 0.1.0 on crates.io as of 2026-08-19
  ([ADR-155](./155-a-release-is-a-resumable-walk-of-a-computed-order.md)) and
  pre-1.0, which is exactly the window in which a name can still be corrected;
  the same rename after 1.0 buys the alias Decision 2 refused, permanently.
- **`RUNTIME_ABI_VERSION` stays 20.** Six new symbols and one renamed one, each a
  manifest row and an arm in `praxis_runtime::abi::address` — both exhaustive
  matches — with no `#[repr(C)]` layout changed. The compiler and the runtime
  that agree on the manifest ship in one build, so a renamed symbol is not a
  compatibility question.
- **Twelve prelude names where there were six**, and each is a manifest row, a
  `GRAPH_HELPERS` row, a `PRELUDE` doc line, a wrapper and a JIT gate. The rule
  is what makes twelve readable where six were not: the table is four search
  families plus `flood_fill`, two suffixes, and a suffix that is the signature.
- **Eight walks in `praxis_runtime::graph` drive the twelve names.** `bfs_order`,
  `dfs_order` and `reachable` are unchanged; `bfs_distance` and `a_star_cost` are
  gone, replaced by `bfs_route`, `dfs_route`, `dijkstra_route` and `a_star_route`
  over the shared `best_route`. The oracle-backed unit tests of ADR-060
  Decision 4 keep working on all of them — a route is a `Vec<GcRef>` a table
  oracle can read back as plainly as a number.
- **A route is rooted the same way the walk's states already were.** `states` is
  built out of the `GcRef`s the walk retained through `GraphOracle::retain`, so
  the route holds nothing the `NativeScope` was not already holding, and the
  `Vec` handed to the program is allocated once at the end.
- **`docs/book` and the corpus move with the names.** Every `a_star` in the tree
  becomes `a_star_distance`; the chapter that taught `bfs_distance` now has a
  route to print.
