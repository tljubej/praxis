# ADR-173: Membership is a row on each receiver that has members, and a sequence's compares with `==`

**Date:** 2026-10-26 · **Status:** accepted

## Context

collections.md said `Vec.contains` was deliberately absent, and its absence was
the book's own example of a `Y110`: "the [pipeline] stages (`any`, `find`, …)
are where those questions get asked", so membership in a vector was spelled
`v.any(|y| y == x)` everywhere. A `Range` had no methods at all.
[Handover 33](../handovers/33-what-the-docs-pass-left.md) item 22 asked for
`contains(x)` on `Iterable[T]` with `T` equatable, and marked it as reversing a
choice the book states. The user said yes to reversing it, choosing concrete
rows on `Vec`, `Deque` and `Range` over `Vec` and `Deque` alone or nothing.

## Decision

### 1. Concrete rows, not a generic one

`Vec[T].contains(T)`, `Deque[T].contains(T)` and `Range.contains(Int)`, each
`-> Bool`, pure.

The handover's generic `Iterable.contains` cannot exist, and not for a
stylistic reason. `Set`, `Map` and `BitSet` already have a `contains/1`, and the
catalog refuses a concrete row beside a generic one on a receiver it accepts
(ADR-127 decision 1) — because both would match the call site and only
insertion order would pick. Removing those three to make room would change what
`m.contains(k)` means: a `Map`'s pipeline item is a `(K, V)` pair, so a generic
row would ask whether a *pair* is present, where `Map.contains` asks about a
key. So membership is a row per receiver that has members, which is what the
other three already were. The heaps, `Counter` and `Text` get none: nothing
asked for them, and a `Counter`'s `get` already answers a stronger question.

### 2. A sequence compares with `==`, and asks for it

The two sequence rows' parameter is `T` bounded by `CapKind::Eq`, the
capability `==` requires (§5.5). A `Vec` of closures is therefore refused at
`check` with `Y004`, "values of type `(Int) -> Int` cannot be compared with
`==`" — the diagnostic `==` itself gives — rather than resolving and answering
`false` at run time.

The comparison is structural, through the descriptor's `equals` callback, so a
`Text` built at run time is found by its characters and a tuple by its
components. The scan runs from the front and stops at the first match. It is
linear, and the book says so: a vector asked `contains` in a loop is a `Set`
waiting to happen.

### 3. A range compares with its bounds, and agrees with `for`

`Range.contains(x)` is two comparisons, through a `RangeVal::contains` that
reads the same half-open interval `len` and `get` do. So `contains` and a `for`
loop agree about every member by construction, including the one place the
payload is lossy: `..=Int::MAX` saturates its exclusive end and drops
`Int::MAX` from the walk, so `contains` answers `false` for it too. That
saturation predates this decision and is reported as its own finding; making
`contains` disagree with the loop would have been a second defect, not a fix.

> **Amended by ADR-185.** The payload is no longer lossy: `..=Int::MAX` ends
> past every `Int` and holds `Int::MAX`, so `contains` answers `true` for it —
> still because it reads the same interval the loop does.

## Consequences

- Three wrappers, all `Pure`: a `Bool` is an immortal singleton, so none
  allocates, and none can fault. No ABI change.
- collections.md gains "Asking whether a value is there", the `Vec` and `Deque`
  tables gain the row, and "A `Range` has no methods at all" becomes "one
  method". The absence example that used `contains` now uses `insert`, which is
  still absent, and the `Range` one is renamed to say what it shows.
- The method catalog gains a `Range` section and three rows.

**The gates.** `jit::a_sequence_contains_by_structural_equality` and
`a_range_contains_what_it_iterates`, and `infer_tests::contains_asks_for_an_element_equality_can_compare`,
all failed before this change. `range::contains_is_exactly_what_get_walks` is
decision 3 against every range shape, the saturated one included;
`runtime::abi::a_sequence_contains_by_value_not_by_reference` is decision 2 at
the wrapper; `builtins::membership_is_a_concrete_row_on_each_receiver_that_has_members`
pins decision 1, including the absence of a generic row.
`tests/aoc-corpus/adr173_contains.px` runs AoC 2018 day 1 part 2 on the
puzzle's examples.
