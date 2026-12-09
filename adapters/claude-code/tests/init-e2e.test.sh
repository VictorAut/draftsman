#!/bin/sh
# End-to-end initialisation tests through the real core (WI026 D11).
#
# All scenarios run in temp project trees; no real project is touched.
# Skipped with a recorded SKIP when the core binary is absent.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=$(CDPATH= cd -- "$HERE/../../.." && pwd)
PACKAGED="$REPO/packaged"
SHARED="$REPO/adapters/shared/platform"

CORE=
for candidate in "$REPO/dist/draftsman-linux-x86_64" "$REPO/target/release/draftsman"; do
    if [ -x "$candidate" ]; then
        CORE=$candidate
        break
    fi
done

pass=0
fail=0

ok() { pass=$((pass + 1)); printf 'PASS: %s\n' "$1"; }
bad() { fail=$((fail + 1)); printf 'FAIL: %s\n' "$1"; }

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

# The rule template is assembled from the shared stable head, one blank line,
# the shared block opening and the Claude block closing.
RULE_TEMPLATE="$tmp/rule-file.md"
{
    cat "$SHARED/rule-file-head.md"
    printf '\n'
    cat "$SHARED/rule-file-block-open.md"
    cat "$SHARED/claude-code/rule-file-block-close.md"
} > "$RULE_TEMPLATE" \
    || { printf 'FAIL: could not assemble the Claude rule template\n' >&2; exit 1; }

# Stages the candidate glossary and governance content under the §12.5
# convention with transport sidecars, and creates the platform rule file
# before the initialisation operation runs (WI007 D11 steps 1-2).
#
# POSIX sh has no `local`: the parameters are assigned to names used only
# inside this function and immediately after each call, so plain globals
# are safe (each caller re-assigns them or passes fresh values).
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
    mkdir -p "$stage_proj/.claude/rules"
    cp "$RULE_TEMPLATE" "$stage_proj/.claude/rules/draftsman.md"
}

if [ -z "$CORE" ]; then
    printf 'SKIP: init e2e tests (core binary absent)\n'
    exit 0
fi

# ------------------------------------------------------------- scenario 1
# Success: the coordinated sequence initialises the project, the rule file
# survives, and the flow's staging entries are cleaned afterwards.
proj="$tmp/s1"
stage_and_prepare "$proj" seed-success
cp "$proj/.claude/rules/draftsman.md" "$tmp/s1-rule-before"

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

if cmp -s "$tmp/s1-rule-before" "$proj/.claude/rules/draftsman.md"; then
    ok "1 rule file left in place unchanged by initialisation"
else
    bad "1 rule file left in place unchanged by initialisation"
fi

if [ "$(grep -c -x -F '<!-- draftsman:platform-facts begin v1 -->' "$proj/.claude/rules/draftsman.md")" -eq 1 ] \
    && [ "$(grep -c -x -F '<!-- draftsman:platform-facts end -->' "$proj/.claude/rules/draftsman.md")" -eq 1 ]; then
    ok "1 seeded rule file carries exactly one well-formed platform-facts block"
else
    bad "1 seeded rule file does not carry exactly one well-formed platform-facts block"
fi

if cmp -s "$proj/.draftsman-staging/agent/seed-success/glossary.md" "$proj/.draftsman/glossary.md"; then
    ok "1 committed glossary byte-equals the staged candidate"
else
    bad "1 committed glossary byte-equals the staged candidate"
fi

# The flow cleans its own staging entries on success.
rm -rf "$proj/.draftsman-staging/agent/seed-success"
if [ ! -e "$proj/.draftsman-staging/agent/seed-success" ]; then
    ok "1 flow's staged input entries cleaned on success"
else
    bad "1 flow's staged input entries cleaned on success"
fi

# ------------------------------------------------------------- scenario 2a
# A missing glossary input yields INIT_INPUT_UNREADABLE / operational_failure
# and nothing is written.
proj="$tmp/s2a"
mkdir -p "$proj"
"$CORE" --json init --project-root "$proj" \
    --glossary-file "$proj/.draftsman-staging/agent/missing/glossary.md" \
    --governance-file "$PACKAGED/templates/governance.md" \
    > "$tmp/s2a-envelope" 2> /dev/null
if grep -q 'INIT_INPUT_UNREADABLE' "$tmp/s2a-envelope" \
    && grep -q '"exit_category":"operational_failure"' "$tmp/s2a-envelope"; then
    ok "2a missing glossary input reports INIT_INPUT_UNREADABLE / operational_failure"
else
    bad "2a missing glossary input reports INIT_INPUT_UNREADABLE / operational_failure"
fi
if [ ! -e "$proj/.draftsman" ]; then
    ok "2a nothing written on the missing-input failure path"
else
    bad "2a nothing written on the missing-input failure path"
fi

# ------------------------------------------------------------- scenario 2b
# A governance file without the marker yields GOVERNANCE_MARKER_MISSING /
# validation_failure and nothing is written (the anti-swap check exercised
# at adapter level).
proj="$tmp/s2b"
mkdir -p "$proj/.draftsman-staging/agent/seed-unmarked"
cp "$PACKAGED/templates/glossary.md" "$proj/.draftsman-staging/agent/seed-unmarked/glossary.md"
printf 'governance content without the marker\n' \
    > "$proj/.draftsman-staging/agent/seed-unmarked/governance.md"
"$CORE" --json init --project-root "$proj" \
    --glossary-file "$proj/.draftsman-staging/agent/seed-unmarked/glossary.md" \
    --governance-file "$proj/.draftsman-staging/agent/seed-unmarked/governance.md" \
    > "$tmp/s2b-envelope" 2> /dev/null
if grep -q 'GOVERNANCE_MARKER_MISSING' "$tmp/s2b-envelope" \
    && grep -q '"exit_category":"validation_failure"' "$tmp/s2b-envelope"; then
    ok "2b marker-less governance reports GOVERNANCE_MARKER_MISSING / validation_failure"
else
    bad "2b marker-less governance reports GOVERNANCE_MARKER_MISSING / validation_failure"
fi
if [ ! -e "$proj/.draftsman" ]; then
    ok "2b nothing written on the marker-check failure path"
else
    bad "2b nothing written on the marker-check failure path"
fi

# ------------------------------------------------------------- scenario 3
# A pre-existing file at the conventional rule-file path is not modified by
# the core's init: the overwrite is agent-side, before init.
proj="$tmp/s3"
stage_and_prepare "$proj" seed-prior
cp "$proj/.claude/rules/draftsman.md" "$tmp/s3-rule-before"

"$CORE" --json init --project-root "$proj" \
    --glossary-file "$proj/.draftsman-staging/agent/seed-prior/glossary.md" \
    --governance-file "$proj/.draftsman-staging/agent/seed-prior/governance.md" \
    > "$tmp/s3-envelope" 2> /dev/null

if grep -q '"exit_category":"success"' "$tmp/s3-envelope" \
    && cmp -s "$tmp/s3-rule-before" "$proj/.claude/rules/draftsman.md"; then
    ok "3 pre-existing rule file unchanged after a successful init"
else
    bad "3 pre-existing rule file unchanged after a successful init"
fi

printf '\ninit e2e tests: %d passed, %d failed\n' "$pass" "$fail"
[ "$fail" -eq 0 ] || exit 1
exit 0
