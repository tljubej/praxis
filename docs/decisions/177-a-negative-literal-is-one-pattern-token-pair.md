# ADR-177: A negative integer literal is a pattern, written with the `-` against the number

**Date:** 2026-10-26 · **Status:** accepted

## Context

pattern-matching.md said there is "no negative literal — `-1` in pattern
position is one `P001`, *a pattern has no operators*". A direction delta, a
floor below zero or a sentinel of `-1` had to be bound and compared with `==` in
the arm body, which loses the coverage check for exactly the values a puzzle
cares about. [Handover 33](../handovers/33-what-the-docs-pass-left.md) item 26
asked for negative literal patterns, noting that it absorbs item 9's refusal and
must decide what `- 1` with a space means. The user chose: adjacent only, `- 1`
one `P001` with a fix — over accepting the space too, or declining.

## Decision

### 1. `-` written against an integer literal is one literal pattern

`-1` is a `PATTERN` holding the `-` and the `IntLit` as direct children;
`Pattern::kind` reads it as `Literal`, `Pattern::is_negated` says it is negative,
and the pattern builder negates the literal's value. **A pattern still has no
operators**: the `-` is part of how one value is spelled, as the quotes are part
of `'#'`, and that is what the adjacency rule keeps true.

The magnitude is read as an expression's literal is, so `-9223372036854775808`
is `Y013` in a pattern exactly as `-9223372036854775808` is in an expression —
the language does not grow a spelling of `Int::MIN` in one place and not the
other. The negation of a value that fits cannot overflow.

### 2. `- 1` with a space is one `P001`, and its fix is `-1`

"a negative literal pattern is written `-1`, with no space", over both tokens,
with the adjacent spelling as its suggestion. The pair is consumed into a
`PARSE_ERROR` as item 9 consumed `-1`, so the arm's `=>` and body still parse and
the pattern is `PatternKind::Error`, which coverage does not count. A spaced form
is refused rather than read because a pattern that reads as an operator applied
to a literal is the shape the rule exists to keep out; `min=` is contextual and
adjacent for the same reason.

### 3. One more `Int` constructor to coverage

A negative literal is a value like any other to ADR-055's usefulness check, so
`-1` and `1` are two arms and a second `-1` is `Y121`. Nothing in the
exhaustiveness code changed: it already saw `Lit::Int` values, and now some are
negative.

## Consequences

- Inference reads a literal pattern's **literal token**, not its first token: a
  negative pattern's first token is the `-`, and reading it would have left the
  pattern unconstrained, so `match s { -1 => … }` over a `Text` would have type
  checked. That was the one place a token-position assumption had to go.
- pattern-matching.md's "no negative literal" becomes the rule with two examples
  (the arms, and the spaced form's `P001` and fix); the grammar appendix and the
  diagnostic index follow.
- The arm-body rule item 9 added — a body ends at a line-leading `- IntLit =>` —
  is unchanged and now ends a body at a real arm.

**The gates.** `parse::a_negative_literal_pattern_parses_and_a_spaced_one_is_one_report`
(replacing item 9's refusal test), `jit::a_negative_literal_pattern_tests_its_value`
and `infer_tests::a_negative_literal_pattern_is_an_int_constructor` (the type,
`Y013`, `Y121`) failed before this change; `ast_tests::a_negative_literal_pattern_is_a_negated_literal`
pins decision 1 at the tree, and `check::an_unsupported_pattern_is_one_diagnostic`
now runs the spaced form. `tests/aoc-corpus/adr177_negative_literal_patterns.px`
runs AoC 2015 day 1 part 2 on the puzzle's examples.
