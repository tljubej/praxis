# Changelog

The extension's version tracks the compiler's minor: `0.2.x` of this extension
is for `0.2.x` of the `praxis` toolchain. Install the compiler with
`cargo install praxis-cli`.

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
