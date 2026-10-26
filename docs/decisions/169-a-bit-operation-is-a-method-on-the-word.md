# ADR-169: A bit operation is a method on the word, and a shift count is a bit position

**Date:** 2026-10-26 · **Status:** accepted

## Context

The language had no bitwise operations, and the book said so twice: numbers.md
closed its operator table with "there are no bitwise operators", and gave that
as the reason `wrapping_mul` existed. [Handover 33](../handovers/33-what-the-docs-pass-left.md)
item 18 asked for them, because whole puzzle families are written in bits —
AoC 2024 day 17 is a three-bit machine, 2024 day 22 mixes secrets with XOR and
shifts, and 2021 days 3 and 16 read binary fields. Without them a program spells
a mask as a power of two and a test of bit `k` as `(x / 2^k) % 2`, which is wrong
for a negative `x`.

The user chose this shape among four: five `Int` methods; the same plus
`bit_not` and `count_ones`; infix operators; or nothing.

## Decision

### 1. Five methods on `Int`, not operators

`bit_and(Int)`, `bit_or(Int)`, `bit_xor(Int)`, `shl(Int)` and `shr(Int)`, each
`-> Int` and pure, each a runtime wrapper beside `wrapping_mul`.

Methods because operators cost twice and buy a spelling. `&`, `|`, `^`, `<<` and
`>>` would need five precedence rows that every reader of every expression has
to know — C's `x & 1 == 0` is the classic error — and `|` is already the closure
delimiter. A method's call is its own grouping, and the catalog was built to
take rows.

There is no `bit_not`, because `x.bit_xor(-1)` is the complement, and no
`count_ones`, because nothing that asked for these needed it.

### 2. An `Int` is read as its two's-complement word

All five read the 64 bits the value is stored as, so a negative operand has its
high bits set: `(-1).bit_and(255)` is `255`, `5.bit_xor(-1)` is `-6`. The
alternative — a sign and a magnitude, as Python's arbitrary-precision integers
present them — has no 64-bit answer for `(-1).bit_and(x)` that differs from
this one, and would need a second rule for shifts.

### 3. A shift moves bits, and its count is a bit position

`shl(n)` drops the bits that pass bit 63. `shr(n)` copies the sign bit in, so it
is arithmetic: the floor of `x / 2^n`, where `/` truncates — `(-7).shr(1)` is
`-4` and `-7 / 2` is `-3`.

`shl` does **not** check the way `*` does. `1.shl(63)` is the sign-bit mask, a
value a bit program needs, and a checked shift would refuse it as an overflow
of `1 * 2^63`. A shift is a bit operation, and bits that leave the word are not
an arithmetic error.

The count is checked: anything outside `0..=63` faults `IntOverflow`, in both
directions, and for a negative count too. Not masked modulo 64, which is what
the hardware does and what Rust's `wrapping_shl` answers — `1.shl(64)` would be
`1`, hiding a count the program computed wrongly. Not saturated to zero, which
is plausible for `shr` and silent for the same reason. `IntOverflow` is the
kind because a shift past the word is an overflow in Rust's own words ("attempt
to shift left with overflow"), and no new kind means no ABI change.

## Consequences

- Five wrappers built from `int_payload`, `int_ref` and `set_fault`, and no new
  machinery. `RUNTIME_ABI_VERSION` does not move — appending a symbol has never been a bump
  (ADR-059).
- `wrapping_mul`'s doc no longer claims to be the one row a program could not
  write: with shifts, wraparound multiplication is spellable, slowly.
- numbers.md's "no bitwise operators" sentences are rewritten to point at the
  methods, and the operator table is unchanged — there are still no operators.
- The catalog grows by five rows.

**The gates.** `jit::the_bit_combinations_read_the_twos_complement_word`,
`a_shift_drops_bits_left_and_keeps_the_sign_right` and
`a_shift_count_the_word_does_not_have_is_an_overflow` are decisions 2 and 3 end
to end; the first failed before this change, as all three did.
`runtime::abi::a_shift_count_is_a_bit_position_of_the_word` and
`the_bit_wrappers_answer_the_word_and_fault_on_a_count_it_lacks` are the same at
the wrapper. `stdlib::abi::a_bit_combination_cannot_fault_and_a_shift_remainder_or_power_can`
pins the effect split, and `builtins::the_bit_and_power_rows_are_pure_int_by_int`
the rows and the absences. `tests/aoc-corpus/adr169_bits_and_powers.px` runs AoC
2024 day 22's secret step against the puzzle's published sequence.
