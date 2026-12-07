#!/bin/sh
# Transport-helper framing tests (WI011 spec D7; acceptance criterion 3).
#
# POSIX sh harness. Builds the expected §8.4 framing independently
# (`stat -c %s` + `cat`) and compares the helper's output byte-for-byte
# with `cmp`. The end-to-end case (12) needs the built core and is skipped
# with a recorded SKIP when the binary is absent.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
HELPER="$HERE/../scripts/draftsman-transport.sh"
REPO=$(CDPATH= cd -- "$HERE/../../.." && pwd)

# The core binary: the staged release artifact or a local release build.
CORE=
for candidate in "$REPO/dist/draftsman-linux-x86_64" "$REPO/target/release/draftsman"; do
    if [ -x "$candidate" ]; then
        CORE=$candidate
        break
    fi
done

pass=0
fail=0
skip=0

ok() { pass=$((pass + 1)); printf 'PASS: %s\n' "$1"; }
bad() { fail=$((fail + 1)); printf 'FAIL: %s\n' "$1"; }
skipped() { skip=$((skip + 1)); printf 'SKIP: %s\n' "$1"; }

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

# Appends the expected framing of one input file to the expected-output
# file: decimal byte count (stat), one newline, the exact bytes (cat).
append_expected_stream() {
    size=$(stat -c %s "$1")
    { printf '%s\n' "$size"; cat "$1"; } >> "$2"
}

# Runs the helper with stdout/stderr captured into files.
run_helper() {
    sh "$HELPER" "$@" > "$tmp/out" 2> "$tmp/err"
}

# Runs the helper expecting failure: captures the status explicitly so the
# caller can assert on it (a non-zero exit is the expected outcome here).
run_helper_failing() {
    sh "$HELPER" "$@" > "$tmp/out" 2> "$tmp/err"
    helper_status=$?
}

# ---------------------------------------------------------------- case 1
# Two ordinary text files: byte-exact framing (count, bytes, count, bytes).
printf 'alpha glossary line\nsecond line\n' > "$tmp/c1-glossary"
printf 'governance body\n' > "$tmp/c1-governance"
: > "$tmp/c1-expected"
append_expected_stream "$tmp/c1-glossary" "$tmp/c1-expected"
append_expected_stream "$tmp/c1-governance" "$tmp/c1-expected"
if run_helper "$tmp/c1-glossary" "$tmp/c1-governance" && cmp -s "$tmp/out" "$tmp/c1-expected"; then
    ok "1 two ordinary text files frame byte-exactly"
else
    bad "1 two ordinary text files frame byte-exactly"
fi

# ---------------------------------------------------------------- case 2
# Empty glossary file: "0\n" then nothing for stream 1.
: > "$tmp/c2-glossary"
printf 'governance\n' > "$tmp/c2-governance"
: > "$tmp/c2-expected"
append_expected_stream "$tmp/c2-glossary" "$tmp/c2-expected"
append_expected_stream "$tmp/c2-governance" "$tmp/c2-expected"
if run_helper "$tmp/c2-glossary" "$tmp/c2-governance" && cmp -s "$tmp/out" "$tmp/c2-expected"; then
    ok "2 empty glossary file frames as 0 then nothing"
else
    bad "2 empty glossary file frames as 0 then nothing"
fi

# ---------------------------------------------------------------- case 3
# A file without a trailing newline: bytes unmodified, no newline appended.
printf 'no trailing newline here' > "$tmp/c3-glossary"
printf 'governance without newline either' > "$tmp/c3-governance"
: > "$tmp/c3-expected"
append_expected_stream "$tmp/c3-glossary" "$tmp/c3-expected"
append_expected_stream "$tmp/c3-governance" "$tmp/c3-expected"
if run_helper "$tmp/c3-glossary" "$tmp/c3-governance" && cmp -s "$tmp/out" "$tmp/c3-expected"; then
    ok "3 files without trailing newlines pass through unmodified"
else
    bad "3 files without trailing newlines pass through unmodified"
fi

