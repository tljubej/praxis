# ADR-165: A line-leading operator after a block is legal and warned about, and the compiler has warnings

**Date:** 2026-10-25 · **Status:** accepted

## Context

A newline ends a statement only where the expression before it could not go on
([ADR-049](./049-the-wildcard-binds-nothing-and-a-newline-ends-a-statement.md)), and a binary operator can
always go on. So:

```praxis
fn f(n) {
    if n > 0 { 1 } else { 2 }
    -1
}
out(f(5))
```

prints `0`: the parser reads `(if n > 0 { 1 } else { 2 }) - 1`. The author meant
two statements and `-1`. When the block is a `for` or `while`, `Unit - Int` is a
type error and the trap is caught; after an `if`/`else`, a `match` or a `loop`
with a value, nothing caught it. control-flow.md documented it and recommended
writing `0 - 1`. [Handover 33](../handovers/33-what-the-docs-pass-left.md) item
10 put four options to the user: a narrower statement rule, a wider one, a
refusal, or leaving it. **The user's answer was none of those: keep the program
legal, and warn.**

That makes it the language's first warning. `Severity::Warning` existed in
`praxis-source`, the CLI's renderer already tallied warnings and the language
server already mapped the severity, but nothing emitted one, and the book said
so as a property: "the compiler emits no warnings", "an underline in your
editor is never advisory".

## Decision 1: `P003`, a warning, decided where continuation is decided

The parser's infix loop is where an operator on a new line is folded into the
expression above it, so that is where the warning is raised: when the operator
is the first token on its line **and** the expression to its left ends in a
block-like expression — `if`, `match`, `loop`, `while`, `for`, or a bare
`{ … }`. "Ends in" follows the right spine of binary, range and unary
expressions, so `1 + if c { 1 } else { 2 }` ends in its `if`; it stops at
anything that closes over the block — a parenthesis, a call, a method call, a
record literal — because those already say what they mean. Every binary operator
counts: a line-leading `+`, `*`, `==`, `&&` or `..` after a block is the same
mistake as `-`.

The code is `P003`, in the Parse block, because the parser raises it. The
message names the operator and the construct:

```text
warning[P003]: this `-` continues the `if` above it, so the two lines are one expression
```

The parse is unchanged — the warning says what the program means; it does not
change it.

## Decision 2: two fixes, one per reading

- **End the statement above with `;`**, so the operator's line starts one of its
  own. `if … { 2 };` then `-1` answers `-1`.
- **Join the two lines**, which keeps the one expression and says so:
  `if … { 2 } -1`. Offered only when nothing but whitespace stands between the
  `}` and the operator, since a comment there would be deleted by the join.

Each replacement is the edited line, so the `help:` text shows what the code
becomes, and each is a quick fix in the editor
([ADR-132](./132-a-code-action-is-a-diagnostics-machine-applicable-suggestion.md)).
Either one silences the warning, which is the only way to silence it: there is
no per-site or per-file switch, because the warning is cheap to answer with a
fix that also documents the intent.

## Decision 3: a warning stops nothing, at every door

`Diagnostic::is_error` is the one question each gate asks:

- `praxis check` exits 0 on warnings alone and counts them in its summary line
  (`praxis: 1 warning(s)`, or `1 error(s), 1 warning(s)`);
- `praxis run` prints warnings to stderr **before** the program runs and then
  runs it, so its stdout is the program's alone;
- the crash debugger's `reload`/`restart` and `p`/`type`/`heap` compile paths
  refuse on the first *error*. Before this, "the first diagnostic" and "the
  first error" were the same thing and those paths asked for the first — a
  program `run` accepts would have failed to `reload`;
- the language server publishes it with `DiagnosticSeverity::WARNING`.

## Consequences

- The book's statements that the compiler has no warnings are rewritten:
  diagnostics.md (the severity bullet and a `P003` row), editors.md, cli.md's
  exit codes, control-flow.md (the `0 - 1` paragraph now shows the warning,
  backed by `control-flow/operator-after-block`, a `.trace` example), and the
  extension README.
- No program in the book or `tests/aoc-corpus` had the shape: the warning
  appears only where the trap is.
- Handover 33 item 12 assumed the no-warnings rule was load-bearing and
  recommended amending the design to say so. That premise is gone: the
  severity, the rendering, the exit codes and the editor path now exist and are
  tested. Whether unused bindings earn a warning is still item 12's own
  decision.
