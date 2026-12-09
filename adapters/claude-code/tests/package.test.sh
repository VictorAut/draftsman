#!/bin/sh
# Structural checks on the assembled Claude Code plugin package
# (WI011 plan T7; acceptance criteria 1, 2, 4, 6, 7 and the WI010
# byte-identity invariants).
#
# Expects the assembled tree at target/claude-code-plugin/ (run standalone
# or from build.sh). Every check is mechanical; any failure exits non-zero
# with a named message.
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

# Stray cleanup on every exit path: the check-9 scratch files and the
# addendum-suffix scratch file are removed whether the run passes or fails,
# so a mid-failure cannot trip check 1 (exact layout) on the next standalone
# run. Installed before any check runs.
trap 'rm -f "$PLUGIN/.package-test-suffix" "$PLUGIN/.package-test-addendum" "$PLUGIN/.package-test-rule" "$PLUGIN/.package-test-version" "$PLUGIN/.package-test-envelope"' EXIT INT TERM

# The composer's own negative-path tests run as part of this suite.
sh "$SHARED/compose.test.sh" || fail "composer: unit tests failed"

# ---------------------------------------------------------------- check 1
# Layout: exactly the spec D1 entries; no bin/, no hooks/, no .mcp.json,
# no other top-level entries.
top=$(find "$PLUGIN" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tr '\n' ' ')
[ "$top" = ".claude-plugin commands core scripts skills templates " ] \
    || fail "layout: unexpected top-level entries: $top"

for d in skills commands templates scripts core .claude-plugin; do
    [ -d "$PLUGIN/$d" ] || fail "layout: missing directory: $d"
done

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
[ "$(ls "$PLUGIN/scripts" | sort | tr '\n' ' ')" = "draftsman-transport.sh " ] \
    || fail "layout: scripts/ must contain exactly the transport helper"
[ "$(ls "$PLUGIN/core" | sort | tr '\n' ' ')" = "draftsman " ] \
    || fail "layout: core/ must contain exactly the bundled executable"
[ "$(ls "$PLUGIN/.claude-plugin" | sort | tr '\n' ' ')" = "plugin.json " ] \
    || fail "layout: .claude-plugin/ must contain exactly plugin.json"

for forbidden in bin hooks agents monitors output-styles themes workflows; do
    [ ! -e "$PLUGIN/$forbidden" ] || fail "layout: forbidden entry present: $forbidden/"
done
for forbidden in .mcp.json .lsp.json marketplace.json; do
    [ ! -e "$PLUGIN/$forbidden" ] || fail "layout: forbidden entry present: $forbidden"
done

# The addendum suffix: one blank-line separator plus the composed addendum.
# The manifest's range is a release fact; it must equal the declared range
# and is no longer a composer input.
declared_range=$(sh "$SHARED/range.sh") || fail "range.sh: failed to read the declared range"
manifest_range=$(sed -n 's/.*"core-contract-range": "\([^"]*\)".*/\1/p' "$MANIFEST")
[ -n "$manifest_range" ] || fail "manifest: core-contract-range missing"
[ "$manifest_range" = "$declared_range" ] \
    || fail "metadata: manifest core-contract-range ($manifest_range) is not the declared range ($declared_range)"
composed_addendum="$PLUGIN/.package-test-addendum"
sh "$SHARED/compose.sh" --template "$SHARED/addendum.md" \
    --platform "$SHARED/claude-code" \
    --output "$composed_addendum" \
    || fail "composer: failed to compose the Claude addendum"
suffix="$PLUGIN/.package-test-suffix"
{ printf '\n'; cat "$composed_addendum"; } > "$suffix"
suffix_len=$(stat -c %s "$suffix")

# ---------------------------------------------------------------- check 2
# Addendum identity: each of the three assembled commands minus the
# addendum suffix is byte-equal to its packaged/ source, and the suffix is
# byte-identical across all three (the per-document comparison against the
# same suffix file proves both).
check_appended() { # packaged-source assembled-doc label
    src_size=$(stat -c %s "$1")
    doc_size=$(stat -c %s "$2")
    [ "$doc_size" -gt "$src_size" ] || fail "addendum: $3 is not longer than its source"
    head -c "$src_size" "$2" | cmp -s - "$1" \
        || fail "addendum: $3 differs from its packaged/ source before the suffix"
    tail -c +"$((src_size + 1))" "$2" | cmp -s - "$suffix" \
        || fail "addendum: $3's suffix is not the byte-identical platform addendum"
}
for cmd in seed seed-auto seed-pedantic; do
    check_appended "$PACKAGED/commands/$cmd.md" "$PLUGIN/commands/$cmd.md" "command $cmd"
done

# ---------------------------------------------------------------- check 3
# Templates byte-verbatim (protects the §8.4 stream-2 byte-prefix guarantee).
cmp -s "$PACKAGED/templates/governance.md" "$PLUGIN/templates/governance.md" \
    || fail "templates: governance.md is not byte-verbatim"
cmp -s "$PACKAGED/templates/glossary.md" "$PLUGIN/templates/glossary.md" \
    || fail "templates: glossary.md is not byte-verbatim"

# ---------------------------------------------------------------- check 4
# Rule template: byte-copy of the composed shared template, the one-line
# generated-by disclaimer as initial content, no marker machinery, and the
# five directives in order with the fixed lead phrases.
RULE="$PLUGIN/templates/rule-file.md"
composed_rule="$PLUGIN/.package-test-rule"
sh "$SHARED/compose.sh" --template "$SHARED/rule-file.md" \
    --platform "$SHARED/claude-code" --output "$composed_rule" \
    || fail "composer: failed to compose the Claude rule template"
