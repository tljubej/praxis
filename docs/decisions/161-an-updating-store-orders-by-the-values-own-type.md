# ADR-161: An updating store orders by the value's own type, and every place has one

**Date:** 2026-08-30 · **Status:** accepted

## Context

[ADR-070](./070-an-updating-store-is-a-row-with-a-contextual-operator.md) gave
`min=` and `max=` to one receiver and one value type, and gave one reason for
each:

> The wrappers compare through `int_payload`, so a `Map[Text, Text]` would read
> its values as `i64`s.

> `Map` only. `Counter`, `Grid`, `Vec` and the rest have no updating store,
> because those are the two wrappers that exist.

Both are facts about the *wrappers that happened to exist*, not about the
operator. §6.2 writes `distance[key] min= candidate` and says only that "an
absent entry accepts the first value"; nothing in it is about integers, and
nothing in it says a map is the only thing with a place worth relaxing. The two
restrictions bite together in ordinary work — a `Grid[Int]` of best costs, a pass
that keeps the alphabetically first word per key, `var best = 0` in a loop — and
what a program writes instead is either the read-modify-write §6.2's own
semantics exists to avoid, or a `max` call with the place spelled twice.

The comparison the operator needed was already in the runtime and already used
by three other things.
[ADR-045](./045-ordering-semantics-and-the-compare-callback.md) put a `compare`
callback on the descriptor and pointed `sorted`, the heaps and `<` at it;
[ADR-138](./138-a-container-orders-by-the-value-and-not-by-its-printing.md) made
it the order a hash-backed container walks. `min=` was the one ordering
operation in the language reading a payload as an integer instead.

## Decision

### 1. The value bound is `SupportsOrd`, and it is the source language's set

Every row's value is bound to `Bound::Kind(CapKind::Ord)` — the scalars §5.4
admits, which are `Int`, `UInt`, `Byte`, `Float`, `Char` and `Text`.

**Not "whatever carries a `compare`".** ADR-138 populated that callback on every
type a `Map` key can be, tuples and records included, because `out(m)` and
`for k in m` have to name one sequence. ADR-045 decision 1 still refuses a
composite a `<`, and `capability::supports_ord` is the smaller set that says so.
Widening to the callback's domain would legalise
`best[key] max= (cost, node)` — a lexicographic product order nobody picked —
one line below the `Y006` that refuses `(1, 2) < (1, 3)`.

### 2. The comparison is the value's own, through its descriptor

`update_cmp` compares through the `compare` in each value's header rather than
through `int_payload`. The two reads are not close. `Int`, `Float`, `Char` and
`Text` are the four orderable types a program can write down, and an `i64`
compare is wrong for three of them:

| type | what an `i64` compare does |
|---|---|
| `Text` | compares the two payload **pointers** — the order the allocator handed them out in |
| `Float` | orders the bit patterns, so `-2.0` reads as larger than `-1.0` |
| `Char` | reads eight bytes out of a four-byte payload |

**A tie keeps the value that is there.** That is what the `<` and `>` this
replaced already did, and it is observable rather than academic now that a value
can be equal to another and print differently: `+0.0` and `-0.0` compare equal,
so a tie that replaced would let `x min= v` answer by how many times it had been
written.

### 3. Every place has an updating store, and an absent index is what varies

A place either exists or it does not, and that — not the receiver's name — is
what decides the semantics:

| place | absent? | what an update does |
|---|---|---|
| a name, a record field | never | read, compare, write back |
| a `Vec`/`Deque` element, a `Grid` cell | never — out of range **faults** | as above, inside one wrapper |
| a `Map` entry | yes | keep the better, **or insert the first value** |

The `Map` row is the one that could not be written any other way, and it is why
the operator exists: a subscript read of an absent key faults (§4.7), so
`d[k] = min(d[k], c)` faults on every key a relaxation reaches first. Everywhere
else the operator is a convenience — and a real one, because the alternative
writes the place twice and calls a prelude `min` that is `Int`-only (ADR-058).

**`Counter` is refused, and it is the one refusal that is a decision rather than
a shape.** Its absent keys read as *zero* rather than as absent, so `c[k] min= 5`
on a fresh key would have to mean either "keep the zero" — consistent with
`c[k] += 1`, and a silent no-op every time, since counts are non-negative — or
"accept the first value", which contradicts §6.2's own "a `Counter` behaves as a
map whose absent values read as zero". Neither is written down, so neither is
chosen. `c[k] = min(c[k], n)` works there and needs no row, precisely because a
`Counter` read never faults. `Text` is refused for its own reason: it is
immutable and has no store of any kind.

### 4. A collection's update is a row; a name's and a field's is a lowering

The four collection updates are catalog rows pointing at eight wrappers, because
dispatch on the receiver's shape and its index count is what a subscript *is*
here (ADR-064) — and because the whole read-compare-write has to happen inside
one wrapper for the `Map`, which must not read at all.

