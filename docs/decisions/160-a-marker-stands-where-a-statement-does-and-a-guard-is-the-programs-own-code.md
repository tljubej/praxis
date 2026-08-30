# ADR-160: A marker stands where a statement does, and a guard is the program's own code

**Date:** 2026-08-30 · **Status:** accepted

## Context

[ADR-150](./150-a-marker-is-a-place-in-the-program-and-a-stop-is-not-a-fault.md)
gave the debugger a way in that is not a fault: `:bp` at the end of a statement,
a stop after that statement has run, and the same screens the crash debugger
already had. Two things it cannot say have turned up in use, and both are about
*which* stop you get rather than about what a stop is.

**A marker in a loop stops on every pass.** The tenth pass is the one you are
asking about and the nine before it are nine `continue`s, or a hit count you
watch go by. ADR-150 named this and offered the hit number as the host's
"cheapest way to say the tenth time round the loop" — which is a way to *read*
the pass you are on, not a way to *arrive* at it. The workaround is the one the
marker was built to replace: edit an `if` around the interesting case, put the
marker inside it, and edit both back out.

**A marker has to have a statement to attach to.** The stop is after the
statement it marks, so "before this line" is written by marking the line above —
and where there is no line above, it cannot be written at all. `:bp` at the top
of a function body, on the blank line between two statements, or under an `fn`
was `P001 expected an expression`. Every one of those is a place a reader would
click a gutter.

Both are gaps in the *marker*, not in the stop. Nothing below changes what a stop
is, what it can do, or who serves it.

## Decision

### 1. A marker with nothing to mark is a statement

`parse_stmt` asks for a marker before it dispatches, so a `:bp` at the head of a
statement is a `BREAKPOINT` node standing where a statement stands. The stop is
**at that line** — before the statement under it, which is the half of ADR-150
decision 2 that had no spelling.

The trailing sweep each statement parser ends with is unchanged and still runs
first. It skips trivia, so a `:bp` written under a `var` is already that `var`'s
marker and never reaches this path; what reaches it is the case with nothing
above to attach to. The two spellings therefore agree — the stop is at the same
program point either way — and neither had to learn about the other.

**Not a new `SyntaxKind`.** The node in both positions is `BREAKPOINT`, so a
consumer that knows what a marker means knows it in both places, and *which*
position it is in is answered by where the node sits: `praxis_ast::breakpoint_marker`
finds the one inside a statement, a plain `cast` over a block's child finds the
one beside it. A `BREAKPOINT_STMT` wrapper would be a second kind meaning the
first, and every match on one would have to name both.

The alternative that needs stating is an `EXPR_STMT` with no expression, which
costs no new kind at all. It is rejected because the parser already emits exactly
that shape for malformed input: a marker would then be indistinguishable from a
statement whose expression failed to parse, which is the illegal state made
representable.

### 2. A standalone marker never demotes a tail

`TypedBlock::tail_bp` exists because a block's trailing expression *is* the
block's value, so a stop cannot follow it as a statement (ADR-150 decision 2).
A marker on the line **under** a tail is that case reached from the other side:

```praxis
fn twice(n: Int) -> Int {
  var m = n
  m + m
  :bp
}
```

Read as an ordinary statement it demotes `m + m` to an effect statement and the
function returns `Unit`, which is a marker changing what the program computes —
the one thing ADR-150 built `tail_bp` to prevent. So a standalone marker arriving
while a tail is pending goes into that slot instead, which is also what source
order asks for: the stop is after the tail, and the block still yields it.

`tail_bp` becomes `tail_bps`, a **list**. Two markers can name the one point
after a tail — its own trailing marker and a standalone one on the line below —
and an `Option` would have to drop one of them silently. Inference's
`infer_block_inner` mirrors the same rule, because it and `lower_block` have to
agree about a block's result type and a marker is the one statement that never
changes it.

### 3. `:bp COND` is the marker's condition, and it is the program's code

A marker takes a trailing expression: `var d = dist(p) :bp d > 100` stops only on
the passes where `d > 100`. The condition is compiled **into the program**, at the
point the marker stands, in the scope it stands in.

That is not a preference. A condition the *debugger* evaluated would have to run
generated code over frames the program is still in the middle of, which is
precisely what rules `p EXPR` out at a stop (ADR-150 decision 6) — `Runtime::context`
forbids a second context executing over a live stack. The only place a guard can
run is where the program already is, so the only thing it can be is the program's
own expression. The cost of that is stated rather than hidden: a guard runs on
every pass, and one with side effects is a program that behaves differently with
the marker in it.

