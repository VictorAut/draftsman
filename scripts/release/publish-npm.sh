#!/bin/sh
# Publishes the assembled OpenCode package to the public npm registry.
#
# Usage: publish-npm.sh <version>
#
# <version> must equal the version in the assembled package.json; anything else
# is refused before npm runs.
#
# NODE_AUTH_TOKEN must be non-empty (the workflow maps the NPM_TOKEN repository
# secret to it). When it is empty the script exits before any npm process runs,
# so an unconfigured secret cannot reach the registry.
#
# The token is written to a temporary npm configuration outside the repository,
# as the literal ${NODE_AUTH_TOKEN} reference, so npm expands it from the
# environment and the secret never lands in the checkout or in a URL.
#
# POSIX sh + coreutils only.
set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=$(CDPATH= cd -- "$HERE/../.." && pwd)

PACKAGE_DIR="$REPO/adapters/opencode/dist"
PACKAGE_NAME='@draftsman/opencode'
REGISTRY=https://registry.npmjs.org/

fail() {
    printf 'publish-npm: %s\n' "$1" >&2
    exit 1
}

[ "$#" -eq 1 ] || { printf 'publish-npm: usage: publish-npm.sh <version>\n' >&2; exit 2; }
expect=$1
[ -n "$expect" ] || { printf 'publish-npm: <version> must not be empty\n' >&2; exit 2; }

[ -f "$PACKAGE_DIR/package.json" ] \
    || fail "no assembled package: run adapters/opencode/scripts/assemble.sh --core-bin <path>"
[ -x "$PACKAGE_DIR/bin/draftsman" ] \
    || fail "the assembled package has no executable bin/draftsman"

version=$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
    "$PACKAGE_DIR/package.json" | head -n 1)
[ "$version" = "$expect" ] \
    || fail "the assembled package version $version does not match the release version $expect"

if [ -z "${NODE_AUTH_TOKEN:-}" ]; then
    printf 'publish-npm: refusing to publish: NODE_AUTH_TOKEN is empty\n' >&2
    printf 'publish-npm: the NPM_TOKEN repository secret must be mapped to NODE_AUTH_TOKEN\n' >&2
    printf 'publish-npm: see docs/reference/build.md (Release Workflow)\n' >&2
    if [ "${GITHUB_ACTIONS:-}" = true ]; then
        printf '::error::The NPM_TOKEN repository secret is not configured; nothing was published.\n'
    fi
    exit 1
fi

npmrc=$(mktemp)
cleanup() { rm -f "$npmrc"; }
trap cleanup EXIT INT TERM

printf '//registry.npmjs.org/:_authToken=${NODE_AUTH_TOKEN}\n' > "$npmrc"

# No --ignore-scripts: prepublishOnly must run so a stale or incomplete tree is
# refused at publish time.
( cd "$PACKAGE_DIR" && NPM_CONFIG_USERCONFIG="$npmrc" \
    npm publish --access public --registry "$REGISTRY" )

printf 'publish-npm: published %s@%s\n' "$PACKAGE_NAME" "$version"
