# What a docs pass found and did not fix: nine defects, four decisions, and a wish list

**Date:** 2026-10-24
**Status:** **Parts A, C and E are closed** — all nine defects, all four
crash-debugger items and all six gates and tooling fixes are fixed, each keeping
its reproduction and gaining a **Fixed** line naming the change and the gate, as
handovers 30 and 31 do. **Part B is closed: all four items are decided and
fixed** — a warning, `P003`; `byte` reads an `Int` and `Byte` is retired; an
unused binding is a warning, `N011`, silenced by naming it; and ADR-168 says
there is no formatter. **Part D is closed: the user decided all sixteen items
and all sixteen are implemented**, each with an ADR (169–184), gates that failed
first, a book example and a corpus program — see "Part D, as decided" below the
table for each item's **Fixed** line. **Every part of this handover is closed.**
The documentation half of the
same pass landed as `f2ae255` ("The book says what the compiler does today, and
forty places had stopped saying it"); this is everything it turned up that is
not a sentence in a document.
**Build:** every transcript below was reproduced against `target/debug/praxis`
built from `f2ae255`. Run them against the current binary and you get the current
answer, which is the point of leaving them in.

The pass read every chapter of the book, every crate README, the design document,
the site and the extension's docs, and checked each claim against this compiler:
by diffing every code and output fence in the book against the example it quotes,
by dumping the method catalog and the diagnostic registry and comparing them with
the tables, and by running each doubtful sentence as a program. Forty places in
the docs were wrong and are fixed. What follows is what was wrong somewhere
other than the docs, or what the pass noticed the language could use.

It is in five parts, ordered by what each costs a user, and the parts are not
equally ready to work on:

- **Part A — defects.** Each has a reproduction, a location and a proposed fix,
  and none needs a design decision. **All nine are fixed.**
- **Part B — decisions.** Each is a defect or a gap whose fix *is* a language
  decision. The options are written out with a recommendation; **ask the user
  before implementing any of them**, because the design is theirs (README,
  "Authorship").
- **Part C — the crash debugger.** Three gaps and one message, all inside
  `praxis-debugger` and `praxis-runtime`'s fault path. **All four are fixed.**
- **Part D — language and stdlib additions.** Proposals, not defects. Each needs
  an ADR before code, per the decisions README's rule that the design document is
  the contract and deviations are recorded first. Several **reverse a choice the
  book states**, and those are marked; do not do those without the user's yes.
- **Part E — gates and tooling**, so the forty documentation errors cannot
  quietly come back. **All six are fixed.**

| # | What | Severity | Part |
|---|---|---|---|
| 1 | a mutated record key is found or not found depending on the hash seed | medium — nondeterministic answer | A |
| 2 | a `fill:` the cell parser cannot read faults at run time, at an offset into the fill reported as an input offset | medium | A |
| 3 | a multi-line snippet's gutter is misaligned across a digit boundary | low | A |
| 4 | an empty record prints `{  }` | low | A |
| 5 | `enum E { A() }` is accepted as a payload-less `A` | low | A |
| 6 | assigning to a `fn` name is accepted and discarded | low | A |
| 7 | "did you mean" fires for one-character names | low | A |
| 8 | `Y003` is registered and never emitted | low | A |
| 9 | one `-1` in a pattern produces 17 errors, one guard 10 | low | A |
| 10 | a line-leading `-` after a valued block subtracts from it | **medium — silent wrong answer** | B |
| 11 | `Byte` is a type a program can hold and do almost nothing with | medium | B |
| 12 | the design requires unused-binding warnings; the compiler has no warnings | low | B |
| 13 | ADR-005 is "accepted" for a formatter that was deleted | low | B |
| 14 | `p` refuses every closure and every prelude call | medium | C |
| 15 | `parser` always answers `<unknown parser>` | medium | C |
| 16 | a captured-and-written `var` is missing from `locals` | low | C |
| 17 | a missing map key faults as `index out of bounds` | low | C |
| 18–33 | sixteen language and stdlib proposals | — | D |
| 34–39 | six gates and tooling fixes | — | E |

## Reproducing

```bash
cargo build -p praxis-cli
```

Each repro is a `.px` file and one command. None needs input unless it says so.
Write the files somewhere outside the tree — `book-verify` walks every `.px`
under `docs/book/examples/`, and a stray file there is a failing example.

---

# Part A — defects

## 1. A mutated record key is found by accident, depending on the hash seed

**Severity: medium.** The answer a program prints changes from run to run, and
the book promises in two places that it never does
([collections.md](../book/src/language/collections.md), "Iteration and its
order" and "The one hole in the rule").

```praxis
struct Point { x: Int, y: Int }

var p = Point { x: 1, y: 2 }
var seen = Set()
seen.insert(p)
p.x = 99
out(seen.contains(p))
```

```console
$ for i in $(seq 300); do praxis run key.px; done | sort | uniq -c
    296 false
      4 true
```

This made `docs/book/examples/collections/record-key-mutation.px` fail
`book-verify` one run in seventy-five. `f2ae255` worked around it in the
example — it now asks about the *old* value, `Point { x: 1, y: 2 }`, which is
deterministically `false` — and the chapter now says the new value is found
"only by accident". Both should be reverted to the stronger statement once this
is fixed.

**Where.** `Map`, `Set` and `Counter` are std `HashMap<DynamicKey, GcRef>` /
`HashSet<DynamicKey>` with the default `RandomState`
(`crates/praxis-runtime/src/maps.rs:190`, `:357`, `:471`); the graph helpers'
visited sets and cost tables are the same (`crates/praxis-runtime/src/graph.rs:89`,
`:135`, `:313`). `DynamicKey`'s `Hash` (`dynamic_key.rs:129`) feeds a
deterministic structural hash into whatever `Hasher` the table supplies, so the
seed enters only through `RandomState`. Iteration is already sorted
(`ordered_entries`, `ordered_members`), which is why printing is deterministic
and lookup is not: after the field store, `contains(p)` hashes `{ x: 99, y: 2 }`
and lands on the old entry's slot when the seed happens to put it there.

**Fix.** A fixed-key `BuildHasher` for every runtime table whose lookups a
program can observe — `BuildHasherDefault<DefaultHasher>` is SipHash with fixed
keys and adds no dependency. HashDoS is not in this language's threat model:
the input is the user's own puzzle file. Then the mutated-key lookup is still
wrong but *reproducibly* wrong, which is what the book's determinism promise
needs. (Making the hole impossible — refusing a field store through a binding
that has been used as a key — is a language decision and out of scope here.)

**Gate.** A runtime test that inserts a record key, mutates it, and asserts the
same `contains` answer over a few hundred fresh `Runtime`s — it must fail on the
current tree with high probability; size it so it does. Measure with
`benchmarks/ab.py` (paired, see `benchmarks/README.md`); `hashwork` and `bfs` are
the rows a hasher change can move. Record the result in an ADR (next free number
is 162). **Docs:** restore `out(seen.contains(p))` in the example with its
now-deterministic expectation, and drop "except through the one hole" from the
iteration-order paragraph.

**Fixed** ([ADR-162](../decisions/162-a-keyed-table-hashes-with-fixed-keys.md)),
as proposed. `dynamic_key.rs` names the hasher once — `KeyHasher =
BuildHasherDefault<DefaultHasher>`, SipHash with fixed keys — and two aliases,
`KeyMap<V>` and `KeySet`, are now the only tables the runtime keys by a Praxis
value: the three collections' payloads, the graph helpers' visited, cost and
parent tables, and the side tables `unique` and `frequencies` build. Since
`HashMap::new()` exists only for `RandomState`, a table of those types cannot be
seeded per run by accident. The mutated-key lookup is still wrong, and now
reproducibly so: the program above prints `false` on every run. Gate:
`maps::tests::a_mutated_record_key_is_found_or_not_the_same_way_on_every_run` —
400 fresh runtimes, each asking a `Set`, a `Map` and a `Counter`, all required
to agree; it failed 20 runs out of 20 before the change. Measured with
`ab.py` in two independent passes over `hashwork` and `bfs` (with `collatz` and
`primes` as controls): no delta resolves in either, and `bfs` changes sign
between them — the same SipHash runs in both arms, so there was nothing to
find. Both passes needed `--max-load 1.5`, because on this Linux machine the
sweep's own runs lift the 1-minute load past the 0.5 gate; ADR-162 records it.
`record-key-mutation.px` asks `seen.contains(p)` again (beside the old value),
its `.out` gained the deterministic `false`, and collections.md says the strong
thing in both places.

## 2. A `fill:` the cell parser cannot read is a run-time fault with a misleading offset

**Severity: medium.** The fill is a literal in the program, known at compile
time, so this is a compile error reported as a run-time input error — and the
error points at the input, which is not where the mistake is.

```praxis
var g = parse("12\n3\n", grid(digit, ragged, fill: "x"))
out(g)
```

```console
$ praxis run fill.px --debug never
error: program faulted: input parse mismatch
       at input offset 0..1: expected digit
       actual: 12⏎3⏎
```

Offset `0..1` is the `1` of the input, which is a perfectly good digit. The
failure is at byte 0 of the *fill*.

**Where.** `crates/praxis-runtime/src/parser.rs:1572-1583`: `walk_grid_ragged`
parses the fill as its own `Input` and propagates the child's `ParseFail`
unchanged, so an offset into the fill literal is rendered as an input offset.
The fill reaches the plan as a literal (`crates/praxis-input-parser/src/plan.rs:760`).

**Fix, two halves.** (a) Validate the fill at compile time: in
`praxis-input-parser`, after the cell parser's type is known, run the cell
parser over the fill literal and refuse with a new `I0xx` (or the existing `I014`,
"a constructor argument that is invalid") naming the fill's own span. This needs
a way to run a plan over a literal at compile time; if that is too much, at least
(b). (b) At run time, never let a fill failure masquerade as an input failure:
report it as the fill, e.g. `grid fill "x" cannot be read as digit`, with no
input offset.

**Gate.** An `I0xx` UI test for `grid(digit, ragged, fill: "x")` and
`grid(int, ragged, fill: "a")`, plus a check that `grid(char, ragged, fill: 0)`
and `grid(int, ragged, fill: "77")` still compile and run (both are legal today
and the book shows the first). **Docs:** the grammar appendix's `fill:` sentence
and [structural.md](../book/src/input/structural.md) "`grid(P, ragged, fill: value)`".

**Fixed**, both halves. (a) The atomics' readers moved from the runtime into
`praxis_input_parser::lexical`, verbatim, and `AtomicKind::read` is now the one
rule: the runtime's `walk_atomic` places its answer and allocates the value, and
`grid`'s builder in `call.rs` — shared by both front ends — asks
`AtomicKind::reads_all_of` of the fill, so a fill the compiler accepts is one the
walk reads. An atomic cell parser that cannot read its fill is `I014` under the
`fill:` argument (which now carries its own span): ``the cell parser `digit`
cannot read `fill:` "x", and a short row is padded with what it reads there``,
and for a fill one cell is too small for, `` `fill:` "12" is more than one
`digit` …``. (b) A cell parser that is not an atomic — `one_of`, a template —
still meets its fill at run time, and that failure is now a
`FailSite::Fill { text }` rather than an input span: `ParseFail::site` is an
enum, so a failure is in the input or in the fill and never both. It outranks
every input failure (no input could have avoided it), previews no input, and
renders as `in the grid's fill "x", not the input: expected one of "abc"`; the
crash debugger's `input` command says the same. Gates:
`lexical::tests::a_fill_is_judged_by_its_cell_parsers_own_rule` and
`a_read_reports_where_its_value_starts_and_ends`,
`validate::tests::a_fill_its_atomic_cell_parser_cannot_read_is_refused_at_the_fill`
(the two named fills and `"12"` refused at the fill's span; `fill: 0` for `char`
and `"77"` for `int` still build), `parse_detail`'s
`a_fill_failure_outranks_the_input_and_previews_nothing`, the debugger's
`noninteractive_names_a_fill_failure_as_the_fill_and_not_the_input`, and end to
end the CLI's `an_unreadable_grid_fill_is_refused_at_compile_time`,
`run_pass_a_readable_grid_fill_still_pads` and
`run_fault_an_unreadable_fill_is_the_fills_fault_not_the_inputs`. The CLI
gates fail against a binary built from the previous commit: `check` exits 0 on
both fills, and the `one_of` fault says `at input offset 0..1`. The grammar
appendix, structural.md, the faults chapter's table and the `I014` row say what
happens now.

## 3. A multi-line snippet's gutter is one column short below line 10

**Severity: low.** Visible in the book: the `Y120` example in
[pattern-matching.md](../book/src/language/pattern-matching.md) prints

```text
  9 |     match t {
     |     ^^^^^^^^^ non-exhaustive match: missing `Wall`, `Portal(_)`...
  10 |         Empty => 1
     | ^^^^^^^^^^^^^^^^^^...
```

**Where.** `crates/praxis-source/src/snippet.rs:172` formats the source line's
gutter as `"  {line} | "` with no padding, while the caret line pads to the
widest line number (`:227-229`). Pad the number to `gutter_width`, right-aligned,
so line 9 renders `   9 |`.

**Gate.** A renderer unit test with a span from line 9 to line 10, asserting
every `|` is in one column. In the book only `records-enums/match-non-exhaustive.err`
changes — the two `input-b/t-*-types.err` files also show lines 9 and 10, but as
separate one-line snippets, each with a consistent gutter. Bless that one file
and read the diff: only gutter columns should move.

**Fixed.** The source line's number is right-aligned to the snippet's widest
one, and both it and the caret line's padding read that width from one helper,
`gutter_width(last_line)`, so the two cannot disagree again. The elided form had
the same defect one line further down — `  ...` jumps from a head below ten to a
tail at ten or more — and is covered too. Gates:
`snippet::tests::a_multi_line_snippet_keeps_its_gutter_across_a_digit_boundary`
(asserts every `|` is in one column, then snapshots it) and
`an_elided_snippet_keeps_its_gutter_across_a_digit_boundary`. Blessed
`records-enums/match-non-exhaustive.err` only; its diff is the one line `9 |`
moving a column, and the fence in pattern-matching.md moved with it.

## 4. An empty record prints `{  }`

**Severity: low.** `struct S {}` then `out(S {})` prints `{  }` — two spaces —
where an empty `Map` and `Set` print `{}`. It reaches interpolation too:
`"[{S {}}]"` prints `[{  }]`. Output is the program's answer and is compared byte
for byte, so an invisible double space is a mysterious diff waiting to happen.

**Where.** `crates/praxis-runtime/src/records.rs:163-176` writes `"{ "`, the
fields, then `" }"`. `crates/praxis-typeck/src/pretty.rs:131-177` does the same
for the type, so an empty anonymous record type would render `{  }` in a
diagnostic too.

**Fix.** Write `{}` when there are no fields, in both. **Gate:** a runtime
format test and a `pretty` test for the zero-field case.

**Fixed**, in both. `record_format` and the anonymous-record arm of
`TypeDb::render` write `{}` for no fields and keep their pads otherwise. Gates:
`records::tests::a_record_of_no_fields_renders_as_empty_braces` (nominal and
anonymous, and a two-field record still `{ x: 1, y: 2 }`),
`types_tests::an_anonymous_record_of_no_fields_renders_as_empty_braces` (bare and
as `Vec[{}]`), and end to end `run_pass_an_empty_record_prints_empty_braces` —
`out`, interpolation and a `Vec`'s elements, beside an empty `Map`.

## 5. `enum E { A() }` declares a payload-less `A`

**Severity: low.** The declaration accepts empty parentheses; every use refuses
them:

```praxis
enum E { A(), B(Int) }
out(A())
out(match A { A() => 1, _ => 2 })
```

```console
$ praxis check e.px --color never
error[Y001]: expected E, found () -> ?T
error[Y124]: `A` in `E` holds 0 value(s), but this pattern names 1
error[P001]: expected a pattern
error[P001]: expected `)` to close variant pattern, found unexpected token
```

So the one place the parens are accepted is the place that suggests they will be
needed everywhere else. The appendix grammar says a payload holds at least one
type, and elsewhere the language refuses an empty form that would be a second
spelling — `()` and `{}` as patterns, `(1,)` at the comma.

**Where.** `crates/praxis-parser/src/parse.rs:925-939`, `parse_enum_item`: the
`if !self.at(SyntaxKind::R_PAREN)` branch makes the list optional.

**Fix.** Report `A()` in a declaration — `P001` with a machine-applicable
suggestion that deletes the `()` — and keep parsing it as payload-less so
nothing downstream cascades. The pattern-side `Y124` above also miscounts
("names 1" for an empty list); fix that while there.

**Gate.** A parser test, a UI test carrying the suggestion, and the
`Y124` count for `A()` in a pattern.

**Fixed**, both sides. The declaration reports `A()` once — ``P001: a variant
with no payload is declared without parentheses: `A`, not `A()` `` — with the
deletion of the `()` as a machine-applicable fix, and the variant stays
payload-less, so a program that otherwise writes `A` gets exactly one error.
The pattern side was the parser's too: `parse_pattern` asked the list for an
element after `A(`, invented an empty `PATTERN`, reported `expected a pattern`
and swallowed the `)` — the two `P001`s above — which is why `Y124` counted one.
It now parses `A()` as a variant pattern naming nothing (`Pattern::kind` reads
the parenthesis, not the children), and analysis decides: a payload-less
variant gets ``Y124: `A` in `E` holds no value, so it is matched as `A`, not
`A()` `` with the bare name as its fix, and a payload-carrying one gets the
existing message counted as the zero it is, with `A(_, …)` over the whole
pattern as its fix. Gates: `parse::tests::empty_parentheses_in_an_enum_declaration_are_refused_with_a_fix`,
`an_empty_variant_pattern_parses_without_inventing_an_element`,
`infer_tests::empty_parentheses_in_a_variant_pattern_are_counted_as_zero`, and
the CLI's `empty_parentheses_in_an_enum_declaration_are_one_report_with_a_fix`.
`out(A())` is still the `Y001` it was — a use of a payload-less variant as a
call is wrong, and saying so is not a cascade. enums.md and the `Y124` row say
what empty parentheses are.

## 6. Assigning to a `fn` name is accepted and does nothing

```praxis
fn double(n) { n * 2 }
double = |n| n * 3
out(double(5))
```

```console
$ praxis run fn-assign.px
10
```

[generalization.md](../book/src/types/generalization.md) documents this as "a
rough edge, not a rule to lean on". It is a program that type-checks, runs, and
silently ignores a statement.

**Where.** `crates/praxis-hir/src/infer.rs:1509` (`infer_assign`) and
`resolve.rs:706` (`resolve_assign`). "Every binding is assignable" (ADR-125) is
about bindings; a `fn` is a declaration.

**Fix.** Refuse an assignment whose target resolves to a `fn` symbol, with a new
code in the `Y0xx` (or `N0xx`) block and a message that says to use a `var`
holding a closure. **Gate:** UI test; check `book-verify`, since
`generalization.md` has an example built on the current behaviour — that example
becomes an `.err`, and the paragraph is rewritten.

**Fixed** as `N010`, in the Name block beside `N008` — the name resolved, to the
wrong sort of thing for the position it is in: ``N010: `double` is a function,
not a binding, so it cannot be assigned; a `var` holding a closure can be``.
The defect was wider than `fn`: `abs = |n| n` and `A = B` (an enum variant)
were dropped the same way, and `P = 1` on a struct was a confusing `Y001`. So
the rule is "a declaration is not a binding": any target whose symbol is not a
`var` or a parameter — a `fn`, a builtin, an enum variant, a struct, an enum or
a built-in type — is `N010`, with the closure remedy only for a `fn` or a
builtin. It is checked in `infer_assign` (`=` and the compound operators) and
in `infer_name_update` (`min=`/`max=`), before the name is read as a value, so a
generic `fn` no longer adds `Y018` and a monomorphic one an ordering error
beside it. Gates: `infer_tests::an_assignment_to_a_declaration_is_refused`
(every kind and every statement shape, exactly one report each, plus a `var`
holding a closure, a parameter, a `for` variable, a pattern name and a local
shadowing a `fn` all still assignable) and the CLI's
`assigning_to_a_fn_name_is_refused`. `types-a/assigning-a-fn-name` is an `.err`
now — blessed, the only file in `types-a` that moved — and generalization.md
quotes it; bindings.md says a declaration is not a binding, and the diagnostic
index has an `N010` row.

## 7. "Did you mean" fires for one-character names

```praxis
var g = 1
out(h)
```

```console
error[N001]: `h` is not defined
help: did you mean `e`?
      e
```

`e` is the prelude's Euler's-number function. The budget is
`max(1, len / 3)` (`crates/praxis-source/src/suggest.rs:26`), so every
one-character name is one edit from every other one-character name, and the
quick fix offers a rewrite that is noise — exactly what
[first-program.md](../book/src/getting-started/first-program.md) says a
suggestion must not do.

**Fix.** No suggestion for a name shorter than three characters (or a budget of
`len / 3` with no floor, which gives the same answer). Check the effect on `let`
→ `Set` (already special-cased by `N009`) and on the two-letter cases in the
book. **Gate:** `suggest.rs` unit tests for lengths 1, 2 and 3.

**Fixed** with the budget `len / 3` and no floor, and an early return when it is
zero, so the rule is stated where it is decided
([ADR-163](../decisions/163-a-name-under-three-characters-has-no-near-misses.md),
since ADR-132 had written `max(1, len / 3)` down). `let` is three letters and
still one edit from `Set`, so `N009`'s special case is untouched. The book's one
two-letter case was `program-and-bindings/let-is-gone.err`, whose two `x` →
`e` suggestions are gone (the chapter quotes only the first error, which did not
change); the three chapters that stated the old formula — first-program.md,
types/errors.md and tooling/editors.md — state the new one. One test leaned on
the floor: the LSP's `a_misspelled_capture_parser_has_a_fix_too` misspelled `int`
as `it`, and now misspells it as `imt`. Gate:
`suggest::tests::a_name_shorter_than_three_characters_suggests_nothing`
(lengths 1 and 2 refused, a non-ASCII one-character name refused, length 3
still suggesting, `let` still meeting `Set`).

## 8. `Y003` is registered and never raised

`DiagCode::AnnotationConflict` (`crates/praxis-source/src/diagnostic.rs:238`,
`:458`) has no emitter anywhere in the workspace; an annotation that disagrees
with its uses reports `Y001`. The book's diagnostic index now says so.

**Fix.** Retire it the way `Y009` was: remove the variant, leave a
`// 3 is retired (…)` comment at its number so it is never reissued, and drop it
from the two exhaustive lists (`:546`, `:1067`). **Gate:** the existing
registry tests; then update the `Y003` row and the "every code but one" sentence
in [diagnostics.md](../book/src/tooling/diagnostics.md).

**Fixed** exactly so. The variant is gone, its number is a `// 3 is retired`
comment beside `Y009`'s in `code()`, and the declaration carries the reason in
the enum. The index's `Y003` row is deleted, the "every code but one" sentence
is back to "every code below can be produced", and the paragraph that retired
`Y009` now retires both. Gate: the existing registry tests, plus
`diagnostic::tests::a_retired_code_is_never_reissued`, which fails if any variant
ever renders `Y003` or `Y009` again.

## 9. One unsupported pattern produces seventeen errors

```praxis
var n = 1
out(match n { -1 => 0, _ => 1 })
```

```console
$ praxis check neg.px --color never | tail -1
praxis: 17 error(s)
```

Ten `P001`s and seven `P002`s, for one character. A guard,
`match n { a if a > 0 => 1, _ => 0 }`, is ten — five `P001`, four `P002` and a
`Y001` about an `if` with no `else`. The book documents both as unsupported;
the cascade is the defect, and it buries the one line that says what happened.

**Where.** `parse_pattern`, `crates/praxis-parser/src/parse.rs:1721`, and the
match-arm loop around it.

**Fix.** Recognize the two shapes and report one diagnostic each — "a pattern
has no operators: write `-1` as …" (see item 26 before writing the message) and
"`match` has no guards: test the condition in the arm body" — then skip to the
`=>` or the arm separator. If items 25 and 26 are accepted, this item is
absorbed by them. **Gate:** UI tests asserting exactly one error each.

**Fixed**, and it took three changes, because the cascade had three sources.
(1) `parse_pattern` recognizes `-` followed by an integer literal and reports
one ``P001: a pattern has no operators, so `-1` is not a pattern; bind the value
and compare it with `==` in the arm body`` over both tokens, and `parse_match`
recognizes `if` after a pattern and reports one ``P001: `match` has no guards;
test the condition in the arm body`` over the guard, which it wraps in a new
`MATCH_GUARD` node up to the `=>` (bracket-aware) — its own kind, so it can
never be read as the arm's body, which a `PARSE_ERROR` would be. The messages
promise nothing about items 25 and 26. (2) With the arms on separate lines, the
previous arm's body read `10\n-1` as `10 - 1` — item 10's rule — and swallowed
the next arm; the infix loop now stops at exactly `- IntLit =>`, which can never
continue an expression, and leaves item 10's question open. (3) Analysis then
added `Y121` or `Y120`, because the recovered pattern read as a wildcard. A
pattern the parser refused is now `PatternKind::Error` — a `PARSE_ERROR` child,
or the shapeless fallback that used to be `Wildcard` — and `check_matches` gives
no coverage answer for a match with an unreadable arm (`MatchArm::is_unreadable`).
That also fixed the same `Y121` after an interpolated-literal pattern, which
nobody had listed. Gates: `parse::tests::a_negative_literal_pattern_is_one_report_and_the_match_survives`
(one line, several lines, two in a row, and `10\n- 1` still one body),
`a_match_guard_is_one_report_and_the_match_survives`, the AST's `-1` →
`PatternKind::Error`, `coverage_tests::a_match_with_an_unreadable_arm_has_no_coverage_answer`,
and the CLI's `an_unsupported_pattern_is_one_diagnostic` (exactly one error for
each of the three shapes, two for both in one match). pattern-matching.md says
what each now reports.

