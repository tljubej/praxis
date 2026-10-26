# ADR-181: An `Option` has one method, and it is a default

**Date:** 2026-10-26 · **Status:** accepted

## Context

enums.md said "There are no methods on an `Option` — no `unwrap`, no `is_some`,
no `?` operator. A `match` is how you get the value out." The commonest use of
that `match` has one interesting arm: `match m.get(k) { Some(n) => n  None => 0 }`,
a default for a missing count, written over two lines everywhere a `Map` or a
`Text.int()` is read. [Handover 33](../handovers/33-what-the-docs-pass-left.md)
item 30 asked for `Option.unwrap_or(v)`, marked as reversing a choice the book
states. The user said yes to reversing it, and chose `unwrap_or` **only** — over
adding `is_some`/`is_none`, adding a faulting `unwrap` as well, or nothing.

## Decision

### 1. `Option[T].unwrap_or(T) -> T`, and no other row

The value inside a `Some`, or the default for a `None`. The default is the
payload's type, so the answer is a plain `T` that does arithmetic; a mismatched
default is `Y001`. It is an ordinary argument, so it is evaluated whether or not
it is used — there is no lazy form, because there is no laziness anywhere else.

No `unwrap`: extracting a value the program might not have is what `match` is
for, and a faulting `unwrap` would make the fault the easiest spelling. No
`is_some`/`is_none`: a test that throws the payload away is a `match` with a `_`,
and offering it invites `if o.is_some() { … }` followed by a second extraction.
`unwrap_or` is the one case where the absent arm is a value rather than a
different control path. `unwrap`, `is_some`, `is_none` and `map` stay `Y110`.

### 2. The prelude `Option` is the one enum with a row

The catalog had `Option[T]` as a *result* pattern and no enum as a receiver.
`type_to_pattern` now bridges an enum type to `TypePattern::Option` exactly when
its def is `TypeDb::option_def()` — the single canonical def every `Option[T]`
in a program names — and every other enum still bridges to nothing, so a
program's own `enum E { A(Int) }` has no `unwrap_or` however its variants look.
A receiver whose type arrives later (`fn or_zero(o) { o.unwrap_or(0) }`) resolves
through the same bridge when the channel pins it.

### 3. The wrapper reads the tag, not the schema

An `Option` the program builds and one a runtime row builds (`Map.get`,
`Text.int`, `checked_add`) carry different enum schemas and the same tags
(`OPTION_SOME_TAG`, which the codegen and the runtime already share), so the
wrapper reads the tag and answers the payload or the default it was handed. It
allocates nothing and cannot fault.

## Consequences

- One wrapper, `Pure`; no ABI change. LSP completion offers `unwrap_or` on an
  `Option` receiver, because completion reads the same bridge.
- enums.md's "There are no methods on an `Option`" becomes "one method", with an
  example and the reason the others are absent; "An `Option` is not the value"
  names `unwrap_or` as the spelling when a default will do.
- The method catalog gains an `Option[T]` section and one row.

**The gates.** `jit::unwrap_or_answers_the_payload_or_the_default` (program-built
and runtime-built Options alike), `unwrap_or_answers_the_payload_itself` and
`infer_tests::an_option_has_unwrap_or_and_nothing_else` (the type, the
mismatch, the deferred receiver, the program's own enum, the four absences)
failed before this change. `catalog::the_prelude_option_bridges_to_an_option_pattern`
is decision 2, `runtime::abi::unwrap_or_answers_the_payload_or_the_default_it_was_handed`
decision 3, and `builtins::an_option_has_one_row_and_it_is_unwrap_or` decision 1.
`tests/aoc-corpus/adr181_option_unwrap_or.px` runs AoC 2024 day 1 part 2 on the
puzzle's example.
