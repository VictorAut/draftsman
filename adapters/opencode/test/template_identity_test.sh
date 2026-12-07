#!/bin/sh
# Template identity test: the shipped shared templates are byte-identical
# copies of the shared content tree's templates.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
PACKAGED="$REPO/packaged"

fail() {
    printf 'template identity test: FAIL: %s\n' "$1" >&2
    exit 1
}

cmp -s "$PACKAGED/templates/governance.md" "$PKG/templates/governance.md" \
    || fail "templates/governance.md is not a byte-identical copy"
cmp -s "$PACKAGED/templates/glossary.md" "$PKG/templates/glossary.md" \
    || fail "templates/glossary.md is not a byte-identical copy"

printf 'template identity tests: all checks passed\n'
