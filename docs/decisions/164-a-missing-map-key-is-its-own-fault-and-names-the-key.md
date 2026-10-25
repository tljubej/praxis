# ADR-164: A missing map key is its own fault, and names the key

**Date:** 2026-10-25 · **Status:** accepted

## Context

`m["zebra"]` on a `Map` without that key faulted as `index out of bounds`.
§4.7 makes the subscript the assertion-like read beside `m.get(key)`'s
`Option`, and §9's list of fault cases names "missing map key through indexing"
as a case of its own — but the runtime had no kind for it, so
`praxis_map_index` borrowed `IndexOutOfBounds`, whose words name a *position*.
A `Map` has none. The fault line was the least specific thing in the report:
debugger/faults.md and collections.md both apologized for it, and
`praxis_map_index`'s own doc said a dedicated kind "would read better" and
"costs an ABI bump (ADR-075)". [Handover 33](../handovers/33-what-the-docs-pass-left.md)
item 17.

## Decision

**`FaultKind::MissingKey = 16`**, appended, so no variant is renumbered. It
renders as `missing key`, and `praxis_map_index` is its one producer.

**The fault names the key.** The wrapper renders the key into the runtime's
`FaultMessage` slot — the slot `panic` already fills — and the host appends it
to the fault line as it does a panic's message:

```text
error: program faulted: missing key: "zebra"
```

The key is rendered the way the debugger renders a value (`format_debug`), not
the way `out` writes one, because the line is a diagnosis: a `Text` key is
quoted, so `""` and `"36"` cannot be read as nothing and as a number. The
message is rendered when the fault is raised, for `panic`'s reason: a `GcRef`
would not outlive the heap the host tears down, and a `String` does.

**`RUNTIME_ABI_VERSION` goes from 20 to 21.** No layout moves, and generated
code is unaffected: an `Inst::CheckFault` tests the kind word for zero and
nothing else (ADR-102), and no wrapper's `Effect` row changes. But the
constant's second class — "meaning, with the layout unchanged" — is about what
generated code *or a host* can observe, and a host built against v20 would read
a kind value from `praxis_map_index` that its `FaultKind` has no variant for.
ADR-075 added its two kinds inside a bump it was already spending; nothing else
in this round spends one, so this change owns it.

## Consequences

- Four book examples change their first line and nothing else:
  `collections/map-missing-key`, `debugger-a/missing-key`,
  `debugger-a/heap-cmd` and `stdlib/catalog-map-index-fault`.
- The faults chapter's table has sixteen kinds, and `index out of bounds` is
  only ever a position again.
- `.get` is unchanged: absence is still a value there, and never a fault.
- A `Counter` subscript is unchanged: an absent key reads as zero.
