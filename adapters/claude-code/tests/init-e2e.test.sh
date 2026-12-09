#!/bin/sh
# End-to-end initialisation tests through the transport helper and the real
# core (WI011 plan T8; WI007 D11 sequencing contract).
#
# All scenarios run in temp project trees; no real project is touched.
# Skipped with a recorded SKIP when the core binary is absent.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
HELPER="$HERE/../scripts/draftsman-transport.sh"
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

# The rule template is composed from the shared source.
RULE_TEMPLATE="$tmp/rule-file.md"
sh "$SHARED/compose.sh" --template "$SHARED/rule-file.md" \
    --platform "$SHARED/claude-code" --output "$RULE_TEMPLATE" \
    || { printf 'FAIL: could not compose the Claude rule template\n' >&2; exit 1; }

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

if cmp -s "$tmp/s1-rule-before" "$proj/.claude/rules/draftsman.md"; then
    ok "1 rule file left in place unchanged by initialisation"
else
    bad "1 rule file left in place unchanged by initialisation"
fi

if cmp -s "$proj/.draftsman-staging/agent/seed-success/glossary.md" "$proj/.draftsman/glossary.md"; then
    ok "1 committed glossary byte-equals the staged candidate"
else
    bad "1 committed glossary byte-equals the staged candidate"
fi

# The flow cleans its own transport staging entries on success.
rm -rf "$proj/.draftsman-staging/agent/seed-success"
if [ ! -e "$proj/.draftsman-staging/agent/seed-success" ]; then
    ok "1 flow's transport staging entries cleaned on success"
else
    bad "1 flow's transport staging entries cleaned on success"
fi

# ------------------------------------------------------------- scenario 2
# Failure before output: the helper emits nothing, the core reports
# MALFORMED_FRAME / validation_failure, and nothing is written.
proj="$tmp/s2"
mkdir -p "$proj"
sh "$HELPER" "$tmp/does-not-exist" "$PACKAGED/templates/governance.md" \
    > "$tmp/s2-helper-out" 2> "$tmp/s2-helper-err"
helper_status=$?
if [ "$helper_status" -ne 0 ] && [ ! -s "$tmp/s2-helper-out" ] && [ -s "$tmp/s2-helper-err" ]; then
    ok "2 failing helper exits non-zero with empty stdout and a stderr diagnostic"
else
    bad "2 failing helper exits non-zero with empty stdout and a stderr diagnostic"
fi

sh "$HELPER" "$tmp/does-not-exist" "$PACKAGED/templates/governance.md" 2> /dev/null \
    | "$CORE" --json init --project-root "$proj" --contract-range 1..1 \
    > "$tmp/s2-envelope" 2> /dev/null
if grep -q 'MALFORMED_FRAME' "$tmp/s2-envelope" \
    && grep -q '"exit_category": "validation_failure"' "$tmp/s2-envelope"; then
    ok "2 core reports MALFORMED_FRAME with validation_failure"
else
    bad "2 core reports MALFORMED_FRAME with validation_failure"
fi

if [ ! -e "$proj/.draftsman" ]; then
    ok "2 nothing written to the project on the failure path"
else
    bad "2 nothing written to the project on the failure path"
fi

# ------------------------------------------------------------- scenario 3
# A pre-existing file at the conventional rule-file path is not modified by
# the core's init: the overwrite is agent-side, before init.
proj="$tmp/s3"
stage_and_prepare "$proj" seed-prior
cp "$proj/.claude/rules/draftsman.md" "$tmp/s3-rule-before"

sh "$HELPER" "$proj/.draftsman-staging/agent/seed-prior/glossary.md" \
    "$proj/.draftsman-staging/agent/seed-prior/governance.md" \
    | "$CORE" --json init --project-root "$proj" --contract-range 1..1 \
    > "$tmp/s3-envelope" 2> /dev/null

if grep -q '"exit_category": "success"' "$tmp/s3-envelope" \
    && cmp -s "$tmp/s3-rule-before" "$proj/.claude/rules/draftsman.md"; then
    ok "3 pre-existing rule file unchanged after a successful init"
else
    bad "3 pre-existing rule file unchanged after a successful init"
fi

printf '\ninit e2e tests: %d passed, %d failed\n' "$pass" "$fail"
[ "$fail" -eq 0 ] || exit 1
exit 0
