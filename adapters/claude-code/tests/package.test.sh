#!/bin/sh
# Structural checks on the assembled Claude Code plugin package
# (WI011 plan T7; acceptance criteria 1, 2, 4, 6, 7 and the byte-identity
# invariants).
#
# Expects the assembled tree at target/claude-code-plugin/ (run standalone
# or from build.sh). The rule template is the static three-part composition
# (stable head, shared block opening, Claude block closing) and each seeding
# command is its packaged source plus the six-line platform bootstrap. Every
# check is mechanical; any failure exits non-zero with a named message.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ADAPTER=$(CDPATH= cd -- "$HERE/.." && pwd)
REPO=$(CDPATH= cd -- "$HERE/../../.." && pwd)
PACKAGED="$REPO/packaged"
SHARED="$REPO/adapters/shared/platform"
PLUGIN="$REPO/target/claude-code-plugin"

fail() {
    printf 'package test: FAIL: %s\n' "$1" >&2
    exit 1
}

[ -d "$PLUGIN" ] || fail "assembled plugin directory missing: $PLUGIN"

MANIFEST="$PLUGIN/.claude-plugin/plugin.json"
[ -f "$MANIFEST" ] || fail "manifest missing: $MANIFEST"

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

# The shared static suite runs as part of this suite.
sh "$SHARED/rule-file.test.sh" || fail "shared rule-file: unit tests failed"

# ---------------------------------------------------------------- check 1
# Layout: exactly the spec D1 entries; no bin/, no hooks/, no .mcp.json,
# no other top-level entries.
top=$(find "$PLUGIN" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tr '\n' ' ')
[ "$top" = ".claude-plugin commands core skills templates " ] \
    || fail "layout: unexpected top-level entries: $top"

for d in skills commands templates core .claude-plugin; do
    [ -d "$PLUGIN/$d" ] || fail "layout: missing directory: $d"
done
[ ! -e "$PLUGIN/scripts" ] || fail "layout: scripts/ must be absent"
[ -z "$(find "$PLUGIN" -name 'draftsman-transport.sh')" ] \
    || fail "layout: the transport helper is still packaged"

skill_ids=$(ls "$PLUGIN/skills" | sort | tr '\n' ' ')
expected_ids=$(ls "$PACKAGED/skills" | sort | tr '\n' ' ')
[ "$skill_ids" = "$expected_ids" ] \
    || fail "layout: skills directory set differs from packaged/: $skill_ids"

[ "$(find "$PLUGIN/skills" -mindepth 2 -maxdepth 2 -name SKILL.md | wc -l)" -eq 6 ] \
    || fail "layout: expected exactly six skills/<id>/SKILL.md entries"
[ "$(find "$PLUGIN/skills" -mindepth 2 | wc -l)" -eq 6 ] \
    || fail "layout: unexpected extra files under skills/"

[ "$(ls "$PLUGIN/commands" | sort | tr '\n' ' ')" = "seed-auto.md seed-pedantic.md seed.md " ] \
    || fail "layout: commands/ must contain exactly the three seeding entry points"
[ "$(ls "$PLUGIN/templates" | sort | tr '\n' ' ')" = "glossary.md governance.md rule-file.md " ] \
    || fail "layout: templates/ must contain exactly the three templates"
[ "$(ls "$PLUGIN/core" | sort | tr '\n' ' ')" = "draftsman " ] \
    || fail "layout: core/ must contain exactly the bundled executable"
[ "$(ls "$PLUGIN/.claude-plugin" | sort | tr '\n' ' ')" = "plugin.json " ] \
    || fail "layout: .claude-plugin/ must contain exactly plugin.json"

for forbidden in bin scripts hooks agents monitors output-styles themes workflows; do
    [ ! -e "$PLUGIN/$forbidden" ] || fail "layout: forbidden entry present: $forbidden/"
done
for forbidden in .mcp.json .lsp.json marketplace.json; do
    [ ! -e "$PLUGIN/$forbidden" ] || fail "layout: forbidden entry present: $forbidden"
done

# The manifest's range is a release fact; it must equal the declared range.
declared_range=$(sh "$SHARED/range.sh") || fail "range.sh: failed to read the declared range"
manifest_range=$(sed -n 's/.*"core-contract-range": "\([^"]*\)".*/\1/p' "$MANIFEST")
[ -n "$manifest_range" ] || fail "manifest: core-contract-range missing"
[ "$manifest_range" = "$declared_range" ] \
    || fail "metadata: manifest core-contract-range ($manifest_range) is not the declared range ($declared_range)"

# The bootstrap suffix: one blank-line separator plus the six-line fragment.
bootstrap="$SHARED/claude-code/seed-bootstrap.md"
[ -s "$bootstrap" ] || fail "bootstrap: the Claude seed bootstrap is missing or empty"
suffix="$tmp/suffix"
{ printf '\n'; cat "$bootstrap"; } > "$suffix"
suffix_len=$(stat -c %s "$suffix")

