#!/bin/sh
# Validates a release tag and the hand-maintained product versions.
#
# Usage: check-tag.sh <tag>
#
# The tag must be exactly v<major>.<minor>.<patch> (no pre-release or build
# metadata), must resolve to the checked-out commit, and must match the version
# in core/Cargo.toml's [package] section and the top-level version in
# adapters/opencode/package.json. The supported core contract range is read
# from packaged/compatibility.json through the shared range helper.
#
# Prints one NAME=value line per validated value, suitable for $GITHUB_ENV and
# $GITHUB_OUTPUT. Exit codes: 0 valid; 1 invalid tag or version mismatch;
# 2 usage error.
#
# POSIX sh + coreutils only.
set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=$(CDPATH= cd -- "$HERE/../.." && pwd)

fail() {
    printf 'check-tag: %s\n' "$1" >&2
    exit 1
}

[ "$#" -eq 1 ] || {
    printf 'check-tag: usage: check-tag.sh <tag>\n' >&2
    exit 2
}
tag=$1

# 1. Shape. The workflow's tag filter is a glob and admits more than this.
printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' \
    || fail "tag must be v<major>.<minor>.<patch>: $tag"
version=${tag#v}

# 2. The checkout is the tagged commit.
tagged=$(git -C "$REPO" rev-parse --verify --quiet "refs/tags/$tag^{commit}") \
    || fail "the tag $tag is not present in this checkout (fetch tags: fetch-depth 0)"
commit=$(git -C "$REPO" rev-parse --verify HEAD)
[ "$commit" = "$tagged" ] \
    || fail "HEAD is $commit but $tag points at $tagged"

# 3. core/Cargo.toml [package] version.
core_version=$(sed -n '/^\[package\]/,/^\[/s/^version = "\([^"]*\)"$/\1/p' \
    "$REPO/core/Cargo.toml" | head -n 1)
[ -n "$core_version" ] || fail "could not read the version from core/Cargo.toml"
[ "$core_version" = "$version" ] \
    || fail "core/Cargo.toml version $core_version does not match tag $tag"

# 4. adapters/opencode/package.json top-level version (the first such key).
package_version=$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
    "$REPO/adapters/opencode/package.json" | head -n 1)
[ -n "$package_version" ] \
    || fail "could not read the version from adapters/opencode/package.json"
[ "$package_version" = "$version" ] \
    || fail "adapters/opencode/package.json version $package_version does not match tag $tag"

# 5. The contract range both plugin manifests carry.
range=$(sh "$REPO/adapters/shared/platform/range.sh") \
    || fail "could not read the supported core contract range"
case $range in
    [0-9]*..[0-9]*) : ;;
    *) fail "unexpected contract range: $range" ;;
esac

printf 'RELEASE_TAG=%s\n' "$tag"
printf 'RELEASE_VERSION=%s\n' "$version"
printf 'RELEASE_COMMIT=%s\n' "$commit"
printf 'CORE_VERSION=%s\n' "$core_version"
printf 'PACKAGE_VERSION=%s\n' "$package_version"
printf 'CONTRACT_RANGE=%s\n' "$range"