# ---------------------------------------------------------------- case 4
# CRLF content and multi-byte UTF-8 content: byte-exact.
printf 'crlf line\r\nsecond crlf line\r\n' > "$tmp/c4-glossary"
printf 'governance — em dash, ünïcode, 日本語\n' > "$tmp/c4-governance"
: > "$tmp/c4-expected"
append_expected_stream "$tmp/c4-glossary" "$tmp/c4-expected"
append_expected_stream "$tmp/c4-governance" "$tmp/c4-expected"
if run_helper "$tmp/c4-glossary" "$tmp/c4-governance" && cmp -s "$tmp/out" "$tmp/c4-expected"; then
    ok "4 CRLF and multi-byte UTF-8 content frame byte-exactly"
else
    bad "4 CRLF and multi-byte UTF-8 content frame byte-exactly"
fi

# ---------------------------------------------------------------- case 5
# Content containing NUL bytes: byte-exact (binary safety).
{ printf 'before-nul'; head -c 1 /dev/zero; printf 'after-nul'; head -c 3 /dev/zero; } > "$tmp/c5-glossary"
{ printf 'gov'; head -c 2 /dev/zero; printf 'end'; } > "$tmp/c5-governance"
: > "$tmp/c5-expected"
append_expected_stream "$tmp/c5-glossary" "$tmp/c5-expected"
append_expected_stream "$tmp/c5-governance" "$tmp/c5-expected"
if run_helper "$tmp/c5-glossary" "$tmp/c5-governance" && cmp -s "$tmp/out" "$tmp/c5-expected"; then
    ok "5 NUL-byte content frames byte-exactly"
else
    bad "5 NUL-byte content frames byte-exactly"
fi

# ---------------------------------------------------------------- case 6
# A >= 1 MiB file: byte-exact.
head -c 1048577 /dev/zero | tr '\0' 'q' > "$tmp/c6-glossary"
printf 'governance after the large stream\n' > "$tmp/c6-governance"
: > "$tmp/c6-expected"
append_expected_stream "$tmp/c6-glossary" "$tmp/c6-expected"
append_expected_stream "$tmp/c6-governance" "$tmp/c6-expected"
if run_helper "$tmp/c6-glossary" "$tmp/c6-governance" && cmp -s "$tmp/out" "$tmp/c6-expected"; then
    ok "6 a 1 MiB-plus stream frames byte-exactly"
else
    bad "6 a 1 MiB-plus stream frames byte-exactly"
fi

# ---------------------------------------------------------------- case 7
# Missing or unreadable first argument: non-zero exit, empty stdout, a
# stderr diagnostic.
run_helper_failing "$tmp/does-not-exist" "$tmp/c1-governance"
if [ "$helper_status" -ne 0 ] && [ ! -s "$tmp/out" ] && [ -s "$tmp/err" ]; then
    ok "7 missing first argument refused with empty stdout"
else
    bad "7 missing first argument refused with empty stdout"
fi

chmod 000 "$tmp/c1-glossary"
run_helper_failing "$tmp/c1-glossary" "$tmp/c1-governance"
if [ "$helper_status" -ne 0 ] && [ ! -s "$tmp/out" ] && [ -s "$tmp/err" ]; then
    ok "7b unreadable first argument refused with empty stdout"
else
    bad "7b unreadable first argument refused with empty stdout"
fi
chmod 644 "$tmp/c1-glossary"

# ---------------------------------------------------------------- case 8
# Wrong argument count: usage on stderr, non-zero exit, empty stdout.
count_wrong_args_ok=yes
for args in 0 1 3; do
    case $args in
        0) run_helper ;;
        1) run_helper "$tmp/c1-glossary" ;;
        3) run_helper "$tmp/c1-glossary" "$tmp/c1-governance" extra ;;
    esac
    status=$?
    [ "$status" -ne 0 ] || count_wrong_args_ok=no
    [ ! -s "$tmp/out" ] || count_wrong_args_ok=no
    grep -q 'usage:' "$tmp/err" || count_wrong_args_ok=no
done
if [ "$count_wrong_args_ok" = yes ]; then
    ok "8 wrong argument counts refused with usage on stderr"
else
    bad "8 wrong argument counts refused with usage on stderr"
fi

# ---------------------------------------------------------------- case 9
# An input path with a .draftsman path component: refused, non-zero exit,
# empty stdout.
mkdir -p "$tmp/.draftsman" "$tmp/nested/.draftsman"
printf 'content\n' > "$tmp/.draftsman/glossary"
printf 'content\n' > "$tmp/nested/.draftsman/glossary"
case_dot_ok=yes
for bad_path in "$tmp/.draftsman/glossary" "$tmp/nested/.draftsman/glossary" ".draftsman" "$tmp/.draftsman/"; do
    run_helper_failing "$bad_path" "$tmp/c1-governance"
    [ "$helper_status" -ne 0 ] || case_dot_ok=no
    [ ! -s "$tmp/out" ] || case_dot_ok=no
