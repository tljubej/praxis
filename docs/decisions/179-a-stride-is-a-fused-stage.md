# ADR-179: A stride is a fused stage on every sequence, and a step it cannot take is refused before the loop

**Date:** 2026-10-26 · **Status:** accepted

## Context

collections.md listed "a `Range` with a step" among the absences, and said "There
is no step or stride form". Every other element was `enumerate().filter(|p|
p.0 % 2 == 0).map(|p| p.1)`, and a countdown by twos had no spelling short of an
index loop. [Handover 33](../handovers/33-what-the-docs-pass-left.md) item 28
asked for `step_by(n)`. The user chose a fused stage on every sequence, over a
new range syntax `a..b by n` or nothing.

## Decision

### 1. `step_by(Int) -> Vec[T]` on the generic pipeline receiver

It keeps the elements at positions 0, n, 2n, … of the sequence that reaches it,
on all ten iterables — so a range strides, a reversed range strides downward,
and a `Text` strides by characters. A range gets no step of its own: a stepped
`Range` would be a second range shape with its own `len`, `get`, equality and
hash, for one use the stage already serves, and `(0..10).step_by(3)` answers a
`Vec` like every stage does.

### 2. A fused stage that counts what reaches it

`Stage::StepBy` lowers like `skip`: its own dense counter, allocated before the
loop scaffold so a `flat_map` in front of it does not restart it, and a keep test
of `position % n == 0` per element. After a `filter` it steps through the
survivors; after a `flat_map`, through the flattened stream. Not a barrier — it
needs nothing ahead of the element in front of it.

### 3. A step of zero or less faults `InvalidSize`, once, before the loop

`chunks` and `windows`' reason (ADR-149 decision 3): a step of zero has no
answer, and a clamp or an empty answer would hide a step the program computed
wrongly. The fused code checks the step once, right after evaluating it and
before the scaffold, through a new `praxis_raise_invalid_size` (the
`RaiseEmptyCollection` shape). So an empty source refuses a zero step too, as
`[].chunks(0)` does. It is the first *fused* stage that can fault; every other
faulting pipeline row is a sink or a barrier.

## Consequences

- One runtime symbol (a raise); no wrapper, no ABI version change.
- collections.md's Range section says how a range strides, with an example and
  the fault; the absences paragraph loses "a `Range` with a step". pipelines.md's
  stage table, the catalog's stages table (and a note that this is the fused
  stage that faults) and design §6.3 follow. The pipeline has 42 rows under 41
  names, 34 of them fused.

**The gates.** `jit::step_by_keeps_every_nth_element_from_the_first`,
`step_by_counts_the_sequence_that_reaches_it` and
`a_step_of_zero_or_less_is_an_invalid_size_before_anything_runs` failed before
this change. `mir::step_by_is_fused_and_its_guard_is_outside_the_loop` is
decision 3's placement — the raise is in no loop region — and
`abi::the_step_refusal_is_a_raise_like_the_empty_collection_one` its manifest
row. `tests/aoc-corpus/adr179_step_by.px` runs AoC 2020 day 3 on the puzzle's
example, where the down-two slope is `rows.step_by(2)`.
