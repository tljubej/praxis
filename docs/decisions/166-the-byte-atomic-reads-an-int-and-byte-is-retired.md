# ADR-166: The `byte` atomic reads an `Int`, and `Byte` is retired

**Date:** 2026-10-25 · **Status:** accepted

## Context

§4.3 lists `Byte` among the built-in scalars ("unsigned 8-bit payload,
byte-oriented input"), and §7.4's `byte` atomic produced one. That was the only
way a program could hold a `Byte`, and once it held one it could do very little
with it. A `Byte` printed, compared with `<`, sorted and could be a `Set`
member, but:

- it could not be **named**: `var x: Byte` was `N002`, because `BUILTIN_TYPES`
  left the name out on purpose;
- it had **no arithmetic**: an operator settles on `Int` unless an operand is
  `Float` or `Text`, so `Byte + Byte` was `expected Int, found Byte`;
- it had **no conversion**: no `to_int()`, no `Int.to_byte()`.

`praxis-typeck` called it "reserved but not constructible", which the atomic
contradicted, and `CapKind::Numeric`'s doc counted it as numeric, which the
operators contradicted. [Handover 33](../handovers/33-what-the-docs-pass-left.md)
item 11 offered finishing it, retiring it, or leaving it. **The user chose to
retire it.**

## Decision

**`byte` reads an `Int`, exactly as `uint` does.** The atomic's `0..=255` is its
*parse rule* — `256`, `-1` and `300` are mismatches, `expected byte` — and the
value is an ordinary `Int`, so it annotates, adds, sums and compares like any
other. `uint` already made this choice for the same reason: a range or a sign
is something the input must satisfy, not a type the program then has to work
around.

**The type is deleted, not reserved.** Nothing can produce a `Byte` any more,
so nothing can represent one:

- `ScalarType::Byte`, the runtime's `BYTE` descriptor and its payload handle,
  `BuiltinTypeId::Byte`, `Runtime::alloc_byte` and `GcRef::as_byte`;
- MIR's `ScalarKind::Byte` and the runtime's `DebugSlotKind::Byte` and
  `ScalarValue::Byte`.

Each existed only to be refused — no boxing wrapper, no inline load, no
descriptor class, no source spelling. Their removal makes four mappings
total: `ScalarKind::alloc_symbol`, `ScalarKind::load_symbol`,
`DescriptorClass::of_scalar` and the backend's `inline_scalar_load_of`.
Each used to answer `None` or panic for exactly one kind.

`UInt` stays as it was: a reserved scalar with no runtime object, kept by §4.3's
"their reserved type names should not be reused". `Byte` was never kept
reserved in the same way — its name was already unbound in annotations — and
it stays unbound: naming it is `N002 unknown type`, as before.

**`RUNTIME_ABI_VERSION` stays 21, and this change shares it.** `Byte` was
built-in id 3, so every id after it moves down one, and
`RuntimeContext::descriptors` — a field generated code reads — is one slot
shorter. That is the constant's first class of change. ADR-164 already bumped
the version in this round, nothing has been released since, and "one numeral
per build" is the rule. The changelog line on the constant names both.

## Consequences

- One book example changes: `input-b/t-atom-types`, whose `read byte` line now
  says `found Int` where it said `found Byte`.
- The atoms chapter, the grammar appendix, type-derivation.md, capabilities.md,
  control-flow.md and heap.md (21 built-in descriptors, five scalars) say what
  `byte` produces now.
- §4.3's table still lists `Byte`, and §7.4 still says `digit` could return "`Int`
  or `Byte`". This ADR is the recorded deviation from both, per the decisions
  README's rule that the design document is the contract and departures from it
  are written down here.
- Handover 33 item 38's two comments — `CapKind::Numeric` counting `UInt` and
  `Byte` as numeric, and `praxis-typeck` calling `Byte` unconstructible — say
  what is true now.
