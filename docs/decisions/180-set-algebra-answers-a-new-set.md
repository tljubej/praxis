# ADR-180: Set algebra answers a new set, and takes a set

**Date:** 2026-10-26 · **Status:** accepted

## Context

collections.md said "There are no set operations — no union, intersection or
difference. A `filter` over one and `to_set()` on the result is the spelling."
That spelling covers intersection and difference at the cost of a closure and a
conversion, and union not at all without a loop of inserts.
[Handover 33](../handovers/33-what-the-docs-pass-left.md) item 29 asked for the
three, marked as reversing a choice the book states. The user said yes to
reversing it, with three rows on `Set` — over the same on `BitSet` too, an
added `is_subset`, or nothing.

## Decision

### 1. Three rows on `Set[T]`, each answering a new set

`union(Set[T])`, `intersection(Set[T])` and `difference(Set[T])`, each
`-> Set[T]`: the members of either, of both, and of the receiver but not the
argument. All three are **pure**. They answer a new set and change neither
operand, so they chain (`a.intersection(b).intersection(c)`), the crash
debugger's `p` evaluates them, and a program that wants the receiver changed
assigns the answer back.

Pure rather than in-place because every other row that answers a collection is
— `sorted`, `reversed`, `transpose` — and because an in-place `union` would be
the one mutating row whose argument is a whole collection, which is exactly the
row a reader expects to leave its argument alone and then cannot tell which of
the two it changed.

### 2. The argument is a `Set` of the same `T`

Not any iterable. A `Vec` becomes a set with `to_set()`, which is where its
duplicates go and where its element is checked as a key; taking an iterable
would hide both. And the same `T` because a set of `Int`s and a set of `Text`s
have no members in common to report.

Members are compared the way a `Set` always compares them, through the
descriptor's `hash` and `equals`, so a `Text` built at run time meets its equal.

### 3. Not `BitSet`, not `is_subset`, not `symmetric_difference`

The user chose `Set` alone. `a.union(b).difference(a.intersection(b))` spells
the symmetric difference, and `a.difference(b).is_empty()` the subset test.

## Consequences

- Three wrappers, `Allocates`, none faulting, sharing one body
  (`set_algebra`) over a `SetOp` the three `#[no_mangle]` entry points name.
  The body roots both operands across the new set's allocation, because the
  answer's members are the operands' own objects; the call site roots its
  arguments as well, so this is the wrapper not relying on that. No ABI
  change.
- collections.md's "There are no set operations" is replaced by the three and an
  example, and "set algebra" leaves the absences paragraph.
- The catalog grows by three rows.

**The gates.** `jit::set_algebra_answers_either_both_and_only_the_receivers`,
`set_algebra_answers_a_new_set_and_leaves_its_operands_alone` and
`set_algebra_compares_members_by_value` failed before this change;
`set_algebra_keeps_its_members_across_collections` runs fifteen hundred unions
under collection pressure. `runtime::abi::set_ops_are_either_both_and_the_receivers_alone`
is `SetOp::apply` against the definitions, the empty set on each side, and
`builtins::set_algebra_is_three_pure_rows_from_two_sets_to_a_new_one` pins
decisions 1–3 in the catalog. `tests/aoc-corpus/adr180_set_algebra.px` runs AoC
2022 day 3 on the puzzle's example.
