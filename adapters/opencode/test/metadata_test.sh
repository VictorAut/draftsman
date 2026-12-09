#!/bin/sh
# Metadata test: the package metadata carries the shared declaration's values
# and is a byte copy of it.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
META="$DIST/metadata/compatibility.json"
SHARED="$REPO/packaged/compatibility.json"

fail() {
    printf 'metadata test: FAIL: %s\n' "$1" >&2
    exit 1
}

[ -f "$META" ] || fail "metadata/compatibility.json missing"

if command -v python3 > /dev/null 2>&1; then
    parse() { python3 -m json.tool "$1" > /dev/null 2>&1; }
    value() { # file json-path-expression
        python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(eval(sys.argv[2], {"d": d}))' "$1" "$2"
    }
elif command -v node > /dev/null 2>&1; then
    parse() { node -e 'JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"))' "$1"; }
    value() {
        node -e 'const d=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));console.log(eval(process.argv[2]))' "$1" "$2"
    }
else
    fail "no JSON tool available (python3 or node required for this test)"
fi

parse "$META" || fail "metadata does not parse as JSON"
parse "$SHARED" || fail "the shared compatibility declaration does not parse"

[ "$(value "$META" 'd["supported_core_contract_range"]["min"]')" = "$(value "$SHARED" 'd["supported_core_contract_range"]["min"]')" ] \
    || fail "supported_core_contract_range.min drifts from the shared declaration"
[ "$(value "$META" 'd["supported_core_contract_range"]["max"]')" = "$(value "$SHARED" 'd["supported_core_contract_range"]["max"]')" ] \
    || fail "supported_core_contract_range.max drifts from the shared declaration"
[ "$(value "$META" 'd["packaged_core_target"]')" = "$(value "$SHARED" 'd["packaged_core_target"]')" ] \
    || fail "packaged_core_target drifts from the shared declaration"

# The shipped metadata is a byte copy of the packaged declaration.
cmp -s "$META" "$SHARED" \
    || fail "metadata/compatibility.json is not a byte copy of packaged/compatibility.json"
printf 'metadata tests: all checks passed\n'
