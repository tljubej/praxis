# ADR-167: A binding nothing reads is a warning, silenced by naming it

**Date:** 2026-10-26 · **Status:** accepted

## Context

§15.2 of the design document listed "Unused binding warnings, configurable" as
a required first-release feature, and the compiler had none.
[Handover 33](../handovers/33-what-the-docs-pass-left.md) item 12 first
recommended amending the design instead, because the language had no warnings
at all. [ADR-165](./165-a-line-leading-operator-after-a-block-is-legal-and-warned-about.md)
changed that premise: `P003` made the language's first warning, and the
severity, the renderer's summary, `check`'s exit code, `run`'s and the
debugger's gates and the editor path all handle a warning now. What was left
was the item's own question: does an unused binding earn a warning, and how is
it configured? **The user chose to add it, configured by naming only, and to
amend §15.2 to say so.**

## Decision 1: what a binding is, and what reading one means

A **binding** is what [ADR-125](./125-a-binding-is-a-binding-and-the-compiler-decides-its-storage.md) says it
is: a `var`, a function or closure parameter, a `for` variable, or a name a
pattern introduces. A punned record-pattern field (`P { x }`) counts, and so
does an explicit field's sub-pattern (`P { x: q }`). A `fn`, a `struct`, an
`enum` and a variant are declarations, not bindings, and are never warned
about. This is the same line `N010` draws.

A binding is **unused** when nothing reads it. Any expression that names it
reads it: inside a closure, in an interpolation hole, as a receiver, in a `:bp`
condition. Writing *through* it also counts as using it (`v[i] = x`,
`v[i] += x`, `m[k] max= x`, `p.f = x`), because that changes a value the program
can see. Writing the **name** does not: `x = …`, `x += …`, `x min= …`. A
binding whose only references are those writes is *assigned but never read*,
and the message says so.

Name resolution already recorded every reference, assignment targets included,
and marked a written binding `reassigned`. What it did not record was *which*
references were the writes, so a binding with one read and one write looked the
same as one with two writes. It now keeps those reference ranges in
`NameResolution::writes`, carried through `Inference` to `Analysis`. A place
base (`v` in `v[0] = 5`) is not in it.

Each binding is judged by its own symbol, so a shadowed name is two bindings.
There is no reachability analysis, so a read in dead code still reads.

A bare name in a pattern is either a binding or a payload-less variant, and
resolution binds it either way; the scrutinee's type decides, which is
`pattern.rs`'s rule. The check asks the same question of the type inference gave
the name — an enum with a variant of that name — so `None => 0` binds nothing
and is not warned about. A *misspelt* variant (`Wal` for `Wall`) is a binding,
and this warning is now what gives it away.

## Decision 2: naming is the only configuration

There is no flag, no setting and no per-file or per-site switch:

- `_` already discards in every binding position, and discards are not bindings.
- A name that begins with `_` is a binding the program may read and is never
  warned about. It is for a parameter a signature must have, or a value kept
  only so the debugger shows it.
- A record pattern need not name every field, so leaving a field out of
  `P { x }` is the third spelling.

This follows ADR-165's reasoning for `P003`: the warning is cheap to answer
with an edit that also documents the intent, so a switch would only hide
mistakes. It also keeps one program's diagnostics the same on every machine and
in every editor, because nothing outside the source decides them. §15.2's
"configurable" now reads "configured by naming".

## Decision 3: none while the file has an error

A parse error can swallow the very expression that reads a binding, and a
type error can stop inference before a read is recorded. A file with an error
therefore under-counts reads, and the warning would be wrong exactly while the
file is half-edited. `unused_bindings` returns nothing if the parser or the
analysis raised an error. It is one function, called by every front end —
`praxis check` and the editor through the LSP query layer, `praxis run` through
its own pipeline — so the rule and its gate are written once.

## Decision 4: `N011`, with the fix its position takes

The code is `N011`, in the Name block next to `N010`. The message is
`` `x` is never read ``, or `` `x` is assigned but never read ``. The primary
span is the binder.

The fix depends on where the binder stands:

- a `var` or a `fn` parameter is renamed `_x`, which keeps the place readable;
- a name in a pattern (a match arm, a `for`, a closure parameter, a
  destructuring) becomes `_`;
- a punned record-pattern field is removed, with the comma before it, or else
  the one after it. The only field leaves `P {}`.

A binding that is also assigned gets advice instead: "rename it and its
assignments to `_x`, or remove them". A suggestion is one edit, and this rename
would have to touch every assignment. Each replacement covers the binder alone,
as the did-you-mean fix does, so two fixes on one line never overlap. A new
`Diagnostic::with_help` attaches the advice to a finished diagnostic, the same
way `with_suggestion` attaches a fix.

The language server publishes `N011` as a warning tagged
`DiagnosticTag::UNNECESSARY`, so editors grey the binding out, and its fix is
the quick fix ([ADR-132](./132-a-code-action-is-a-diagnostics-machine-applicable-suggestion.md)).

## Consequences

- `praxis check` exits 0 on `N011` alone, and `praxis run` prints it to stderr
  and runs the program, as for every warning.
- Book examples that bound a value only to ignore it now spell that `_`:
  `control-flow/descending-range` and `range-is-a-value`,
  `grid-graphs/around-and-counts`, `negative-weight` and `weighted`,
  `pipelines/sources`, `scalars/precedence`. `input-b/s-choice` leaves the
  field it never read out of its record pattern.
- `records-enums/match-bare-name-binds` became a `.trace` showing the `N011` its
  misspelt variant draws, and pattern-matching.md now names that warning as the
  tell.
- The debugger examples whose `.session` or `.fault` reports include warnings
  were blessed: `debugger-b/expr-limits`, `expr-purity`, `expr-values`,
  `nonint-cap`, `nonint-panic`; and `types-a/ask-the-compiler` and
  `row-result-types`. The diff is the warning lines only.
- A few `.out` examples still warn on purpose: `program-and-bindings/shadowing`
  (the shadowed first `a`), `control-flow/capture-by-value-or-cell` (the second
  `base`, which the closure never sees, is the point) and
  `types-b/destructured` (an inlay hint on an `n` that is never read). Each
  warning is true and the chapters show stdout, which is all a `.out` compares.
- bindings.md has a section on the rule, quoting the new
  `program-and-bindings/unused-binding`. diagnostics.md, editors.md and the
  extension README say there are two warnings.
