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
trap 'rm -f "$PLUGIN/.package-test-suffix" "$PLUGIN/.package-test-version" "$PLUGIN/.package-test-envelope"' EXIT INT TERM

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

# The addendum suffix: one blank-line separator plus the substituted
# addendum. The contract range is taken from the assembled manifest so the
# check reconstructs exactly what build.sh appended.
range=$(sed -n 's/.*"core-contract-range": "\([^"]*\)".*/\1/p' "$MANIFEST")
[ -n "$range" ] || fail "manifest: core-contract-range missing"
suffix="$PLUGIN/.package-test-suffix"
{ printf '\n'; sed "s|__CONTRACT_RANGE__|$range|g" "$ADAPTER/packaging/addendum.md"; } > "$suffix"
suffix_len=$(stat -c %s "$suffix")

# ---------------------------------------------------------------- check 2
# Addendum identity: each of the nine assembled documents minus the
# addendum suffix is byte-equal to its packaged/ source, and the suffix is
# byte-identical across all nine (the per-document comparison against the
# same suffix file proves both). This preserves WI010's Blocks A/B
# byte-identity across the six packaged skills.
check_appended() { # packaged-source assembled-doc label
    src_size=$(stat -c %s "$1")
    doc_size=$(stat -c %s "$2")
    [ "$doc_size" -gt "$src_size" ] || fail "addendum: $3 is not longer than its source"
    head -c "$src_size" "$2" | cmp -s - "$1" \
        || fail "addendum: $3 differs from its packaged/ source before the suffix"
    tail -c +"$((src_size + 1))" "$2" | cmp -s - "$suffix" \
        || fail "addendum: $3's suffix is not the byte-identical platform addendum"
}
for src in "$PACKAGED/skills"/*/SKILL.md; do
    id=$(basename "$(dirname "$src")")
    check_appended "$src" "$PLUGIN/skills/$id/SKILL.md" "skill $id"
done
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
# Rule template: byte-copy of the adapter source, marker as initial
# content, template-revision 1, project-root-relative path field, -->
# terminator, and the five §10.1 directives in order with the fixed lead
# phrases.
RULE="$PLUGIN/templates/rule-file.md"
cmp -s "$ADAPTER/templates/rule-file.md" "$RULE" \
    || fail "rule template: assembled copy differs from the adapter source"
head -1 "$RULE" | grep -qx '<!-- draftsman:rule-file' \
    || fail "rule template: marker token is not the initial content"
[ "$(grep -c '^template-revision: [0-9][0-9]*$' "$RULE")" -eq 1 ] \
    || fail "rule template: template-revision field missing or duplicated"
[ "$(grep -c '^path: \.[^/].*$' "$RULE")" -eq 1 ] \
    || fail "rule template: project-root-relative path field missing or duplicated"
[ "$(grep -cx -- '-->' "$RULE")" -eq 1 ] \
    || fail "rule template: --> terminator missing or duplicated"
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
# Metadata coherence: the manifest parses, and its rule-file-template
# revision equals the packaged rule template's marker revision.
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

manifest_rev=$(sed -n 's/.*"rule-file-template-revision": \([0-9][0-9]*\).*/\1/p' "$MANIFEST")
[ -n "$manifest_rev" ] || fail "manifest: rule-file-template-revision missing"
template_rev=$(sed -n 's/^template-revision: \([0-9][0-9]*\)$/\1/p' "$RULE")
[ "$template_rev" = "$manifest_rev" ] \
    || fail "metadata: template revision ($template_rev) and manifest revision ($manifest_rev) disagree"

# The manifest's contract range is the value baked into the addendum.
grep -Fq -- "--contract-range $range" "$suffix" \
    || fail "metadata: manifest contract range not baked into the addendum"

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
[ "$(grep -c -- '--json' "$suffix")" -ge 3 ] \
    || fail "prose parsing: the addendum does not request --json on every invocation line"
grep -q 'never parse terminal prose' "$suffix" \
    || fail "prose parsing: the envelope-only consumption rule is missing"
grep -Eq '(^|[^a-zA-Z])(grep|awk|sed|perl|python|head|tail|cut|sort|strings|od)([^a-zA-Z]|$)' \
    "$PLUGIN/scripts/draftsman-transport.sh" \
    && fail "prose parsing: the helper interprets content instead of transporting bytes"

# ---------------------------------------------------------------- check 8
# Addendum placeholders present literally in all nine assembled documents
# (substitution happens at load time; they must never be pre-substituted).
for doc in "$PLUGIN"/skills/*/SKILL.md "$PLUGIN"/commands/*.md; do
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
grep -q '"command": "version"' "$PLUGIN/.package-test-envelope" \
    || fail "executable: --json version is not a version envelope"
grep -q '"schema_version"' "$PLUGIN/.package-test-envelope" \
    || fail "executable: --json version envelope lacks schema_version"
rm -f "$PLUGIN/.package-test-envelope"

printf 'package tests: all checks passed\n'
exit 0
