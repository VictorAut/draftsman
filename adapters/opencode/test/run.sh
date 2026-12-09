#!/bin/sh
# Draftsman OpenCode plugin package test dispatcher.
#
# Runs every package test script against the assembled package in dist/; each
# is standalone-failable. The suite is POSIX sh + coreutils + a built core
# binary; `npm` is used by pack_test.sh (skipped when absent) and `node` by
# registration_test.sh Part B (that part skipped when node is absent), while
# metadata_test.sh requires python3 or node and fails without either.
#
# The core is a build input, never a committed file. It is taken from
# DRAFTSMAN_BIN when set, otherwise from the first of
#   dist/draftsman-linux-x86_64                      (scripts/build-release.sh)
#   target/x86_64-unknown-linux-musl/release/draftsman
#   target/release/draftsman
# and passed to scripts/assemble.sh as --core-bin.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)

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

# Resolve the core the assembly and the core-executing tests consume.
core=${DRAFTSMAN_BIN:-}
if [ -z "$core" ]; then
    for candidate in "$REPO/dist/draftsman-linux-x86_64" \
        "$REPO/target/x86_64-unknown-linux-musl/release/draftsman" \
        "$REPO/target/release/draftsman"; do
        if [ -x "$candidate" ]; then
            core=$candidate
            break
        fi
    done
fi
if [ -z "$core" ]; then
    printf 'package suite: no core binary found\n' >&2
    printf '  build one first:  sh scripts/build-release.sh\n' >&2
    printf '  or set DRAFTSMAN_BIN to a built core binary\n' >&2
    exit 1
fi
case $core in
    /*) : ;;
    *) core="$PWD/$core" ;;
esac
[ -x "$core" ] || {
    printf 'package suite: the core binary is not executable: %s\n' "$core" >&2
    exit 1
}
DRAFTSMAN_BIN=$core
export DRAFTSMAN_BIN

# Every other script depends on a fresh dist/: assemble before anything else
# and fail fast with a named message.
printf '\n=== assemble (fresh dist/, core: %s) ===\n' "$core"
if ! sh "$PKG/scripts/assemble.sh" --core-bin "$core"; then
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