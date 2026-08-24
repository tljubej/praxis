# ADR-158: A direction off the grid is a `None`, and a record the runtime builds is nominal

**Date:** 2026-08-24 · **Status:** accepted
**Builds on:** [ADR-152](./152-a-brace-a-block-cannot-explain-is-a-record-and-a-shape-has-one-field-order.md)
(a shape has one field order, because a field read compiles to a slot index),
[ADR-060](./060-the-graph-helpers-are-closure-driven-walks.md) (a walk's
neighbour closure answers a `Vec`)

## Context

§6.4 gives a grid two neighbourhood rows, and both answer a clipped `Vec`:

```praxis
out(g.neighbors4((0, 0)))     // [(0, 1), (1, 0)] — two, not four
```

That `Vec` says **which neighbouring cells exist**. It does not say which
direction any of them is, and at an edge it does not say that the direction was
there at all: the corner's `up` and `left` are not `None` in the answer, they are
absent from it, and the two are indistinguishable from `[(0, 1), (1, 0)]` alone.

For a graph walk that is the right shape and the clipping is the feature.
`bfs(start, |p| g.neighbors4(p))` is ADR-060's own spelling; `GraphParam::Neighbours`
is typed `(T) -> Vec[T]`, the walk wants the in-bounds successors and nothing
else, and the *position* of an element in that `Vec` carries no meaning to it —
which is why nothing has ever depended on `praxis_grid_neighbors4`'s
up-down-left-right order.

For "what is above-left of here" it is the wrong shape twice. The caller has to
recover each direction by subtracting the centre back out, and the directions
that left the grid cannot be recovered at all. So a program that cares about
direction writes the arithmetic instead:

```praxis
var up = (p.0, p.1 - 1)
if g.contains(up.0, up.1) && g[up.0, up.1] == wall { ... }
```

four or eight times over, with the offsets restated at each use. That is the
language's own bounds check reimplemented beside it, in the shape of mistake
where the `-1` lands on the wrong coordinate and nothing says so.

The count is the other half. "How many of my neighbours are walls" is one of the
two or three things a grid program asks most, and it was a loop:

```praxis
var n = 0
for q in g.neighbors8(p) {
    if g[q.0, q.1] == wall { n = n + 1 }
}
```

— a mutable counter, a subscript and three lines, for a question with a one-word
name, and it allocates a `Vec` of eight positions to look at each of them once.

## Decision 1: the neighbourhood record is an addition, and `neighbors4` does not change

`g.around4(p)` and `g.around8(p)` are new rows. `neighbors4` and `neighbors8`
answer exactly what they answered, and `the_clipped_vec_rows_still_answer_a_vec`
in `praxis-stdlib::builtins` asserts it.

Retyping the existing rows was the obvious alternative and it is not available.
The neighbours closure a graph helper takes is `(T) -> Vec[T]` in its scheme —
not "something iterable", a `Vec` — and the refusal is gated:
`docs/book/examples/grid-graphs/neighbours-must-be-a-vec.px` returns a `Set` of
neighbours and earns

```text
error[Y001]: expected (Int, (Int) -> Vec[Int]) -> Vec[Int], found (Int, (Int) -> Set[Int]) -> ?T
```

A record would be refused at the same place, by the same rule, and every walk in
the book is written through one of these two rows.

Nor would it be right if it were possible. The two shapes answer different
questions: a walk wants the successors and does not care where they were, while
a direction query wants all four answers including the empty ones. One row cannot
be both, the language has no overloading (ADR-060 Decision 1 hit the same wall),
and a *second name* is what a second question costs here.

## Decision 2: a field is `Option[(Int, Int)]`

Every field of `Around4` and `Around8` is an `Option` of a position.

**Optional, because the direction exists even where the cell does not.** `None`
is what the clipped `Vec` throws away, and it is the answer the caller asked for:
"is there anything above me" has a truthful answer at the top row. The two
alternatives are both lies. Clamping to the edge would make `up` of `(0, 0)`
answer `(0, 0)` — the cell itself, silently counted as its own neighbour — and a
`(-1, -1)` sentinel is a position no grid contains, which is ADR-058's rule
about a number nobody wrote, applied to a pair. `Option[T]` is real, `Some`/`None`
are seeded, and matching on them is exhaustive-checked, so the honest shape costs
a `match` and buys a checked one.

**A position and not the cell.** `Some((x, y))` is what a further step needs — to
index, to compare, to hand to a walk — and the cell is one subscript away
(`g[p.0, p.1]`). Answering the cell instead would make the record's type depend
on the grid's `T`, and an `Around4[T]` is not something this language can
currently declare: `TypeDb::builtin_record` registers its def with an empty
parameter list, because `register_record`'s `params` is empty at every caller in
the tree and there is no `struct P[T]` syntax to fill it. A cell-valued record
would also throw away the position, which is the thing that cannot be recovered
from it.

