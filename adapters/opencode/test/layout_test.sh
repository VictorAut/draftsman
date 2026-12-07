#!/bin/sh
# Layout test: the package tree matches the approved layout exactly
# (acceptance criterion 2, mechanical inspection).
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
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

# Top level: exactly the approved entries.
top=$(listing "$PKG")
[ "$top" = "README.md bin commands metadata package.json scripts skills src templates test " ] \
    || fail "unexpected top-level entries: $top"

[ "$(listing "$PKG/src")" = "addendum.md index.ts resources.ts " ] \
    || fail "src/ must contain exactly the server part and the addendum"
[ "$(listing "$PKG/scripts")" = "assemble.sh " ] \
    || fail "scripts/ must contain exactly assemble.sh"

# Skills: exactly the six catalogue IDs, each a directory holding SKILL.md.
skill_ids=$(listing "$PKG/skills")
expected_ids=$(listing "$PACKAGED/skills")
[ "$skill_ids" = "$expected_ids" ] \
    || fail "skills directory set differs from the shared catalogue: $skill_ids"
[ "$(find "$PKG/skills" -mindepth 2 -maxdepth 2 -name SKILL.md | wc -l)" -eq 6 ] \
    || fail "expected exactly six skills/<id>/SKILL.md entries"
[ "$(find "$PKG/skills" -mindepth 2 | wc -l)" -eq 6 ] \
    || fail "unexpected extra files under skills/"

# Commands: exactly the three seeding entry points.
[ "$(listing "$PKG/commands")" = "seed-auto.md seed-pedantic.md seed.md " ] \
    || fail "commands/ must contain exactly the three seeding entry points"

# Templates: the rule-file template plus the two shared template copies.
[ "$(listing "$PKG/templates")" = "glossary.md governance.md rule-file.md " ] \
    || fail "templates/ must contain exactly the three templates"

# Metadata and bin.
[ "$(listing "$PKG/metadata")" = "compatibility.json " ] \
    || fail "metadata/ must contain exactly compatibility.json"
[ "$(listing "$PKG/bin")" = "draftsman draftsman-transport.sh " ] \
    || fail "bin/ must contain exactly the executable and the transport helper"
[ -x "$PKG/bin/draftsman" ] || fail "bin/draftsman is not executable"
[ -x "$PKG/bin/draftsman-transport.sh" ] || fail "bin/draftsman-transport.sh is not executable"

# Frontmatter shapes: skills carry name and description; commands carry a
# description and a non-empty body.
for f in "$PKG"/skills/*/SKILL.md; do
    id=$(basename "$(dirname "$f")")
    head -1 "$f" | grep -qx -- '---' \
        || fail "skill $id: frontmatter does not open the file"
    sed -n '2,/^---$/p' "$f" | grep -q '^name: ' \
        || fail "skill $id: name field missing"
    sed -n '2,/^---$/p' "$f" | grep -q '^description: ' \
        || fail "skill $id: description field missing"
done

for cmd in seed seed-auto seed-pedantic; do
    f="$PKG/commands/$cmd.md"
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
    grep -qF "{ id: \"$id\", relativePath: \"skills/$id/SKILL.md\" }" "$PKG/src/resources.ts" \
        || fail "resources table: skill entry missing or drifted: $id"
done
for cmd in seed seed-auto seed-pedantic; do
    grep -qF "{ name: \"$cmd\", relativePath: \"commands/$cmd.md\" }" "$PKG/src/resources.ts" \
        || fail "resources table: command entry missing or drifted: $cmd"
done

printf 'layout tests: all checks passed\n'
