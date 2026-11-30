# Changelog

The extension's version tracks the compiler's minor: `0.4.x` of this extension
is for `0.4.x` of the `praxis` toolchain. Install the compiler with
`cargo install praxis-cli`.

## 0.4.0 — 2026-11-30

- The grammar paints `hex` and `bin` as parser atomics inside a `read`, and
  `\{` and `\}` as template escapes — the two atomics and the two escapes the
  `0.4.0` compiler adds (ADR-172, ADR-171).
- The first warnings. `P003`, an operator that begins a line after a block and
  so continues it, is shown as a warning with a quick fix for each reading;
  `N011`, a binding nothing reads, is greyed out and carries the rename to
  `_name` that silences it. Every other diagnostic is still an error.

Everything else new in `0.4.0` — match guards, negative literal patterns,
record types in annotations and two dozen new methods — is served by the
binary, so hover, completion and diagnostics pick it up with no change on this
side.

## 0.3.0 — 2026-08-30

Nothing in the extension itself changed. The number moved because the
compiler's minor did, and this is a launcher for a particular toolchain:
`0.3.x` here speaks to the `0.3.x` binary `cargo install praxis-cli` now gives
you (ADR-159). What is new in `0.3.0` — `min=`/`max=` over every ordered value
type and every place, `:bp COND` guards, and `:bp` on a line of its own — is
served by that binary, so highlighting and the language server pick it up with
no change on this side.

## 0.2.0 — 2026-08-26

The first release on the Marketplace. `0.1.0` existed only as a `.vsix` you
packaged yourself from a checkout, so everything the extension does is new here.

- Registers the `praxis` language and the `.px` extension, with comment,
  bracket, autoclosing and indentation rules and a file icon.
- Launches `praxis lsp` and surfaces everything the server serves: diagnostics,
  hover, completion, signature help, go-to-definition, document and workspace
  symbols, find references, rename, semantic tokens, inlay hints and quick
  fixes.
- Ships a TextMate grammar so a `.px` file is coloured before the server
  attaches, mapped to the same scopes the semantic tokens use so the two layers
  cannot paint the same construct differently. Backtick templates are coloured
  wherever they appear, so `parse(text, `…`)` reads as a parser expression and
  not as code; a `read` expression's colouring stops where the expression does,
  so a chained `.map(|word| …)` is no longer read as a parser; `\x20` is the
  only hex escape a template offers, because it is the only one the language
  has; and `min=` / `max=` are recognised only where the `=` is adjacent, so an
  ordinary variable named `min` or `max` is no longer painted as an operator.
- Three commands — `Praxis: Run File`, `Praxis: Check File`,
  `Praxis: Restart Language Server`. The first two save the buffer and run in an
  integrated terminal, because the crash debugger is interactive.
- Two settings — `praxis.binaryPath` and `praxis.trace.server`. Changing the
  binary path restarts the server.
- Does not run in an untrusted workspace: `praxis.binaryPath` names a program to
  execute, and a folder can carry its own settings. Highlighting still works
  there.
