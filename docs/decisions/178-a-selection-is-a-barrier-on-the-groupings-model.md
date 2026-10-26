# ADR-178: Every pair and every k-subsequence are barriers on the groupings' model

**Date:** 2026-10-26 · **Status:** accepted

## Context

An all-pairs question — two entries that sum to a target, every two antennas of
one frequency — was written with two indices and two loops, and every three was
three. [Handover 33](../handovers/33-what-the-docs-pass-left.md) item 27 asked
for `combinations(k)` or `pairs()`. The user chose **both**, over either alone
or neither.

## Decision

### 1. `pairs() -> Vec[(T, T)]` and `combinations(Int) -> Vec[Vec[T]]`

Both on the generic pipeline receiver. `pairs()` answers every `(v[i], v[j])`
with `i < j`; `combinations(k)` every `k`-element subsequence. Both in index
order — lexicographic in the indices — so the first answer a `find` reaches is
the one an index loop would have reached.

Two rows rather than one, because the types differ in what they guarantee.
`pairs()` answers a tuple, so `p.0` and `p.1` are statically two and never out
of range; `combinations(k)` answers `Vec`s, because a group of `k` has no width a
tuple type could name. A program asking about pairs gets the type that says so.

### 2. The edges are answers

`combinations(0)` is `[[]]` — there is exactly one way to choose nothing — and a
`k` longer than the receiver is `[]`, which is an answer about which groups exist
rather than an error, as `windows` past the length is. `pairs()` of fewer than
two elements is `[]`.

### 3. A negative `k`, or an answer too large to build, faults `InvalidSize`

A negative `k` names nothing — `chunks(0)`'s reason (ADR-149 decision 3). And
both refuse an answer larger than the runtime builds at a stroke: more groups,
or more element slots across them, than `VecExtent::MAX_ITEMS` allows. That is
ADR-041's rule — a size that merely fits a `usize` is still an allocation no host
can serve, and refusing it is a fault and not an abort — and it is the bound
`Vec(n, fill)` already has. `pairs()` of a hundred thousand elements is five
billion pairs; it faults before allocating any. The count is computed
incrementally in `u128` and stops as soon as it passes the bound.

### 4. Barriers, unbounded, sharing their elements

`MethodLowering::RuntimeSymbol`, so MIR materializes a non-`Vec` receiver in
front of the wrapper exactly as for `chunks`. No bound on `T`: neither reads a
descriptor callback, so a `Vec` of closures has pairs. The groups share the
receiver's elements, ADR-149 decision 6. `combinations`' outer `Vec` is labelled
`VEC` and each inner one with the receiver's element descriptor, ADR-149 decision
1's rule; `pairs`' tuples use a runtime schema with two null slots, which the
value's own header answers for and which `same_shape` treats as agreeing with the
compiler's tuples — so `[3, 4].pairs()[0] == (3, 4)`.

## Consequences

- Two wrappers, `AllocatesAndFaults`, and one more runtime tuple schema. No ABI
  version change.
- pipelines.md's barrier table gains both and a paragraph with AoC 2020 day 1 in
  two lines; the catalog's stages table and barrier list follow, and design §6.3.
  The pipeline has 44 rows under 43 names.

**The gates.** `jit::pairs_answers_every_index_ordered_pair_once`,
`combinations_answers_index_ordered_subsequences`,
`combinations_of_a_negative_size_or_an_unservable_count_is_an_invalid_size` and
`pairs_and_combinations_share_their_elements` failed before this change.
`runtime::abi::combinations_are_every_increasing_index_set_in_order` checks the
index generator and the count against a filter over all `n^k` sequences for every
`n ≤ 6`, `k ≤ 7`; `a_combination_count_past_the_extent_is_refused` is decision 3;
`builtins::the_selections_are_unbounded_barriers_that_can_fault` is decision 4's
row shape, and `mir::a_barrier_materializes_a_non_vec_receiver_before_the_wrapper`
gains both rows. `tests/aoc-corpus/adr178_pairs_and_combinations.px` runs AoC
2020 day 1 on the puzzle's example and 2024 day 8's antinodes for one pair.
