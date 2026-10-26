# ADR-183: The most common counts come first, and a tie goes to the key

**Date:** 2026-10-26 · **Status:** accepted

## Context

The top of a tally was spelled `c.to_vec().sorted_by_key(|p| 0 - p.1).take(n)`:
a conversion, a negated key to get a descending sort, and a cut.
[Handover 33](../handovers/33-what-the-docs-pass-left.md) item 32 asked for
`Counter.most_common(n)`. The user chose that signature over an argumentless
`most_common()` followed by `take(n)`, or nothing.

## Decision

### 1. `most_common(Int) -> Vec[(T, Int)]`

The `n` largest counts as `(key, count)` pairs, largest first, and all of them
when `n` is more than the number of keys. Pure, and a runtime wrapper.

The argument is there because the cut is the question — "the three most common"
— and a `Counter` with a million keys should not build a million pairs to keep
three. It answers pairs, the item a `Counter` already yields to a pipeline, so
`p.0` and `p.1` read the same here as in `for p in c`.

### 2. A tie goes to the key that comes first in the key's own order

Equal counts are ordered by their keys, in exactly the order `keys()` walks —
`container_cmp`, the same order ADR-138 fixed for printing and iteration. The
sort is a stable sort on the count alone over rows already in key order, so the
tie-break is that order and nothing else.

Not insertion order, which is what Python's `Counter.most_common` uses. A
`Counter` here does not remember insertion order — it is a hash table with fixed
keys (ADR-162) — and an answer that depended on when each key was first counted
would differ between two counters holding the same counts. With the key order,
`"bbaacc"` and `"aabbcc"` answer the same three pairs.

### 3. A negative `n` faults `InvalidSize`

As `chunks` and `windows` treat a size of zero or less (ADR-149 decision 3), and
for the same reason: a clamp to zero would answer a plausible `[]` for a size the
program computed wrongly. Zero itself is a size with an answer, `[]`.

## Consequences

- One wrapper, `AllocatesAndFaults`. Its pairs are built with a runtime tuple
  schema whose key slot is **null** — the documented encoding for "the
  compiler's type, not the runtime's" (`TupleSchema`), answered by the key's own
  header — and whose count slot is `Int`. A null slot agrees with any type in
  `same_shape`, so the pairs equal, hash like and print like the tuples the
  compiler builds for the same values. No ABI change.
- collections.md's Counter table gains the row and an example; pipelines.md's
  descending-sort paragraph points at it.
- The catalog grows by one row.

**The gates.** `jit::most_common_answers_the_largest_counts_first_and_breaks_ties_by_key`,
`most_common_does_not_depend_on_the_order_keys_were_counted_in` and
`most_common_of_a_negative_count_is_an_invalid_size` failed before this change;
`a_most_common_pair_is_the_tuple_the_compiler_would_build` pins the schema
consequence through `==`, a `Set` and interpolation.
`runtime::abi::most_common_rows_sort_by_count_and_keep_key_order_for_ties` is
decision 2 at its source, `tuples::the_counted_schema_is_an_unknown_key_and_an_int`
the schema, and `builtins::most_common_answers_key_count_pairs_and_can_fault`
the row. `tests/aoc-corpus/adr183_most_common.px` runs AoC 2016 day 6 on the
puzzle's example, both parts.
