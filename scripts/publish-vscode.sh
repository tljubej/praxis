#!/usr/bin/env bash
#
# Publish the VS Code extension.
#
# Three modes, and the default is the one that only packages:
#
#     ./scripts/publish-vscode.sh --plan      # local version vs. each registry; reads only
#     ./scripts/publish-vscode.sh             # build the .vsix, upload nothing
#     ./scripts/publish-vscode.sh --publish   # upload it
#
# ## Two registries, and the second one is not optional in practice
#
# The Visual Studio Marketplace is what VS Code itself queries. It is also the
# only one Microsoft runs, and its terms do not let other editors use it — so
# VSCodium, Cursor, Windsurf and the `code-server` family query Open VSX
# instead. An extension published only to the Marketplace is invisible to all of
# them, and the failure looks to those users like the extension not existing.
#
# So both are published, from **one `.vsix`**: the same bytes go to both
# registries, which is what makes "the same version" mean the same thing in each
# of them. `vsce publish` would build its own; this builds once and uploads the
# file.
#
# ## What the credentials are
#
# Open VSX is the simple one: `OVSX_PAT` is an access token from an eclipse.org
# account that is a member of the `tljubej` namespace. Being a *member* is what
# publishing needs; being the *owner* is a separate thing, asked for by hand, and
# it is what turns the listing's warning icon into a shield. ADR-159 has both.
#
# The Marketplace has two ways in and **the one that works today has a
# deadline**.
#
#   - `VSCE_PAT` — an Azure DevOps personal access token with the Marketplace
#     *Manage* scope. It has to be scoped to *All accessible organizations*,
#     because the Marketplace is not inside any one of them. That is a **global
#     PAT, and Azure DevOps retires those on 2026-12-01.** Creating one is still
#     allowed until then — the announced March 2026 block was withdrawn — so
#     this is the path for now and not the path for long.
#   - `VSCE_AZURE_CREDENTIAL` — set to anything to authenticate with Microsoft
#     Entra ID (`vsce publish --azure-credential`) instead. This is what
#     survives the retirement, and it is not a drop-in: it wants an Azure
#     subscription, a user-assigned managed identity added to the publisher as a
#     Contributor, and a federated service connection. Microsoft documents it
#     for CI and not for a laptop.
#
# An organization-scoped PAT is **not** a third option today. Whether the
# publishing endpoint will take one is unresolved upstream
# (microsoft/vsmarketplace#2121), so it is not something to plan on.
#
# Nothing is stored here; all of it is read from the environment, and
# `--publish` refuses rather than prompting, because a prompt in CI is a job
# that hangs for six hours.
#
# The first-time registry setup — the publisher, the namespace, and whichever
# credential — is in ADR-159.
set -euo pipefail

cd "$(dirname "$0")/.."

MODE=package
case "${1:-}" in
    --plan) MODE=plan ;;
    --publish) MODE=publish ;;
    "") ;;
    *)
        echo "usage: $0 [--plan|--publish]" >&2
        exit 2
        ;;
esac

EXT_DIR=editors/vscode
PUBLISHER=$(node -p "require('./$EXT_DIR/package.json').publisher")
NAME=$(node -p "require('./$EXT_DIR/package.json').name")
VERSION=$(node -p "require('./$EXT_DIR/package.json').version")
VSIX="$EXT_DIR/$NAME-$VERSION.vsix"

# ---------------------------------------------------------------------------
# Preflight
# ---------------------------------------------------------------------------

# The extension is a launcher for a particular toolchain, so its major and minor
# are the workspace's. The patch is free: an extension-only fix ships without a
# crates.io release. `crates/praxis-cli/tests/grammar.rs` gates the same rule in
# `just ci`; this repeats it because a release must not depend on someone having
# run the suite.
check_version() {
    local ws
    ws=$(cargo metadata --format-version 1 --no-deps |
        python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')
    if [[ "${ws%.*}" != "${VERSION%.*}" ]]; then
        echo "error: the extension is $VERSION and the workspace is $ws" >&2
        echo "  the extension's major.minor tracks the compiler's; set them together" >&2
        exit 1
    fi
}

check_clean_tree() {
    if [[ -n "$(git status --porcelain)" ]]; then
        echo "error: working tree is dirty; commit or stash before publishing" >&2
        git status --short >&2
        exit 1
    fi
}

# What a registry already has at this name, or the empty string. Absence is a
# normal answer here — it is what the first release sees — so neither query is
# allowed to fail the run.
marketplace_version() {
    npx --yes @vscode/vsce show "$PUBLISHER.$NAME" --json 2>/dev/null |
        node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{
            try { console.log(JSON.parse(s).versions[0].version) } catch { console.log("") }
        })'
}