## Decision 3: the field order is reading order, centre skipped

`Around8` is `up_left, up, up_right, left, right, down_left, down, down_right` —
the eight cells of a 3×3 block in row-major order with the middle left out.
`Around4` is that same order restricted to the plus: `up, left, right, down`.

One rule describes both, which is the point: a reader who has seen either knows
where to find a direction in the other, and a printed `Around8` reads like the
block it describes. Row-major is also the order §6.4 already uses everywhere else
— `positions()`, `cells()` and `praxis_grid_neighbors8` are all row-major — so
this is the grid's existing convention rather than a new one.

It is deliberately **not** `praxis_grid_neighbors4`'s order, which is up, down,
left, right. Position carries no meaning in that clipped `Vec`, nothing consumes
it in order, and changing it would be churn in exchange for a symmetry no caller
can observe.

## Decision 4: the record types are nominal, and that is what makes them safe

`Around4` and `Around8` are **nominal** records — `SchemaIdentity::Nominal` at
run time, a named def in `TypeDb` — and this is the load-bearing half of the
decision rather than a naming preference.

### The mechanism

A field read compiles to a **slot index**. `Lowerer::lower_field_place`
(`crates/praxis-hir/src/lower.rs`) asks `TypeDb::record_field_of` for the index
of the named field in the *definition's* field list and emits a
`TypedExpr::FieldGet { field_idx }`; MIR carries that index as an immediate.
Nothing about the field's *name* survives into the running program.

The value, meanwhile, is assembled by the runtime in its **schema's** order —
`praxis_runtime::records::around4_schema()`, laid out from `AROUND4_DIRECTIONS`,
which is fixed when `praxis-runtime` is compiled and long before any Praxis
program is read.

So the definition's order and the schema's order have to be the same order, and
ADR-152 is the ADR about what happens when they are not.

### Why an anonymous shape could not be used

ADR-152 Decision 2 makes an anonymous shape's field order **the order it was
first written anywhere in the program**: `TypeDb::canonical_field_order` keys on
the sorted field names and remembers the first spelling's sequence, and
`TypeDb::register_record` permutes every later anonymous registration into it.

If `Around4` were anonymous, that rule would decide its slot order from the
user's source. A file containing

```praxis
var d = { left: 1, up: 2, right: 3, down: 4 }
```

establishes `left, up, right, down` as the canonical order of the shape whose
sorted key is `down, left, right, up` — the field *types* do not enter into it,
because `canonical_field_order` is keyed on the name set and §5.6 says identity
is too — and `g.around4(p).up` then compiles to slot **1**,
while the runtime put `up` in slot **0**. `.up` reads `left`, on every grid, with
no diagnostic and no crash. Which field a program reads would depend on an
unrelated literal elsewhere in the file, which is precisely the bug ADR-152 was
written to close, reopened from the runtime side.

The escape ADR-152 used for parser templates is not available here. There, the
compiler threads the canonical order out to the plan node (`PlanNode::Template`'s
`field_order`, filled through the `FieldOrder` trait) so `alloc_record` assembles
into it — the producer is told the answer. `praxis_grid_around4` has no plan node
and no per-compile channel: it is an ABI wrapper reached by symbol, and telling
it the order would mean the compiler computing a permutation and passing it as an
extra argument on every call.

A nominal def needs none of that. `register_record` permutes **only when the name
is absent**, so a named def keeps its declaration order verbatim, and the
declaration is the method catalog row.

One def per name is the other half, and `TypeDb::builtin_record` is where it
lives: `unify` links two record types only when their def-ids match or *both* are
anonymous (§4.5 — nominal records with different def-ids never unify, identical
fields or not), so minting a fresh def per call site would make

```praxis
var a = g.around4(p)
a = g.around4(q)
```

a type error. The map is keyed on the name and the def is minted on first demand;
a second row claiming the same name with different fields is a panic, because two
catalog rows disagreeing about one record type is an authoring bug and not
something to resolve by whichever ran first.

### What is left to hold, and what holds it

The order is now written down in two crates with nothing deriving one from the
other: `around4_pattern` in `praxis-stdlib::builtins` (the catalog, hence the
def, hence the slot index) and `AROUND4_DIRECTIONS` in
`praxis-runtime::records` (the schema, hence the layout, and also the offsets the
wrapper iterates). Two tests hold them together:

