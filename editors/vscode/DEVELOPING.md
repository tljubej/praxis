# Working on the Praxis VS Code extension

Thin by design: it registers `.px`, launches `praxis lsp`, exposes three
commands, and ships a TextMate grammar. **No parsing and no type logic in
TypeScript** — everything the editor knows about a Praxis program comes from the
compiler over the protocol, so the two cannot disagree.

[README.md](README.md) is the user-facing document, and it is also the
Marketplace page: it ships inside the `.vsix`. This file does not.

## Where each thing lives

| Thing | Where |
|---|---|
| The `praxis` language and `.px` extension | `package.json` |
| Comments, brackets, autoclosing, indentation | `language-configuration.json` |
| Fallback syntax highlighting | `syntaxes/praxis.tmLanguage.json` |
| Semantic-token → TextMate scope mapping | `package.json`'s `semanticTokenScopes` |
| `Praxis: Run File` / `Check File` / `Restart Language Server` | `src/extension.ts` |
| The argv every command builds | `src/argv.ts` |
| Marketplace metadata, trust and virtual-workspace declarations | `package.json` |

Diagnostics, hover, completion, signature help, go-to-definition, document
symbols, semantic tokens, find references, rename, workspace symbols, inlay
hints and quick fixes arrive without the extension contributing anything. All of
them are server capabilities: the extension registers nothing for them, which is
what "thin by design" means in practice.

## The two highlighting layers, and why they agree

Highlighting arrives twice: the TextMate grammar paints a `.px` file instantly —
before the server attaches, while it is restarting, and in any renderer that
does not speak LSP — and the server's semantic tokens refine it once analysis
has run.

They must not *fight*. If the grammar scoped a parser constructor as a plain
function and the semantic layer scoped it as something a theme colours
differently, the token would change colour as the server connected. So both
layers emit the **same TextMate scopes**: the grammar directly, and the semantic
tokens through `contributes.semanticTokenScopes`.

| Construct | Scope |
|---|---|
| Parser constructor (`lines`, `grid`, …) | `entity.name.function.parser.praxis` |
| Template literal text | `string.quoted.other.template.praxis` |
| Capture name (`n` in `{n:int}`) | `variable.other.capture.praxis` |
| Capture type (`int` in `{n:int}`) | `support.type.capture.praxis` |

The one place the layers are *allowed* to disagree is which identifiers are
parser constructors: `lines` is a constructor inside a parser expression and an
ordinary name outside one, and a regex grammar approximates the region. The
disagreement resolves toward the compiler, because semantic tokens win.

## The drift gates are Rust tests

A grammar's keyword list is a copy of the lexer's that no compiler checks, and
the failure is invisible — a word quietly stops being coloured, and nobody files
it. There is a second failure, and it is worse: an escape the grammar paints valid
that the compiler refuses tells a reader a program compiles when `praxis check`
reports on it. This grammar painted every `\xHH` as a template escape while the
scanner accepted only `\x20`, so `\x41` looked right and checked as `I030`.

So `crates/praxis-cli/tests/grammar.rs` **reads these files at test time**
and checks in `just ci`:

1. every keyword in `SyntaxKind`'s table is in the grammar's keyword pattern;
2. every `AtomicKind::keyword()` is in the capture-type pattern;
3. every `Constructor::keyword()` is in the constructor pattern;
4. every custom semantic token type in the server's legend has a
   `semanticTokenScopes` entry, and that entry's scope is one the grammar emits;
5. `argv.ts` names only subcommands and flags `praxis --help` lists;
6. the `:bp` marker has a rule of its own, and that rule is reached;
7. this manifest's version agrees with the workspace's, to the minor — see
   *Releasing it* below, and the lockfile agrees with the manifest;
8. the text literal's escape class is `decode_escape`'s domain plus the
   backtick, **in both directions**, and the character literal's is that set
   plus `'`;
9. every template escape the grammar paints is one `scan_template` accepts —
   the scanner is *run*, not quoted — and the near misses it refuses are ones
   the grammar leaves alone;
10. the parser-flag pattern offers every `SkipPolicy` and every constructor's
    `flag_arg`, and nothing that is neither.

**One thing is not checkable, and is the approximation this layer is allowed:**
which identifiers are types. A capitalized name reads as a type in a regex, so
an enum variant and `Vec()` are painted as types where the server says
`enumMember` and `function`. The semantic layer corrects it, and the
disagreement resolves toward the compiler.

This adds **no Node toolchain to CI** — `just ci` is the whole gate.

## Building it

```bash
npm install
npm run compile
npm test
```