open_vsx_version() {
    curl -sS "https://open-vsx.org/api/$PUBLISHER/$NAME" 2>/dev/null |
        node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{
            try { const j=JSON.parse(s); console.log(j.version ?? "") } catch { console.log("") }
        })'
}

# ---------------------------------------------------------------------------
# Modes
# ---------------------------------------------------------------------------

if [[ "$MODE" == plan ]]; then
    check_version
    printf '%-22s %s\n' "extension id" "$PUBLISHER.$NAME"
    printf '%-22s %s\n' "local version" "$VERSION"
    printf '%-22s %s\n' "marketplace" "$(marketplace_version || true)"
    printf '%-22s %s\n' "open vsx" "$(open_vsx_version || true)"
    echo
    echo "an empty registry column is a name that has never been published there"
    exit 0
fi

# Everything that can refuse does so before anything is built, so a release that
# is going to stop stops in a second rather than after a full install.
check_version
if [[ "$MODE" == publish ]]; then
    check_clean_tree
    : "${OVSX_PAT:?set OVSX_PAT to an Open VSX access token for the $PUBLISHER namespace}"

    # Which way into the Marketplace, decided here so the failure is a sentence
    # rather than a `vsce` usage error forty seconds into a build.
    if [[ -n "${VSCE_AZURE_CREDENTIAL:-}" ]]; then
        VSCE_AUTH=(--azure-credential)
    elif [[ -n "${VSCE_PAT:-}" ]]; then
        VSCE_AUTH=(--pat "$VSCE_PAT")
    else
        echo "error: no Visual Studio Marketplace credential; set one of" >&2
        echo "  VSCE_PAT               an Azure DevOps PAT, Marketplace > Manage, scoped to" >&2
        echo "                         'All accessible organizations'. Azure DevOps retires" >&2
        echo "                         that kind of token on 2026-12-01." >&2
        echo "  VSCE_AZURE_CREDENTIAL  anything, to use Microsoft Entra ID instead — which is" >&2
        echo "                         what outlives the PAT. See ADR-159 for what it needs." >&2
        exit 1
    fi
fi

# `npm ci` and not `npm install`: the tree that ships is the one the lockfile
# pins. `vsce` bundles `node_modules` because `vscode-languageclient` is a
# runtime dependency, so "what is installed" is part of the artifact.
echo "== building $VSIX"
(cd "$EXT_DIR" && npm ci --silent && npm run --silent compile && npm test)
rm -f "$VSIX"
# `vsce package` runs `vscode:prepublish`, which compiles again. That is cheap
# and it is the guarantee that the `out/` inside the `.vsix` is this `src/`.
(cd "$EXT_DIR" && npx --yes @vscode/vsce package)
test -f "$VSIX" || {
    echo "error: expected $VSIX and it is not there" >&2
    exit 1
}

if [[ "$MODE" == package ]]; then
    echo
    echo "packaged $VSIX"
    echo
    echo "install it locally:"
    echo "  code --install-extension $VSIX"
    echo
    echo "or upload it — both registries take the file through their website, which is"
    echo "the whole of a release done by hand and needs no credential:"
    echo "  https://marketplace.visualstudio.com/manage  new extension > Visual Studio Code"
    echo "  https://open-vsx.org                         Publish > Publish Extension"
    exit 0
fi

# ---------------------------------------------------------------------------
# The real thing. **Irreversible**: a version can be unpublished but the number
# is never reissued, and the Marketplace requires each upload to be strictly
# greater than the last.
# ---------------------------------------------------------------------------
echo "== publishing $PUBLISHER.$NAME $VERSION to the Visual Studio Marketplace"
# The reminder prints only on the path that expires, so it stops appearing the
# day this moves to Entra ID rather than becoming noise nobody reads.
if [[ "${VSCE_AUTH[0]}" == "--pat" ]]; then
    echo "-- using a global PAT; Azure DevOps retires those on 2026-12-01 (ADR-159)"
fi
npx --yes @vscode/vsce publish --packagePath "$VSIX" "${VSCE_AUTH[@]}"

echo "== publishing $PUBLISHER.$NAME $VERSION to Open VSX"
npx --yes ovsx publish "$VSIX" --pat "$OVSX_PAT"

echo
echo "published"
echo "  https://marketplace.visualstudio.com/items?itemName=$PUBLISHER.$NAME"
echo "  https://open-vsx.org/extension/$PUBLISHER/$NAME"
