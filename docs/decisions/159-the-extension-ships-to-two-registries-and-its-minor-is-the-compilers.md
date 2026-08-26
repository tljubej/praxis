# ADR-159: The extension ships to two registries from one `.vsix`, and its minor is the compiler's

**Date:** 2026-08-26 · **Status:** accepted

## Context

`editors/vscode` has been buildable since Milestone 11 and installable only by
packaging it yourself. Publishing it changes three things about it that were
free while it was a directory in a checkout.

**Its README becomes a product page.** The file that ships inside a `.vsix` is
what the Marketplace renders, and the one there was written for whoever works on
the extension: how the drift gates work, what `F5` does not cover, which step of
the manual check needs a packaged build. None of that is what someone who just
installed it opens it to read, and the thing they do need — *this is a launcher,
install the compiler first* — was in neither.

**Its version becomes permanent.** A registry never reissues a number and the
Marketplace requires each upload to be strictly greater than the last. Nothing
in the tree noticed that this manifest sat at `0.1.0` through the whole `0.2.0`
release: the extension is not in the cargo workspace, `just ci` builds no
TypeScript, and the number is read by nobody until it is somewhere it cannot be
corrected.

**Its settings become somebody else's.** `praxis.binaryPath` names a program to
execute, and a `window`-scoped setting can come from the folder you opened. In a
checkout that is your own repository. On a registry it is any repository anyone
clones, and opening a folder is not consent to run what its `.vscode/settings.json`
names.

