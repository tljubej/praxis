# ADR-168: There is no formatter

**Date:** 2026-10-26 · **Status:** accepted
**Supersedes:** [ADR-005](./005-formatter-lives-in-praxis-parser.md) in its
entirety.

## Context

ADR-005 put Milestone 1's formatter skeleton in `praxis-parser`, as a `fmt`
module that the language server's formatting request would call. `47ba04d`
("A tree ready to be read is not a tree reporting its own progress") deleted
that module and its `format_node`/`format_source` exports. Its message says
"the formatter is gone rather than deferred", and it left `docs/decisions/`
exactly as it was, so ADR-005 still read as the current decision.
[Handover 33](../handovers/33-what-the-docs-pass-left.md) item 13 recommended
a superseding ADR, the archive's own mechanism, which edits no existing record.
**The user agreed.**

## Decision

**Praxis has no formatter**, in `praxis-parser` or anywhere else. Nothing
formats source, and nothing promises to.

**The language server says so by staying silent.** It does not advertise
`documentFormattingProvider`, `documentRangeFormattingProvider` or
`documentOnTypeFormattingProvider`. An editor told that the server formats
stops offering its own behaviour and then does nothing on `Format Document`,
which is worse than the feature being missing. `capabilities` in
`praxis-lsp/src/server.rs` documents the rule, and
`the_handshake_completes_and_advertises_the_implemented_capabilities` in
`crates/praxis-cli/tests/lsp.rs` pins all three as absent. That test predates
`47ba04d` and was left untouched by it, because it was never the formatter's
stub: it is the rule.

A formatter could come back later. That would be a new decision with its own
ADR, not a revival of ADR-005.

## Consequences

- ADR-005 is left as written. Its index entry stays, and this record is the
  one that says it no longer holds.
- §15.2's "Formatting" paragraph already says there is no formatter (`f2ae255`).
  The design document still mentions one in §13.1 (the lossless tree is
  "required for: Formatter"), §17.4 (fuzzing "formatter idempotence"), §19's
  Milestones 1 and 12, and §20.1's definition of done ("formatter coverage if
  syntax changes"). Those describe the plan as it was. This ADR is the
  recorded deviation from them, per the decisions README's rule that the design
  document is the contract and departures from it are written down here.
- The lossless tree ([ADR-003](./003-lossless-tree-uses-rowan.md)) loses one
  of its reasons, not its purpose: incremental edits, accurate spans, code
  actions and the fix-its that splice source all still need it.