# ---------------------------------------------------------------- check 2
# Bootstrap identity: each of the three assembled commands minus the bootstrap
# suffix is byte-equal to its packaged/ source, and the suffix is byte-identical
# across all three (the per-document comparison against the same suffix file
# proves both).
check_appended() { # packaged-source assembled-doc label
    src_size=$(stat -c %s "$1")
    doc_size=$(stat -c %s "$2")
    [ "$doc_size" -gt "$src_size" ] || fail "bootstrap: $3 is not longer than its source"
    [ $((doc_size - src_size)) -eq "$suffix_len" ] \
        || fail "bootstrap: $3 suffix length differs from the separator plus bootstrap"
    head -c "$src_size" "$2" | cmp -s - "$1" \
        || fail "bootstrap: $3 differs from its packaged/ source before the suffix"
    tail -c +"$((src_size + 1))" "$2" | cmp -s - "$suffix" \
        || fail "bootstrap: $3's suffix is not the byte-identical platform bootstrap"
}
for cmd in seed seed-auto seed-pedantic; do
    check_appended "$PACKAGED/commands/$cmd.md" "$PLUGIN/commands/$cmd.md" "command $cmd"
done

# ---------------------------------------------------------------- check 3
# Templates byte-verbatim (protects the §8.4 governance-file byte-prefix guarantee).
cmp -s "$PACKAGED/templates/governance.md" "$PLUGIN/templates/governance.md" \
    || fail "templates: governance.md is not byte-verbatim"
cmp -s "$PACKAGED/templates/glossary.md" "$PLUGIN/templates/glossary.md" \
    || fail "templates: glossary.md is not byte-verbatim"

# ---------------------------------------------------------------- check 4
# Rule template: the static three-part composition, the one-line generated-by
# disclaimer as initial content, exactly one well-formed platform-facts block,
# no other marker machinery, and the five directives in order with the fixed
# lead phrases.
RULE="$PLUGIN/templates/rule-file.md"
expected_rule="$tmp/rule-file.md"
{
    cat "$SHARED/rule-file-head.md"
    printf '\n'
    cat "$SHARED/rule-file-block-open.md"
    cat "$SHARED/claude-code/rule-file-block-close.md"
} > "$expected_rule"
cmp -s "$expected_rule" "$RULE" \
    || fail "rule template: assembled copy differs from the head plus shared opening plus Claude closing"
[ "$(grep -c -x -F '<!-- draftsman:platform-facts begin v1 -->' "$RULE")" -eq 1 ] \
    || fail "rule template: exactly one begin marker is required"
[ "$(grep -c -x -F '<!-- draftsman:platform-facts end -->' "$RULE")" -eq 1 ] \
    || fail "rule template: exactly one end marker is required"
[ "$(sed -n '1p' "$RULE")" = '<!-- This file is generated by draftsman -->' ] \
    || fail "rule template: line 1 is not the authoritative one-line disclaimer"
[ "$(sed -n '2p' "$RULE")" = '' ] \
    || fail "rule template: line 2 is not blank"
grep -q 'draftsman:rule-file' "$RULE" \
    && fail "rule template: marker token still present"
grep -q 'template-revision:' "$RULE" \
    && fail "rule template: template-revision field still present"
grep -q '^path:' "$RULE" \
    && fail "rule template: path field still present"
lead=0
for h in 'Determine whether the project is initialised' \
    'Load the canonical files completely' \
    'Honour their authority' \
    'Keep the files fresh' \
    'Fail closed'; do
    [ "$(grep -c "\*\*$h" "$RULE")" -eq 1 ] \
        || fail "rule template: directive lead phrase missing: $h"
    lead=$((lead + 1))
done

# ---------------------------------------------------------------- check 5
# Metadata coherence: the manifest parses.
if command -v python3 > /dev/null 2>&1; then
    python3 -m json.tool "$MANIFEST" > /dev/null 2>&1 \
        || fail "manifest: plugin.json does not parse as JSON"
elif command -v node > /dev/null 2>&1; then
    node -e 'JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"))' "$MANIFEST" \
        || fail "manifest: plugin.json does not parse as JSON"
else
    # Minimal brace/quote check (documented fallback): the first and last
    # non-space characters are braces and double quotes are balanced.
    head -c 1 "$MANIFEST" | grep -q '{' || fail "manifest: does not start with {"
    tail -c 1 "$MANIFEST" | grep -q '}' || fail "manifest: does not end with }"
    quotes=$(grep -o '"' "$MANIFEST" | wc -l)
    [ $((quotes % 2)) -eq 0 ] || fail "manifest: unbalanced double quotes"
fi

# The platform facts carry no runtime range argument or read.
grep -qF -- '--contract-range' "$RULE" \
    && fail "metadata: the rule template still passes a contract range"
