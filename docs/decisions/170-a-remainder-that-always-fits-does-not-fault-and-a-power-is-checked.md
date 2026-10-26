# ADR-170: A remainder that always fits does not fault, and a power is checked

**Date:** 2026-10-26 · **Status:** accepted

## Context

`%` answers with the dividend's sign — `-3 % 10` is `-3` — which is right for a
quotient and wrong for a position. Wrapping a coordinate onto a board took
`((x % m) + m) % m`, and AoC 2024 day 14's robots wrap that way on every step.
There was also no exponent operator, so `10^k` was a `fold`.
[Handover 33](../handovers/33-what-the-docs-pass-left.md) item 19 asked for both.

The user chose: both rows, faulting; over both plus a `checked_pow`, only the
remainder, or neither.

## Decision

### 1. `rem_euclid(m)` is the remainder in `0..|m|`

Whatever either sign is: `(-7).rem_euclid(3)` is `2`, `7.rem_euclid(-3)` is `1`.
It is Rust's `rem_euclid`, under Rust's name, because the name says which
remainder it is; `mod` and `modulo` mean different things in different
languages.

A zero modulus faults `DivByZero`, exactly as `%` does. **That is its only
fault.** `Int::MIN % -1` faults `IntOverflow`, because `%` is defined beside a
quotient that does not fit; `rem_euclid` answers no quotient, and its answer is
in `0..|m|`, which always fits — so `Int::MIN.rem_euclid(-1)` is `0`. Faulting
there to match `%` would refuse a question that has an answer.

There is no `div_euclid`. Nothing asked for it.

### 2. `pow(e)` is checked like `*`

`2.pow(10)` is `1024`; a power past `Int`'s range faults `IntOverflow`, as the
`*` it abbreviates would. `(-2).pow(63)` is `Int::MIN` and fits. `0.pow(0)` is
`1`, by the usual convention and Rust's.

**A negative exponent faults `NoAnswer`.** `2.pow(-1)` is a half; there is no
`Int` to round it to that the program asked for. `NoAnswer` is "an argument this
algorithm has no answer for", which is exactly this, and `InvalidSize` would name
an extent.

The exponent is the whole `i64`. `i64::checked_pow` takes a `u32`, and
truncating to fit it would make `2.pow(2^32)` answer `1`; the wrapper squares
over the whole range instead, which is at most 63 squarings because any base
other than `-1`, `0` and `1` overflows long before that.

There is no `checked_pow`. A program that wants a miss as a value has
`checked_mul` in a loop; the row would be a second answer to a question `pow`
already answers.

## Consequences

- Two wrappers, both `AllocatesAndFaults`; no ABI change.
- numbers.md gains "A remainder that is never negative" under division, and a
  "Powers and bits" section with ADR-169's methods.
- The catalog grows by two rows.

**The gates.** `jit::a_euclidean_remainder_is_never_negative` and
`a_power_is_checked_and_a_negative_exponent_has_no_answer` failed before this
change and are both decisions end to end, the first carrying the `Int::MIN`
pair and the `%` contrast beside it. `runtime::abi::power_agrees_with_repeated_multiplication`
checks the squaring against a naive reference for every base in `-40..=40`, and
`power_reads_the_whole_exponent_and_refuses_a_negative_one` covers the
exponents a `u32` cannot hold. `a_euclidean_remainder_fits_where_the_quotient_does_not`
is decision 1's exception at the wrapper, with `%` faulting beside it.