A name and a record field get no row, for the reason `p.x` is not a method call
(ADR-077): their storage is a MIR slot and a field index, both the compiler's
own, so there is no receiver to dispatch on and nothing for a wrapper to write.
What is left is the ordering, which is `praxis_value_keep_min` /
`praxis_value_keep_max` — two wrappers that *pick* rather than compute, taking
`(current, candidate)` so a tie keeps the current. MIR does the same
read-modify-write it already does for `+=`, with that call where the arithmetic
would be.

So `AssignOp::MinAssign`/`MaxAssign` reach MIR **only** for a name or a field.
An indexed place carries `AssignOp::Assign` and a `set` symbol that is the
updating row's wrapper. One operator, two lowerings, and the target picks.

`lower_compound_arith` answers them **before** it asks `arith_kind`, and that
ordering is the rule rather than an optimization: they are not arithmetic, and
`Char` has no arithmetic arm — it would fall to the `Int` one and be *added*.

### 5. A capability bound asks where a scalar bound pinned, and the pinning was never the bound's

ADR-070 decision 4 chose `Bound::Is` over a literal `Int` parameter so the bound
would *pin* an open value type. `Bound::Kind` cannot pin — it is discharged
through the constraint channel, and a variable nothing has resolved is deferred
rather than answered.

Nothing is lost, because the pinning was never coming from the bound. The value
is the row's `V` **parameter**, and `infer_catalog_call` unifies each parameter
with its argument as it walks them, so `var d = Map()` followed by `d[k] min= 1`
still ends with `d: Map[?K, Int]` — from the argument, exactly as
`d.insert(k, 1)` would.

### 6. A degenerate comparison answers `Equal`, and no fault channel is opened

Two states the comparison cannot make sense of — the two values carrying
different descriptors, and a value type with no `compare` at all — are answered
`Equal`, which for an updating store means "keep what you have".

Neither is reachable: a collection's elements are one type, and decision 1's
bound refuses the second at `praxis check`. So the choice is only about how a
*miscompile* presents, and it follows
[`HeapEntry::cmp`](../../crates/praxis-runtime/src/heaps.rs) — the closest thing
in the tree, a mutating store into a collection that orders through its
element's `compare`, and `Allocates` rather than `AllocatesAndFaults`. A store
that compares `Equal` is one step from the bug and still consistent; what
neither may do is dispatch a callback on a foreign payload.

`praxis_vec_sorted` and `praxis_value_cmp` do fault on the same pair of
conditions, and the difference is not severity. Both already declare `Faults`,
so their callers already pay the check. Declaring it here would put a fault
check after every `min=` in every relaxation loop, to observe a state the type
checker has already refused.

## Consequences

- **`Symbol::reassigned` is set for a bare-name update, and that is load-bearing
  in a way no diagnostic would have caught.** `x min= v` parses as a
  `PLACE_ASSIGN_STMT` whose target is a `Path` *expression*, not as the
  `ASSIGN_STMT` whose name token `resolve_assign` marks — so the resolver has to
  be told. The flag decides whether a closure captures the binding `ByCell` or
  `ByValue` (ADR-027), so missing it makes
  `var best = 0; var f = |n| { best max= n }` update a copy nothing can read, and
  the program merely answers `0`. It also gates generalization, which a write
  must not survive. `mark_reassigned` is one function called from both statements
  for that reason, and `an_updating_store_works_on_a_name_and_on_a_field` is the
  gate.
- **Eight new runtime symbols, and no ABI bump.** Six updating stores
  (`Vec`/`Deque`/`Grid` × `min`/`max`, all `Faults` — nothing is inserted, so
  nothing allocates) and the two `value_keep_*` pickers (`Pure` — each answers
  one of the two `GcRef`s it was handed). No layout changed, so
  `RUNTIME_ABI_VERSION` stands.
- **No new diagnostic code.** A place whose type has no order is `Y006` —
  *"values of type `(Int, Int)` cannot be ordered"* — which is the message a heap
  element and a `sorted()` already get, because it is the same missing callback.
  A candidate that disagrees with the place's type is still `Y001`, and a
  receiver with no updating store is still `Y020` naming the operator.
- **`Y016` no longer fires for `min=`/`max=`.**
  [ADR-124](./124-a-field-and-a-sequence-element-are-places.md) refused them on a
  field with it; a field takes them now, and that decision carries the note.
- **Nothing that compiled before compiles differently.** Every change here turns
  a refusal into an acceptance.
- `min` and `max` remain ordinary prelude functions, including as a subscript
  receiver and as a value — the contextual grammar rule (ADR-070 decisions 1 and
  2) is untouched, and it is what makes `d[k] min = 3`, with a space, still two
  statements.