There is also a second registry. The Visual Studio Marketplace is what VS Code
queries, it is the only one Microsoft runs, and its terms do not let other
editors use it — so VSCodium, Cursor, Windsurf and the `code-server` family
query [Open VSX](https://open-vsx.org) instead. An extension published only to
the Marketplace is not merely lower-ranked for those users; it does not exist.

## Decision

- **`scripts/publish-vscode.sh` is the release**, with three modes — `--plan`,
  package, and `--publish` — and the `justfile` only names them, per ADR-002.
- **Both registries, one `.vsix`.** The script builds the package once and
  uploads that file to the Marketplace and to Open VSX, rather than letting each
  tool build its own. The same version number then means the same bytes.
- **The extension's major and minor are the workspace's**, and gate 7 of
  `crates/praxis-cli/tests/grammar.rs` enforces it in `just ci`. **The patch is
  free.**
- **The manifest declares what it cannot do.**
  `capabilities.untrustedWorkspaces` is `false`, `capabilities.virtualWorkspaces`
  is `false`, `extensionKind` is `["workspace"]`, and `praxis.binaryPath` is
  `machine-overridable`.
- **`README.md` is the user's document and ships; `DEVELOPING.md` is the
  contributor's and is in `.vscodeignore`.** `CHANGELOG.md` and `LICENSE.md`
  ship, because they are the Marketplace's other two tabs.
- The registry-side accounts are set up by hand, once, and are not automated.
  There is no publish workflow in `.github/`.

## Reason

- One `.vsix` for both registries removes the only way two registries can
  disagree about a version. Two builds of the same commit are two artifacts, and
  the difference between them is exactly the kind nobody looks for.
- The version rule follows from what the extension *is*. It contributes no
  language knowledge of its own; everything the editor shows arrives from
  `praxis lsp` in the binary the user installed. Pinning the minor says which
  binary that is. Leaving the patch free means a wrong error message in
  `extension.ts` does not cost fifteen crates a version they did not change.
- The gate is a Rust test for the same reason the grammar gates are (ADR-002):
  it reads `package.json` at test time, and it adds no Node toolchain to `ci`.
- Declining untrusted workspaces is the smallest correct answer. `"limited"`
  would mean auditing which of the extension's paths reach the binary and
  keeping that audit true; `false` costs a user nothing but the server in a
  folder they have not trusted, and highlighting — which executes nothing —
  still works there.
- Publishing is manual for ADR-155's reason. A tag push is easy to do by
  accident and a version number is never handed back.

## Consequences

- Two accounts exist outside the repository. Both registries take a `.vsix`
  **through their website**, and for a release performed by hand that is the
  whole of the upload — no token, no CLI, and nothing to keep secret:
  - **Marketplace:** <https://marketplace.visualstudio.com/manage> → the
    publisher → *New extension* → *Visual Studio Code*, and drop the file. A
    later version goes in through the extension's ⋮ → *Edit* → the pencil beside
    the VSIX name.
  - **Open VSX:** <https://open-vsx.org> → *Publish* → *Publish Extension*, and
    drop the file.

  **The publisher ID is `tljubej`, and it is not a free choice.** It is the
  manifest's `publisher`, and the two must be equal or the upload is rejected;
  together with `name` it is the extension's permanent identity
  (`tljubej.praxis`), which cannot be changed after the first upload without
  becoming a different extension that nobody's installs carry over to. A
  project-shaped id like `praxis-lang` would read better and was what this
  manifest first said, but the account that owns the publisher is a person's,
  and matching what the registry actually holds beats matching what the name
  ought to be. The same string is the Open VSX namespace.

- **On Open VSX, existing and being owned are two different things, and only the
  second is asked for by hand.** A namespace has to exist before anything
  publishes into it, and `ovsx create-namespace tljubej` makes it and makes you a
  *contributor* — not the owner. A namespace with no owner is **unverified**:
  every extension in it carries a ⚠ on its page, and nothing stops another
  account publishing into it either, because there is no owner to say who may.
  Ownership is claimed by opening an issue on
  [EclipseFdn/open-vsx.org](https://github.com/EclipseFdn/open-vsx.org), publicly,
  so that the claim is on the record. Once granted, the namespace is verified,
  the ⚠ becomes a shield, and the owner controls who can publish.

  So the release does not depend on it — an unverified extension installs and
  works — but the first release is the right time to file it, because until it is
  granted the listing tells every reader that nobody has established the package
  is ours.

- **`--publish` is for the day this is automated, and is not the way in.** It
  exists so a release can stop being a manual step, and it costs a credential
  per registry — `OVSX_PAT`, and for the Marketplace one of the two below. It
  refuses when either is missing rather than prompting, because a prompt in CI
  is a job that hangs. Until there is a workflow calling it, `just vsix` and two
  drag-and-drops are strictly less machinery.

- **If it is automated, the Marketplace credential that works today expires, and
  the successor is not a drop-in.** This is the part most likely to be wrong by
  the time somebody reads it, so it is dated rather than stated flatly — and it
  is a reason to stay with the website upload until there is a workflow that
  needs otherwise. As of 2026-08-26:

  | | Today | After 2026-12-01 |
  |---|---|---|
  | Global PAT (*All accessible organizations*, *Marketplace → Manage*) | works, and can still be created — the announced March 2026 block on creating them was withdrawn | **retired** |
  | Organization-scoped PAT | not accepted by the publishing endpoint; unresolved upstream (microsoft/vsmarketplace#2121) | unknown |
  | Microsoft Entra ID (`vsce publish --azure-credential`) | works | works |

  The PAT has to be global because the Marketplace is not inside any one Azure
  DevOps organization, which is exactly the shape of token Azure DevOps is
  retiring. So `VSCE_PAT` is the path for the first release and not the path for
  long, and `scripts/publish-vscode.sh` takes `VSCE_AZURE_CREDENTIAL` instead
  the day that changes — it prints the deadline only while a PAT is in use, so
  the reminder disappears rather than becoming noise.

  Entra ID is not a swap of one secret for another: it wants an Azure
  subscription, a user-assigned managed identity added to the publisher as a
  Contributor, and a federated service connection, and Microsoft documents it
  for CI rather than for a laptop. `vsce` also has an `--oidc` trusted-publishing
  mode for GitHub Actions, which would suit this repository better than either —
  it is not in a released `vsce` yet (3.9.2 does not have it), so it is the thing
  to check for before building out the Entra path.
- A Node toolchain is now a *release-time* dependency, alongside ADR-155's
  `python3`. It is still not needed to build or test Praxis.
- The extension is not bundled: 167 JavaScript files ship because
  `vscode-languageclient` is a runtime dependency and `.vsix` carries
  `node_modules`. `vsce` warns about it. At 307 KB and one activation event the
  warning is not worth an esbuild step, and the `.vscodeignore` comment says
  what changes if that stops being true.
- `LICENSE.md` in `editors/vscode` links the root license texts rather than
  copying them. It exists because `vsce` warns when there is no license file and
  the Marketplace shows a *License* tab; it carries no terms of its own, so
  there is nothing in it to drift.
