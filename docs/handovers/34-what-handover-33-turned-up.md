# What closing handover 33 turned up: two silent wrong answers, two noisy diagnostics, and three things in the tooling

**Date:** 2026-10-26
**Status:** **closed — all seven items are fixed**, each with a **Fixed** line
below it. The user decided both **Ask first** items: item 2 is refused (a binding
that reuses a prelude name is `N004`, ADR-186), and item 4 is a record type
writable in an annotation (ADR-187). Items 1, 2 and 4 are ADR-185 to ADR-187.
**Build:** every reproduction below was run against `target/debug/praxis` built
from `6638ec8`, the commit that closed
[handover 33](./33-what-the-docs-pass-left.md). Run them against the current
binary and you get the current answer.

Working through handover 33 — its nine defects, four decisions, four debugger
items, six gates and sixteen language additions — left a short list of things
that were found and deliberately not fixed, because each was outside the item at
hand. Some were noticed by the sessions that did Parts A, C and E, and the rest
while Part D was being built. This handover collects all of them, so none of
them lives only in a session transcript or a notes file.

The items are ordered by what each costs a user: silent wrong answers first,
then diagnostics that bury the one line that matters, then tooling.

| # | What | Severity | Ask first? |
|---|---|---|---|
| 1 | `..=Int::MAX` drops `Int::MAX` — from the walk, `count()` and `contains` | **medium — silent wrong answer** | no |
| 2 | a local closure named like a numeric prelude helper calls the helper | **medium — silent wrong answer** | **yes** |
| 3 | the JIT test harness runs programs that have errors | medium — a test can pass or fail for the wrong reason | no |
| 4 | a record type in a parameter annotation is a cascade of ~26–88 errors | low | **yes** |
| 5 | a malformed call in a template capture is underlined by one character | low | no |
| 6 | catalog doc strings carry ADR and design-decision tags into editor hover | low | no |
| 7 | `benchmarks/ab.py`'s quiescence gate voids sweeps on Linux | low — tooling | no |

## How to work this handover

The rules are handover 33's, restated so this document stands alone:

- **One commit per item.** The title states the finding as a sentence and the
  body is long-form. End every message with the `Co-Authored-By` line.
- **A gate test that fails on the tree before the change**, and say in the
  commit that it did. Then test the way `AGENTS.md` asks — every feature
  extensively, unit and integration — and make illegal states unrepresentable.
- **An ADR for anything that is a decision**, which is at least items 1, 2 and
  4. The next free number is **185**. Add each one to
  `docs/decisions/README.md`.
- **A book change where a reader sees the difference**, with the example quoted
  by its chapter. Bless only the examples you mean to change, and read every
  diff.
- **A Fixed line on the item here**, in handover 33's style (what changed, the
  gates by name), and keep the Status line current.
- **ci by hand**, because `just` is not installed. Run these in order:
  `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace --no-fail-fast` (in the background),
  `cargo build -p praxis-cli`, and
  `PRAXIS=$PWD/target/debug/praxis ./docs/book/examples/verify.sh` (452 ok at
  `6638ec8`). If the example count changes, also run
  `python3 www/tools/capture.py --stats-only --praxis target/debug/praxis`.
- Push nothing. Put scratch files outside `docs/book/examples/`, because
  `verify.sh` walks every `.px` under it.

---

## 1. `..=Int::MAX` drops `Int::MAX`

```praxis,fragment
var top = 9223372036854775807
for i in (top - 2)..=top { out(i) }
out(((top - 2)..=top).count())
out(((top - 2)..=top).contains(top))
```

```text,fragment
9223372036854775805
9223372036854775806
2
false
```

Three values were asked for, and two came back.

