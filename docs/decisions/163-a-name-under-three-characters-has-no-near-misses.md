# ADR-163: A name under three characters has no near misses

**Date:** 2026-10-24 · **Status:** accepted

## Context

[ADR-132](./132-a-code-action-is-a-diagnostics-machine-applicable-suggestion.md)
put one threshold behind every "did you mean": an edit distance within
`max(1, len / 3)`, rustc's rule. The floor of one is what goes wrong. Every
one-character name is one edit from every other one-character name, so
[handover 33](../handovers/33-what-the-docs-pass-left.md) item 7 found

```praxis
var g = 1
out(h)
```

answered with ``help: did you mean `e`?`` — the prelude's Euler's number — and a
quick fix that rewrites `h` to it. A two-character name is one edit from every
two-letter name that keeps one of its letters in place, and from every one- or
three-letter name it differs from by a single letter. The book's own `let-is-gone`
example offered `e` for `x`, twice. That is the suggestion ADR-132 itself says
must not exist: one that fires so eagerly the user stops reading the list.

## Decision

The budget is `len / 3`, with no floor. A name shorter than three characters gets
a budget of zero, and since an exact match is never a suggestion, it gets no
suggestion at all. `praxis_source::suggest::nearest` returns early on a zero
budget, so the rule is stated where it is decided rather than falling out of the
arithmetic.

Everything from three characters up is unchanged. In particular `let` is still
one edit from `Set`, which is why `N009` answers `let` before the search runs;
that special case stays exactly as it was.

## Consequences

- The four passes that suggest — names, methods, atomic parsers and parser
  constructors — all change together, because they share `nearest`. No book
  example lost a suggestion it should have had; `let-is-gone.err` lost the two
  that offered `e`.
- A two-letter misspelling of a three-letter catalog name (`it` for `int`) no
  longer earns a fix. That is the price of the rule, and it is the right side to
  err on: a short name is cheap to retype, and an offered rewrite that is wrong
  costs the reader's trust in every other one.
- Gate: `suggest::tests::a_name_shorter_than_three_characters_suggests_nothing`.
