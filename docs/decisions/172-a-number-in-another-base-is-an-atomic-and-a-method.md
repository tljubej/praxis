# ADR-172: A number in another base is two atomics and a method, sharing one digit rule

**Date:** 2026-10-26 · **Status:** accepted

## Context

Binary and hexadecimal fields are common in puzzle input — AoC 2021 days 3 and
16, 2023 day 18 — and nothing in the language read one: no atomic, no method.
A program folded over characters by hand. [Handover 33](../handovers/33-what-the-docs-pass-left.md)
item 21 offered `hex`/`bin` atomics **or** `Text.int_radix(r) -> Option[Int]`.
The user chose **both**, over either alone or neither.

The two answer different questions, and 2023 day 18 is the case that shows it:
`(#70c710)` packs a distance into five hex digits and a direction into the
sixth. An atomic reads as many digits as there are, so it reads the colour whole
and cannot read the pieces; a method on `Text` reads a piece the program has cut
out. A field that *is* one number wants the atomic, because that is where input
arrives and where a mismatch is reported with its position.

## Decision

### 1. One digit rule, in `praxis_input_parser::lexical`

`take_radix_run(bytes, radix, sign)`: an optional `-` where `Sign::Allowed`,
then the base's digits in either case. No `+` and no `0x`/`0b` prefix, as
`int` takes neither. Both halves read through it, for the reason `int()` and
the `int` atomic share `take_int_run` (ADR-136): two answers to "what is a hex
number" would be a defect in one of them.

### 2. `hex` and `bin` atomics, unsigned, typed `Int`

An unsigned run of hexadecimal (either case) or binary digits, after the
horizontal space the numeric atomics skip. **No sign**: a negative number in hex
is not a spelling input uses, and a signed `hex` would read `-ff` where a
template meant a literal `-`. **No prefix**: `0x`, `0b` and `#` are literal text,
written in the template (`` `0x{n:hex}` ``), where the rest of the line's
punctuation already lives. A run past `Int`'s range is a miss, as an `int`'s is,
not a wrap to a negative number — `8000000000000000` is not `Int::MIN`.

§7.4's closed list grows from ten atomics to twelve. No valid program changes
meaning: an atom name resolves only to an atomic, so `hex` and `bin` were
"unknown atomic parser" errors before.

### 3. `Text.int_radix(r) -> Option[Int]`

`int()` in base `r`: the whole trimmed text, an optional `-`, the base's digits,
and `None` for anything else, including a value past `Int`'s range. A base
outside `2..=36` faults `InvalidSize` — below two there are no digits to read,
above 36 no letters to spell them with — and it is checked before reading, so
`"".int_radix(1)` faults rather than answering `None`.

`int_radix` takes the `-` the atomics refuse, because it is `int()`'s twin and
`int()` takes one; the atomics are `uint`'s kin.

## Consequences

- The atomics need no runtime change beyond `AtomicKind::read`, which both the
  runtime and the compiler's ragged-`fill:` check already call, and their type
  is `Int` through `AtomicClass::Int`. The VS Code grammar's capture-type list
  learns both, which `grammar.rs` checks against `AtomicKind::ALL`.
- One wrapper for the method, `AllocatesAndFaults`. No ABI change.
- atoms.md: "ten of them" becomes twelve, the table and the tour gain both, the
  leading-space list gains both, and a new "Numbers in other bases" section shows
  the atomic and the method side by side on 2023 day 18's colour. The grammar
  appendix, text.md and the catalog follow; design §7.4 is amended.

**The gates.** `jit::int_radix_reads_a_whole_trimmed_number_in_its_base`,
`int_radix_outside_two_to_thirty_six_is_an_invalid_size`,
`the_hex_and_bin_atomics_read_their_digits_as_an_int` and
`the_hex_and_bin_atomics_refuse_a_sign_a_prefix_and_an_overflow` failed before
this change. `lexical::a_radix_run_is_the_bases_digits_and_an_allowed_sign` and
`hex_and_bin_read_an_unsigned_run_as_an_int` are decisions 1 and 2 at the
scanner; `parser::every_atomic_the_design_requires_has_a_parser_and_a_type`,
`ast::atomic_round_trips_keywords` and `synthesize::every_atomic_the_design_requires_has_a_type`
grow to twelve; `builtins::int_radix_is_int_with_a_base_and_can_fault` is
decision 3's row. `tests/aoc-corpus/adr172_other_bases.px` runs AoC 2021 day 3
part 1 on the puzzle's example and decodes three of 2023 day 18's instructions
against the puzzle's own table.
