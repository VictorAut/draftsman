#!/bin/sh
# Unit tests for the shared platform composer (compose.sh).
#
# Fixture-based: no network, no repository state; POSIX sh + coreutils only.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
COMPOSE="$HERE/compose.sh"

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

pass=0
fail=0
ok() { pass=$((pass + 1)); printf 'PASS: %s\n' "$1"; }
bad() { fail=$((fail + 1)); printf 'FAIL: %s\n' "$1"; }

platform="$tmp/platform"
mkdir -p "$platform"

# expect_fail <label> <args...> : composition must exit non-zero and leave no
# output file behind. The output path is always "$tmp/out".
expect_fail() {
    label=$1
    shift
    rm -f "$tmp/out"
    if sh "$COMPOSE" "$@" > /dev/null 2>&1; then
        bad "$label (expected non-zero exit)"
    elif [ -e "$tmp/out" ]; then
        bad "$label (output file left behind)"
    else
        ok "$label"
    fi
}

# --------------------------------------------------------------- case 1
# Inline substitution (value with ${...} and backticks), a present block, an
# absent block, and a contract range produce the exact expected bytes.
cat > "$platform/vars" <<'EOF'
NAME=Widget ${ROOT}/`bin`
EOF
printf 'BLOCK __NAME__\n' > "$platform/present.md"
cat > "$tmp/template.md" <<'EOF'
Line: __NAME__/end
@@present@@
after
@@absent@@
range __CONTRACT_RANGE__
EOF
cat > "$tmp/expected" <<'EOF'
Line: Widget ${ROOT}/`bin`/end
BLOCK Widget ${ROOT}/`bin`
after
range 1..1
EOF
rm -f "$tmp/out"
if sh "$COMPOSE" --template "$tmp/template.md" --platform "$platform" \
    --contract-range 1..1 --output "$tmp/out" \
    && cmp -s "$tmp/expected" "$tmp/out"; then
    ok "1 inline substitution, present/absent blocks and contract range"
else
    bad "1 inline substitution, present/absent blocks and contract range"
fi

# --------------------------------------------------------------- case 2
# An empty value substitutes to nothing with no stray space.
printf 'EMPTY=\n' > "$platform/vars"
printf 'a__EMPTY__b\n' > "$tmp/t2.md"
printf 'ab\n' > "$tmp/e2"
rm -f "$tmp/out"
if sh "$COMPOSE" --template "$tmp/t2.md" --platform "$platform" \
    --output "$tmp/out" && cmp -s "$tmp/e2" "$tmp/out"; then
    ok "2 empty value substitutes to nothing"
else
    bad "2 empty value substitutes to nothing"
fi

# --------------------------------------------------------------- case 3
# An unsubstituted token fails and leaves no output file.
printf 'OK=1\n' > "$platform/vars"
printf '__MISSING__\n' > "$tmp/t3.md"
expect_fail "3 unsubstituted token fails with no output" \
    --template "$tmp/t3.md" --platform "$platform" --output "$tmp/out"

# --------------------------------------------------------------- case 4
# Residual @@ / malformed block tokens fail.
printf 'OK=1\n' > "$platform/vars"
printf 'text @@block@@\n' > "$tmp/t4a.md"
expect_fail "4a @@ inside a non-token line fails" \
    --template "$tmp/t4a.md" --platform "$platform" --output "$tmp/out"
printf '@@Bad@@\n' > "$tmp/t4b.md"
expect_fail "4b malformed block token (uppercase) fails" \
    --template "$tmp/t4b.md" --platform "$platform" --output "$tmp/out"
printf '@@\n' > "$tmp/t4c.md"
expect_fail "4c bare @@ fails" \
    --template "$tmp/t4c.md" --platform "$platform" --output "$tmp/out"

# --------------------------------------------------------------- case 5
# Invalid contract ranges fail.
printf 'OK=1\n' > "$platform/vars"
printf 'x\n' > "$tmp/t5.md"
for r in 1 1.. a..b 1..2..3; do
    expect_fail "5 invalid contract range: $r" \
        --template "$tmp/t5.md" --platform "$platform" \
        --contract-range "$r" --output "$tmp/out"
done

# --------------------------------------------------------------- case 6
# Rejected value characters and duplicate keys fail.
printf 'BAD=a&b\n' > "$platform/vars"
expect_fail "6a value with & fails" \
    --template "$tmp/t5.md" --platform "$platform" --output "$tmp/out"
printf 'BAD=a|b\n' > "$platform/vars"
expect_fail "6b value with | fails" \
    --template "$tmp/t5.md" --platform "$platform" --output "$tmp/out"
printf 'BAD=a\\b\n' > "$platform/vars"
expect_fail "6c value with backslash fails" \
    --template "$tmp/t5.md" --platform "$platform" --output "$tmp/out"
printf 'BAD=a__b\n' > "$platform/vars"
expect_fail "6d value with __ fails" \
    --template "$tmp/t5.md" --platform "$platform" --output "$tmp/out"
printf 'A=1\nA=2\n' > "$platform/vars"
expect_fail "6e duplicate key fails" \
    --template "$tmp/t5.md" --platform "$platform" --output "$tmp/out"

printf '\ncompose tests: %d passed, %d failed\n' "$pass" "$fail"
[ "$fail" -eq 0 ] || exit 1
exit 0
