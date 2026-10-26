# ADR-185: A range to the last `Int` holds it, and its end is past every `Int`

**Date:** 2026-10-26 · **Status:** accepted

## Context

A `Range` is one value per set of integers (ADR-059): the constructor
normalizes `a..=b` into the half-open `a..b+1`, so `1..=4` and `1..5` are equal,
hash alike and print alike, and nothing downstream remembers which was written.
The payload was two `i64`s, `start` and an exclusive `end`.

`a..=Int::MAX` has no half-open equivalent in that payload: its exclusive end is
`2^63`, one past every `Int`. The constructor saturated it to `Int::MAX`, and
the half-open `[start, Int::MAX)` it then held excluded `Int::MAX` itself. Its
doc comment said the saturation "loses nothing", and the test that covered it,
`an_inclusive_range_to_the_last_int_keeps_that_int`, asserted the loss under a
name that claimed the opposite. So `for i in (top - 2)..=top` walked two values
of the three asked for, `count()` answered `2`, and `Range.contains(top)` —
which reads the same interval on purpose (ADR-173), so that it and a `for` loop
cannot disagree — answered `false`. Every one of the three was consistent with
the others and wrong. [Handover 34](../handovers/34-what-handover-33-turned-up.md)
item 1 reported it.

## Decision

### 1. The exclusive end is an `Int` or "past every `Int`", and nothing else

The payload's end is a two-case type, `End::Before(i64)` and `End::PastMax`,
rather than a wider integer. Every exclusive end a range can have is an `Int`
or `2^63`, and those are exactly the values the type holds: an `i128` end would
also hold `2^64`, `-2^100` and every other end no range has, kept out only by
the constructor. With the two cases the invariant left to the constructor is
the one ADR-059 already had, `end >= start`, and `PastMax` is above every
`start`, so a range that reaches `Int::MAX` is never empty.

`a..=b` builds `Before(b + 1)` when that addition fits and `PastMax` when it
does not, which is exactly when `b` is `Int::MAX`. A half-open `a..b` builds
`Before(b)` — never `PastMax`, because `..` excludes `b` and `b` is an `Int`.
So `(top - 2)..top` and `(top - 2)..=top` are two values, differing by the one
member they should.

### 2. Still one representation per set of members

A non-empty set of integers has one `(start, end)`: `Before` can only hold an
end that is an `Int`, and `PastMax` only the one that is not. The derived order
puts every `Before` below `PastMax`, which is the order of the ends they stand
for, so `range_compare`'s start-then-end order still agrees with equality, and
`range_equals` and `range_hash` read the same two fields. The empty ranges keep
ADR-059's rule — empty at their `start` — unchanged.

### 3. A count with no `Int` faults; membership never needs one

`len` is computed in `i128` from the end each case stands for, so it is exact
for every range, `Int::MIN..=Int::MAX`'s `2^64` included. `praxis_range_len`,
which a `for`, `count()` and every fused pipeline read, already faults with
`IntOverflow` when the count has no `Int`, and that now covers `0..=Int::MAX`
(`2^63` members, one more than `Int::MAX`) as it covered `Int::MIN..Int::MAX`.
It answers or faults; it never wraps. `contains` is two comparisons against the
bounds and needs no count, so `(0..=Int::MAX).contains(Int::MAX)` answers
`true`.

### 4. It prints the way it is written

A range prints in its half-open form, which is why `1..=4` prints as `1..5`.
A range whose end is past every `Int` has no half-open form that is a program —
`9223372036854775808` is not an `Int` literal — so it prints with `..=` and
`Int::MAX`: `(top - 2)..=top` prints as `9223372036854775805..=9223372036854775807`.
Every printed range is still one a program can write, and still one per value.

## Consequences

- `RangeVal`'s end is `range::End`. The payload grows from 16 to 24 bytes; no
  generated code reads it inline (the walk, `count()` and `contains` all call
  the runtime), so the ABI does not change.
- `for`, every pipeline over a range, `count()` and `contains` agree about
  `Int::MAX`, because they all read `len`, `get` and `contains`, and those three
  read the one end.
- collections.md's `Range` section says what `..=Int::MAX` holds and prints,
  with an example.

**The gates.** `jit::an_inclusive_range_to_the_last_int_walks_counts_and_contains_that_int`
and `range::an_inclusive_range_to_the_last_int_keeps_that_int` failed before this
change: the walk ran twice, `count()` answered `2`, `contains` answered `false`,
and the range printed as its half-open spelling.
`jit::a_range_to_the_last_int_with_no_countable_length_faults_rather_than_wrapping`
pins decision 3; `range::contains_is_exactly_what_get_walks` sweeps every range
shape, the ones that reach `Int::MAX` included;
`range::one_set_of_members_has_one_representation` and
`range::range_compare_is_start_then_end_and_agrees_with_equality` pin decision 2;
`range::a_range_past_every_int_prints_as_it_is_written` pins decision 4.
