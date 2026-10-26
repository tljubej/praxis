# ADR-184: A deque turns in place, and the sign of the count is the direction

**Date:** 2026-10-26 · **Status:** accepted

## Context

collections.md listed `Deque.rotate` among the absences a reader from Python or
Rust will look for. A circular structure — AoC 2018 day 9's marble game, a
round-robin, a ring buffer — was therefore a `push_back(pop_front())` loop per
step. [Handover 33](../handovers/33-what-the-docs-pass-left.md) item 33 asked for
it, marked as reversing a choice the book states. The user said yes to reversing
it, choosing one signed `rotate(n)` over a `rotate_left`/`rotate_right` pair or
nothing.

## Decision

### 1. One row, `rotate(Int) -> Unit`, which mutates

A positive `n` moves the back element to the front `n` times; a negative `n`
moves the front to the back. That is Python's `collections.deque.rotate`, whose
direction a reader translating a deque program already has, and it puts the
direction where the program computes it — `rotate(7)` and `rotate(-1)` in the
same loop are one call with two counts.

Not a pair named for the direction. `Grid.rotate_left` and `rotate_right` answer
rotated *copies*; a `Deque` pair under the same two names that changed the
receiver would give one name two meanings, and a reader of `d.rotate_left()`
could not tell from the call which one happened.

### 2. The count is taken modulo the length, and every count has an answer

A whole turn is the identity, so `n` is reduced with `rem_euclid(len)`, which
also turns a negative count into the right turn that reaches the same place.
Every `Int` is a valid count, `Int::MIN` included. An empty deque is unchanged
for every count: there is nothing to move, so no count can be wrong — the same
reason `remove` on an absent key is not a fault.

Not Rust's contract, where `rotate_left(k)` panics for `k > len`. A count larger
than the length is a meaningful question about a circle (seven places round a
circle of five), and refusing it would make the program reduce the count itself
before every call.

## Consequences

- One wrapper, `Pure` in the manifest — `VecDeque::rotate_right` moves elements
  within the buffer it has, so nothing allocates, and nothing faults — and
  `Purity::Impure` in the catalog, because it changes the receiver. No ABI
  change.
- collections.md's Deque table gains the row and an example, and "`Deque.rotate`"
  leaves the absences paragraph.
- The catalog grows by one row.

**The gates.** `jit::rotate_moves_the_back_to_the_front_for_a_positive_count`
(eleven counts, including both ends of `Int`), `rotating_an_empty_deque_is_a_no_op`
and `rotate_changes_the_deque_in_place` failed before this change.
`runtime::abi::a_rotation_is_that_many_single_moves` checks the reduction
against single moves for every length to 7 and every count in `-20..=20`, and
`builtins::a_deque_rotates_in_place_through_one_signed_row` pins decision 1.
`tests/aoc-corpus/adr184_deque_rotate.px` plays AoC 2018 day 9 on all six of the
puzzle's examples.