**The condition is `Bool`**, joined at the condition's own span, exactly as an
`if`'s is. There is no truthiness in this language, so `:bp n` is `Y001 expected
Bool, found Int` and not a stop on every nonzero pass.

**A bare expression, decided by the line.** `:bp` is followed by a condition only
when one begins on the marker's own line — `Parser::starts_expr`, which is
`break`/`return`'s rule (D8, [ADR-049](./049-the-wildcard-binds-nothing-and-a-newline-ends-a-statement.md)) at a
third position. A newline is what ends a statement, so the statement written
under a marked one is a statement and never the marker's guard, and that is what
lets the condition go unbracketed. `:bp(cond)` would buy nothing the newline does
not already give and would put a paren where the marker's whole claim is that it
is two tokens; `:bp if cond` would spend a keyword saying what the position
already says.

The condition rides **inside** the `BREAKPOINT` node, for the reason the marker
rides inside its statement: one node answers "is there a stop here, and what gates
it?", so no consumer has to pair a marker with an expression sitting beside it.

### 4. A guarded stop is the same bare call under a branch

`Inst::Breakpoint` does not change, and neither does anything ADR-150 decision 5
says about it: no `RootSlots`, no `DebugSlots`, no `CheckFault`, and
`RUNTIME_ABI_VERSION` unmoved. What a condition adds is a `Terminator::Branch` in
front of it and a block for the call to sit alone in, so a pass the guard declines
costs the test and nothing else.

Lowered in MIR rather than desugared in HIR into `if COND { … }`. The desugaring
would put the stop inside a block whose value HIR has to give a type, for a
construct that has none — and the branch is three lines where the desugaring is a
synthesized `TypedExpr::If` with a `TypedBlock` under it.

Whatever the condition itself needs — a fault check after an arithmetic operator,
a root spill around a call, a lifted closure — comes from lowering that code and
not from the marker. `TypedBreakpoint::cond` is therefore in `stmt_exprs`'s list
and in a new `tail_breakpoint_exprs` beside it, for the reason `stmt_exprs`
exists: a block walk that reads `stmts` and `tail` and stops there would skip the
guard's code, and each of the five such walks would have to remember the field by
hand.

## Consequences

**`:bp` is still two tokens and still costs one call.** An unmarked program emits
nothing, an unconditional marker emits what it always did, and the branch is paid
only where a guard was written.

**A guard can fault.** `:bp xs[i] > 0` with `i` past the end raises where it
stands, and the report is a fault at the marker's line — which is honest, because
that is where the program was. Nothing special-cases it.

**Where the two positions disagree, the trailing one wins.** A `:bp` on the line
below a statement is that statement's marker rather than a statement of its own,
because the trailing sweep runs first. The stop is at the same point either way,
so nothing observable turns on it; what does turn on it is the tail case, where
attaching is the answer that keeps the block's value (decision 2).

**`praxis check` still says nothing about a marker**, and the question ADR-150
left open — whether a committed marker deserves a warning — is still open. A
guard makes it slightly sharper, because a marker that never fires is now
possible and silent; it is still not a diagnostic, for the reason it was not one
before.

**The gates.**
`parse::a_marker_with_nothing_to_mark_is_a_statement_of_its_own` is decision 1:
the three positions the trailing sweep cannot reach, the marker as a *child of
the block* rather than of a statement, and `{ :bp` still a block rather than a
record literal.
`parse::a_markers_condition_is_an_expression_on_the_markers_own_line` is decision
3's newline rule from both sides — the condition inside the node, and the next
line's statement still a statement.
`hir_tests::a_standalone_marker_stops_where_it_stands` is decision 1 lowered, and
`a_standalone_marker_after_a_tail_rides_the_tail` is decision 2, including the
two markers on one point that make `tail_bps` a list and the demotion that takes
both down with the tail.
`hir_tests::a_conditional_marker_carries_its_condition` is decision 3, with the
`Y001` a non-`Bool` guard raises.
`build::a_conditional_breakpoint_is_the_bare_call_under_a_branch` is decision 4 as
the shape: the stop still carrying neither slot set, the false arm skipping it,
both arms arriving at the same place, and an unconditional marker adding no
branch at all.
`jit::a_conditional_marker_stops_only_when_its_condition_holds` is decision 3 end
to end — the guard reads the loop variable a generated store wrote, on the pass it
wrote it — and `a_marker_on_its_own_line_stops_where_it_stands` is decision 1's,
where the binding under the marker is still `<none>` because its line had not run.
`run::a_guarded_breakpoint_stops_only_on_the_passes_it_admits` is both through the
real binary: six markers reached, three stops.
`docs/book/examples/debugger-c/bp-guard.px` and `bp-line.px` are the two of them
as running programs.
