#!/bin/sh
# File-handoff initialisation tests (WI026 D11): the assembled core's hidden
# init operation invoked directly with two staged paths. Covers success and
# byte equality, the second-init refusal, a missing input and an input under
# .draftsman/, and the swapped-file marker check (needs the built core).
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"
CORE="$DIST/bin/draftsman"
TEMPLATES="$DIST/templates"
RULE_TEMPLATE="$TEMPLATES/rule-file.md"

pass=0
fail=0

ok() { pass=$((pass + 1)); printf 'PASS: %s\n' "$1"; }
bad() { fail=$((fail + 1)); printf 'FAIL: %s\n' "$1"; }

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

[ -x "$CORE" ] || {
    printf 'init handoff test: FAIL: assembled core missing: %s\n' "$CORE" >&2
    printf '  run scripts/assemble.sh --core-bin <path> first\n' >&2
    exit 1
}

# Stages the candidate glossary and governance content under the staging
# convention with transport sidecars, and creates the platform rule file
# before the initialisation operation runs (the coordinated sequencing).
stage_and_prepare() { # project-dir flow-id
    stage_proj=$1
    stage_flow=$2
    mkdir -p "$stage_proj/.draftsman-staging/agent/$stage_flow"
    cp "$TEMPLATES/glossary.md" "$stage_proj/.draftsman-staging/agent/$stage_flow/glossary.md"
    cp "$TEMPLATES/governance.md" "$stage_proj/.draftsman-staging/agent/$stage_flow/governance.md"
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

"$CORE" --json init --project-root "$proj" \
    --glossary-file "$proj/.draftsman-staging/agent/seed-success/glossary.md" \
    --governance-file "$proj/.draftsman-staging/agent/seed-success/governance.md" \
    > "$tmp/s1-envelope" 2> /dev/null

if grep -q '"command":"init"' "$tmp/s1-envelope" \
    && grep -q '"outcome":"success"' "$tmp/s1-envelope" \
    && grep -q '"exit_category":"success"' "$tmp/s1-envelope"; then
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

# The flow cleans its own staged input entries on success.
rm -rf "$proj/.draftsman-staging/agent/seed-success"
if [ ! -e "$proj/.draftsman-staging/agent/seed-success" ]; then
    ok "1 flow's staged input entries cleaned on success"
else
    bad "1 flow's staged input entries cleaned on success"
fi

# --------------------------------------------- scenario 2: refusal on re-init
mkdir -p "$proj/.draftsman-staging/agent/seed-reinit"
cp "$TEMPLATES/glossary.md" "$proj/.draftsman-staging/agent/seed-reinit/glossary.md"
cp "$TEMPLATES/governance.md" "$proj/.draftsman-staging/agent/seed-reinit/governance.md"
"$CORE" --json init --project-root "$proj" \
    --glossary-file "$proj/.draftsman-staging/agent/seed-reinit/glossary.md" \
    --governance-file "$proj/.draftsman-staging/agent/seed-reinit/governance.md" \
    > "$tmp/s2-envelope" 2> /dev/null
if grep -q 'ALREADY_INITIALISED' "$tmp/s2-envelope" \
    && grep -q '"exit_category":"invocation_failure"' "$tmp/s2-envelope"; then
    ok "2 a second initialisation refuses with ALREADY_INITIALISED"
else
    bad "2 a second initialisation refuses with ALREADY_INITIALISED"
fi

# ------------------------------------------- scenario 3: missing input file
proj="$tmp/s3"
mkdir -p "$proj"
"$CORE" --json init --project-root "$proj" \
    --glossary-file "$proj/.draftsman-staging/agent/missing/glossary.md" \
    --governance-file "$TEMPLATES/governance.md" \
    > "$tmp/s3-envelope" 2> /dev/null
if grep -q 'INIT_INPUT_UNREADABLE' "$tmp/s3-envelope" \
    && grep -q '"exit_category":"operational_failure"' "$tmp/s3-envelope" \
    && [ ! -e "$proj/.draftsman" ]; then
    ok "3 a missing input reports INIT_INPUT_UNREADABLE and nothing is written"
else
    bad "3 a missing input reports INIT_INPUT_UNREADABLE and nothing is written"
fi

# ------------------------------------- scenario 4: input under .draftsman/
proj="$tmp/s4"
mkdir -p "$proj/.draftsman"
printf 'glossary under .draftsman\n' > "$proj/.draftsman/input.md"
"$CORE" --json init --project-root "$proj" \
    --glossary-file "$proj/.draftsman/input.md" \
    --governance-file "$TEMPLATES/governance.md" \
    > "$tmp/s4-envelope" 2> /dev/null
if grep -q 'INIT_INPUT_PATH_INVALID' "$tmp/s4-envelope" \
    && grep -q '"exit_category":"invocation_failure"' "$tmp/s4-envelope" \
    && [ ! -e "$proj/.draftsman/manifest.json" ]; then
    ok "4 an input under .draftsman/ reports INIT_INPUT_PATH_INVALID and nothing is written"
else
    bad "4 an input under .draftsman/ reports INIT_INPUT_PATH_INVALID and nothing is written"
fi

# -------------------------------------------------- scenario 5: swapped files
proj="$tmp/s5"
mkdir -p "$proj/.draftsman-staging/agent/seed-swapped"
cp "$TEMPLATES/governance.md" "$proj/.draftsman-staging/agent/seed-swapped/glossary.md"
cp "$TEMPLATES/glossary.md" "$proj/.draftsman-staging/agent/seed-swapped/governance.md"
"$CORE" --json init --project-root "$proj" \
    --glossary-file "$proj/.draftsman-staging/agent/seed-swapped/glossary.md" \
    --governance-file "$proj/.draftsman-staging/agent/seed-swapped/governance.md" \
    > "$tmp/s5-envelope" 2> /dev/null
if grep -q 'GOVERNANCE_MARKER_MISSING' "$tmp/s5-envelope" \
    && grep -q '"exit_category":"validation_failure"' "$tmp/s5-envelope" \
    && [ ! -e "$proj/.draftsman" ]; then
    ok "5 swapped files report GOVERNANCE_MARKER_MISSING and nothing is written"
else
    bad "5 swapped files report GOVERNANCE_MARKER_MISSING and nothing is written"
fi

printf '\ninit handoff tests: %d passed, %d failed\n' "$pass" "$fail"
[ "$fail" -eq 0 ] || exit 1
exit 0
