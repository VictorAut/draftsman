#!/bin/sh
# Hygiene test (acceptance criterion 6): no prose parsing of core output, no
# AGENTS.md modification path anywhere in the package, no auto-initialisation
# machinery, no forbidden internal references, the authored/derived split
# holds, and the docs describe the built-package model.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
SHARED="$REPO/adapters/shared/platform"
CONTENT="$DIST/skills $DIST/commands $DIST/templates $DIST/README.md \
$DIST/metadata/compatibility.json $DIST/src/index.ts $DIST/src/resources.ts \
$DIST/bin/draftsman-transport.sh"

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
    "$DIST/src/index.ts" "$DIST/src/resources.ts"; then
    fail "the plugin server part contains process-execution machinery"
fi

# The helper transports bytes; it never interprets content.
if grep -Eq '(^|[^a-zA-Z])(grep|awk|sed|perl|python|head|tail|cut|sort|strings|od)([^a-zA-Z]|$)' \
    "$DIST/bin/draftsman-transport.sh"; then
    fail "the transport helper interprets content instead of transporting bytes"
fi

# The helper's only redirects are the sanctioned >&2 diagnostics and `<`
# reads; any other `>` would be a file write.
if grep -v '>&2' "$DIST/bin/draftsman-transport.sh" | grep -q '>'; then
    fail "the transport helper writes to a file"
fi

# The instruction content directs JSON consumption only.
[ "$(grep -c -- '--json' "$addendum")" -ge 5 ] \
    || fail "the addendum does not request --json on every invocation line"
grep -q 'never parse terminal prose' "$addendum" \
    || fail "the envelope-only consumption rule is missing"

# Shipped content carries no unresolved template tokens.
if grep -rEq '__[A-Z][A-Z0-9_]*__' \
    "$DIST/skills" "$DIST/commands" "$DIST/templates/rule-file.md"; then
    fail "shipped content contains an unresolved __TOKEN__"
fi
if grep -rFq '@@' "$DIST/skills" "$DIST/commands" "$DIST/templates/rule-file.md"; then
    fail "shipped content contains a residual @@ block token"
fi

# ------------------------------------------------------- no AGENTS.md writes
# No AGENTS.md reference at all in the plugin code or the helper.
if grep -rn 'AGENTS\.md' "$DIST/src/index.ts" "$DIST/src/resources.ts" "$DIST/bin"; then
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
# No install-time or pack-time lifecycle script in the shipped manifest, and
# exactly the one publish guard.
grep -Eq '"(preinstall|install|postinstall|prepare|prepack|prepublish)"' "$DIST/package.json" \
    && fail "dist/package.json carries an install-time or pack-time script"
[ "$(grep -c -F '"prepublishOnly": "sh ../scripts/assemble.sh --check . --core-bin bin/draftsman"' "$DIST/package.json")" -eq 1 ] \
    || fail "dist/package.json does not carry exactly the publish guard"
grep -q '"private"' "$DIST/package.json" \
    && fail "dist/package.json is marked private and cannot be published"
# No executable files outside bin/ in the published file set.
exes=$(find "$DIST/src" "$DIST/skills" "$DIST/commands" "$DIST/templates" "$DIST/metadata" -type f -perm -u=x)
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
grep -E 'Claude Code|\.claude' "$DIST/bin/draftsman-transport.sh" \
    && fail "the transport helper references another platform"

# ------------------------------------------------------- authored/derived split
for d in skills commands templates metadata; do
    [ ! -e "$PKG/$d" ] || fail "derived directory present in the authored tree: $d/"
done
[ -z "$(git -C "$REPO" ls-files -- adapters/opencode/skills \
    adapters/opencode/commands adapters/opencode/templates \
    adapters/opencode/metadata)" ] \
    || fail "derived files are still tracked by git"
[ ! -e "$PKG/bin/draftsman" ] \
    || fail "the authored package still contains bin/draftsman"
[ "$(cd "$PKG/bin" && LC_ALL=C ls -A | LC_ALL=C sort | tr '\n' ' ')" = "draftsman-transport.sh " ] \
    || fail "authored bin/ must contain exactly the transport helper"
[ -z "$(git -C "$REPO" ls-files -- adapters/opencode/bin/draftsman)" ] \
    || fail "a core binary is still tracked at adapters/opencode/bin/draftsman"

# Repository-level check (AC1): no tracked file is an ELF binary. The check
# targets ELF magic, the build-artefact hazard; tracked image assets are not
# build artefacts. `file` is required, as it is for the release script.
command -v file > /dev/null 2>&1 \
    || fail "file(1) is required for the repository binary check"
elfs=$(git -C "$REPO" ls-files -z | xargs -0 -r file -- | grep -E ': +ELF' || true)
[ -z "$elfs" ] || fail "tracked ELF binary in the repository: $elfs"

# --------------------------------------- build output is ignored and not tracked
git -C "$REPO" check-ignore -q adapters/opencode/dist/package.json \
    || fail "adapters/opencode/dist/ is not gitignored"
[ -z "$(git -C "$REPO" status --porcelain -- adapters/opencode/dist)" ] \
    || fail "adapters/opencode/dist/ is not clean under git"

# --------------------------------------------------- no non-regular files ship
[ -z "$(find "$DIST" -type l)" ] || fail "dist/ contains a symbolic link"

# ------------------------------------------------------------------- doc sync
for doc in "$PKG/README.md" "$REPO/docs/guide/installation-opencode.md"; do
    grep -qF 'adapters/opencode/dist' "$doc" \
        || fail "$doc does not document the assembled local-evaluation path"
    grep -qE '"plugins": \["\./adapters/opencode"\]' "$doc" \
        && fail "$doc still documents the unassembled local path"
done
grep -qF 'scripts/assemble.sh' "$PKG/README.md" \
    || fail "README does not name the assembly command"
for doc in "$PKG/README.md" "$REPO/docs/guide/installation-opencode.md"; do
    grep -qi 'git url' "$doc" \
        || fail "$doc does not mention git-URL installs"
    grep -qiE 'not supported|unsupported' "$doc" \
        || fail "$doc does not state that git-URL installs are unsupported"
done
for doc in "$PKG/README.md" "$REPO/docs/guide/installation-opencode.md"; do
    grep -qF 'scripts/build-release.sh' "$doc" \
        || fail "$doc does not name the core bootstrap command"
    grep -qF -- '--core-bin' "$doc" \
        || fail "$doc does not document the --core-bin build input"
done
for doc in "$PKG/README.md" "$REPO/docs/guide/installation-opencode.md" \
    "$REPO/docs/reference/build.md"; do
    if grep -n 'assemble\.sh' "$doc" | grep -vq -- '--core-bin'; then
        fail "$doc names assemble.sh without --core-bin"
    fi
done
grep -qF 'adapters/claude-code/build.sh' "$REPO/docs/reference/build.md" \
    || fail "docs/reference/build.md does not name the Claude Code build command"
grep -qF -- '--core-bin' "$REPO/docs/reference/build.md" \
    || fail "docs/reference/build.md does not document --core-bin"
grep -qF 'dist/draftsman-linux-x86_64' "$REPO/docs/reference/build.md" \
    || fail "docs/reference/build.md does not name the staged release artifact"
grep -rn 'adapters/opencode/bin/draftsman' "$PKG/README.md" "$REPO/docs" \
    && fail "a document names the removed authored core path"

# Shared content tree untouched.
[ -z "$(git -C "$REPO" status --porcelain packaged/)" ] \
    || fail "the shared packaged/ tree has been modified"

printf 'hygiene tests: all checks passed\n'
