#!/bin/sh
# Draftsman OpenCode plugin package test dispatcher.
#
# Runs every package test script against the assembled package in dist/; each
# is standalone-failable. The suite is POSIX sh + coreutils + the real core
# binary; `npm` is used by pack_test.sh (skipped when absent) and `node` by
# registration_test.sh Part B (that part skipped when node is absent), while
# metadata_test.sh requires python3 or node and fails without either.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)

tests="
layout_test.sh
assembly_test.sh
template_identity_test.sh
metadata_test.sh
executable_test.sh
pack_test.sh
registration_test.sh
transport_framing_test.sh
transport_roundtrip_test.sh
hygiene_test.sh
"

failed=0

# Every other script depends on a fresh dist/: assemble before anything else
# and fail fast with a named message.
printf '\n=== assemble (fresh dist/) ===\n'
if ! sh "$PKG/scripts/assemble.sh"; then
    printf 'package suite: assembly failed\n' >&2
    exit 1
fi

printf '\n=== shared compose.test.sh ===\n'
if sh "$HERE/../../shared/platform/compose.test.sh"; then
    :
else
    failed=$((failed + 1))
fi
for t in $tests; do
    printf '\n=== %s ===\n' "$t"
    if sh "$HERE/$t"; then
        :
    else
        failed=$((failed + 1))
    fi
done

printf '\npackage suite: %d script(s) failed\n' "$failed"
[ "$failed" -eq 0 ] || exit 1
exit 0