done
if [ "$case_dot_ok" = yes ]; then
    ok "9 .draftsman path components refused"
else
    bad "9 .draftsman path components refused"
fi

# ---------------------------------------------------------------- case 10
# Input under .draftsman-staging/: accepted (the required location).
mkdir -p "$tmp/.draftsman-staging/agent/run"
printf 'staged glossary\n' > "$tmp/.draftsman-staging/agent/run/glossary.md"
printf 'staged governance\n' > "$tmp/.draftsman-staging/agent/run/governance.md"
: > "$tmp/c10-expected"
append_expected_stream "$tmp/.draftsman-staging/agent/run/glossary.md" "$tmp/c10-expected"
append_expected_stream "$tmp/.draftsman-staging/agent/run/governance.md" "$tmp/c10-expected"
if run_helper "$tmp/.draftsman-staging/agent/run/glossary.md" "$tmp/.draftsman-staging/agent/run/governance.md" \
    && cmp -s "$tmp/out" "$tmp/c10-expected"; then
    ok "10 .draftsman-staging inputs accepted"
else
    bad "10 .draftsman-staging inputs accepted"
fi

# ---------------------------------------------------------------- case 11
# Output ends exactly at stream 2's last byte: no trailing additions.
tail -c 1 "$tmp/out" > "$tmp/c11-out-last"
tail -c 1 "$tmp/.draftsman-staging/agent/run/governance.md" > "$tmp/c11-gov-last"
if cmp -s "$tmp/c11-out-last" "$tmp/c11-gov-last"; then
    ok "11 output ends exactly at stream 2's last byte"
else
    bad "11 output ends exactly at stream 2's last byte"
fi

# ---------------------------------------------------------------- case 12
# End-to-end through the real core (needs the built binary).
if [ -z "$CORE" ]; then
    skipped "12 end-to-end init (core binary absent)"
else
    # 12a: success — the helper piped into init initialises a temp project.
    proj="$tmp/c12-project"
    mkdir -p "$proj/.draftsman-staging/agent/e2e"
    cp "$REPO/packaged/templates/glossary.md" "$proj/.draftsman-staging/agent/e2e/glossary.md"
    cp "$REPO/packaged/templates/governance.md" "$proj/.draftsman-staging/agent/e2e/governance.md"
    if sh "$HELPER" "$proj/.draftsman-staging/agent/e2e/glossary.md" \
        "$proj/.draftsman-staging/agent/e2e/governance.md" \
        | "$CORE" --json init --project-root "$proj" --contract-range 1..1 \
        > "$tmp/c12-envelope" 2> "$tmp/c12-err" \
        && grep -q '"command": "init"' "$tmp/c12-envelope" \
        && grep -q '"exit_category": "success"' "$tmp/c12-envelope" \
        && [ -f "$proj/.draftsman/manifest.json" ]; then
        ok "12a helper | core init yields a success envelope"
    else
        bad "12a helper | core init yields a success envelope"
    fi

    # 12b: failure before output — the helper emits nothing, the core
    # reports MALFORMED_FRAME / validation_failure, nothing is written.
    proj2="$tmp/c12-project-b"
    mkdir -p "$proj2"
    sh "$HELPER" "$tmp/does-not-exist" "$tmp/c1-governance" 2> /dev/null \
        | "$CORE" --json init --project-root "$proj2" --contract-range 1..1 \
        > "$tmp/c12b-envelope" 2> /dev/null
    if grep -q 'MALFORMED_FRAME' "$tmp/c12b-envelope" \
        && grep -q '"exit_category": "validation_failure"' "$tmp/c12b-envelope" \
        && [ ! -e "$proj2/.draftsman" ]; then
        ok "12b helper failure before output yields MALFORMED_FRAME and nothing written"
    else
        bad "12b helper failure before output yields MALFORMED_FRAME and nothing written"
    fi
fi

printf '\ntransport-helper tests: %d passed, %d failed, %d skipped\n' "$pass" "$fail" "$skip"
[ "$fail" -eq 0 ] || exit 1
exit 0
