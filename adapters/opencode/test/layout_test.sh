#!/bin/sh
# Layout test: the authored package tree holds only authored sources, the
# assembled dist/ matches the approved shipped layout exactly, and the copied
# authored files are byte-identical in both trees (acceptance criterion 2,
# mechanical inspection).
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"
PACKAGED=$(CDPATH= cd -- "$PKG/../../packaged" && pwd)

fail() {
    printf 'layout test: FAIL: %s\n' "$1" >&2
    exit 1
}

listing() { # dir
    (CDPATH= cd -- "$1" && LC_ALL=C ls -A | LC_ALL=C sort | tr '\n' ' ')
}

[ -f "$PKG/package.json" ] || fail "package.json missing"
[ -f "$PKG/README.md" ] || fail "README.md missing"

# --------------------------------------------------------------- authored tree
# The derived trees never live in the authored package.
for d in skills commands templates metadata; do
    [ ! -e "$PKG/$d" ] || fail "derived directory present in the authored tree: $d/"
done
top=$(listing "$PKG")
case $top in
    "README.md bin dist package.json scripts src test "|\
    "README.md bin package.json scripts src test ") : ;;
    *) fail "unexpected authored top-level entries: $top" ;;
esac
[ "$(listing "$PKG/src")" = "index.ts resources.ts " ] \
    || fail "src/ must contain exactly the server part"
[ "$(listing "$PKG/scripts")" = "assemble.sh " ] \
    || fail "scripts/ must contain exactly assemble.sh"
[ "$(listing "$PKG/bin")" = "draftsman-transport.sh " ] \
    || fail "authored bin/ must contain exactly the transport helper"

# ------------------------------------------------------------------ dist tree
[ -d "$DIST" ] || fail "dist/ missing: run scripts/assemble.sh"
[ "$(listing "$DIST")" = "README.md bin commands metadata package.json skills src templates " ] \
    || fail "unexpected dist/ top-level entries"
[ "$(listing "$DIST/src")" = "index.ts resources.ts " ] || fail "dist/src layout"
[ "$(listing "$DIST/bin")" = "draftsman draftsman-transport.sh " ] || fail "dist/bin layout"
[ -x "$DIST/bin/draftsman" ] || fail "dist/bin/draftsman is not executable"
[ -x "$DIST/bin/draftsman-transport.sh" ] || fail "dist/bin/draftsman-transport.sh is not executable"

# Skills: exactly the six catalogue IDs, each a directory holding SKILL.md.
[ "$(listing "$DIST/skills")" = "$(listing "$PACKAGED/skills")" ] || fail "dist skills set"
[ "$(find "$DIST/skills" -mindepth 2 -maxdepth 2 -name SKILL.md | wc -l)" -eq 6 ] || fail "six SKILL.md"
[ "$(find "$DIST/skills" -mindepth 2 | wc -l)" -eq 6 ] || fail "no extra files under dist/skills"

# Commands, templates and metadata.
[ "$(listing "$DIST/commands")" = "seed-auto.md seed-pedantic.md seed.md " ] || fail "dist commands set"
[ "$(listing "$DIST/templates")" = "glossary.md governance.md rule-file.md " ] || fail "dist templates set"
[ "$(listing "$DIST/metadata")" = "compatibility.json " ] || fail "dist metadata set"
for d in scripts test; do
    [ ! -e "$DIST/$d" ] || fail "authored-only directory leaked into dist/: $d/"
done

# Frontmatter shapes: skills carry name and description; commands carry a
# description and a non-empty body.
for f in "$DIST"/skills/*/SKILL.md; do
    id=$(basename "$(dirname "$f")")
    head -1 "$f" | grep -qx -- '---' \
        || fail "skill $id: frontmatter does not open the file"
    sed -n '2,/^---$/p' "$f" | grep -q '^name: ' \
        || fail "skill $id: name field missing"
    sed -n '2,/^---$/p' "$f" | grep -q '^description: ' \
        || fail "skill $id: description field missing"
done

for cmd in seed seed-auto seed-pedantic; do
    f="$DIST/commands/$cmd.md"
    head -1 "$f" | grep -qx -- '---' \
        || fail "command $cmd: frontmatter does not open the file"
    sed -n '2,/^---$/p' "$f" | grep -q '^description: ' \
        || fail "command $cmd: description field missing"
    body=$(awk '!open && /^---$/ { open = 1; next }
        open && /^---$/ && !closed { closed = 1; next }
        closed { print }' "$f")
    [ -n "$(printf %s "$body" | tr -d '[:space:]')" ] \
        || fail "command $cmd: body is empty"
done

# Declarative table agreement: every table entry's id/name and relativePath
# must match the packaged layout.
for id in concise-communication structured-communication accessible-communication \
    technical-documentation user-facing-prose commit-and-review-writing; do
    grep -qF "{ id: \"$id\", relativePath: \"skills/$id/SKILL.md\" }" "$DIST/src/resources.ts" \
        || fail "resources table: skill entry missing or drifted: $id"
done
for cmd in seed seed-auto seed-pedantic; do
    grep -qF "{ name: \"$cmd\", relativePath: \"commands/$cmd.md\" }" "$DIST/src/resources.ts" \
        || fail "resources table: command entry missing or drifted: $cmd"
done

# Copied authored files are byte-identical in both trees. bin/draftsman has no
# authored counterpart: it is the --core-bin build input, checked by
# assembly_test.sh against that input.
for f in package.json README.md src/index.ts src/resources.ts \
    bin/draftsman-transport.sh; do
    cmp -s "$PKG/$f" "$DIST/$f" || fail "dist/$f is not a byte copy of the authored file"
done

printf 'layout tests: all checks passed\n'
