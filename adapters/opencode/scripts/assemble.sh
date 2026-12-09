#!/bin/sh
# Assembles the publishable OpenCode plugin package into adapters/opencode/dist/.
#
# Usage:
#   assemble.sh                  build a fresh dist/ (the npm publish root)
#   assemble.sh --check [<dir>]  build into a temporary tree and verify that
#                                <dir> (default: dist/) is byte-identical to it
#
# The authored package files (package.json, README.md, src/, bin/) are copied
# verbatim. The skills, commands, rule-file template and metadata are derived
# from packaged/ and the shared platform sources at assembly time. The authored
# tree is never modified; dist/ is the only output.
#
# Exit codes: 0 success; 1 the --check target does not match a fresh assembly;
# 2 usage or input error.
#
# POSIX sh + coreutils only.
set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
PACKAGED="$REPO/packaged"
SHARED="$REPO/adapters/shared/platform"
DIST="$PKG/dist"

# The bundled core. A required --core-bin argument replaces this assignment.
CORE_BIN="$PKG/bin/draftsman"

SKILL_IDS="concise-communication structured-communication accessible-communication
technical-documentation user-facing-prose commit-and-review-writing"
COMMAND_NAMES="seed seed-auto seed-pedantic"

mode=build
while [ "$#" -gt 0 ]; do
    case $1 in
        --check) mode=check; shift ;;
        --) shift; break ;;
        -*) echo "assemble.sh: unknown argument: $1" >&2; exit 2 ;;
        *) break ;;
    esac
done

if [ "$mode" = check ]; then
    [ "$#" -le 1 ] || { echo "assemble.sh: --check takes at most one directory" >&2; exit 2; }
    check_root=${1:-"$DIST"}
    case $check_root in
        /*) : ;;
        *) check_root="$PWD/$check_root" ;;
    esac
else
    [ "$#" -eq 0 ] || { echo "assemble.sh: unexpected argument: $1" >&2; exit 2; }
fi

fail() { echo "assemble.sh: $1" >&2; exit 2; }
mismatch() { echo "assemble.sh: --check: $1" >&2; exit 1; }

# Pre-flight: every input must exist before dist/ is touched.
[ -d "$PACKAGED/skills" ] || fail "missing $PACKAGED/skills"
[ -d "$PACKAGED/commands" ] || fail "missing $PACKAGED/commands"
[ -d "$PACKAGED/templates" ] || fail "missing $PACKAGED/templates"
[ -f "$PACKAGED/compatibility.json" ] || fail "missing $PACKAGED/compatibility.json"
[ -f "$SHARED/compose.sh" ] || fail "missing $SHARED/compose.sh"
[ -f "$SHARED/range.sh" ] || fail "missing $SHARED/range.sh"
[ -f "$PKG/package.json" ] || fail "missing $PKG/package.json"
[ -f "$PKG/README.md" ] || fail "missing $PKG/README.md"
[ -f "$PKG/src/index.ts" ] || fail "missing $PKG/src/index.ts"
[ -f "$PKG/src/resources.ts" ] || fail "missing $PKG/src/resources.ts"
[ -f "$PKG/bin/draftsman-transport.sh" ] || fail "missing $PKG/bin/draftsman-transport.sh"
[ -f "$CORE_BIN" ] || fail "missing $CORE_BIN"

addendum=$(mktemp)
rule_file=$(mktemp)
listing=$(mktemp)
target=
cleanup() {
    rm -f "$addendum" "$rule_file" "$listing"
    if [ -n "$target" ]; then rm -rf "$target"; fi
}
trap cleanup EXIT INT TERM

range=$(sh "$SHARED/range.sh") || fail "could not read the contract range"
sh "$SHARED/compose.sh" --template "$SHARED/addendum.md" \
    --platform "$SHARED/opencode" --contract-range "$range" \
    --output "$addendum" || fail "could not compose the platform addendum"
# The separator is supplied explicitly, so the addendum must not begin blank.
[ -n "$(head -c 1 "$addendum")" ] \
    || fail "the composed addendum must not begin with a blank line"
sh "$SHARED/compose.sh" --template "$SHARED/rule-file.md" \
    --platform "$SHARED/opencode" \
    --output "$rule_file" || fail "could not compose the rule-file template"

# In build mode the output is dist/ itself; in check mode it is a temporary
# tree that the exit trap removes. `target` is only ever the temporary tree.
if [ "$mode" = check ]; then
    target=$(mktemp -d)
    out=$target
else
    out=$DIST
    rm -rf "$out"
fi
mkdir -p "$out/src" "$out/bin" "$out/skills" "$out/commands" \
    "$out/templates" "$out/metadata"

cp "$PKG/package.json" "$out/package.json"
cp "$PKG/README.md" "$out/README.md"
cp "$PKG/src/index.ts" "$PKG/src/resources.ts" "$out/src/"
cp "$CORE_BIN" "$out/bin/draftsman"
cp "$PKG/bin/draftsman-transport.sh" "$out/bin/draftsman-transport.sh"
chmod +x "$out/bin/draftsman" "$out/bin/draftsman-transport.sh"

for id in $SKILL_IDS; do
    mkdir -p "$out/skills/$id"
    { cat "$PACKAGED/skills/$id/SKILL.md"; printf '\n'; cat "$addendum"; } \
        > "$out/skills/$id/SKILL.md"
done
for name in $COMMAND_NAMES; do
    { cat "$PACKAGED/commands/$name.md"; printf '\n'; cat "$addendum"; } \
        > "$out/commands/$name.md"
done

cp "$PACKAGED/templates/governance.md" "$out/templates/governance.md"
cp "$PACKAGED/templates/glossary.md" "$out/templates/glossary.md"
cp "$rule_file" "$out/templates/rule-file.md"
cp "$PACKAGED/compatibility.json" "$out/metadata/compatibility.json"

if [ "$mode" = build ]; then
    printf 'assembled the OpenCode package in %s\n' "$DIST"
    exit 0
fi

# --check: the target must be exactly this tree, byte for byte.
[ -d "$check_root" ] || mismatch "not a directory: $check_root"

expected=$(cd "$out" && find . -mindepth 1 | LC_ALL=C sort)
actual=$(cd "$check_root" && find . -mindepth 1 | LC_ALL=C sort)
if [ "$expected" != "$actual" ]; then
    printf '%s\n' "$expected" > "$listing"
    printf '%s\n' "$actual" | diff -u "$listing" - >&2 || true
    mismatch "$check_root does not hold the assembled file set"
fi

for rel in $expected; do
    [ -f "$out/$rel" ] || continue
    cmp -s "$out/$rel" "$check_root/$rel" \
        || mismatch "$rel differs from a fresh assembly"
done

[ -z "$(find "$check_root" ! -type d ! -type f)" ] \
    || mismatch "$check_root contains a non-regular file"

exes=$(cd "$check_root" && find . -type f -perm -u=x | LC_ALL=C sort | tr '\n' ' ')
[ "$exes" = "./bin/draftsman ./bin/draftsman-transport.sh " ] \
    || mismatch "$check_root has an unexpected executable set: $exes"

printf 'assemble.sh: %s matches a fresh assembly\n' "$check_root"
