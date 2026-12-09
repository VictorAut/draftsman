#!/bin/sh
# Hygiene test (acceptance criterion 6): no prose parsing of core output, no
# AGENTS.md modification path anywhere in the package, no auto-initialisation
# machinery, no forbidden internal references, shared content untouched.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
README="$PKG/README.md"
SHARED="$REPO/adapters/shared/platform"
CONTENT="$PKG/skills $PKG/commands $PKG/templates $README $PKG/metadata/compatibility.json $PKG/src/index.ts $PKG/src/resources.ts $PKG/bin/draftsman-transport.sh"

fail() {
    printf 'hygiene test: FAIL: %s\n' "$1" >&2
    exit 1
}

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

# The composed OpenCode addendum replaces the deleted authored source as the
# subject of the instruction-content checks below.
addendum="$tmp/addendum.md"
sh "$SHARED/compose.sh" --template "$SHARED/addendum.md" \
    --platform "$SHARED/opencode" --contract-range "$(sh "$SHARED/range.sh")" \
    --output "$addendum" || fail "could not compose the OpenCode addendum"

# ---------------------------------------------------------- no core invocation
# The plugin only registers resources: no subprocess machinery of any kind in
# the server part.
if grep -rn -E 'child_process|node:child_process|\bspawn\(|\bexec\(|\bexecFile\(|\bexecSync\(|spawnSync' \
    "$PKG/src/index.ts" "$PKG/src/resources.ts"; then
    fail "the plugin server part contains process-execution machinery"
fi

# The helper transports bytes; it never interprets content.
if grep -Eq '(^|[^a-zA-Z])(grep|awk|sed|perl|python|head|tail|cut|sort|strings|od)([^a-zA-Z]|$)' \
    "$PKG/bin/draftsman-transport.sh"; then
    fail "the transport helper interprets content instead of transporting bytes"
fi

# The helper's only redirects are the sanctioned >&2 diagnostics and `<`
# reads; any other `>` would be a file write.
if grep -v '>&2' "$PKG/bin/draftsman-transport.sh" | grep -q '>'; then
    fail "the transport helper writes to a file"
fi

# The instruction content directs JSON consumption only.
[ "$(grep -c -- '--json' "$addendum")" -ge 5 ] \
    || fail "the addendum does not request --json on every invocation line"
grep -q 'never parse terminal prose' "$addendum" \
    || fail "the envelope-only consumption rule is missing"

# Shipped content carries no unresolved template tokens.
if grep -rEq '__[A-Z][A-Z0-9_]*__' \
    "$PKG/skills" "$PKG/commands" "$PKG/templates/rule-file.md"; then
    fail "shipped content contains an unresolved __TOKEN__"
fi
if grep -rFq '@@' "$PKG/skills" "$PKG/commands" "$PKG/templates/rule-file.md"; then
    fail "shipped content contains a residual @@ block token"
fi

# ------------------------------------------------------- no AGENTS.md writes
# No AGENTS.md reference at all in the plugin code or the helper.
if grep -rn 'AGENTS\.md' "$PKG/src/index.ts" "$PKG/src/resources.ts" "$PKG/bin"; then
    fail "AGENTS.md appears in the package's code or helper"
fi
# In content, AGENTS.md may appear only in the never-modified statement.
for hit in $(grep -rln 'AGENTS\.md' $CONTENT 2> /dev/null); do
    if grep -i 'AGENTS\.md' "$hit" | grep -viq 'never'; then
        fail "AGENTS.md mentioned in $hit outside the never-modified statement"
    fi
done
[ "$(grep -rl 'AGENTS\.md' $CONTENT 2> /dev/null | wc -l)" -ge 1 ] \
    || fail "the never-modified statement for AGENTS.md is missing from the content"

# -------------------------------------------------------- no auto-init machinery
# No lifecycle scripts, no install hooks in the package manifest.
grep -Eq '"(scripts|postinstall|prepare|prepublish)"' "$PKG/package.json" \
    && fail "package.json carries lifecycle scripts"
# No executable files outside bin/ in the published file set.
exes=$(find "$PKG/src" "$PKG/skills" "$PKG/commands" "$PKG/templates" "$PKG/metadata" -type f -perm -u=x)
[ -z "$exes" ] || fail "unexpected executable file in the package: $exes"

# --------------------------------------------------- forbidden reference scan
# No internal project artefacts, no workflow-role names, no other platform's
# conventions in the shipped content.
if grep -rn -E '\.dev/|WI[0-9]{3}|work[- ]item|backlog|roadmap|ROADMAP|DECISIONS|REQUIREMENTS\.md|ARCHITECTURE|spec\.md|plan\.md|todo\.md|requirement\.md|Planner|Implementer|Reviewer|the Lead|planning package|approval\.md' \
    $CONTENT; then
    fail "forbidden internal reference found in package content"
fi
if grep -rn -E 'Claude Code|\.claude' $CONTENT; then
    fail "another platform's conventions referenced in this package's content"
fi
# Regression (review correction M1): the shipped transport helper's header
# must name this integration; a wrong-platform reference in a shipped,
# binary-adjacent file would have been caught by the scan above only after
# bin/ was added to it. The helper's .draftsman-component refusal logic is
# unaffected: .draftsman does not match .claude.
grep -E 'Claude Code|\.claude' "$PKG/bin/draftsman-transport.sh" \
    && fail "the transport helper references another platform"

# Shared content tree untouched.
[ -z "$(git -C "$REPO" status --porcelain packaged/)" ] \
    || fail "the shared packaged/ tree has been modified"

printf 'hygiene tests: all checks passed\n'
