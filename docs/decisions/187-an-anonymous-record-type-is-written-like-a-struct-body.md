# ADR-187: An anonymous record type is written like a `struct` body with no name

**Date:** 2026-10-26 · **Status:** accepted

## Context

Anonymous records are values (§5.6, ADR-152): a literal `{ x: 1, y: 2 }` builds
one and a named-capture template derives one, and both are the type
`{ x: Int, y: Int }` — which is how `praxis check`, hover and the debugger print
it. No annotation could name one. So

```praxis
fn f(p: { lo: Int, hi: Int }) -> Bool {
    p.lo < p.hi
}
out(f({ lo: 1, hi: 2 }))
```

was twenty-six errors (eighty-eight for a four-field version in a realistic
program): `P001 expected a type` at the `{`, then the lost signature's cascade —
`expected {`, a `P002` per token across the annotation, `N001` for every field
name, an `N008` for `Bool` read as a record literal, an `N001` for every use of
`p`. [Handover 34](../handovers/34-what-handover-33-turned-up.md) item 4 asked
whether an anonymous record type is ever writable, and offered two answers: no,
with the `{` reduced to one `P001` and skipped; or yes, with the full treatment.
The user chose yes.

## Decision

### 1. The syntax is a `struct` body with no name

```text
atom_type := …
           | "{" (field (member_sep field)* member_sep?)? "}"
field     := Ident ":" type
```

A field list between braces, each field a name, a `:` and a type, separated by
commas or line breaks with a trailing separator allowed — exactly what a
`struct` declaration's body is, read by the same parser function
(`parse_field_list`) into the same `FIELD_LIST` of `FIELD`s, under a new node
kind `RECORD_TYPE`. It is also exactly how the type prints, so a type copied out
of a diagnostic or a hover reads back as itself.

No block can stand in type position, so a `{` there is always this; the
expression-side rule that tells a record literal from a block (ADR-152) is not
needed. It nests in every other type form — a collection's argument, a tuple, a
function type, another record — and goes wherever a type does: `var`, `fn` and
closure parameters, return types, `struct` fields and `enum` payloads. `{}` is
the empty record type, as `struct E {}` is an empty struct.

### 2. It is the type a literal of the same fields has

The annotation resolves through the same `TypeDb::record(None, …)` a literal
does, so it is that type and not a third kind: field order does not decide it
(ADR-152), and a template's rows, a literal and the annotation all unify. A
field's type is resolved like any annotation, and one that does not resolve
becomes a fresh variable, as a tuple element does, so one bad field does not
discard the shape. A field named twice is `Y008`, as in a `struct`.

**Field names are never looked up.** Name resolution walks an annotation's
identifiers to find its type names; it now skips a `FIELD`'s own name, as a
`struct` body's is skipped, so `{ max: Int }` is a field called `max` and not a
reference to the prelude's `max`, and `{ lo: Itn }` is one `N002`, about `Itn`.

### 3. A written type is a spelling, counted where it is written

ADR-152 gives a shape the field order of its first spelling. An annotation is a
spelling, and inference now resolves a `var`'s annotation **before** its
initializer — the order they are written in — so
`var p: { x: Int, y: Int } = { y: 2, x: 1 }` prints `{ x: 1, y: 2 }`. Before,
the initializer registered its order first, which did not matter while an
annotation could not name a record.

### 4. A mistake in a field list is one report

The field list is shared with `struct` bodies, and its recovery is now that of a
list rather than a statement: a field that does not begin with its name
(`{ 1: Int }`, `{ (a, b): Int }`) is reported once and skipped, brackets
balanced, up to its separator or the list's end; the list keeps going after a
separator whatever follows it; and a `)` or `]` ends the list, leaving the
missing `}` as the one report. `struct S { 1: Int, y: Int }` was fifteen errors
and is one.

## Consequences

- `SyntaxKind::RECORD_TYPE`, admitted by `is_type_node`, so every walker of
  annotations sees it: `TypeRef::cast`, `Annotations::resolve_node`, and the
  editor's annotation checks.
- The editor's inlay hints now decide whether a type is writable from the type
  itself rather than its rendering: an anonymous record's hint carries its
  accept edit, and a one-variant anonymous enum — which also renders in braces,
  `{ N(Int) }` — still does not. Document symbols no longer list a record type's
  fields as members of the declaration that uses it.
- The book: structural-records.md gains "Writing its type"; the grammar
  appendix, the cookbook's almanac (which now names its ranges' type in a
  helper) and both editor chapters stop saying the type cannot be written; the
  technical design's §5.6 says it can.

**The gates.** `check::a_record_type_in_an_annotation_checks_clean_and_runs`
(the handover's program, clean and printing; a bad field type one `N002`) failed
before the change with the `P001` cascade. Also: in the parser,
`a_record_type_parses_wherever_a_type_is_written` (thirteen positions and the
node shape) and `a_mistake_in_a_field_list_is_one_report` (ten mistakes, record
types and `struct` bodies); in inference,
`a_record_type_annotation_is_the_type_its_literal_has`,
`a_value_that_is_not_the_written_record_is_one_error` and
`a_record_types_field_names_are_never_resolved`; in the editor,
`a_hint_offers_an_edit_only_where_the_annotation_would_compile`,
`applying_a_hints_edit_keeps_the_file_clean`,
`document_symbols_do_not_list_a_record_types_fields_as_members` and
`a_record_types_fields_highlight_as_a_struct_bodys_do`; and
`tests/aoc-corpus/adr187_record_type_annotations.px`, AoC 2018 day 3 on the
puzzle's example, with every helper naming the claim's shape.