cmp -s "$composed_rule" "$RULE" \
    || fail "rule template: assembled copy differs from the composed shared template"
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

# The addendum's Disclaimer bullet pins the same one-line comment exactly once.
[ "$(grep -c -F -- '<!-- This file is generated by draftsman -->' "$suffix")" -eq 1 ] \
    || fail "addendum: the one-line generated-by comment is not pinned exactly once"
grep -qF 'Disclaimer:' "$suffix" \
    || fail "addendum: the Disclaimer bullet is missing"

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


# The addendum carries no runtime range argument or read.
grep -qF -- '--contract-range' "$suffix" \
    && fail "metadata: the addendum still passes a contract range"
grep -qF '__CONTRACT_RANGE__' "$suffix" \
    && fail "metadata: the addendum still carries the range token"

# ---------------------------------------------------------------- check 6
# No auto-initialisation: no hooks, no install scripts, no lifecycle keys;
# the only script is the transport helper, which writes only stdout/stderr.
grep -Eq '"(hooks|mcpServers|lspServers|userConfig|experimental|monitors|channels|dependencies)"' "$MANIFEST" \
    && fail "manifest: lifecycle or automation key present"
[ "$(find "$PLUGIN" -type f -perm -u=x ! -name draftsman ! -name draftsman-transport.sh)" = "" ] \
    || fail "auto-init: unexpected executable file in the package"
# The helper's only redirects are the sanctioned >&2 diagnostics and `<`
# reads; any other `>` (on a line without >&2) would be a file write.
if grep -v '>&2' "$PLUGIN/scripts/draftsman-transport.sh" | grep -q '>'; then
    fail "auto-init: the transport helper writes to a file"
fi

# ---------------------------------------------------------------- check 7
# No prose parsing: the addendum requests --json everywhere and states the
# envelope-only consumption rule; the helper is byte transport only.
[ "$(grep -c -- '--json' "$suffix")" -ge 6 ] \
    || fail "prose parsing: the addendum does not request --json on every invocation line"
grep -q 'never parse terminal prose' "$suffix" \
    || fail "prose parsing: the envelope-only consumption rule is missing"
grep -Eq '(^|[^a-zA-Z])(grep|awk|sed|perl|python|head|tail|cut|sort|strings|od)([^a-zA-Z]|$)' \
    "$PLUGIN/scripts/draftsman-transport.sh" \
    && fail "prose parsing: the helper interprets content instead of transporting bytes"

# Parity addition: validate/generate/version appear exactly once each.
for verb in validate generate version; do
    [ "$(grep -c -F -- "--json $verb" "$suffix")" -eq 1 ] \
        || fail "parity: --json $verb is not present exactly once"
done
# No invocation line carries a contract range.
[ "$(grep -c -F -- '--contract-range ' "$suffix")" -eq 0 ] \
    || fail "range: an invocation line still carries --contract-range"
# The envelope schema_version tripwire is present.
grep -qF 'This integration expects the value `2`.' "$suffix" \
    || fail "range: the schema_version tripwire is missing"
# No unresolved tokens remain.
grep -Eq '__[A-Z][A-Z0-9_]*__' "$suffix" \
    && fail "tokens: an unsubstituted __TOKEN__ remains"
grep -qF '@@' "$suffix" \
    && fail "tokens: a residual @@ block token remains"
# No runtime range read.
grep -qF 'supported_core_contract_range' "$suffix" \
    && fail "range: the addendum still instructs a runtime range read"
grep -qF 'metadata/compatibility.json' "$suffix" \
    && fail "range: the addendum still references metadata/compatibility.json"
# The platform governance-delivery fact is present exactly once.
[ "$(grep -c -F -- 'Claude Code loads project rules under `.claude/rules/`' "$suffix")" -eq 1 ] \
    || fail "governance delivery: the Claude Code delivery fact is missing or duplicated"

# ---------------------------------------------------------------- check 8
# Addendum placeholders present literally in all three assembled seeding
# commands (substitution happens at load time; they must never be
# pre-substituted).
for doc in "$PLUGIN"/commands/*.md; do
    grep -Fq '${CLAUDE_PLUGIN_ROOT}' "$doc" \
        || fail "placeholders: ${CLAUDE_PLUGIN_ROOT} missing in $doc"
    grep -Fq '${CLAUDE_PROJECT_DIR}' "$doc" \
        || fail "placeholders: ${CLAUDE_PROJECT_DIR} missing in $doc"
done

# ---------------------------------------------------------------- check 9
# Bundled executable: present, executable, and runs.
[ -f "$PLUGIN/core/draftsman" ] && [ -x "$PLUGIN/core/draftsman" ] \
    || fail "executable: core/draftsman missing or not executable"
"$PLUGIN/core/draftsman" version > "$PLUGIN/.package-test-version" 2>&1 \
    || fail "executable: core/draftsman version failed"
grep -q 'draftsman' "$PLUGIN/.package-test-version" \
    || fail "executable: version output has no version line"
rm -f "$PLUGIN/.package-test-version"
"$PLUGIN/core/draftsman" --json version > "$PLUGIN/.package-test-envelope" 2>&1 \
    || fail "executable: core/draftsman --json version failed"
grep -q '"command":"version"' "$PLUGIN/.package-test-envelope" \
    || fail "executable: --json version is not a version envelope"
grep -q '"schema_version"' "$PLUGIN/.package-test-envelope" \
    || fail "executable: --json version envelope lacks schema_version"
rm -f "$PLUGIN/.package-test-envelope"

printf 'package tests: all checks passed\n'
exit 0