`npm test` runs `src/argv.test.ts` under `node --test`. It is not part of
`just ci`, for the reason above; the drift it would catch that matters — a
subcommand the CLI no longer has — is caught by the Rust gate instead.

## Sideloading it

`F5` runs the extension from *source*, which is not the same thing a user
installs — and the difference has already hidden one bug (see the `.vscodeignore`
comment). So the packaged form is worth checking too:

```bash
just vsix
```

That writes `editors/vscode/praxis-<version>.vsix`. Install it from the
Extensions view's `…` menu → **Install from VSIX…**, or with the CLI:

```bash
code --install-extension editors/vscode/praxis-0.4.0.vsix
```

Then set `praxis.binaryPath` to an absolute path to the built binary, or put
`praxis` on `PATH` with `cargo install --path crates/praxis-cli`. The `.vsix` is
gitignored; reinstalling the same version replaces the previous one.

## The manual check

The last mile genuinely needs a host, so it is written down rather than
automated. Steps 1–8 run from source (`F5`); **step 9 is the packaged form**,
because the two differ:

1. `cargo build --release` (or `cargo build`), and set `praxis.binaryPath` to
   `target/debug/praxis` in the extension development host's settings.
2. `F5` in this directory to launch the Extension Development Host.
3. Open `tests/aoc-corpus/day02_grid_of_char.px`.
4. Expect: the file is coloured before anything connects; `grid` and `char`
   inside the `read` are coloured as a parser constructor and a capture type;
   hovering `read`'s body shows `Grid[Char]`; hovering `grid` itself shows its
   signature and what it does; typing `map.` offers the grid methods; every
   unannotated binding carries an inferred-type hint.
5. Put the caret on a binding: `Shift+F12` lists its references, and `F2`
   renames it — try renaming it to `out` and expect a refusal that names the
   collision rather than a silent no-op.
6. Run `Praxis: Check File` — the integrated terminal shows
   `<binaryPath> check <file>` and its exit status.
7. Run `Praxis: Run File` — the same terminal runs the program, with
   `--input input.txt` appended when that file sits beside the source.
8. Run `Praxis: Restart Language Server` and confirm diagnostics come back.
9. Package and install per "Sideloading it" above, reload, and confirm the
   extension **activates** — a missing runtime dependency shows up only here,
   as "Cannot find module" in the Extension Host log, and never under `F5`.

Once, and not per release: open a folder you have not trusted and confirm
highlighting works while the server does not start. That is
`capabilities.untrustedWorkspaces` doing its job, and it is invisible from a
trusted window.

## Releasing it

`just vsix` builds the `.vsix`, and **both registries take that file through
their website** — so a release by hand is one build and two drag-and-drops, with
no token anywhere:

```bash
just vsix-plan     # local version, what the registries have; reads only
just vsix          # build editors/vscode/praxis-<version>.vsix
```

- **Marketplace:** <https://marketplace.visualstudio.com/manage> → the publisher
  → *New extension* → *Visual Studio Code*. A later version goes in through the
  extension's ⋮ → *Edit* → the pencil beside the VSIX name.
- **Open VSX:** <https://open-vsx.org> → *Publish* → *Publish Extension*. The
  listing carries a ⚠ until the `tljubej` namespace has an owner, which is a
  public request rather than a command — see the ADR.

`just publish-vsix` does the same upload from the command line, and is there for
the day this becomes a workflow rather than a step. It costs a credential per
registry, and the Marketplace one is the awkward part — see the ADR.

**The version tracks the compiler's minor.** The extension is a launcher for a
particular toolchain, and a user who installs it should get one that speaks to
the compiler `cargo install praxis-cli` gives them, so `0.4.x` of this extension
belongs to `0.4.x` of the workspace. Gate 7 in `grammar.rs` enforces the major
and minor and leaves the patch free, which is what lets an extension-only fix
ship as `0.4.1` without a compiler release.

So a release is: `just set-version X.Y.Z` at the root, bump `"version"` here to
match, set the version the book and this file print by hand — gate 14 in
`grammar.rs` names every one that disagrees — `just ci`, then the recipes above. Add the version to
[CHANGELOG.md](CHANGELOG.md) — that file is the Marketplace's *Changelog* tab.

The registry-side setup — the publisher, the namespace, and the credentials the
automated path needs, which is the part most likely to have changed since this
was written (Azure DevOps retires the kind of token `VSCE_PAT` holds on
2026-12-01) — is in
[docs/decisions/159-the-extension-ships-to-two-registries-and-its-minor-is-the-compilers.md](../../docs/decisions/159-the-extension-ships-to-two-registries-and-its-minor-is-the-compilers.md).
