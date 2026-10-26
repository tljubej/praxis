# ADR-186: A binding cannot reuse a prelude name, and a call is dispatched on its symbol

**Date:** 2026-10-26 · **Status:** accepted

## Context

```praxis
var abs = |n| n * 2
out(abs(3))
var min = |a, b| a + b
out(min(4, 5))
```

printed `3` and `4`. The program's closures never ran: `abs(3)` was the prelude's
`abs`, `min(4, 5)` the prelude's `min`, and `praxis check` reported nothing.

Name resolution had it right — the call's name resolved to the program's `var`.
The MIR builder did not ask. `TypedExpr::Call` carried the resolved symbol and
the callee's spelling side by side, and the builder tested the spelling against
`praxis_stdlib::numeric_helper` and `graph_helper` (and before them the
collection constructors, `out` and the control builtins) before it looked the
symbol up among the function's locals. So any binding spelled like a prelude
function was called as that function.

The language already had one answer for reusing a prelude name: a top-level
`fn abs(n) { … }` is `N004`, "`abs` is already declared in this scope", because
the prelude is the root scope and a `fn` is declared there. A `var`, declared in
a scope of its own, was accepted, and prelude.md said so: "a `var` of the same
name shadows it". [Handover 34](../handovers/34-what-handover-33-turned-up.md)
item 2 offered the user two honest fixes: honor the shadowing, or refuse it. The
user chose to refuse it.

## Decision

### 1. A binding that reuses a prelude name is `N004`

A `var`, a `fn` or closure parameter, a `for` variable and a name a pattern binds
(a punned record field included) are refused when the name is one the prelude
declares: every row of `praxis_stdlib::PRELUDE` — the output and control
functions, the numeric helpers, `pi` and `e`, the collection constructors,
`Option`, `Some` and `None`, the graph helpers — and every seeded built-in type
name (`Int`, `Text`, …). The two declaration forms now agree: neither a `fn` nor
a binding may reuse a prelude name.

The message is the code's second form, "`{name}` is already declared by the
prelude". The first form's "in this scope" would be false: the prelude is the
root scope, and the binding is usually in one nested inside it.

**The binding is still made.** Resolution reports the error and binds the name
anyway, so the rest of the file resolves to the binding it wrote: one mistake is
one error, not a cascade of type errors about a prelude function nobody meant to
call, and the editor keeps describing the local as the local.

**A bare `None` in a pattern is not a binding.** A bare name in a pattern is
resolved as a binding and becomes a payload-less variant at inference, when the
scrutinee's enum has one of that name. So a pattern name that is a prelude
*variant* is left alone; `None =>` matches `None` as it always did. `var None =
1` is still refused.

Only the prelude's names are reserved. A binding that reuses a name the *file*
declares — a `fn` included — is an ordinary shadow, as before.

### 2. A call is dispatched on its symbol, never its spelling

Refusing the binding closes the hole for the names the prelude has today. It does
not close the class: a binding form the check misses, or a prelude name added
later, would reopen it, because the builder would still ask the prelude's tables
about a spelling. So the call itself now says what it calls.

`TypedExpr::Call`'s `callee: SymbolId` and `callee_name: String` are one field,
`callee: Callee`, decided in HIR lowering from the resolved symbol's kind:

- `Callee::Prelude(name)` — the symbol is the prelude's seeded builtin;
- `Callee::Fn { symbol, name }` — a top-level `fn` (monomorphization rewrites
  `name` to a clone's);
- `Callee::Binding { symbol, name }` — a `var` or parameter holding a closure;
- `Callee::Unresolved { name }` — nothing callable, or a call on an expression.

A call cannot be both a prelude function and a binding, because they are
different variants. The builder lowers `Callee::Prelude` through
`lower_prelude_call`, which holds the old chain — collection constructors, `out`,
`dbg`/`panic`/`assert`, the numeric and graph helpers, `pi` and `e` — and ends in
an internal-error panic, since a prelude function with no lowering is a compiler
bug. Only `Callee::Binding` reaches the indirect call through a local, and only
`Callee::Fn` and `Callee::Unresolved` reach the direct call by name. The crash
debugger's read-only gate, which already dispatched on the symbol's kind, reads
the same field, and no longer needs the symbol table.

## Consequences

- Programs that bound a prelude name stop checking. `e` — Euler's constant,
  `e()` — is the one that bites: it is the natural name for an edge or an entry.
  Six corpus programs, nine book examples, two CLI fixtures and some thirty
  test programs bound `e`, `out`, `min` or `max`, and were renamed. A
  book example whose bindings ran `a` to `h` now skips `e`.
- prelude.md's "They are ordinary bindings" section is now "A binding cannot
  reuse one", with an `N004` example and one showing the renamed binding beside
  the prelude's own `max`. bindings.md's shadowing section says what cannot be
  shadowed, and the diagnostic index lists `N004`'s second form.

**The gates.** `check::a_binding_that_reuses_a_prelude_name_is_refused` (every
binding form, every kind of prelude name, exactly one error per binding, and the
names that are still fine) and
`build::tests::a_call_is_dispatched_on_its_symbol_and_never_on_its_spelling`
(the handover's program and a parameter named `dfs`, lowered despite their
`N004`s, call through the closure and never the runtime helper) both failed
before the change. `infer_tests::a_binding_that_reuses_a_prelude_name_is_a_redeclaration`
pins decision 1 at the resolver — the bare-`None` pattern, two rebinds as two
reports, and the binding still typed as written — and
`infer_tests::shadowing_an_outer_name_is_not_a_redeclaration` keeps the
non-prelude shadows legal.
