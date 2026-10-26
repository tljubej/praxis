# ADR-175: A by-key minimum or maximum is a fused sink, and it keeps the first of a tie

**Date:** 2026-10-26 · **Status:** accepted

## Context

`sorted_by_key` takes a key closure, but the one-element question had only
`min_by` and `max_by`, which take a `(T, T) -> Bool` "less-than" comparator —
easy to write backwards, and twice the closure for the common case of comparing
one field. [Handover 33](../handovers/33-what-the-docs-pass-left.md) item 24
asked for `min_by_key(f)` and `max_by_key(f)`. The user chose the first-wins tie
rule for both, over Rust's (where `max_by_key` keeps the last), or nothing.

## Decision

### 1. Two rows, `(T) -> K` with `K` orderable, answering `T`

`min_by_key` and `max_by_key` on the generic pipeline receiver, taking exactly
the closure `sorted_by_key` takes — the same `TypePattern`, so the same `Y006`
for an unorderable key — and answering the element, not the key. The element
need not be orderable: that is the reason to extract a key.

### 2. A tie keeps the first, for both

Strictly better replaces; equal does not. That is today's `min_by` and `max_by`
(both seed from the first element and replace only when the comparator says
strictly better), so the four agree, and a reader who learns the rule once has
learned it for all of them. Rust's `max_by_key` keeps the *last* of a tie, which
makes it `sorted_by_key(k).last()`; the consistency within this language was
worth more than agreement with that one.

### 3. Fused sinks, not barriers

Each is a `Sink` the MIR recognizer fuses into the chain's loop, like `min_by`:
the key closure runs once per element, the best element and its key are kept in
two `Gc` slots, and the keys are compared through the descriptor
(`Inst::ValueCmp`, which `<` on a `Text` already uses), so any orderable key
works. An empty sequence faults `EmptyCollection` through the same guard
`min_by` uses.

## Consequences

- No wrapper and no ABI change; two intrinsic rows. The catalog's pipeline has
  41 rows under 40 names, 33 of them fused.
- pipelines.md's sink table, the empty-sequence paragraph and the
  `min_by`/`max_by` paragraph gain the two, with an example; the catalog's
  sinks table and its faulting-sinks sentence follow, and design §6.3's list.

**The gates.** `jit::by_key_answers_the_element_and_keeps_the_first_of_a_tie`
(against `min_by`/`max_by` on the same input), `by_key_orders_by_any_orderable_key_over_any_element`,
`by_key_on_nothing_is_an_empty_collection_and_a_key_fault_propagates` and
`by_key_fuses_with_the_chain_in_front_of_it` (the key runs once per surviving
element) failed before this change. `infer_tests::a_by_key_sink_orders_by_the_key_and_asks_nothing_of_the_element`
is decision 1's type half, and the MIR's
`intrinsics_are_all_recognized_so_there_is_no_second_lowering` covers the two
names. `tests/aoc-corpus/adr175_by_key.px` runs AoC 2022 day 1 on the puzzle's
example.