grep -qF '__CONTRACT_RANGE__' "$RULE" \
    && fail "metadata: the rule template still carries the range token"

# ---------------------------------------------------------------- check 6
# No auto-initialisation: no hooks, no install scripts, no lifecycle keys;
# the bundled core is the only executable and carries no file writes.
grep -Eq '"(hooks|mcpServers|lspServers|userConfig|experimental|monitors|channels|dependencies)"' "$MANIFEST" \
    && fail "manifest: lifecycle or automation key present"
[ "$(find "$PLUGIN" -type f -perm -u=x ! -name draftsman)" = "" ] \
    || fail "auto-init: unexpected executable file in the package"

# ---------------------------------------------------------------- check 7
# No prose parsing: the rule template requests --json everywhere and states the
# envelope-only consumption rule.
[ "$(grep -c -- '--json' "$RULE")" -ge 6 ] \
    || fail "prose parsing: the rule template does not request --json on every invocation line"
grep -q 'never parse terminal prose' "$RULE" \
    || fail "prose parsing: the envelope-only consumption rule is missing"

# Parity addition: validate/generate/version appear exactly once each.
for verb in validate generate version; do
    [ "$(grep -c -F -- "--json $verb" "$RULE")" -eq 1 ] \
        || fail "parity: --json $verb is not present exactly once"
done
# No invocation line carries a contract range.
[ "$(grep -c -F -- '--contract-range ' "$RULE")" -eq 0 ] \
    || fail "range: an invocation line still carries --contract-range"
# The envelope schema_version tripwire is present.
grep -qF 'This integration expects the value `4`.' "$RULE" \
    || fail "range: the schema_version tripwire is missing"
# No unresolved tokens remain.
grep -Eq '__[A-Z][A-Z0-9_]*__' "$RULE" \
    && fail "tokens: an unsubstituted __TOKEN__ remains"
grep -qF '@@' "$RULE" \
    && fail "tokens: a residual @@ block token remains"
# No runtime range read.
grep -qF 'supported_core_contract_range' "$RULE" \
    && fail "range: the rule template still instructs a runtime range read"
grep -qF 'metadata/compatibility.json' "$RULE" \
    && fail "range: the rule template still references metadata/compatibility.json"
# The handoff names the two path arguments and no removed helper.
grep -qF -- '--glossary-file' "$RULE" \
    || fail "handoff: --glossary-file is missing from the rule template"
grep -qF -- '--governance-file' "$RULE" \
    || fail "handoff: --governance-file is missing from the rule template"
grep -qF 'draftsman-transport' "$RULE" \
    && fail "handoff: the rule template names the removed transport helper"
grep -qF 'TRANSPORT_HELPER_PATH' "$RULE" \
    && fail "handoff: the rule template carries the removed helper token"
# The platform governance-delivery fact is present exactly once.
[ "$(grep -c -F -- 'Claude Code loads project rules under `.claude/rules/`' "$RULE")" -eq 1 ] \
    || fail "governance delivery: the Claude Code delivery fact is missing or duplicated"

# ---------------------------------------------------------------- check 8
# Symbolic anchors stay literal: the bootstrap names the packaged template with
# ${CLAUDE_PLUGIN_ROOT}, and the rule template carries both host expressions.
for doc in "$PLUGIN"/commands/*.md; do
    grep -Fq '${CLAUDE_PLUGIN_ROOT}' "$doc" \
        || fail "placeholders: ${CLAUDE_PLUGIN_ROOT} missing in $doc"
done
grep -Fq '${CLAUDE_PLUGIN_ROOT}/templates/rule-file.md' "$bootstrap" \
    || fail "placeholders: the bootstrap does not name the packaged template"
grep -Fq '${CLAUDE_PROJECT_DIR}' "$RULE" \
    || fail "placeholders: ${CLAUDE_PROJECT_DIR} missing from the rule template"

# ---------------------------------------------------------------- check 9
# Bundled executable: present, executable, and runs.
[ -f "$PLUGIN/core/draftsman" ] && [ -x "$PLUGIN/core/draftsman" ] \
    || fail "executable: core/draftsman missing or not executable"
"$PLUGIN/core/draftsman" version > "$tmp/version" 2>&1 \
    || fail "executable: core/draftsman version failed"
grep -q 'draftsman' "$tmp/version" \
    || fail "executable: version output has no version line"
"$PLUGIN/core/draftsman" --json version > "$tmp/envelope" 2>&1 \
    || fail "executable: core/draftsman --json version failed"
grep -q '"command":"version"' "$tmp/envelope" \
    || fail "executable: --json version is not a version envelope"
grep -q '"schema_version"' "$tmp/envelope" \
    || fail "executable: --json version envelope lacks schema_version"

printf 'package tests: all checks passed\n'
exit 0