---

# Part B — decisions

Each of these needs the user's answer before code. The recommendation is the
pass's, not a decision.

## 10. A line-leading `-` after a valued block subtracts from it

**Severity: medium — a silent wrong answer.**

```praxis
fn f(n) {
    if n > 0 { 1 } else { 2 }
    -1
}
out(f(5))
```

```console
$ praxis run minus.px
0
```

The author meant two statements and a result of `-1`; the parser read
`(if … { 1 } else { 2 }) - 1`. [control-flow.md](../book/src/language/control-flow.md)
documents this as a trap and recommends writing `0 - 1`. When the block is a
`for` or `while`, `Unit - Int` is a type error and the trap is caught; when it is
an `if`/`else`, a `match` or a `loop` with a value, nothing catches it.

The language already has the shape of the answer. A line-leading `(` or `[` does
**not** continue the expression before it
([program-structure.md](../book/src/language/program-structure.md), "The two
line-leading brackets"), for the same kind of reason.

**Options.**
1. *Extend the tie-break:* a line-leading `-` after an expression that ends in a
   block's `}` starts a new statement. Narrow, matches the existing rule, breaks
   nothing that is not already this bug.
2. *Extend it to every line-leading binary operator after a block.*
3. *A diagnostic instead:* refuse a binary operator whose left operand is a block
   expression and whose operator begins a new line, with a fix offering either
   reading.
4. Leave it documented.

**Recommendation:** 1, with an ADR beside ADR-049 ("a newline ends a
statement"). Gate: the program above prints `-1`, and `1 +\n2` and a
`.method()` chain across lines are unaffected.

**Decided and fixed — by none of the four.** The user's answer was to keep the
program legal and **warn** ([ADR-165](../decisions/165-a-line-leading-operator-after-a-block-is-legal-and-warned-about.md)),
which makes `P003` the language's first warning. The parser's infix loop raises
it where it folds the operator in: the operator is the first token on its line,
and the expression to its left ends in an `if`, `match`, `loop`, `while`, `for`
or bare block — through the right spine of binary, range and unary expressions,
and not through a parenthesis, a call or a record literal. Every binary operator
counts. ``warning[P003]: this `-` continues the `if` above it, so the two lines
are one expression``, with a fix per reading: `;` after the `}` (a statement of
its own) or the lines joined (one expression, said so), each shown as the edited
line; the join is not offered across a comment. The parse is unchanged — the
program above still prints `0`. A warning stops nothing, at every door, through
one new question, `Diagnostic::is_error`: `check` exits 0 and counts it, `run`
prints it to stderr before running, the debugger's `reload` and `p` refuse only
on an error (they used to stop on the first diagnostic of any kind), and the
editor shows it as a warning. Gates: the parser's
`an_operator_beginning_a_line_after_a_block_is_a_warning` (six constructs, five
operators, nested and unary operands, a closure body),
`an_operator_continuing_anything_but_a_block_is_not_warned_about`,
`the_warning_offers_each_reading_as_a_fix`; the CLI's
`an_operator_beginning_a_line_after_a_block_is_a_warning_that_does_not_stop_the_run`;
the LSP's `an_operator_after_a_block_is_a_warning_with_a_fix_for_each_reading`
(both fixes applied, each file clean, the two different); the debugger's
`a_warning_does_not_refuse_the_expression`. No program in the book or the corpus
had the shape. The new `control-flow/operator-after-block` (a `.trace`: the
warning on stderr, `0` on stdout) is quoted by control-flow.md where it used to
recommend `0 - 1`, and diagnostics.md, editors.md, cli.md and the extension
README no longer say the compiler has no warnings.

## 11. `Byte` is half a type

The `byte` input atomic produces a `Byte`
(`crates/praxis-input-parser/src/ast.rs:38`). A `Byte` prints, compares with
`<`, sorts, and can be a `Set` member. It has **no** `to_int()`, **no**
arithmetic (`Byte + Byte` is `expected Int, found Byte`, because an operator
settles on `Int` unless an operand is `Float` or `Text`), and **cannot be
written in an annotation** — `var x: Byte` is `N002`, because `BUILTIN_TYPES`
leaves it out on purpose (`crates/praxis-stdlib/src/prelude.rs`, the comment
above `BUILTIN_TYPES`). `praxis-typeck/src/data.rs:45` calls it "reserved but
not constructible", which the atomic contradicts. So a program that reads a
`byte` has a value it can only print, compare and store.

**Options.**
1. *Finish it:* bind `Byte` in the root scope, add `Byte.to_int()` and
   `Int.to_byte()` (faulting outside `0..=255`), decide whether arithmetic is
   `Byte`-closed or always widens.
2. *Retire it:* make `byte` produce `Int` the way `uint` does (the parse rule
   enforces `0..=255`, exactly as `uint`'s refuses a sign), and delete the `Byte`
   descriptor.
3. Leave it.

**Recommendation:** 2. It is what `uint` already does for the same reason, it
removes a type nobody can name, and nothing in the corpus or the book depends on
`Byte` beyond showing what `byte` returns. Either way, align
`CapKind::Numeric`'s doc comment (`crates/praxis-stdlib/src/capability.rs:50`,
which says `Int`, `UInt`, `Byte` and `Float` are numeric) and the book's
`Byte` mentions (`atoms.md`, `type-derivation.md`, `capabilities.md`, `heap.md`,
`control-flow.md`, the grammar appendix).

**Decided — option 2 — and fixed** ([ADR-166](../decisions/166-the-byte-atomic-reads-an-int-and-byte-is-retired.md)).
`byte` reads an `Int`, as `uint` does: the lexical reader answers
`AtomicValue::Int` for a decimal in `0..=255`, `AtomicClass::of` puts `byte`
with `int`, `uint` and `digit`, and the range stays the parse rule (`256` and
`-1` are still `expected byte`). The type is deleted rather than reserved, since
nothing can produce one: `ScalarType::Byte`, the `BYTE` descriptor and its
payload handle, `BuiltinTypeId::Byte`, `alloc_byte`/`as_byte`, MIR's
`ScalarKind::Byte`, and the runtime's `DebugSlotKind::Byte`/`ScalarValue::Byte`.
Each existed only to be refused, so four mappings became total —
`ScalarKind::alloc_symbol`/`load_symbol`, `DescriptorClass::of_scalar` and the
backend's `inline_scalar_load_of` — with the panics, the `BYTE_HAS_NO_WRAPPER`
essay and the tests that pinned the refusals gone with them. Retiring id 3
renumbers the built-in ids after it and shortens `RuntimeContext::descriptors`,
an ABI change that shares this round's `RUNTIME_ABI_VERSION` 21 (its changelog
line names both). `UInt` is untouched. Gates: the runtime's atomic test asserts
a `byte` is an `Int` (0 and 255; 256 and -1 refused); the input parser's
`every_atomic_the_design_requires_has_a_type` expects `Int`; the CLI's
`a_byte_is_an_int_whose_range_is_the_parse_rule` annotates one `Int`, adds,
sums and compares — `check` was `Y001 expected Int, found Byte` on that program
before — and still faults on `256`. Blessed `input-b/t-atom-types` only: its
diff is `found Byte` → `found Int`, twice. atoms.md, the grammar appendix,
type-derivation.md, capabilities.md, control-flow.md and heap.md (21
descriptors, five scalars) say what `byte` produces; §4.3 and §7.4 of the design
document still list `Byte`, and the ADR records the deviation.

## 12. Unused-binding warnings are in the design and not in the language

`technical-design.md` §15.2 lists "Unused binding warnings, configurable" as a
required first-release feature. The compiler emits no warnings at all, and the
book presents that as a property: "an underline in your editor is never
advisory" ([editors.md](../book/src/tooling/editors.md)).

**Options:** implement a warning severity (it touches `Severity`, the renderer,
the LSP's publish path, `check`'s exit code and the book's "always `error`"
sentences); or amend §15.2 to say the language has no warnings and why.
**Recommendation:** amend the design. The no-warnings rule is load-bearing in
three chapters and in the extension README.

**The premise has changed** (ADR-165, item 10): the language has a warning now,
and the severity, the renderer's summary, `check`'s exit code, `run`'s and the
debugger's gates and the editor path all handle one and are tested, and the
chapters that said "no warnings" have been rewritten. So the first option is
most of the way built, and the second would have to undo item 10. What is left
is the item's own question: whether an unused binding earns a warning, and how
it is configured. Still the user's to decide.

**Decided — add the warning, configured by naming only — and fixed**
([ADR-167](../decisions/167-a-binding-nothing-reads-is-a-warning-silenced-by-naming-it.md)).
`N011`, a warning in the Name block: a `var`, a parameter, a `for` variable or a
pattern's name — punned record fields included — that nothing reads. Writing
*through* a binding (`v[0] = 5`, `p.x = 2`) uses it; writing the name (`x =`,
`x +=`, `x min=`) does not, and earns `` `x` is assigned but never read ``.
Resolution now records which references are those writes
(`NameResolution::writes`, carried to `Analysis`), which it could not tell from
reads before. A bare pattern name that is a variant of the scrutinee's enum is
not a binding, so `None => 0` is silent, and a misspelt variant is warned
about. `_` and a `_name` are the only switch, and a file with an error gets no
`N011`. Both are stated once in `praxis_hir::unused_bindings`, which `check`,
`run` and the editor all call. Fixes by position: a `var` or parameter becomes
`_name`, a pattern name `_`, and a punned field leaves the pattern with its
comma. An assigned binding gets advice through the new
`Diagnostic::with_help`. The editor greys the binding out (`UNNECESSARY`).
§15.2 says "configured by naming". Gates:
- `praxis-hir`'s `unused_tests.rs`, seven tests: every binding form; every kind
  of read; name writes; the opt-outs; shadowing and payload-less variants; the
  error gate; each position's fix, applied and re-checked clean.
- the CLI's `an_unused_binding_is_a_warning_silenced_only_by_naming`: `check`
  exits 0, `run` runs, the named-out file is silent, and an erroneous one has
  no `N011`.
- the LSP's `an_unused_binding_is_greyed_out_and_its_fix_leaves_the_file_clean`.

None of these could compile before. Book changes:
- Renamed to `_` (the chapters' fences with them): `control-flow/descending-range`
  and `range-is-a-value`, `grid-graphs/around-and-counts`, `negative-weight`
  (its `.fault` blessed: the source text its temps quote) and `weighted`,
  `pipelines/sources`, `scalars/precedence`; `input-b/s-choice` drops the
  unread `name` from its record pattern instead.
- `records-enums/match-bare-name-binds` is now a `.trace` whose warning is the
  tell pattern-matching.md describes.
- Blessed, diffs read and warnings only: `debugger-b/expr-limits`,
  `expr-purity`, `expr-values`, `nonint-cap` and `nonint-panic`;
  `types-a/ask-the-compiler` and `row-result-types`.
- Added: `program-and-bindings/unused-binding`, quoted by a new bindings.md
  section.
- diagnostics.md (the `N011` row, two warnings), editors.md, control-flow.md
  and the extension README say what is true.
- Four LSP query fixtures read their bindings, so "clean" still means clean.

## 13. ADR-005 is "accepted" for a formatter that was deleted

`47ba04d` deleted `praxis-parser`'s `fmt` module ("The formatter is gone rather
than deferred") and said `docs/decisions/` stays exactly as it is.
[ADR-005](../decisions/005-formatter-lives-in-praxis-parser.md) still reads as
the current decision, and the design document's milestone plan (M1, M12) still
lists a formatter. `f2ae255` corrected §1 and §15.2 of the design document and
left the milestone plan as the plan it was.

**Options:** a short superseding ADR ("there is no formatter", pointing at
47ba04d and at the LSP test that pins `documentFormattingProvider` absent), or
nothing. **Recommendation:** the superseding ADR — it is the archive's own
mechanism and edits no existing record.

**Decided — the superseding ADR — and written**
([ADR-168](../decisions/168-there-is-no-formatter.md)). It supersedes ADR-005
in its entirety and says there is no formatter. It cites `47ba04d`, which
deleted the `fmt` module, and the rule that keeps the server from advertising
`documentFormattingProvider` and its range and on-type variants. That rule is
documented on `capabilities` in `praxis-lsp/src/server.rs` and pinned by
`the_handshake_completes_and_advertises_the_implemented_capabilities` in
`crates/praxis-cli/tests/lsp.rs`. ADR-005 is left as written. The design
document's remaining formatter lines (§13.1, §17.4, Milestones 1 and 12, §20.1)
describe the plan as it was, and the ADR records the deviation from them. No
code changed, so the gate is the existing capabilities test, which already
passes.

---

# Part C — the crash debugger

## 14. `p` refuses every closure and every prelude call

```text
Praxis crash> p xs.filter(|x| x > 3)
error: closure literals may capture and mutate — `p` rejects them
Praxis crash> p abs(zero - 5)
error: call to `abs` — `p` cannot prove a user function is read-only
```

So every pipeline that takes a closure — most of the catalog — and every numeric
helper is unavailable at the prompt. The second message is also wrong on its
face: `abs` is not a user function.

**Where.** `crates/praxis-debugger/src/purity.rs:163` (`TypedExpr::Call`) and
`:172` (`TypedExpr::Closure`).

**Fix.** (a) A call whose callee is a prelude helper backed by a runtime symbol
the ABI manifest marks free of mutation is as provable as a pure catalog method:
accept the numeric helpers (`abs`, `sign`, `min`, `max`, `clamp`, `gcd`, `lcm`,
`pi`, `e`); the graph helpers call back into closures and follow (b). (b) A
closure literal whose body passes the same gate — no assignment, no impure
method, no call the gate refuses — and that captures nothing it writes is
read-only; walk it rather than refusing it. Keep refusing user `fn` calls.
Fix the wording of the `Call` message either way. **Gate:** purity unit tests
for both acceptances and for a closure that assigns a captured binding (still
refused); a `.session` example in `debugger-b/` and the table in
[expressions.md](../book/src/debugger/expressions.md), "The read-only gate".

**Fixed**, both halves, and a hole beside them. (a) The manifest has no
mutation flag to read — `Effect` says allocates and faults, nothing more — so
the call side is an **accept list** in `purity.rs`, `read_only_prelude`: the
numeric helpers, `pi` and `e`, the collection constructors (a fresh object, a
list literal's kind of read-only) and the graph helpers; `out`/`dbg` are
refused as output and `panic`/`assert` as stopping the program, each by name,
and a prelude name added later is refused until someone lists it. Which symbol a
call names is read from the synthesized module's symbol table, not its spelling,
so the gate now takes a `Module` (the `TypeDb` and `NameTable` `build_pipeline`
already had). (b) A closure literal is walked like any block, so an assignment
in it — to a captured binding (named: ``the closure captures `steps`, which is
assigned``) or to a local — and an impure method are refused as they are
anywhere else. The hole: a closure *value* passed to a pure method,
`p queue.map(f)`, already passed the gate unchecked, and `f`'s body is the
program's and may write what it captured. Now any function-typed argument that
is not a literal is refused (``map` would call a closure value…``), a call
through a local holding one says so (``double` holds a closure…``), and a
function value as the answer has no readable form. No message calls a prelude
function a user function any more. Gates: `evaluate::tests` drives the gate
through real synthesized modules — `a_read_only_prelude_call_and_a_closure_literal_pass_the_gate`
(every accepted helper, nested literals, a literal in parens),
`a_closure_literal_that_mutates_is_refused`,
`a_closure_value_is_refused_wherever_it_would_run` and
`a_prelude_call_that_writes_or_stops_is_refused_by_name`. `debugger-b/expr-purity`
gained a closure local and seven commands, `bfs` with a literal among them,
which runs end to end in the crash generation; blessed, it is the only example
that moved, and its diff is those lines. expressions.md's transcript, table and
the paragraphs after it say what passes now. **Found on the way, not fixed:**
MIR picks a numeric helper by *name* before it checks for a local, so
`var abs = |n| n * 2` then `out(abs(3))` prints `3` — a silent wrong answer
outside the debugger.

## 15. `parser` always answers `<unknown parser>`

```text
Praxis crash> parser
expected: int
parser expression: <unknown parser>
```

Every parse fault, every time. The book has a paragraph explaining it away
([parser.md](../book/src/debugger/parser.md), "What the fault does not tell
you"), and for a program with several `read`s it is the one thing that would say
which one failed.

**Where.** `crates/praxis-runtime/src/parse_detail.rs:48` (the field the
renderer falls back from) and `crates/praxis-debugger/src/render.rs:523`.

**Fix.** Carry the failing plan node's source span into the plan (the parser
AST already has spans; `plan.rs` drops them), set it on the `ParseFail`, and
render the parser expression's source text. **Gate:** a `.session` example with
two `read`s where the second fails, asserting `parser` names it; update
[parser.md](../book/src/debugger/parser.md) and
[input/faults.md](../book/src/input/faults.md), which both quote the current
line.

**Fixed** as proposed. `ParserPlan` gained `spans`, one per node by the same
index, and `PlanBuilder::push_node` takes a node and its AST span together, so
a lowered plan cannot have one without the other; a plan built by hand (the
runtime's tests) may leave it empty, and `span_of` answers `None`. The runtime's
`walk` is now a wrapper around the old dispatch (`walk_node`) that writes the
node's span onto a failure coming back through it *if it has none*, so the name
is the innermost node whose own rule broke and no enclosing node renames it:
`int` when a token is not a number, `lines(int)` when a line has text left over,
the template when a literal between captures is missing — the choice and
deepest-failure rules are untouched, since they pick among failures that are
already named. `parser` prints the expression's text and its line —
`parser expression (line 4): lines(int)` — and a multi-line expression across
its lines; `<unknown parser>` is left only for a span-less plan. Gates:
`plan::tests::every_node_carries_its_parser_expressions_span`, the runtime's
`a_failure_names_the_parser_expression_whose_rule_broke` (both cases, and
`None` for a span-less plan), the renderer's
`parser_context_names_the_line_of_the_failing_expression`, and the new
`debugger-b/parse-which-read` — two `read`s of one input, the second failing,
and `parser` naming line 4. Blessed `debugger-a/parse-cmd`,
`debugger-b/parse-{depths,points,sections}` and `input-b/f-debugger`: each diff
is the one `parser expression` line. parser.md (the paragraph that explained
`<unknown parser>` away is the two-`read` example now, and "three limits" are
two), commands.md and input/faults.md say what `parser` names.

## 16. A `var` that a closure captures and writes is missing from `locals`

```praxis
var n = 1
var bump = || { n = n + 1 }
bump()
var xs = [1]
out(xs[n])
```

```console
  locals:
    bump: () -> Unit = <closure:1>
    xs: Vec[Int] = [1]
  temps:
    <tmp#2> @ "var n = 1" = <var-cell>
    …
```

`n` — the binding the fault is about, holding `2` — is not in `locals`, and its
cell renders as `<var-cell>` (`crates/praxis-runtime/src/var_cell.rs:50`).
[entering.md](../book/src/debugger/entering.md) documents it ("One binding form
still reads oddly").

**Fix.** List a cell-backed binding under its own name with the cell's current
value, and let `p n` bind it (through the cell). The slot is already
attributed: its provenance is `var n = 1`. **Gate:** a render test and a
`.session` example; then drop the paragraph from `entering.md`.

**Fixed** at the layer where a slot word becomes a value, so the renderer and
`p` needed no change. MIR's `bind_cell` gives the cell's slot the binding's
name and a new `LocalDebugKind::Cell(MirType)` carrying the *binding's* type —
the slot's own stays `Opaque`, because what it holds is the cell and a pass
that read it as an `Int` would treat the cell as the box. Codegen records such
a local as a user binding at that type with a new `DebugSlotKind::Cell`, and
`DebugLocalMeta::read` — the one door from a word to a value — answers a cell
slot with what the cell holds now, after asking the cell's own header whether
it was reclaimed (and answering `<uninit>` for a word that names something
other than a cell). The collector's post-sweep scan asks a new
`slot_object`, which names the cell rather than its value: a reclaimed cell's
payload is not a value. Debug metadata is Rust-side only (generated code
stores just the `FunctionDebugMeta` address), so there is no ABI bump. The
defect was a little wider than listed: a captured-and-written *parameter* or
`for` variable kept its arrival slot named `n`, showing the value it started
with as if it were current. Those two slots are now retired to anonymous temps
(`Function::retire_binding`); a pattern name's cell is built from the
scrutinee's slot, which is not the binding's, so it is left alone. Gates:
`debug::tests::a_cell_slot_reads_as_what_the_cell_holds_now` (the value, a write
through the cell, a collection, a non-cell word) and
`a_cell_slot_whose_cell_died_becomes_an_absence` (value still rooted, cell
not); MIR's `a_captured_and_written_binding_is_its_cells_slot` over a `var`, a
parameter, a `for` variable and a pattern name — one slot of the name, `Cell` at
a known type, the slot itself opaque; and the new `debugger-a/captured-binding`
session (`n: Int = 3`, `p n` answering `3`). No existing example moved.
entering.md shows the example where the paragraph apologized.

## 17. A missing map key faults as `index out of bounds`

`m["zebra"]` on a `Map` without that key prints `error: program faulted: index
out of bounds`. [debugger/faults.md](../book/src/debugger/faults.md) and
[collections.md](../book/src/language/collections.md) both apologise for it, and
`crates/praxis-runtime/src/abi.rs:4323` already says "a dedicated `MissingKey`
kind would read better".

**Fix.** A `FaultKind::MissingKey` raised by the map read, rendered as
`missing key`, ideally with the key: `missing key "zebra"`. Adding a variant is
an ABI-visible change if generated code compares kinds by value — check
`RUNTIME_ABI_VERSION`'s doc for whether it needs a bump. **Gate:** the
`map-missing-key` book examples change their first line; `book-bless
collections debugger-a` and read the diff.

**Fixed** ([ADR-164](../decisions/164-a-missing-map-key-is-its-own-fault-and-names-the-key.md)),
with the key: `error: program faulted: missing key: "zebra"`.
`FaultKind::MissingKey = 16` is appended, so nothing is renumbered, and
`praxis_map_index` is its one producer; it renders the key into the
`FaultMessage` slot `panic` already uses, in the debugger's form (`format_debug`),
so a `Text` key is quoted and `""` or `"36"` cannot be misread. **The bump is
owed, and taken: `RUNTIME_ABI_VERSION` 20 → 21.** Generated code only tests the
kind word for zero (ADR-102) and no `Effect` row changes, but the doc's second
class is about what generated code *or a host* can observe, and a v20 host
would read a kind value it has no variant for; nothing else this round spends a
bump, so this one owns it, and the two tests that pin the numeral moved with it
(the folded payload offset beside it is re-confirmed at 16). Gates: the
runtime's `a_map_index_faults_where_get_answers_and_a_counter_set_replaces`,
which pinned `IndexOutOfBounds` and went red, now asserts `MissingKey` and the
key; `a_missing_key_fault_names_the_key_as_the_debugger_shows_it` covers
`"zebra"`, `""` and `"36"`. Blessed `collections/map-missing-key`,
`debugger-a/missing-key`, and two the item did not list —
`debugger-a/heap-cmd` and `stdlib/catalog-map-index-fault`, both map
subscripts — each diff the first line alone. The faults chapter's table has a
`missing key: <key>` row and sixteen kinds, its section shows the key and stops
apologizing, and collections.md and the catalog's subscript example quote the
new line.

---

# Part D — language and stdlib additions

Each of these is a proposal: write an ADR first (the next free number is 169; if
several land in parallel, reserve numbers in `docs/decisions/README.md` as its
introduction describes), test it the way `AGENTS.md` asks — every feature,
extensively, unit and integration — and give it a book example. The
"Why" column is what the pass ran into; "AoC" names a puzzle where the absence
costs a workaround.

**Marked ⚠ — the book states the opposite as a choice.** Do not implement those
without the user agreeing to reverse it, and rewrite the sentence that states
the choice when you do.

| # | Proposal | Why | AoC |
|---|---|---|---|
| 18 | **Bitwise operations** — `Int` methods `bit_and`, `bit_or`, `bit_xor`, `shl`, `shr` (or operators; methods fit the catalog and need no precedence) | the language has none, and `wrapping_mul` is documented as existing *because* of that | 2024 d17, d22; 2021 d3, d16 |
| 19 | **`Int.rem_euclid(m)`** (non-negative remainder) and **`Int.pow(e)`** (checked) | `%` takes the dividend's sign, so wrapping a coordinate needs `((x % m) + m) % m`; there is no exponent operator | 2024 d14 |
| 20 | **`\{` and `\}` in templates** | a literal brace in input cannot be written in a template (`\{` is `I030`); the workaround is a capture, `{c:one_of("{")}`, which adds a field | 2023 d19 |
| 21 | **Integers in other bases** — `hex`/`bin` atomics, or `Text.int_radix(r) -> Option[Int]` | binary and hex fields are common and have no parser | 2021 d3, d16; 2023 d18 |
| 22 | **`contains(x)` on `Iterable[T]`**, `T` equatable ⚠ | `v.any(\|y\| y == x)` is the spelling; collections.md lists `Vec.contains` as deliberately absent | everywhere |
| 23 | **`Vec.pop()` and `Vec.last()`**, both faulting on empty ⚠ | stack algorithms use a `Deque`; collections.md lists `pop` as absent | 2022 d5, bracket matching |
| 24 | **`min_by_key(f)` / `max_by_key(f)`** | `sorted_by_key` exists; `min_by` takes a less-than comparator, which is easy to get backwards | everywhere |
| 25 | **Match guards**, `P if cond => …` | today a parse error with a cascade (item 9); the book says "match on the condition" | — |
| 26 | **Negative integer literal patterns**, `-1 => …` | today a parse error with a cascade; a pattern has no operators, so this is a literal token in pattern position only | — |
| 27 | **`combinations(k)`** or **`pairs()`** on a sequence | all-pairs loops are written by hand with two indices | 2020 d1; 2024 d8 |
| 28 | **`step_by(n)`** on a sequence | "a `Range` with a step" is listed as absent | — |
| 29 | **Set algebra** — `union`, `intersection`, `difference` ⚠ | collections.md says "a `filter` over one and `to_set()` on the result is the spelling" | 2022 d3 |
| 30 | **`Option.unwrap_or(v)`** ⚠ | a two-arm `match` for a default; enums.md says "There are no methods on an `Option`" | everywhere |
| 31 | **`components` and `topo_sort` graph helpers** | `technical-design.md` §6.5 lists both as initial algorithms and says they "remain unimplemented" | 2024 d5; 2023 d25 |
| 32 | **`Counter.most_common(n)`** | `to_vec().sorted_by_key(\|p\| 0 - p.1).take(n)` | — |
| 33 | **`Deque.rotate(n)`** ⚠ | listed as absent in collections.md | 2018 d9 |

Notes that apply to several:

- **A catalog row is the whole job for most of these** (18, 19, 22–24, 27–29,
  32, 33): a `MethodEntry` in `crates/praxis-stdlib/src/builtins.rs`, a wrapper
  row in `abi.rs` and its `praxis_*` implementation, or an intrinsic the MIR
  pipeline recognizer fuses. The pipeline rows in particular must say whether
  they are a barrier; `chunks`/`windows` (ADR-149) are the most recent model.
  Every new row must appear in [method-catalog.md](../book/src/language/method-catalog.md),
  whose counts (157 rows, 39 pipeline rows) will move.
- **25 and 26 absorb item 9** if accepted, and touch exhaustiveness. A guarded arm covers nothing (ADR-055's
  usefulness check must treat it as non-covering), and a negative literal is one
  more `Int` constructor. 26 also has to decide what `- 1` with a space means.
- **20 is mostly a scanner change** in `crates/praxis-syntax`'s template rule
  and `crates/praxis-input-parser/src/scan.rs`, and the extension's grammar test
  (`crates/praxis-cli/tests/grammar.rs`, `the_template_escapes_are_the_ones_the_scanner_accepts`)
  will fail until `editors/vscode/syntaxes/praxis.tmLanguage.json` learns the
  escape — which is that test working.

## Part D, as decided

The user answered every item on 2026-10-26, choosing the recommended option
each time except item 21, where the answer was both halves. ADR numbers
169–184 went to them in order, one per item, and every item below has its
**Fixed** line.

**18. Bitwise operations — fixed** ([ADR-169](../decisions/169-a-bit-operation-is-a-method-on-the-word.md)).
Five `Int` methods, not operators: `bit_and`, `bit_or`, `bit_xor`, `shl`, `shr`.
They read the 64-bit two's-complement word; `shl` drops bits past 63 (so
`1.shl(63)` is the sign bit), `shr` copies the sign in (the floor of `x / 2^n`),
and a count outside `0..=63` faults `IntOverflow` in either direction. No
`bit_not` (`bit_xor(-1)`), no `count_ones`. numbers.md's two "no bitwise
operators" sentences are rewritten, and `wrapping_mul` no longer claims to be
unwritable. Gates: `jit::the_bit_combinations_read_the_twos_complement_word`,
`a_shift_drops_bits_left_and_keeps_the_sign_right`,
`a_shift_count_the_word_does_not_have_is_an_overflow` (all three failed first);
`runtime::abi::a_shift_count_is_a_bit_position_of_the_word`,
`the_bit_wrappers_answer_the_word_and_fault_on_a_count_it_lacks`;
`stdlib::abi::a_bit_combination_cannot_fault_and_a_shift_remainder_or_power_can`;
`builtins::the_bit_and_power_rows_are_pure_int_by_int`. Book:
`scalars/bits` and `scalars/shift-out-of-range` under numbers.md's new "Powers
and bits"; corpus: `adr169_bits_and_powers` (AoC 2024 day 22's secret step,
against the puzzle's published sequence).

**19. `rem_euclid` and `pow` — fixed** ([ADR-170](../decisions/170-a-remainder-that-always-fits-does-not-fault-and-a-power-is-checked.md)).
`rem_euclid(m)` answers in `0..|m|` and faults only `DivByZero`; unlike `%` it
answers `Int::MIN.rem_euclid(-1)` with `0`, because a remainder in range always
fits. `pow(e)` is checked like `*` over the whole `i64` exponent (no `u32`
truncation), and a negative exponent faults `NoAnswer`. No `checked_pow`, no
`div_euclid`. Gates: `jit::a_euclidean_remainder_is_never_negative` and
`a_power_is_checked_and_a_negative_exponent_has_no_answer` (both failed first);
`runtime::abi::power_agrees_with_repeated_multiplication`,
`power_reads_the_whole_exponent_and_refuses_a_negative_one`,
`a_euclidean_remainder_fits_where_the_quotient_does_not`. Book:
`scalars/rem-euclid`, `scalars/pow`, `scalars/pow-negative-exponent`. The catalog
chapter's count is 164, and its gate learned to write `171st`.

**20. `\{` and `\}` in templates — fixed**
([ADR-171](../decisions/171-a-literal-brace-in-a-template-is-escaped.md)). Both
are a literal brace and add no field; a lone `}` stays literal. The change is the
interior scanner's escape table and the VS Code grammar — **not** the outer
lexer, which this handover (and the question put to the user) expected to need
one: `praxis_syntax::template` already lets `\` hide the next scalar, and the
"unterminated text literal" a probe showed came from the probe's input string
`"a{b 3"`, whose `{` is an interpolation hole. The grammar gate dropped `{`/`}`
from its near-misses and gained the reverse check (every escape the scanner
takes is painted). Gates: `scan::an_escaped_brace_is_literal_text_beside_a_capture`,
`jit::a_template_reads_an_escaped_brace_as_text`,
`grammar::the_template_escapes_are_the_ones_the_scanner_accepts` (all failed
first). Book: `input-a/template-brace-escape` in templates.md's Escapes, the
grammar appendix, design §7.2; corpus: `adr171_template_brace_escapes` (AoC
2023 day 19's parts).
**21. Integers in other bases — fixed, both halves**
([ADR-172](../decisions/172-a-number-in-another-base-is-an-atomic-and-a-method.md)).
`hex` and `bin` atomics: an unsigned run of the base's digits (hex in either
case) as an `Int`, no sign, no prefix, a run past `Int`'s range a mismatch;
§7.4's closed list is twelve. `Text.int_radix(r) -> Option[Int]`: `int()` in base
`r` — trimmed, an optional `-`, no prefix — faulting `InvalidSize` for `r`
outside `2..=36`. Both read through one `lexical::take_radix_run`. The VS Code
grammar learned both atomics. Gates:
`jit::int_radix_reads_a_whole_trimmed_number_in_its_base`,
`int_radix_outside_two_to_thirty_six_is_an_invalid_size`,
`the_hex_and_bin_atomics_read_their_digits_as_an_int`,
`the_hex_and_bin_atomics_refuse_a_sign_a_prefix_and_an_overflow` (all four
failed first); `lexical::a_radix_run_is_the_bases_digits_and_an_allowed_sign`,
`hex_and_bin_read_an_unsigned_run_as_an_int`;
`builtins::int_radix_is_int_with_a_base_and_can_fault`; the three
every-atomic sweeps grew to twelve. Book: `input-a/atom-hex-bin` under a new
"Numbers in other bases" in atoms.md, and `atom-tour` runs all twelve; corpus:
`adr172_other_bases` (AoC 2021 day 3, 2023 day 18's decoding).
**22. `contains` — ⚠ reversed with the user's yes, and fixed**
([ADR-173](../decisions/173-membership-is-a-row-on-each-receiver-that-has-members.md)).
Concrete rows, `Vec.contains(T)` and `Deque.contains(T)` with `T` bounded by
`==` (a `Vec` of closures is `Y004` at `check`), and `Range.contains(Int)`. A
generic `Iterable.contains` is not possible: ADR-127 decision 1 refuses a
concrete row beside a generic one, and `Map.contains` asks about keys where a
`Map`'s item is a pair. The sequence rows compare structurally; the range row
reads the same interval `for` walks — including the pre-existing loss of
`Int::MAX` from `..=Int::MAX`, which is reported separately rather than made a
disagreement. collections.md's "no `contains`" and "A `Range` has no methods at
all" are rewritten; `vec-has-no-contains` became `vec-has-no-insert`, and
`range-has-no-methods` became `range-has-no-len`. Gates:
`jit::a_sequence_contains_by_structural_equality`,
`a_range_contains_what_it_iterates`,
`infer_tests::contains_asks_for_an_element_equality_can_compare` (all failed
first); `range::contains_is_exactly_what_get_walks`;
`runtime::abi::a_sequence_contains_by_value_not_by_reference`;
`builtins::membership_is_a_concrete_row_on_each_receiver_that_has_members`.
Book: `collections/contains`, `contains-needs-equality`; corpus:
`adr173_contains` (AoC 2018 day 1 part 2).
**23. `Vec.pop` and `Vec.last` — ⚠ reversed with the user's yes, and fixed**
([ADR-174](../decisions/174-a-vec-is-a-stack.md)). `pop()` mutates and `last()`
does not; both answer `T` and fault `EmptyCollection` on an empty vector, as
`Deque.pop_back` does. `first`, `insert` and `remove` stay absent. A `pop` inside
a `for` over the same vector ends the loop early, because the loop re-reads the
length — no change needed, now pinned. collections.md's two absence sentences
are rewritten and the Vec table and catalog gain the rows. Gates:
`jit::pop_removes_the_last_element_and_last_reads_it_in_place`,
`pop_and_last_on_an_empty_vec_fault_empty_collection`,
`a_vec_popped_inside_its_own_loop_ends_the_loop`,
`a_vec_is_a_stack_of_any_element_type` (all four failed first);
`runtime::abi::pop_shortens_and_last_does_not_and_both_fault_when_empty`;
`builtins::a_stacks_two_reads_differ_only_in_purity`. Book:
`collections/vec-stack`, `vec-pop-empty`, and the `vec-stack-debugger` session
(`p` takes `last()` and refuses `pop()`); corpus: `adr174_vec_as_a_stack` (AoC
2022 day 5's crane).
**24. `min_by_key` and `max_by_key` — fixed**
([ADR-175](../decisions/175-a-by-key-sink-keeps-the-first-of-a-tie.md)).
Both take `sorted_by_key`'s `(T) -> K` closure, `K` orderable (`Y006`
otherwise), and answer the element; a tie keeps the first for both, as `min_by`
and `max_by` do; an empty sequence faults `EmptyCollection`. Fused sinks: the
key runs once per element, the best element and its key sit in two `Gc` slots,
and keys compare through `Inst::ValueCmp`. Gates:
`jit::by_key_answers_the_element_and_keeps_the_first_of_a_tie`,
`by_key_orders_by_any_orderable_key_over_any_element`,
`by_key_on_nothing_is_an_empty_collection_and_a_key_fault_propagates`,
`by_key_fuses_with_the_chain_in_front_of_it` (all four failed first);
`infer_tests::a_by_key_sink_orders_by_the_key_and_asks_nothing_of_the_element`.
Book: `pipelines/by-key`, the sink tables and the empty-sequence paragraphs;
corpus: `adr175_by_key` (AoC 2022 day 1).
**25. Match guards — fixed**
([ADR-176](../decisions/176-a-guarded-arm-covers-nothing.md)). `pattern if
cond => body`: a `MATCH_GUARD` holding one `Bool` expression in the arm's scope,
tried after the pattern matched; false goes to the next arm's test. A guarded arm
covers nothing — it never joins ADR-055's matrix, so it satisfies no
exhaustiveness and makes no later arm unreachable, and is itself checked for
reachability. The debugger's `p` walks guards. Absorbs item 9's guard refusal;
`MatchArm::is_unreadable` no longer counts a guard. Gates:
`parse::a_match_guard_is_the_arms_condition_and_the_match_parses`,
`infer_tests::a_match_guard_is_a_bool_that_sees_the_patterns_bindings`,
`coverage_tests::a_guarded_arm_covers_nothing_and_can_itself_be_unreachable`,
`jit::a_false_guard_falls_through_to_the_next_arm`,
`a_guard_sees_the_payload_and_runs_only_after_its_pattern_matches` (all failed
first); `check::a_match_guard_checks_as_the_arms_condition`;
`purity::rejects_an_impure_call_in_a_match_guard`. Book:
`records-enums/match-guard`, `match-guard-not-covering` under a new "Guards" in
pattern-matching.md, the grammar appendix, design §4.6; corpus:
`adr176_match_guards` (AoC 2020 day 2).
**26. Negative integer literal patterns — fixed**
([ADR-177](../decisions/177-a-negative-literal-is-one-pattern-token-pair.md)).
`-1`, the `-` against the number, is one literal pattern (`Pattern::is_negated`),
one more `Int` value to coverage; `- 1` with a space is one `P001` whose fix is
`-1`; `-9223372036854775808` is `Y013` as in an expression. Absorbs item 9's
`-1` refusal. Inference now reads a literal pattern's literal token rather than
its first token, which would have been the `-`. Gates:
`parse::a_negative_literal_pattern_parses_and_a_spaced_one_is_one_report`,
`jit::a_negative_literal_pattern_tests_its_value`,
`infer_tests::a_negative_literal_pattern_is_an_int_constructor` (all failed
first); `ast_tests::a_negative_literal_pattern_is_a_negated_literal`. Book:
`records-enums/match-negative-literal`, `match-negative-literal-spaced`, the
grammar appendix and the diagnostic index; corpus:
`adr177_negative_literal_patterns` (AoC 2015 day 1).
**27. `pairs` and `combinations` — fixed, both**
([ADR-178](../decisions/178-a-selection-is-a-barrier-on-the-groupings-model.md)).
`pairs() -> Vec[(T, T)]` and `combinations(k) -> Vec[Vec[T]]`, in index order;
`combinations(0)` is `[[]]` and a `k` past the length `[]`. Barriers on
`chunks`' model — no bound on `T`, elements shared, the outer `Vec` labelled at
every length — and both fault `InvalidSize` on a negative `k` or on an answer
larger than `VecExtent::MAX_ITEMS` (ADR-041: a fault, not an abort). Gates:
`jit::pairs_answers_every_index_ordered_pair_once`,
`combinations_answers_index_ordered_subsequences`,
`combinations_of_a_negative_size_or_an_unservable_count_is_an_invalid_size`,
`pairs_and_combinations_share_their_elements` (all four failed first);
`runtime::abi::combinations_are_every_increasing_index_set_in_order`,
`a_combination_count_past_the_extent_is_refused`;
`builtins::the_selections_are_unbounded_barriers_that_can_fault`. Book:
`pipelines/pairs-combinations`; corpus: `adr178_pairs_and_combinations` (AoC
2020 day 1, 2024 day 8).
**28. `step_by` — fixed**
([ADR-179](../decisions/179-a-stride-is-a-fused-stage.md)). `step_by(n)` on
every iterable keeps positions 0, n, 2n, … of what reaches it, as a fused stage
with its own counter (so it strides through a `filter`'s survivors and a
`flat_map`'s flattened stream); a step of zero or less faults `InvalidSize`,
checked once before the loop by a new `praxis_raise_invalid_size`, so an empty
source refuses it too. A `Range` has no step of its own. collections.md's "There
is no step or stride form" and "a `Range` with a step" absence are rewritten.
Gates: `jit::step_by_keeps_every_nth_element_from_the_first`,
`step_by_counts_the_sequence_that_reaches_it`,
`a_step_of_zero_or_less_is_an_invalid_size_before_anything_runs` (all three
failed first); `mir::step_by_is_fused_and_its_guard_is_outside_the_loop`;
`abi::the_step_refusal_is_a_raise_like_the_empty_collection_one`. Book:
`collections/range-step`, `step-by-zero`; corpus: `adr179_step_by` (AoC 2020
day 3).
**29. Set algebra — ⚠ reversed with the user's yes, and fixed**
([ADR-180](../decisions/180-set-algebra-answers-a-new-set.md)).
`Set[T].union`, `intersection` and `difference`, each taking a `Set[T]` and
answering a **new** `Set[T]`; pure, so they chain and `p` evaluates them. Not on
`BitSet`, and no `symmetric_difference` or `is_subset`. collections.md's "There
are no set operations" is replaced by the rows and an example. Gates:
`jit::set_algebra_answers_either_both_and_only_the_receivers`,
`set_algebra_answers_a_new_set_and_leaves_its_operands_alone`,
`set_algebra_compares_members_by_value` (all three failed first),
`set_algebra_keeps_its_members_across_collections`;
`runtime::abi::set_ops_are_either_both_and_the_receivers_alone`;
`builtins::set_algebra_is_three_pure_rows_from_two_sets_to_a_new_one`. Book:
`collections/set-algebra`; corpus: `adr180_set_algebra` (AoC 2022 day 3).
**30. `Option.unwrap_or` — ⚠ reversed with the user's yes, and fixed**
([ADR-181](../decisions/181-an-option-has-one-method-and-it-is-a-default.md)).
`Option[T].unwrap_or(T) -> T` and no other row: no `unwrap`, `is_some`,
`is_none` or `?`, which stay `Y110`. The HIR bridge maps the one canonical
`Option` def to `TypePattern::Option`, so a program's own enum still has no
methods; the wrapper reads the tag, so runtime-built Options (`Map.get`,
`Text.int`) read as program-built ones do. enums.md's "There are no methods on
an `Option`" is rewritten with the reason the others stay absent. Gates:
`jit::unwrap_or_answers_the_payload_or_the_default`,
`unwrap_or_answers_the_payload_itself`,
`infer_tests::an_option_has_unwrap_or_and_nothing_else` (all three failed first);
`catalog::the_prelude_option_bridges_to_an_option_pattern`;
`runtime::abi::unwrap_or_answers_the_payload_or_the_default_it_was_handed`;
`builtins::an_option_has_one_row_and_it_is_unwrap_or`. Book:
`records-enums/option-unwrap-or`; corpus: `adr181_option_unwrap_or` (AoC 2024
day 1 part 2).
**31. `components` and `topo_sort` — fixed**
([ADR-182](../decisions/182-a-whole-graph-helper-takes-every-node.md)).
Both take the node list where a walk takes a start (`GraphParam::Nodes`, with
the key requirement moved to the list's element). `components` floods from each
listed node no earlier group took, in list order; `topo_sort` is Kahn's
algorithm taking the earliest-listed ready node first, and faults `NoAnswer` on
a cycle or an edge to an unlisted node, keeping ADR-157's Option-iff-goal rule.
§6.5's "remain unimplemented" is rewritten. Gates:
`jit::components_partition_the_nodes_in_list_order`,
`topo_sort_takes_the_earliest_listed_ready_node`,
`topo_sort_of_a_cycle_or_an_unlisted_node_has_no_answer` (all three failed
first); `graph::components_partition_what_the_listed_nodes_reach_in_list_order`,
`a_topological_order_takes_the_earliest_listed_ready_node`;
`infer_tests::a_whole_graph_helper_asks_for_a_key_of_the_listed_nodes_element`;
`prelude::a_graph_helper_takes_a_start_or_the_nodes_and_then_only_functions`.
Book: `grid-graphs/components-and-topo-sort`, `topo-sort-cycle`; corpus:
`adr182_components_and_topo_sort` (AoC 2024 day 12, 2018 day 7).
**32. `Counter.most_common` — fixed**
([ADR-183](../decisions/183-the-most-common-counts-come-first-and-a-tie-goes-to-the-key.md)).
`most_common(n) -> Vec[(T, Int)]`, largest count first, all of them when `n`
exceeds the keys, a tie going to the key that sorts first (the order `keys()`
walks, so two counters with the same counts answer the same pairs — not
insertion order, which a `Counter` does not keep); a negative `n` faults
`InvalidSize`. The pairs use a runtime `(?, Int)` tuple schema whose null key
slot agrees with the compiler's tuples. Gates:
`jit::most_common_answers_the_largest_counts_first_and_breaks_ties_by_key`,
`most_common_does_not_depend_on_the_order_keys_were_counted_in`,
`most_common_of_a_negative_count_is_an_invalid_size` (all three failed first),
`a_most_common_pair_is_the_tuple_the_compiler_would_build`;
`runtime::abi::most_common_rows_sort_by_count_and_keep_key_order_for_ties`;
`tuples::the_counted_schema_is_an_unknown_key_and_an_int`;
`builtins::most_common_answers_key_count_pairs_and_can_fault`. Book:
`collections/counter-most-common`; corpus: `adr183_most_common` (AoC 2016
day 6).
**33. `Deque.rotate` — ⚠ reversed with the user's yes, and fixed**
([ADR-184](../decisions/184-a-deque-turns-in-place-and-the-sign-is-the-direction.md)).
`Deque[T].rotate(Int)` mutates: a positive `n` moves the back element to the
front `n` times, as Python's does, a negative one the front to the back; `n` is
taken modulo `len()` (any `Int`, `Int::MIN` included), and an empty deque is
unchanged. One signed row rather than a direction-named pair, because `Grid`'s
`rotate_left`/`rotate_right` answer copies. collections.md's absence is replaced
by the row and an example. Gates:
`jit::rotate_moves_the_back_to_the_front_for_a_positive_count`,
`rotating_an_empty_deque_is_a_no_op`, `rotate_changes_the_deque_in_place` (all
three failed first); `runtime::abi::a_rotation_is_that_many_single_moves`;
`builtins::a_deque_rotates_in_place_through_one_signed_row`. Book:
`collections/deque-rotate`; corpus: `adr184_deque_rotate` (AoC 2018 day 9, all
six examples).

---

# Part E — gates and tooling

## 34. A gate for chapter fences against the files they quote

**This is the one that matters.** Every one of the forty documentation errors
`f2ae255` fixed survived `book-verify`, because `verify.sh` checks each example
against its expectation file and nothing checks that the *chapter* still quotes
them. Four debugger transcripts predated a rendering change; three chapters
described a diagnostic split ADR-133 had removed; tables lagged the catalog.

What the pass did by hand, and what a gate should do:

1. For every ` ```praxis ` fence in `docs/book/src/`, require it to equal (after
   trimming trailing whitespace) the contents of some `.px` under
   `docs/book/examples/`, or to be a contiguous substring of one.
2. For every ` ```text ` / ` ```console ` fence, drop leading `$ ` command lines
   and require the rest to equal or be contained in an expectation file — `.out`,
   `.err`, `.fault`, `.fault-head`, `.trace`, `.in` — or in a `.session` file
   **annotated with its `.cmds`**: insert each command after the
   `Praxis crash> ` prompt it was typed at, since the session does not echo it.
3. Some fences are legitimately neither: syntax templates (`{Type}: {value}`),
   grammar productions, LSP hover payloads, TUI screenshots, and fragments
   such as `var v = Vec()`. At `f2ae255` that is 18 `praxis` fences and about 50
   output fences. Mark them explicitly — an info-string attribute such as
   ` ```praxis,fragment ` or ` ```text,excerpt ` (mdBook passes attributes after
   a comma through as classes) — so an unmarked fence that matches nothing is a
   failure.
4. Also fail on a broken relative link or `#anchor`. mdBook's heading ids are
   the lowercased heading text with code spans unwrapped, alphanumerics, `_` and
   `-` kept, whitespace turned into `-`, and everything else dropped. `f2ae255`
   fixed the one broken anchor the book had.

Write it as a Rust integration test beside
`crates/praxis-cli/tests/design_doc.rs` rather than a script, so `just ci` runs
it with no new toolchain (the same reason the extension's drift checks are Rust
tests). It needs no binary — it compares files.

A second, cheaper gate in the same test: the method-catalog tables against
`praxis_stdlib::builtin_catalog()`, and the diagnostic index against the
`DiagCode` registry. Both were compared by hand in this pass; the catalog had
drifted by two rows and the index by three messages.

**Fixed**, all of it, as four tests in `crates/praxis-cli/tests/book.rs` (the
file item 37 started), each with a test of its own reader beside it.
`every_fence_in_the_book_quotes_an_example` holds every ```praxis, ```text and
```console fence to the examples as proposed, with three refinements. A
`.session` counts both as recorded (a reader piping the commands in, which is
how `breakpoints.md` shows one) and with each `.cmds` line typed after its
prompt; a console fence's output is matched run by run between its `$ ` lines,
and one of commands alone has nothing to compare; and `{{#include}}` is a quote
if the file is there. The marks are `excerpt` and `fragment`, and `excerpt` is
*checked*: its lines must be one file's, in order, with gaps — so a transcript
cut to the lines a paragraph is about still cannot drift. A mark is held to what
it says both ways (an `excerpt` that quotes whole, or a `fragment` that quotes
or elides, is told to change it), and an unknown mark is refused. At this tree
the gate marked 4 excerpts and 61 fragments (14 of them `praxis`: syntax shapes,
partial programs) and turned 9 fences into quotes: item 39's, a `depth`
recursion in noninteractive.md that is now the `recursion-limit` example it
duplicated, and seven one-line diagnostics nothing had checked — six in
collections.md and enums.md's bare-`Step` `Y124` — which are now examples,
`collections/{bitset-type-argument,set-has-no-subscript,subscript-two-receiver-kinds,counter-has-no-updating-store,range-has-no-methods,vec-has-no-contains}`
and `records-enums/match-variant-without-its-payload`, each producing exactly
the line the chapter prints. `every_link_in_the_book_reaches_its_target` checks
374 relative links and their anchors by mdBook's id rule (repeats get `-1`,
`-2`); it finds `f2ae255`'s one broken anchor, `scalars.md#escapes`, in the
tree before it. `the_method_catalog_chapter_is_the_catalog` finds every
`builtin_catalog()` row exactly once under its receiver (the pipeline's under
`## The pipeline`, subscripts by their spelling) and compares the signature, the
result, **Mutates** against purity, **Allocates** and **Faults** against the
manifest — **Faults** only for a row with a wrapper, since the chapter says a
fused row's is what the fused code does — and the four counts its prose states,
in digits and in words. **What it does** is not compared: it is edited from the
row's `doc`, which carries ADR and section references (`(ADR-086)`, `(D1)`)
that LSP hover shows to users verbatim — worth a look on its own.
`the_diagnostic_index_is_the_registry` finds every `DiagCode::ALL` code once,
in its category's section, and no row for an unregistered one; and since a
message is built where it is raised rather than stored with its code, it checks
every `error[CODE]: …` line of every `.err` in the book against the forms that
code's row lists (`{…}` and `…` match anything; a list trailing off in a bare
`…` is open). That found two gaps nobody had listed: `N010`'s full message was
split across two code spans and fit neither, and `I014`'s skip-policy message
was missing — both rows now carry the forms. Against the chapters as they were
before `f2ae255`, the catalog gate names `chunks`, `windows` and all four counts
and the index gate names `Y003`, `I028`'s two messages and the `I014` gap; the
fence gate names the two stale transcripts in expressions.md. The book's
README, the justfile's book section and `verify.sh`'s header say what the marks
are and that `cargo test` holds the chapters to the files.

## 35. Version strings in the docs are not moved by `set-version.sh`

`scripts/set-version.sh` rewrites the sixteen versions in `Cargo.toml`, and
nothing else. The install chapter printed `praxis 0.2.0` and named
`praxis-0.2.0.vsix`, `editors/vscode/DEVELOPING.md` the same `.vsix`, and two
chapters said "`0.2.x` of the extension" — all a release behind. Either have the
script rewrite them, or add a test (beside
`the_docs_advertise_the_extension_id_the_manifest_carries` in
`crates/praxis-cli/tests/grammar.rs`) that every `praxis X.Y.Z`,
`praxis-X.Y.Z.vsix` and "`X.Y.x` of the extension" in the docs matches the
workspace version. The test is better: it also catches a hand-written one.

**Fixed** with the test. Gate 14 in `grammar.rs`,
`the_docs_print_the_version_this_release_carries`, reads the version from the
build and the extension's manifest rather than spelling it, and checks the
three shapes in the files gate 13 reads (the root and extension READMEs,
`DEVELOPING.md`, every chapter): `praxis X.Y.Z` against the compiler,
`praxis-X.Y.Z.vsix` against the *extension's* version, since its patch is free
and the package is named after it, and "`X.Y.x` of the …" against the shared
minor. It found one more `f2ae255` had missed — `DEVELOPING.md` still said
`0.2.x` of the extension belongs to `0.2.x` of the workspace — and each shape,
set back to `0.2` in install.md, fails it. `the_version_reader_takes_three_parts_and_no_more`
pins the reader (`0.3.x`, `0.3` and `0.3.0.1` are not versions).
`set-version.sh` now prints the command that names every version to move by
hand, and `DEVELOPING.md`'s release steps say so.

## 36. The site's benchmark table is hand-written

`www/README.md` says "every count on the page is produced by running
something", and `www/tools/capture.py` does produce the snippets, the
terminals and the book counts — but the benchmark table and the "fixed cost is
between N% and M%" sentence are typed into `index.html`. They had fallen a sweep
behind `benchmarks/REPORT.md`; `f2ae255` copied the current rows across.
Generate both from `benchmarks/results.json` in `capture.py`, the way
`report.py` renders `REPORT.md`, with `data-` markers like the stat spans.

`capture.py` also has no way to refresh the counts without re-recording the
debugger session (its README warns against re-running the capture for an
unrelated change, because the recording changes every time). Add a
`--stats-only` mode that runs `book_stats` and `check_snippets` and nothing else.
It also runs `main()` at import, so nothing can reuse its functions; guard it.

**Fixed**, all three, and the four figures above the table with them: they were
typed too, and two were stale — `5×` faster than CPython where the sweep says
5.7, and `1.09×` its peak resident set, ADR-129's figure, where this sweep says
1.01. `capture.py`'s `bench_stats` computes every number in the speed section
the way `report.py` does, with its `ORDER` and `fmt_time` (imported, so
`report.py`'s `main()` is guarded too), and writes the table into
`<tbody data-bench="rows">` and the figures, the Python version, the benchmark
and repetition counts and the fixed-cost percentages into `data-bench` spans —
the `data-stat` mechanism, now one `fill` helper for both. Two figures are
claims as well as numbers (faster than CPython, slower than Rust), and a sweep
that falsifies either stops the capture. `--stats-only` re-runs the snippets
and re-counts the book and the sweep, and records nothing; `main()` is guarded.
Run against the current sweep, the table came out byte-identical to the
hand-written one. Gate: `book::the_sites_benchmark_figures_are_the_sweeps`
recomputes every figure from `results.json` in Rust and compares the page, so a
sweep nobody carried onto the page fails `cargo test`; it fails on the page as
`f2ae255` left it (no markers), and on each stale figure put back. The book's
counts are deliberately not gated — every new example would have to touch the
site. `www/README.md` and `benchmarks/README.md` say when to run `--stats-only`.

## 37. `verify.sh` fails with a relative `PRAXIS`

```console
$ PRAXIS=target/debug/praxis ./docs/book/examples/verify.sh getting-started
FAIL     docs/book/examples/getting-started/count-lines.px — expected success, exited 127
         ./docs/book/examples/verify.sh: line 117: target/debug/praxis: No such file or directory
```

The script `cd`s into each example's directory before running it, so a relative
binary path stops resolving. `just book-verify` passes an absolute one, which is
why CI never sees it. Resolve `PRAXIS` to an absolute path once at the top.

**Fixed** as proposed: after the binary is chosen, a path with a slash that is
not absolute is prefixed with the starting directory, and a bare name is looked
up on `PATH` — `PRAXIS=praxis` would otherwise have become `$PWD/praxis`. Gate:
`book::verify_sh_runs_with_a_relative_praxis`, a new integration test file for
the book's gates, which runs `verify.sh intro` (a success, an input and a crash
session) with `PRAXIS` written relative to the binary's own grandparent, so it is
relative wherever the target directory is. It failed with three exit-127s before
the change.

## 38. Two code comments say what the code does not

- `crates/praxis-stdlib/src/capability.rs:50`: `Numeric` — "`Int`, `UInt`, `Byte`
  and `Float` are". `UInt` has no values at all, and a `Byte` has no arithmetic
  (item 11).
- `crates/praxis-typeck/src/data.rs:45`: "`UInt` and `Byte` are reserved but not
  constructible" — `byte` constructs a `Byte`.

Resolve with item 11.

**Fixed with item 11.** `CapKind::Numeric`'s doc says what `supports_numeric`
does: `Int` and `Float`, and the reserved `UInt` no program can construct.
`praxis-typeck`'s says `UInt` is reserved and unconstructible and `Byte` is no
type at all. The capability module's header list and the two `supports_*`
docs lost `Byte` with the code.

## 39. A book example omits the comments its file has

[pattern-matching.md](../book/src/language/pattern-matching.md)'s `fn cell`
fence is `docs/book/examples/records-enums/match-a-grid-cell.px` minus its two
comment blocks. The code and the output agree, so this is cosmetic, but it is
the one `praxis` fence that matches no file and is not a fragment, and item 34's
gate will flag it. Quote the file whole, or mark the fence.

**Fixed** by quoting the file whole, comments and all; they say what the
paragraphs around the fence say. Gate: item 34's
`every_fence_in_the_book_quotes_an_example`, which reported this fence as
leaving lines of `records-enums/match-a-grid-cell.px` out until it did.

---

## What was fixed, for reference

`f2ae255` touched 39 files. The categories, so nobody re-does them: debugger
transcripts and prose that predated `Text` quoting and `<collected>`; three
chapters and `tests/README.md` that still described a `check`/`run` split
ADR-133 removed; the method catalog's `chunks`/`windows` rows and counts;
`Text.int`/`float`; grid `min=`/`max=`; the Option table; `UInt`/`Byte` in the
type chapters; `I022`, `I028` and `Y003` in the diagnostic index; the grammar
appendix's `\s*`, `fill:` and record-pattern rules; `0.2.0` → `0.3.0`; the
prelude-name, corpus and manifest counts; `a_star`; seventeen console lines
with repo-root paths; the design document's `watch`, `repl`, Watch File and
formatter; and the site's example count and benchmark rows. `book-verify` was
415 ok on four consecutive runs afterwards.
