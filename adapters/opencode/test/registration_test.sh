#!/bin/sh
# Registration test (acceptance criterion 5): against an assembled dist/, the
# resolved package root holds the nine catalogue documents in the shape the
# plugin requires (Part A), and the real registration code registers exactly
# six skills and three commands from a byte copy of dist/ when run under node
# with a stubbed host (Part B). A manual live smoke against the OpenCode CLI is
# recorded separately, not executed here.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"

SKILL_IDS="concise-communication structured-communication accessible-communication
technical-documentation user-facing-prose commit-and-review-writing"
COMMAND_NAMES="seed seed-auto seed-pedantic"

fail() {
    printf 'registration test: FAIL: %s\n' "$1" >&2
    exit 1
}

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

# ------------------------------------- Part A: structural oracle (unconditional)
[ -f "$DIST/package.json" ] || fail "dist/package.json missing"
grep -q '"name": "@draftsman/opencode"' "$DIST/package.json" \
    || fail "dist/package.json does not name the plugin package"
[ ! -e "$DIST/src/package.json" ] \
    || fail "a nested manifest would shadow package-root discovery"
[ -f "$DIST/src/index.ts" ] && grep -q 'Plugin.define' "$DIST/src/index.ts" \
    || fail "dist/src/index.ts is not the plugin entry"

for id in $SKILL_IDS; do
    rel="skills/$id/SKILL.md"
    grep -qF "{ id: \"$id\", relativePath: \"$rel\" }" "$DIST/src/resources.ts" \
        || fail "resources table: skill entry missing or drifted: $id"
    f="$DIST/$rel"
    [ -f "$f" ] || fail "registered skill document missing: $rel"
    [ "$(head -1 "$f")" = "---" ] \
        || fail "skill $id: frontmatter does not open the file"
    sed -n '2,/^---$/p' "$f" | grep -q '^name: ' \
        || fail "skill $id: name field missing"
    sed -n '2,/^---$/p' "$f" | grep -q '^description: ' \
        || fail "skill $id: description field missing"
done

for name in $COMMAND_NAMES; do
    rel="commands/$name.md"
    grep -qF "{ name: \"$name\", relativePath: \"$rel\" }" "$DIST/src/resources.ts" \
        || fail "resources table: command entry missing or drifted: $name"
    f="$DIST/$rel"
    [ -f "$f" ] || fail "registered command document missing: $rel"
    [ "$(head -1 "$f")" = "---" ] \
        || fail "command $name: frontmatter does not open the file"
    sed -n '2,/^---$/p' "$f" | grep -q '^description: ' \
        || fail "command $name: description field missing"
    body=$(awk '!open && /^---$/ { open = 1; next }
        open && /^---$/ && !closed { closed = 1; next }
        closed { print }' "$f")
    [ -n "$(printf %s "$body" | tr -d '[:space:]')" ] \
        || fail "command $name: body is empty"
done

# --------------------------- Part B: runtime registration, stubbed host (node)
if command -v node > /dev/null 2>&1; then
    reg="$tmp/reg"
    mkdir -p "$reg/node_modules/@opencode/plugin"
    printf '{"name":"@opencode/plugin","type":"module","exports":"./index.js"}\n' \
        > "$reg/node_modules/@opencode/plugin/package.json"
    printf 'export const Skill = {}\nexport const Plugin = { define: (x) => x }\n' \
        > "$reg/node_modules/@opencode/plugin/index.js"
    cp -a "$DIST" "$reg/pkg"

    if ! node --input-type=module -e '
      import { registerResources } from "file://'"$reg"'/pkg/src/resources.ts"
      const skills = [], commands = []
      const ctx = {
        skill:   { transform: async (cb) => cb({ add: (s) => skills.push(s) }) },
        command: { transform: async (cb) => cb({ add: (c) => commands.push(c) }) },
        session: { prompt: async () => {} },
      }
      await registerResources(ctx)
      console.log("SKILLS=" + skills.length + " COMMANDS=" + commands.length)
      for (const s of skills)   console.log("SKILL " + s.id + " " + s.path)
      for (const c of commands) console.log("COMMAND " + c.name)
    ' > "$reg/out" 2> "$reg/err"; then
        cat "$reg/err" >&2
        fail "the runtime registration oracle failed"
    fi

    grep -q '^SKILLS=6 COMMANDS=3$' "$reg/out" \
        || fail "runtime registered a count other than six skills and three commands"
    printf 'registration: %s\n' "$(sed -n '1p' "$reg/out")"
    for id in $SKILL_IDS; do
        grep -q "^SKILL $id " "$reg/out" \
            || fail "runtime did not register skill $id"
    done
    for name in $COMMAND_NAMES; do
        grep -q "^COMMAND $name\$" "$reg/out" \
            || fail "runtime did not register command $name"
    done
    awk -v prefix="$reg/pkg/skills/" '
        /^SKILL / { if (index($3, prefix) != 1) { exit 1 } }
    ' "$reg/out" || fail "a registered skill path does not resolve under the package root"

    diff -r "$DIST" "$reg/pkg" > /dev/null \
        || fail "the scratch package root is not a byte copy of dist/"
else
    printf 'SKIP: registration runtime oracle (node absent)\n'
fi

printf 'registration tests: all checks passed\n'