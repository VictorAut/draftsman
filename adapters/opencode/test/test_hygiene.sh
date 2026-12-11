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
CONTENT="$DIST/skills $DIST/commands $DIST/templates $DIST/README.md \
$DIST/src/index.ts $DIST/src/resources.ts"

fail() {
    printf 'hygiene test: FAIL: %s\n' "$1" >&2
    exit 1
}

# The composed rule template is the subject of the instruction-content checks
# below: the platform facts live in the rule-file template, and the seeding
# commands carry only the short bootstrap.
rule="$DIST/templates/rule-file.md"
[ -s "$rule" ] || fail "the assembled rule template is missing or empty"

# ---------------------------------------------------------- no core invocation
# The plugin only registers resources: no subprocess machinery of any kind in
# the server part.
if grep -rn -E 'child_process|node:child_process|\bspawn\(|\bexec\(|\bexecFile\(|\bexecSync\(|spawnSync' \
    "$DIST/src/index.ts" "$DIST/src/resources.ts"; then
    fail "the plugin server part contains process-execution machinery"
fi

# The instruction content directs envelope consumption only. The retired
# output-flag token is assembled from fragments so this suite carries no
# literal spelling of it.
retired_flag=$(printf -- '--%s' json)
[ "$(grep -c -F -- "$retired_flag" "$rule")" -eq 0 ] \
    || fail "the rule template still names the retired output flag"
grep -q 'never parse terminal prose' "$rule" \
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
# No AGENTS.md reference at all in the plugin code or the bundled core.
if grep -rn 'AGENTS\.md' "$DIST/src/index.ts" "$DIST/src/resources.ts" "$DIST/bin"; then
    fail "AGENTS.md appears in the package's code or core"
fi
# Every AGENTS.md mention in the rule template must be either a never-modified
# statement or the exact shared filename bullet. Any other line fails, naming it.
bad_agents=$(grep -i 'AGENTS\.md' "$rule" 2> /dev/null \
    | grep -vi 'never' \
    | grep -v -x -F -- '- User-owned instruction file: `AGENTS.md`.' \
    | head -1)
if [ -n "$bad_agents" ]; then
    fail "AGENTS.md mentioned in $rule outside the allowed shapes: $bad_agents"
fi
grep -qi 'AGENTS\.md' "$rule" \
    || fail "the AGENTS.md user-owned filename is missing from the rule template"
grep -qF 'is never modified by Draftsman' "$rule" \
    || fail "the shared never-modified invariant is missing from the rule template"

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
exes=$(find "$DIST/src" "$DIST/skills" "$DIST/commands" "$DIST/templates" -type f -perm -u=x)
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

# ------------------------------------------------------- authored/derived split
for d in skills commands templates; do
    [ ! -e "$PKG/$d" ] || fail "derived directory present in the authored tree: $d/"
done
[ -z "$(git -C "$REPO" ls-files -- adapters/opencode/skills \
    adapters/opencode/commands adapters/opencode/templates)" ] \
    || fail "derived files are still tracked by git"
[ ! -e "$PKG/bin/draftsman" ] \
    || fail "the authored package still contains bin/draftsman"
[ ! -e "$PKG/bin" ] \
    || fail "the authored package must not contain bin/"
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
