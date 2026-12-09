#!/bin/sh
# Runs the release pipeline's local stages, end to end, without publishing.
#
# Usage: preflight.sh
#
# Runnable from a fresh checkout. core/vendor/ is not tracked, so a clone has no
# vendored sources; this script creates them exactly as the release workflow
# does, before building.
#
# Performs the same stages the release workflow performs, except the parts that
# need GitHub or npm credentials: tag and version validation, dependency
# vendoring, the core build and its provenance checks, the core checks, the
# Claude Code build and its package tests, the OpenCode package suite, the
# package assembly and tarball, the publish dry run, the absent-token refusal
# and the branch push into a throwaway bare repository.
#
# It performs no npm upload and pushes only to a throwaway bare repository under
# a temporary directory; no configured remote is contacted.
#
# Requires the mise toolchain, node/npm and git. Temporary trees are removed on
# exit.
set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=$(CDPATH= cd -- "$HERE/../.." && pwd)
cd "$REPO"

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT INT TERM

step() { printf '\n=== %s ===\n' "$1"; }

version=$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
    adapters/opencode/package.json | head -n 1)
range=$(sh adapters/shared/platform/range.sh)

step 'tag and version validation (scratch copy with a local tag)'
# No release tag exists locally and this script never creates one, so the tag is
# simulated in a copy of the tree: the real validation script then runs against
# the same files with a local v<version> tag on the copied commit.
mkdir -p "$scratch/tagcheck"
tar -C "$REPO" --exclude=./.git --exclude=./.agents --exclude=./node_modules \
    --exclude=./core/vendor --exclude=./target --exclude=./dist \
    --exclude=./adapters/opencode/dist -cf - . \
    | tar -C "$scratch/tagcheck" -xf -
(
    cd "$scratch/tagcheck"
    git init --quiet .
    git add -A
    git -c user.name=preflight -c user.email=preflight@example.invalid \
        commit --quiet -m 'preflight tag simulation'
    git tag "v$version"
    sh scripts/release/check-tag.sh "v$version"
) > "$scratch/tag.env"
grep -Fx "RELEASE_VERSION=$version" "$scratch/tag.env"
grep -Fx "CONTRACT_RANGE=$range" "$scratch/tag.env"
grep -Eq '^RELEASE_COMMIT=[0-9a-f]{40}$' "$scratch/tag.env"

step 'vendor the core dependencies'
# Same step the release workflow runs: core/.cargo/config.toml replaces
# crates.io with core/vendor/, which a fresh checkout does not have.
( cd core && mise exec -- cargo vendor --locked vendor > /dev/null )
test -d core/vendor

step 'build the core from source'
sh scripts/build-release.sh

step 'build provenance'
grep -Fx "commit: $(git rev-parse HEAD)" dist/provenance.txt
grep -Fx 'target: x86_64-unknown-linux-musl' dist/provenance.txt
grep -Eq '^sha256: [0-9a-f]{64}$' dist/provenance.txt
if grep -Fqx 'tree_state: dirty' dist/provenance.txt; then
    printf 'preflight: note: the working tree is dirty; the release workflow requires a clean tree\n'
fi

step 'core formatting'
( cd core && mise exec -- cargo fmt --check )

step 'core lints'
( cd core && mise exec -- cargo clippy --all-targets -- -D warnings )

step 'core tests'
( cd core && mise exec -- cargo test )

step 'Claude Code plugin build and package tests'
sh adapters/claude-code/build.sh --version "$version" --contract-range "$range" \
    --core-bin dist/draftsman-linux-x86_64
sh adapters/claude-code/tests/package.test.sh

step 'OpenCode package suite'
DRAFTSMAN_BIN="$REPO/dist/draftsman-linux-x86_64" sh adapters/opencode/test/run.sh

step 'OpenCode assembly and tarball'
sh adapters/opencode/scripts/assemble.sh --core-bin dist/draftsman-linux-x86_64
mkdir -p "$scratch/artefacts"
( cd adapters/opencode/dist && npm pack --pack-destination "$scratch/artefacts" )
test -f "$scratch/artefacts/draftsman-opencode-$version.tgz"

step 'npm publish dry run (guard only, no upload)'
sh scripts/release/publish-npm.sh --expect-version "$version" --dry-run

step 'npm token refusal'
if env -u NODE_AUTH_TOKEN sh scripts/release/publish-npm.sh \
    --expect-version "$version" > "$scratch/refusal.out" 2>&1; then
    printf 'preflight: publish-npm.sh published without a token\n' >&2
    exit 1
fi
grep -Fq 'NODE_AUTH_TOKEN is empty' "$scratch/refusal.out" || {
    printf 'preflight: the no-token refusal failed for the wrong reason:\n' >&2
    cat "$scratch/refusal.out" >&2
    exit 1
}

step 'Claude Code distribution branch simulation'
git init --quiet --bare "$scratch/dist.git"
sh scripts/release/push-dist-branch.sh \
    --tree target/claude-code-plugin \
    --branch claude-code-dist \
    --version "$version" \
    --contract-range "$range" \
    --source-commit "$(git rev-parse HEAD)" \
    --remote "$scratch/dist.git" > /dev/null
git --git-dir="$scratch/dist.git" rev-parse --verify refs/heads/claude-code-dist > /dev/null

printf '\npreflight: all local stages passed\n'
