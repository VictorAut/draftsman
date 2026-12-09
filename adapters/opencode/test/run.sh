#!/bin/sh
# Draftsman OpenCode plugin package test dispatcher.
#
# Runs every package test script; each is standalone-failable. The suite is
# POSIX sh + coreutils + the real core binary only: no JavaScript runtime is
# required (a local bun/node is used only for an optional syntax check of the
# plugin sources, recorded separately).
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

tests="
layout_test.sh
assembly_test.sh
template_identity_test.sh
metadata_test.sh
executable_test.sh
transport_framing_test.sh
transport_roundtrip_test.sh
hygiene_test.sh
"

failed=0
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
