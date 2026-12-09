#!/bin/sh
# Prints the supported core contract range as <min>..<max>.
#
# Usage: range.sh [<compatibility.json>]
#
# The range is read from supported_core_contract_range in the given JSON file
# (default: <repo>/packaged/compatibility.json). The parse is strict: the
# object must exist and yield exactly one numeric min and one numeric max.
#
# POSIX sh + coreutils only.
set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=$(CDPATH= cd -- "$HERE/../../.." && pwd)

file=${1:-"$REPO/packaged/compatibility.json"}

fail() {
    echo "range.sh: $1" >&2
    exit 1
}

[ -f "$file" ] || fail "compatibility file not found: $file"

# The packaged file is single-line machine-managed JSON. Extract the object
# body after the supported_core_contract_range key.
obj=$(sed -n 's/.*"supported_core_contract_range"[[:space:]]*:[[:space:]]*{\([^}]*\)}.*/\1/p' "$file")
[ -n "$obj" ] || fail "supported_core_contract_range object not found in $file"

min_hits=$(printf '%s\n' "$obj" | grep -o '"min"' | wc -l)
max_hits=$(printf '%s\n' "$obj" | grep -o '"max"' | wc -l)
[ "$min_hits" -eq 1 ] || fail "expected exactly one min in supported_core_contract_range"
[ "$max_hits" -eq 1 ] || fail "expected exactly one max in supported_core_contract_range"

min=$(printf '%s\n' "$obj" | sed -n 's/.*"min"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p')
max=$(printf '%s\n' "$obj" | sed -n 's/.*"max"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p')
[ -n "$min" ] || fail "could not parse a numeric min"
[ -n "$max" ] || fail "could not parse a numeric max"

case "$min..$max" in
    [0-9]*..[0-9]*) : ;;
    *) fail "parsed range has the wrong shape: $min..$max" ;;
esac
dots=$(printf '%s' "$min..$max" | tr -cd '.' | wc -c)
[ "$dots" -eq 2 ] || fail "parsed range has the wrong shape: $min..$max"

printf '%s..%s\n' "$min" "$max"
