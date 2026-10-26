# ADR-182: A whole-graph helper takes every node, and a topological order takes the earliest listed

**Date:** 2026-10-26 · **Status:** accepted

## Context

§6.5 lists connected components and topological sort among the initial graph
algorithms, and says they "remain unimplemented and are not prelude names". A
program wanting either wrote a visited set and a `flood_fill` loop, or Kahn's
algorithm by hand. [Handover 33](../handovers/33-what-the-docs-pass-left.md)
item 31 asked for both. The user chose both, closure-shaped, with `topo_sort`
faulting on a cycle rather than answering an `Option`.

## Decision

### 1. The node list where a walk takes a start

`components(Vec[T], (T) -> Vec[T]) -> Vec[Vec[T]]` and
`topo_sort(Vec[T], (T) -> Vec[T]) -> Vec[T]`. Both answer about every node at
once, so they take the list of every node where a walk takes one start state,
and then the same neighbour function the walks take — the graph is still the
closure (ADR-060). `GraphParam::Nodes` is the new first-parameter shape, and the
prelude's shape test now pins that a helper taking the node list answers a
whole-graph result and a walk does not.

The state type the walk remembers is the list's *element*, so the call-site
`HashStable` requirement moves to it: `components([[1]], …)` is `Y014` at the
element, not a refusal of every `Vec` argument.

### 2. `components` floods from each listed node no earlier group took

Components come in list order, each listing its members in the order a
breadth-first flood from its first node reached them. With symmetric neighbours
that is the connected components; the book says the function is taken to be
symmetric, and states what an asymmetric one gets — a partition of everything
reached, each group what its first node reaches that no earlier group did —
rather than leaving it undefined.

### 3. `topo_sort` is Kahn's algorithm, earliest-listed ready node first

Every listed node comes after every node that points at it (the closure answers
which nodes come *after*). Among the nodes ready at once it takes the one listed
earliest — a min-heap of list positions — so a sorted list gives the smallest
order, which is AoC 2018 day 7's "alphabetical" without a second parameter for
it. A node listed twice is one node at its first position. Each node's
successors are asked for once.

### 4. A cycle, or an edge out of the list, faults `NoAnswer`

A cycle has no topological order, and an edge to an unlisted node would put a
node in the answer the program never named. Both fault `NoAnswer` — "an argument
this algorithm has no answer for", the negative-weight `dijkstra` fault — rather
than answering `Option`. That keeps ADR-157's rule, that a helper answers an
`Option` exactly when it takes a goal predicate: `topo_sort` takes none.

## Consequences

- Two runtime walks in `graph.rs`, tested against the adjacency-table oracle,
  and two wrappers, `AllocatesAndFaults`; the debugger's `p` accepts both,
  because it accepts every graph helper. No ABI version change.
- grid-and-graphs.md gains "The whole graph" with both helpers, an example and
  the cycle fault; prelude.md's table and fault list, editors.md's prelude count
  (thirty-nine) and design §6.5 follow.

**The gates.** `jit::components_partition_the_nodes_in_list_order`,
`topo_sort_takes_the_earliest_listed_ready_node` and
`topo_sort_of_a_cycle_or_an_unlisted_node_has_no_answer` failed before this
change. `graph::components_partition_what_the_listed_nodes_reach_in_list_order`
and `a_topological_order_takes_the_earliest_listed_ready_node` are decisions 2–4
without a JIT; `infer_tests::a_whole_graph_helper_asks_for_a_key_of_the_listed_nodes_element`
is decision 1's requirement; `prelude::a_graph_helper_takes_a_start_or_the_nodes_and_then_only_functions`
replaces the test that said every helper starts from a state.
`tests/aoc-corpus/adr182_components_and_topo_sort.px` runs AoC 2024 day 12 part 1
and 2018 day 7 part 1 on the puzzles' examples.
