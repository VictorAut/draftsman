#!/bin/sh
# Executable test: the bundled core runs and reports the compatibility
# handshake (acceptance criterion 4, mechanical).
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"
BIN="$DIST/bin/draftsman"

fail() {
    printf 'executable test: FAIL: %s\n' "$1" >&2
    exit 1
}

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

[ -f "$BIN" ] && [ -x "$BIN" ] || fail "bin/draftsman missing or not executable"
[ -x "$DIST/bin/draftsman-transport.sh" ] || fail "bin/draftsman-transport.sh is not executable"

"$BIN" version > "$tmp/out" 2>&1 \
    || fail "draftsman version failed"
grep -q 'draftsman' "$tmp/out" \
    || fail "version output has no version line"

"$BIN" --json version > "$tmp/env" 2>&1 \
    || fail "draftsman --json version failed"
grep -q '"command": "version"' "$tmp/env" \
    || fail "--json version is not a version envelope"
grep -q '"schema_version"' "$tmp/env" \
    || fail "version envelope lacks schema_version"

"$BIN" --json version --contract-range 1..1 > "$tmp/hs" 2>&1 \
    || fail "draftsman --json version --contract-range 1..1 failed"
grep -q '"compatible": true' "$tmp/hs" \
    || fail "compatibility handshake does not report compatible: true"

if command -v file > /dev/null 2>&1; then
    desc=$(file -b "$BIN")
    case $desc in
        *ELF*64-bit*x86-64*)
            case $desc in
                *statically\ linked* | *static-pie\ linked*) : ;;
                *) fail "the executable is not statically linked: $desc" ;;
            esac
            ;;
        *) fail "the executable is not a 64-bit x86-64 ELF: $desc" ;;
    esac
else
    printf 'executable test: file(1) unavailable; ELF check skipped\n'
fi

printf 'executable tests: all checks passed\n'
