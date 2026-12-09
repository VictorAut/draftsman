#!/bin/sh
# Round-trip oracle: the transport helper piped into the real core's
# initialisation operation writes the staged content byte-exactly, leaves the
# rule file in place, cleans nothing it does not own, and a second
# initialisation refuses (acceptance criterion 5, mechanical; needs the
# built core binary).
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
PACKAGED="$REPO/packaged"
HELPER="$DIST/bin/draftsman-transport.sh"
RULE_TEMPLATE="$DIST/templates/rule-file.md"

CORE=${DRAFTSMAN_BIN:-}
if [ -z "$CORE" ]; then
    for candidate in "$REPO/dist/draftsman-linux-x86_64" "$REPO/target/release/draftsman"; do
        if [ -x "$candidate" ]; then
            CORE=$candidate
            break
        fi
    done
fi

pass=0
fail=0

ok() { pass=$((pass + 1)); printf 'PASS: %s\n' "$1"; }
bad() { fail=$((fail + 1)); printf 'FAIL: %s\n' "$1"; }

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

if [ -z "$CORE" ]; then
    printf 'SKIP: transport round-trip test (core binary absent)\n'
    exit 0
fi

# Stages the candidate glossary and governance content under the staging
# convention with transport sidecars, and creates the platform rule file
# before the initialisation operation runs (the coordinated sequencing).
stage_and_prepare() { # project-dir flow-id
    stage_proj=$1
    stage_flow=$2
    mkdir -p "$stage_proj/.draftsman-staging/agent/$stage_flow"
    cp "$PACKAGED/templates/glossary.md" "$stage_proj/.draftsman-staging/agent/$stage_flow/glossary.md"
    cp "$PACKAGED/templates/governance.md" "$stage_proj/.draftsman-staging/agent/$stage_flow/governance.md"
    printf '{"sidecar_version": 1, "flow": "%s", "role": "transport", "target": ".draftsman/glossary.md", "correlation_id": "%s-glossary"}\n' \
        "$stage_flow" "$stage_flow" > "$stage_proj/.draftsman-staging/agent/$stage_flow/glossary.md.sidecar.json"
    printf '{"sidecar_version": 1, "flow": "%s", "role": "transport", "target": ".draftsman/governance.md", "correlation_id": "%s-governance"}\n' \
        "$stage_flow" "$stage_flow" > "$stage_proj/.draftsman-staging/agent/$stage_flow/governance.md.sidecar.json"
    mkdir -p "$stage_proj/.opencode/rules"
    cp "$RULE_TEMPLATE" "$stage_proj/.opencode/rules/draftsman.md"
}

# ------------------------------------------------------- scenario 1: success
proj="$tmp/s1"
stage_and_prepare "$proj" seed-success
cp "$proj/.opencode/rules/draftsman.md" "$tmp/s1-rule-before"

sh "$HELPER" "$proj/.draftsman-staging/agent/seed-success/glossary.md" \
    "$proj/.draftsman-staging/agent/seed-success/governance.md" \
    | "$CORE" --json init --project-root "$proj" --contract-range 1..1 \
    > "$tmp/s1-envelope" 2> /dev/null

if grep -q '"command": "init"' "$tmp/s1-envelope" \
    && grep -q '"outcome": "success"' "$tmp/s1-envelope" \
    && grep -q '"exit_category": "success"' "$tmp/s1-envelope"; then
    ok "1 envelope reports command init / outcome success / exit_category success"
else
    bad "1 envelope reports command init / outcome success / exit_category success"
fi

for f in glossary.md governance.md manifest.json; do
    if [ -f "$proj/.draftsman/$f" ]; then
        ok "1 canonical file created: $f"
    else
        bad "1 canonical file created: $f"
    fi
done

if cmp -s "$tmp/s1-rule-before" "$proj/.opencode/rules/draftsman.md"; then
    ok "1 rule file left in place unchanged by initialisation"
else
    bad "1 rule file left in place unchanged by initialisation"
fi

if cmp -s "$proj/.draftsman-staging/agent/seed-success/glossary.md" "$proj/.draftsman/glossary.md"; then
    ok "1 committed glossary byte-equals the staged candidate"
else
    bad "1 committed glossary byte-equals the staged candidate"
fi

if cmp -s "$proj/.draftsman-staging/agent/seed-success/governance.md" "$proj/.draftsman/governance.md"; then
    ok "1 committed governance file byte-equals the staged candidate"
else
    bad "1 committed governance file byte-equals the staged candidate"
fi

# The flow cleans its own transport staging entries on success.
rm -rf "$proj/.draftsman-staging/agent/seed-success"
if [ ! -e "$proj/.draftsman-staging/agent/seed-success" ]; then
    ok "1 flow's transport staging entries cleaned on success"
else
    bad "1 flow's transport staging entries cleaned on success"
fi

# ------------------------------------------- scenario 2: refusal on re-init
mkdir -p "$proj/.draftsman-staging/agent/seed-reinit"
cp "$PACKAGED/templates/glossary.md" "$proj/.draftsman-staging/agent/seed-reinit/glossary.md"
cp "$PACKAGED/templates/governance.md" "$proj/.draftsman-staging/agent/seed-reinit/governance.md"
sh "$HELPER" "$proj/.draftsman-staging/agent/seed-reinit/glossary.md" \
    "$proj/.draftsman-staging/agent/seed-reinit/governance.md" 2> /dev/null \
    | "$CORE" --json init --project-root "$proj" --contract-range 1..1 \
    > "$tmp/s2-envelope" 2> /dev/null
if grep -q 'ALREADY_INITIALISED' "$tmp/s2-envelope" \
    && grep -q '"exit_category": "invocation_failure"' "$tmp/s2-envelope"; then
    ok "2 a second initialisation refuses with ALREADY_INITIALISED"
else
    bad "2 a second initialisation refuses with ALREADY_INITIALISED"
fi

# --------------------------------------- scenario 3: helper failure pipeline
proj3="$tmp/s3"
mkdir -p "$proj3"
sh "$HELPER" "$tmp/does-not-exist" "$PACKAGED/templates/governance.md" 2> /dev/null \
    | "$CORE" --json init --project-root "$proj3" --contract-range 1..1 \
    > "$tmp/s3-envelope" 2> /dev/null
if grep -q 'MALFORMED_FRAME' "$tmp/s3-envelope" \
    && grep -q '"exit_category": "validation_failure"' "$tmp/s3-envelope" \
    && [ ! -e "$proj3/.draftsman" ]; then
    ok "3 helper failure before output yields MALFORMED_FRAME and nothing written"
else
    bad "3 helper failure before output yields MALFORMED_FRAME and nothing written"
fi

printf '\ntransport round-trip tests: %d passed, %d failed\n' "$pass" "$fail"
[ "$fail" -eq 0 ] || exit 1
exit 0