**Where.** `RangeVal::new_inclusive` in `crates/praxis-runtime/src/range.rs`
normalizes `a..=b` to the half-open `a..b+1`. When `b + 1` overflows, it
saturates the exclusive end to `i64::MAX`, and the half-open payload
`[start, i64::MAX)` then excludes `i64::MAX` itself. The test that covers it,
`an_inclusive_range_to_the_last_int_keeps_that_int`, asserts the loss ("the last
element is unreachable by index") under a name and doc comment that claim the
opposite. `Range.contains` (ADR-173) reads the same interval on purpose, so that
it and a `for` loop cannot disagree. It answers `false` here, which is consistent
with the walk and wrong.

**Proposed fix.** Make the payload able to hold the interval — an `i128`
exclusive end, or an explicit "to the top" case — without giving one set of
values two representations: `1..=4` and `1..5` are one value (ADR-059), and they
must stay equal, hash alike and print alike. Then `len`, `get`, `contains`,
`range_format`, `range_equals`, `range_hash` and `range_compare` all follow.
`range::tests::contains_is_exactly_what_get_walks` already sweeps the saturated
case and will keep `contains` honest. Also check `0..=Int::MAX`: it has
2⁶³ members, so `count()` and anything that materializes the range must answer
or fault, never wrap.

**Done means.** The three answers above are `…805`, `…806`, `…807`, then `3`, then
`true`, and an ADR records the representation chosen.

**Fixed** ([ADR-185](../decisions/185-a-range-to-the-last-int-holds-it.md)), with
the explicit case. `RangeVal`'s exclusive end is now `range::End`, either
`Before(i64)` or `PastMax`: exactly the ends a range can have, where an `i128`
would also have held `2^64` and every other end no range has. `..=b` builds
`Before(b + 1)` when that fits and `PastMax` only at `Int::MAX`, and `..` never
builds `PastMax`, so `(top - 2)..=top` and `(top - 2)..top` are two values and
every non-empty set of members still has one `(start, end)`. `len`, `get` and
`contains` read the end as the integer it stands for; `range_equals`,
`range_hash` and `range_compare` read the same two fields, and `End`'s derived
order puts `PastMax` above every `Before`. A range past every `Int` prints as
`start..=9223372036854775807`, the one way a program writes it. `0..=Int::MAX`
holds `2^63` members, so walking it faults `IntOverflow` at the first count, as
`Int::MIN..Int::MAX` always did, and its `contains` still answers. The program
above now prints `…805`, `…806`, `…807`, `3`, `true`. Gates:
`jit::an_inclusive_range_to_the_last_int_walks_counts_and_contains_that_int`
(the walk ran twice, and nothing else could pass after it) and
`range::an_inclusive_range_to_the_last_int_keeps_that_int` (`len` was `2`), both
failing before the change; `jit::a_range_to_the_last_int_with_no_countable_length_faults_rather_than_wrapping`
(walked without faulting before), and in `range`,
`only_an_inclusive_range_to_the_last_int_ends_past_every_int`,
`one_set_of_members_has_one_representation`,
`a_range_past_every_int_prints_as_it_is_written`, and the existing
`contains_is_exactly_what_get_walks` and
`range_compare_is_start_then_end_and_agrees_with_equality` over the new shapes.
ADR-059's saturation paragraph and ADR-173 decision 3 carry a note pointing
here. collections.md's `Range` section gains the new example
`collections/range-to-the-last-int.px`.

## 2. A local closure named like a numeric prelude helper calls the helper — **Ask first**

```praxis,fragment
var abs = |n| n * 2
out(abs(3))
var min = |a, b| a + b
out(min(4, 5))
```

```text,fragment
3
4
```

The program's closures never run: `abs(3)` is the prelude's `abs`, and
`min(4, 5)` is the prelude's `min`. `praxis check` reports nothing.

**Where.** The `Call` arm of `lower_expr_gc` in `crates/praxis-mir/src/build.rs`
dispatches by *name*: `praxis_stdlib::numeric_helper(callee_name)` (and, just
below it, `graph_helper`) is tested before the callee is looked up as a local.
Name resolution knows the call refers to the program's `var`; MIR does not ask
it.

**The decision.** A top-level `fn abs(n) { … }` is refused with `N004 \`abs\` is
already declared in this scope`, so the language already has an answer for one
way of reusing a prelude name. A `var` is accepted. There are two honest fixes,
and they differ in what the language says:

1. **Honor the shadowing.** A local binding shadows a prelude name, as locals
   shadow outer names everywhere else. The fix is in MIR: dispatch on what
   resolution resolved (the symbol), never on the spelling.
2. **Refuse it.** A `var` that reuses a prelude name is `N004`, like a `fn`.
   That makes the two declaration forms agree, but it also forbids a common name
   like `min` for a local.

Either way, MIR must dispatch on the resolved symbol, so that this class of bug
cannot recur for some other name.

**Fixed** ([ADR-186](../decisions/186-a-binding-cannot-reuse-a-prelude-name.md)),
as the user decided: option 2, refuse it. Resolution's new `bind_local` is the
one funnel for a `var`, a `fn` or closure parameter, a `for` variable and a name
a pattern binds (a punned record field included), and it reports `N004`,
"`{name}` is already declared by the prelude", for any name the prelude seeds —
its functions, constants, collection constructors, `Option`, `Some`, `None` and
the built-in type names — and binds the name anyway, so the rest of the file
resolves as written and one mistake is one error. A bare `None` in a pattern
names the variant and is left alone; a shadow of the file's own declarations is
unchanged. And MIR now dispatches on the symbol: `TypedExpr::Call`'s
`callee`/`callee_name` pair is one `Callee` enum decided from the symbol's kind —
`Prelude(name)`, `Fn { symbol, name }`, `Binding { symbol, name }`,
`Unresolved { name }` — so a call cannot be both a prelude function and a
binding. The prelude chain moved into `lower_prelude_call`, reached only for
`Callee::Prelude`; mono rewrites only `Callee::Fn`; the debugger's purity gate
reads the same field and no longer needs the symbol table. Gates, both failing
before: `check::a_binding_that_reuses_a_prelude_name_is_refused` (every binding
form and kind of prelude name, one error each; `abss`, `_abs`, a shadowed own
`fn` and `None =>` still clean; a top-level `fn abs` keeps its old message) and
`build::tests::a_call_is_dispatched_on_its_symbol_and_never_on_its_spelling`
(this item's program and a `dfs` parameter, lowered past their `N004`s, call
the closures and never `praxis_int_abs`/`min`/the `dfs` walk). Also
`infer_tests::a_binding_that_reuses_a_prelude_name_is_a_redeclaration` at the
resolver, and `shadowing_an_outer_name_is_not_a_redeclaration` rewritten for the
shadows that stay legal. The name that bites is `e`: six corpus programs, nine
book examples, two CLI fixtures and some thirty test programs bound `e`, `out`,
`min` or `max` and were renamed (`edge`, `entry`, `exponent`; a lettered `a`…`h`
run now skips `e`). prelude.md's "They are ordinary bindings" is now "A binding
cannot reuse one", with `stdlib/prelude-names-are-taken.px` (the `N004`) and
`stdlib/prelude-names-stay-the-preludes.px` replacing `prelude-shadowing.px`;
bindings.md, errors.md and the `N004` index row say the same.

## 3. The JIT test harness runs programs that have errors

`compile` in `crates/praxis-codegen-cranelift/tests/jit.rs` asserts that
**lowering** produced no diagnostics, but never looks at the parse diagnostics
or at `analyze_root`'s. A program with a name or type error is therefore
compiled and run, and the test then reports whatever the lowered remains of it
compute. Handover 33 met this directly: a test that declared `fn sign(n: Int)`
collided with the prelude's `sign` (`N004`), and the test failed with an
unrelated wrong number instead of naming the collision. The same gap means a
test could *pass* on a program the compiler rejects.

**Proposed fix.** In `compile`, assert that the parse diagnostics and the
analysis diagnostics hold no `Severity::Error` (warnings such as `N011` and
`P003` are legitimate in a test program), and print them when they do. Then run
the whole `jit` suite and fix any test that was silently compiling an erroneous
program: each one is a test that was not testing what it said. The gate is a
`#[should_panic]` (or `catch_unwind`) test showing that `compile` refuses a
program with an `N001`.

**Fixed**, as proposed. `compile` passes the parse diagnostics and then the
analysis diagnostics to a new `refuse_errors`, which panics with every
`Diagnostic::is_error` one rendered by `render_one` — `error[N004]: …` with its
snippet — and lets warnings through, as `praxis run` does. Thirteen `jit` tests
had been compiling a program the compiler rejects. Seven were missing a
statement separator on a one-line body (`loop { if i >= 5 { break } i = i + 1 }`
is `P002`, and the parser's recovery happened to keep the meaning);
`char_type_annotation_is_accepted` declared `-> Char` over a body that answers
`Unit`, and now answers a `Char` and runs; `closure_returned_and_called`
declared `-> Int` for a function that answers a closure, now `-> (Int) -> Int`;
`text_get_out_of_bounds_faults` and `adv_fused_find_predicate_fault_propagates`
declared `-> Int` for a `Char` and an `Option[Int]`;
`adv_recursive_function_with_captured_var` answered a closure's `Unit` where an
`Int` was declared; and `a_for_over_a_text_yields_its_characters` counted a
`Text` and a `Vec[Int]` with one unannotated parameter, which ADR-062 makes
monomorphic in its element (`Y001`) — the `Vec` now holds `Char`s, which is the
Text-clone-and-Vec-clone case the test describes. Every one still asserts the
answer it did. The same hole was in two `adversarial_audit.rs` helpers
(`runtime_symbols_emitted_for`, `comparison_shapes_for`) and three `mono.rs` test
helpers; they refuse errors the same way, and nothing they ran had one. Gates:
`jit::the_harness_refuses_a_program_with_an_error_and_names_it` (`N001`,
handover 33's `fn sign` `N004`, a `Y001` and a `P001`, each required in the
panic message) failed before the change — `compile` ran the `N001` program —
and `the_harness_runs_a_program_whose_diagnostics_are_only_warnings` (`N011`,
`P003`) pins that warnings still run.

## 4. A record type in a parameter annotation is a cascade — **Ask first**

```praxis,fragment
fn f(p: { lo: Int, hi: Int }) -> Bool {
    p.lo < p.hi
}
out(f({ lo: 1, hi: 2 }))
```

`praxis check` prints **26 errors** for this one mistake, and a four-field
version in a realistic program printed 88. It starts with `P001 expected a
type` at the `{`, then loses the function: `expected \`{\` to begin function
body`, a `P002` per token across the annotation, `N001` for every field name, an
`N008` for the `Bool` return type read as a record literal, and `N001` for every
use of `p` in the body.

**The decision.** Anonymous records are values (ADR-152) and come out of the
input parser, but no annotation can name one. Is an anonymous record type ever
writable in an annotation?

- **If not:** the `{` in type position is one `P001` naming the alternatives
  (leave the parameter unannotated, or declare a `struct`). The parser then
  skips the balanced `{ … }` and resumes at the `)`, so the signature, the body
  and the uses parse as written. Handover 33's item 9 (the `-1` and guard
  cascades) is the model.
- **If so:** it needs the full treatment — the type grammar, typeck (ADR-152's
  canonical field order applies), the book's type chapters and tests.

Either way, the gate is a `praxis check` test asserting the program above is
exactly one error, or none.

**Fixed** ([ADR-187](../decisions/187-an-anonymous-record-type-is-written-like-a-struct-body.md)),
as the user decided: yes, with the full treatment. In type position `{` begins a
new `RECORD_TYPE` node holding a `struct` body's `FIELD_LIST` of `FIELD`s, read
by the same `parse_field_list` the `struct` uses — fields separated by commas or
line breaks, a trailing one allowed, `{}` the empty record — and admitted by
`is_type_node`, so every annotation walker sees it. `Annotations::resolve_record_type`
builds it through `TypeDb::record(None, …)`, the door a literal uses, so the
annotation is the literal's and the template's type in either field order
(ADR-152); a bad field type is a fresh variable plus its own error, and a field
named twice is `Y008`. Resolution skips a field's own name, so `{ max: Int }`
looks nothing up. Inference resolves a `var`'s annotation before its
initializer, so the annotation, written first, fixes the shape's display order.
The field list's recovery is now a list's: a field that does not begin with its
name is one report and is skipped, and a `)` or `]` ends an unclosed list — which
also takes `struct S { 1: Int, y: Int }` from fifteen errors to one. The program
above checks clean and prints `true`. In the editor, inlay hints decide
spellability on the type, so a record's hint carries its edit while a one-variant
anonymous enum (`{ N(Int) }`) still does not, and document symbols no longer list
a record type's fields as the enclosing `struct`'s. Gate:
`check::a_record_type_in_an_annotation_checks_clean_and_runs` (the program above
clean and printing `true`/`false` for both field orders; a bad field type exactly
one `N002`) failed before with the `P001` cascade. Also
`parse::tests::a_record_type_parses_wherever_a_type_is_written` and
`a_mistake_in_a_field_list_is_one_report`; `infer_tests::a_record_type_annotation_is_the_type_its_literal_has`,
`a_value_that_is_not_the_written_record_is_one_error` and
`a_record_types_field_names_are_never_resolved`; the LSP's
`document_symbols_do_not_list_a_record_types_fields_as_members` (which failed
first), `a_record_types_fields_highlight_as_a_struct_bodys_do` and the two inlay
tests; and `tests/aoc-corpus/adr187_record_type_annotations.px` (AoC 2018 day 3
on the example; the corpus floor is now its real count, 65). The book:
structural-records.md gains "Writing its type" with `types-a/written-type.px`
and `types-a/written-type-mismatch.px`; the grammar appendix, the technical
design's §5.6, both editor chapters and the cookbook's almanac (which now names
its ranges' type in a helper) say the type is writable.

## 5. A malformed call in a template capture is underlined by one character

A template capture whose body is a malformed constructor call reports
`ScanError::CallShape` (`I030`) with a one-character caret. The variant carries
a `ValidationError` with a full span, but `parser_lower.rs` builds the
diagnostic's extent from `ScanError::byte_offset()`, which answers only the
span's start. It then falls through to `Span::at(at)`, because `CallShape` is not
a name error and so gets no width.

**Proposed fix.** Give the diagnostic the call's real extent, shifted onto the
source as the other `ScanError` variants are. Make the point-only form
unrepresentable for an error that knows its extent — for example, have
`ScanError` answer a span rather than an offset. Gates: a scanner test of the
reported range, and a `check.rs` test of the caret's width.

**Fixed**, as proposed. `ScanError::byte_offset()` is gone; its one accessor is
now `ScanError::span()`, an exhaustive match that answers the text each error is
about — `CallShape` its `ValidationError`'s span, a bad escape its `seq`, a bad
capture name, unknown parser or unknown constructor its word — and a point only
for the errors that are about a position (an unterminated or empty capture, a
malformed body, the nesting bound). `parser_lower.rs` shifts that span onto the
file and clamps it to the template token, so a report can no longer be built
from a start alone, and the special case that widened only the name errors is
gone. Two of the errors the scanner raises carried a point where they knew more:
the `repeated` marker's call now carries the call's extent, as the rowan front
end does, and a non-literal count its word; and a bad capture name was anchored
at the capture's `{`, so its caret (and its "at byte N") named the brace — it is
anchored at the name now. `` read `{v:lines(int, int)}` `` underlines
`lines(int, int)`, fifteen carets, as the same call outside a template does.
Gates: `check::a_malformed_call_in_a_capture_is_underlined_by_its_whole_extent`
(eight programs: a call at three depths, inside a nested template, the
`repeated` marker, an escape, a capture name and an unknown parser, each
required to match the caret the same mistake gets outside a template) failed
before the change with a one-character caret; `scan::tests::an_errors_span_is_the_text_it_is_about`
asserts the range for every variant that knows one, the point for three that do
not, and that `shifted` keeps the width; `every_span_is_the_text_it_names_even_inside_a_nested_template`
now asserts the nested error's text rather than its offset. The book's input
faults chapter gains `input-b/f-err-shape-in-capture.px`, the same mistake inside
a template.

## 6. Catalog doc strings carry ADR and design-decision tags into hover

The LSP shows each catalog row's `doc` verbatim in hover and completion, and
several carry internal references a user cannot use:

```text,fragment
Format as Text — the same digits `out` writes (ADR-143).
The Unicode scalar value, as an `Int`. Never faults (ADR-086).
Smallest (Int) element. Faults on an empty sequence (D1).
```

At `6638ec8` five rows in `crates/praxis-stdlib/src/builtins.rs` do this.

**Proposed fix.** Move each reference into the Rust doc comment above the row,
where maintainers read it, and add a test that sweeps `builtin_catalog()` and
fails on any `doc` containing an ADR number, a `§` reference or a `(D<n>)` tag.
Run the same sweep over the prelude's `PreludeEntry` descriptions and the
atomic and constructor `doc()` strings in `crates/praxis-input-parser/src/ast.rs`,
which also reach hover.

**Fixed**, as proposed. Eleven catalog rows carried a reference, not five: two
`(D1)`s on `min`/`max`, five `ADR-086`s (`Text.get`, `t[i]`, `Char.to_int`,
`Int.to_char`), two `ADR-143`s (`Int.to_text`, `Char.to_text`), one `ADR-144`
(`Vec[Char].to_text`), and two `§`s (`Int.to_float`'s `§4.12`, `m[key]`'s
`§4.7`). Each `doc` now ends at what the reader can use, and the reference
moved into the Rust doc comment above the row — `(D1)` as what it is, ADR-076
decision 2. The gate is a new `praxis-lsp` test file, `shown_text.rs`:
`nothing_the_editor_shows_carries_an_internal_reference` sweeps every
description the editor shows — every catalog row, the prelude, the
built-in types, and every atomic's and constructor's `doc()`, 254 in all, with
that count as its floor — for an `ADR-<n>`, a `§` or a standalone `D<n>`, and
failed before the change naming all eleven.
`an_internal_reference_is_an_adr_a_section_or_a_decision_tag` pins the
predicate, including what it leaves alone (`2D`, `DFS`, an identifier ending in
`D1`). The prelude, type, atomic and constructor descriptions were already
clean. The book's method catalog already wrote these rows without the
references, so nothing a reader sees there changes.

## 7. `benchmarks/ab.py`'s quiescence gate voids sweeps on Linux

`check_quiescent` refuses to measure while the one-minute load average is above
`MAX_LOAD_1MIN = 0.5`, and it is re-asked between benchmarks so that a build
starting mid-sweep is caught. On Linux the sweep's *own* runs push the
one-minute average past 0.5 after about 30 seconds of one benchmark, so the
re-check voids the sweep it is part of. Handover 33's Part A had to run with
`--max-load 1.5` to get a result. The comment above the constant explains the
macOS reasoning (XProtect's exec scans, an editor's steady load), and none of it
covers load the script generated itself.

**Proposed fix.** Make the gate measure *other* load. Candidates: let the
one-minute average decay between benchmarks before re-asking, subtract the
script's own CPU time, or keep the process-name check between benchmarks and the
load check only at the top. Pick one and write the reason beside the constant.
Show both cases: a quiet Linux machine completes a full sweep at the default
ceiling, and a deliberately loaded one (a background `yes > /dev/null`) is
refused. Leave `benchmarks/results.json` alone unless a fresh sweep is the point.

**Fixed**, with the second candidate: the gate subtracts the script's own load,
and the reason is written beside `MAX_LOAD_1MIN`. Each benchmark run is recorded
with the cores it kept busy — its CPU seconds (`getrusage(RUSAGE_CHILDREN)`)
over its wall seconds — and `OwnLoad` folds those runs into the same 60-second
exponential average the kernel keeps, so it answers the share of the 1-minute
figure the sweep's own runs account for. `check_quiescent` now answers a frozen
`Quiescence` (the load, the own share, the competing processes, the ceiling)
whose `quiet` is read off those readings, and the between-benchmarks and
end-of-sweep checks compare the ceiling with `other`, the load the sweep did not
generate. The top-of-run check is unchanged, because nothing has run yet; the
process check is untouched. It errs toward refusing: a run that waited for a
core counts in the load but not in its CPU time. Decaying between benchmarks
would have asked the same question a minute per benchmark later, and dropping
the load re-check would have gone blind to the step change it is for. The JSON
records the own and other shares at the end. Both cases, on this Linux machine
with a release build in both arms: the unchanged script, started at a load of
0.40 with nothing else running, voided its own sweep after `vm` ("1-minute load
0.60, 0 competing process(es)", 4 of 8 benchmarks); the new one, started at
0.38, completed all eight at the default 0.5 ceiling, ending at a load of 0.98
of which 0.93 was its own and 0.06 other. With a `yes > /dev/null` started eight
seconds into a sweep, it voided after `hashwork` — "1-minute load 1.32, of which
0.67 is not this sweep's own runs (they account for 0.65)" — and `--check-only`
with the `yes` still running refused at the top. Gate: `benchmarks/test_ab.py`,
eleven tests run by `cargo test` through the new
`crates/praxis-cli/tests/tools.rs`, covering the closed form of `OwnLoad`, that
back-to-back runs add up to one long run, the cores a run holds, the sweep whose
own load voided it (quiet now, refused by the whole-figure comparison),
somebody else's core still refused, a competing build fatal at any load, and a
real child's CPU recorded through `timed_run`; all eleven fail on the unchanged
script, which has no notion of its own load. `benchmarks/README.md` says what
the ceiling is asked of. `results.json` is untouched.