- `around_schemas_match_the_catalog` (`praxis-runtime::records`) is the one that
  can see both — `praxis-stdlib` is a dependency of `praxis-runtime` — and it
  compares the catalog row's field names, the schema's field names and the
  direction table's names as three lists that must be equal, plus the nominal
  name and the `Option` type of every field.
- `the_neighbourhood_records_field_order_is_reading_order`
  (`praxis-stdlib::builtins`) pins the sequence at the catalog end, so an author
  editing the row is told that the order is not theirs alone to change.

Name and offset are **one struct** (`Direction { name, dx, dy }`) rather than two
parallel lists, for the same reason: parallel lists are exactly the shape that
lets slot *i* hold the neighbour of direction *j*, and no test of either list
alone would catch it.

## Decision 5: the count comes in a value form and a closure form

Four rows, all answering `Int`:

| Row | Second argument |
|---|---|
| `count4(p, v)` / `count8(p, v)` | a value; equality against each in-bounds neighbouring cell |
| `count4_where(p, f)` / `count8_where(p, f)` | a predicate `(T) -> Bool` |

Both exist because they are not the same call.

**The value form is the common case, and it is cheaper than its own sugar.**
`g.count4(p, wall)` is what the question sounds like. Spelled through the
closure form it would be `g.count4_where(p, |c| c == wall)`, which allocates a
closure and calls back into JIT'd code once per neighbour; the value form calls
nothing. Equality goes through the cell value's own descriptor callback — the
same path `praxis_grid_find` and `praxis_grid_find_all` take — so "equals" means
one thing across every `Grid` row (§5.5), and the receiver's `T` stays unbounded
exactly as `find`'s is. A `CapKind` bound on the row would refuse `Grid[T]`
receivers that never call it.

**The closure form is the general one**, and the questions it answers are
ordinary: neighbours greater than this cell, neighbours in a set, neighbours
satisfying anything the value form cannot spell.

The manifest tells them apart, and the difference is not cosmetic. `GridCount4`
is `Allocates`; `GridCount4Where` is `AllocatesAndFaults`, because the predicate
is program code that can fault. Without the declared fault, MIR emits no
`CheckFault` after the call, and a predicate that divided by zero would set a
fault nothing reads and hand the program the Unit sentinel typed as an `Int`
(ADR-088). The value pair is the contrast: it calls nothing, so declaring a fault
there would be a dead check after every call.
`only_the_counts_that_run_a_closure_can_fault` asserts the pairing from the
catalog side.

**A direction that leaves the grid is not counted, and the predicate never sees
it.** There is no cell to hand it, and inventing one would mean choosing a value
the cell type may not have — so `g.count4_where((0, 0), |c| true)` is 2, not 4.
That is the same clipping `neighbors4` does, and it is the one place where a
count and an `around` record deliberately disagree: the record answers four
fields at a corner, two of them `None`; the count answers 2.

## Consequences

- **`Around4` and `Around8` are the first types the runtime declares and the
  source language cannot.** No syntax names them, so a program can hold one,
  read its fields and print it, but cannot write an annotation for it or declare
  a second record of the same name. That is deliberate — the catalog is the
  declaration — and it is why `same_type` comparing the name is enough to keep an
  `Around8` from matching an `Around4`.
- **`TypePattern` gains a `Record` variant**, and with it the arms every
  exhaustive match over the pattern needs: `pattern_matches` (by name, then
  field-wise and positionally, because a nominal record's order is part of its
  declaration), `collect_bounds`, `mentions_iterable`, `Display` and
  `pattern_to_type`. `Display` answers the **name** alone, which is what makes
  the rows offerable in completion and hover at all.
- **A record is a result and never a receiver.** `praxis_hir::catalog::type_to_pattern`
  answers `None` for `TypeData::Record`, so no row can dispatch on one and
  `g.around4(p).up_left` is a field read rather than a method lookup.
- **Six new runtime symbols, and `RUNTIME_ABI_VERSION` stays 20.** Additive rows
  in the manifest and arms in `praxis_runtime::abi::address`, both exhaustive
  matches, with no `#[repr(C)]` layout changed.
- **Every field of an `around` record costs up to four allocations** — two `Int`s,
  a point tuple and a `Some` — so eight fields is up to thirty-two, each a
  safepoint, and the record is rooted for the whole assembly loop. A program in a
  hot loop that only wants a count should use a count: that is the other reason
  Decision 5's rows exist.
- **The field descriptor of every `around` slot is `enums::ENUM`.** A null
  descriptor is legal in a *tuple* slot and `RecordSchema::descriptor_at` honours
  it, but `record_format` and `record_equals` dereference `fields[i].descriptor`
  directly — and there is nothing to be honest about here anyway, since every
  field of both shapes is statically an `Option`.
