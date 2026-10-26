# ADR-176: A match arm may carry a guard, and a guarded arm covers nothing

**Date:** 2026-10-26 · **Status:** accepted

## Context

`match` had no guards: `A if n > 3 => …` was one `P001`, "`match` has no guards;
test the condition in the arm body", and pattern-matching.md told a reader to
put the condition in the arm body or match on the condition. Item 9 of
[handover 33](../handovers/33-what-the-docs-pass-left.md) had already reduced the
refusal to one report and a `MATCH_GUARD` node; item 25 asked for guards
themselves, noting that a guarded arm must not count for coverage. The user said
yes, over keeping the refusal.

## Decision

### 1. `pattern if condition => body`

The `if` and its condition are a `MATCH_GUARD` between the pattern and the `=>`,
holding one expression, parsed as an `if`'s condition is — record literals off,
so a `{` is a block (`if { n += 1\n n > 3 }`) and never the head of a record that
would swallow the `=>`. A missing condition is one report at the `=>`.

The condition is a `Bool` (`Y001` otherwise, as an `if`'s), resolved in the arm's
own scope: it reads the pattern's bindings, and a binding it reads is *read*, so
`N011` does not call it unused. The next arm cannot see them.

### 2. Tried after the pattern, and false goes to the next arm

MIR evaluates the guard on the pattern's success path, after the bindings are
installed, and branches to the body or to the next arm's test — the same block a
failed pattern goes to. So a guard runs only when its pattern matched, at most
once per value, and the next arm tests the value afresh.

### 3. A guarded arm covers nothing

What a guarded arm claims depends on a condition the coverage check cannot
evaluate, so it never joins ADR-055's matrix: it satisfies no exhaustiveness and
makes no later arm unreachable. `match n { x if x > 0 => …, x if x <= 0 => … }`
is therefore `Y120` — the guards happen to say everything, and the check cannot
know that; dropping the last guard (`_ => …`) says the same thing visibly. A
guarded arm is still an arm: it is checked for reachability against the
unguarded arms before it, so one after a `_` is `Y121`.

This is the usual rule (Rust's and ML's) and the only sound one: counting a
guarded arm as covering would accept a match that falls off its end at run time.

### 4. The guard is code the debugger runs

`p` walks a `match`'s guards as it walks its bodies, so a guard that would mutate
is refused like any other impure call.

## Consequences

- `TypedMatchArm` gains `guard: Option<TypedExpr>`, and the typed tree's child
  walk yields it before the body, which is how capture analysis, monomorphization
  and every other walk see it without a change of their own.
- `MatchArm::is_unreadable` no longer counts a guard; a spaced `- 1` and an
  interpolated literal are still unreadable.
- pattern-matching.md's "There are no guards" becomes a "Guards" section with an
  example and the coverage rule shown as a `Y120`; the grammar appendix's `arm`
  rule and design §4.6 follow.

**The gates.** `parse::a_match_guard_is_the_arms_condition_and_the_match_parses`
(replacing item 9's refusal test), `infer_tests::a_match_guard_is_a_bool_that_sees_the_patterns_bindings`,
`coverage_tests::a_guarded_arm_covers_nothing_and_can_itself_be_unreachable`,
`jit::a_false_guard_falls_through_to_the_next_arm` and
`a_guard_sees_the_payload_and_runs_only_after_its_pattern_matches` failed before
this change; `check::a_match_guard_checks_as_the_arms_condition` is the CLI half
and `purity::rejects_an_impure_call_in_a_match_guard` decision 4.
`tests/aoc-corpus/adr176_match_guards.px` runs AoC 2020 day 2 on the puzzle's
example with the policies written as guarded arms.
