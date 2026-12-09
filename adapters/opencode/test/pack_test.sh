#!/bin/sh
# Pack test (acceptance criterion 3): the assembled dist/ packs exactly the
# intended 19-file set with the two executable modes, and the publish guard
# refuses an incomplete package root and accepts a fresh one.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"

fail() {
    printf 'pack test: FAIL: %s\n' "$1" >&2
    exit 1
}

command -v npm > /dev/null 2>&1 || { printf 'SKIP: pack test (npm absent)\n'; exit 0; }

tmp=$(mktemp -d)
scratch="$PKG/.dist-guard-test"
cleanup() { rm -rf "$tmp" "$scratch"; }
trap cleanup EXIT INT TERM

# ------------------------------------------------- 1. shipped set and modes
( cd "$DIST" && npm pack --dry-run --json ) > "$tmp/pack.json" 2> "$tmp/pack.err" \
    || fail "npm pack --dry-run failed: $(cat "$tmp/pack.err")"

count=$(node -e 'const fs=require("fs");const d=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));const p=Array.isArray(d)?d[0]:d[Object.keys(d)[0]];console.log(p.entryCount)' \
    "$tmp/pack.json") || fail "could not parse npm pack --json output"
[ "$count" = "19" ] || fail "entryCount is $count, expected 19"

node -e 'const fs=require("fs");const d=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));const p=Array.isArray(d)?d[0]:d[Object.keys(d)[0]];for(const f of p.files)console.log(f.mode+" "+f.path);' \
    "$tmp/pack.json" > "$tmp/actual.raw" || fail "could not read the packed file list"
LC_ALL=C sort "$tmp/actual.raw" > "$tmp/actual.txt"

cat > "$tmp/expected.txt" <<'EOF'
420 README.md
420 commands/seed-auto.md
420 commands/seed-pedantic.md
420 commands/seed.md
420 metadata/compatibility.json
420 package.json
420 skills/accessible-communication/SKILL.md
420 skills/commit-and-review-writing/SKILL.md
420 skills/concise-communication/SKILL.md
420 skills/structured-communication/SKILL.md
420 skills/technical-documentation/SKILL.md
420 skills/user-facing-prose/SKILL.md
420 src/index.ts
420 src/resources.ts
420 templates/glossary.md
420 templates/governance.md
420 templates/rule-file.md
493 bin/draftsman
493 bin/draftsman-transport.sh
EOF
LC_ALL=C sort "$tmp/expected.txt" > "$tmp/expected.sorted"

diff -u "$tmp/expected.sorted" "$tmp/actual.txt" \
    || fail "the packed file set or modes differ from the intended 19 entries"

grep -Eq ' (scripts|test|dist|node_modules)/' "$tmp/actual.txt" \
    && fail "the tarball includes an authored-only or build-only directory"

# --------------------------------- 2. the guard refuses an incomplete tree
# The guard now validates its core input first, so the scratch root gets one:
# the tree, not the core, must be the reason this run is refused.
mkdir -p "$scratch/bin"
cp -p "$DIST/package.json" "$scratch/package.json"
cp -p "$DIST/bin/draftsman" "$scratch/bin/draftsman"
if ( cd "$scratch" && npm publish --dry-run ) > "$tmp/guard.out" 2>&1; then
    fail "the publish guard accepted an incomplete package root"
fi
grep -q 'does not hold the assembled file set' "$tmp/guard.out" \
    || fail "the publish guard failed for the wrong reason"

# ------------------------------ 2b. the guard refuses a root with no core
rm -rf "$scratch"
mkdir -p "$scratch"
cp -a "$DIST/." "$scratch/"
rm -f "$scratch/bin/draftsman"
if ( cd "$scratch" && npm publish --dry-run ) > "$tmp/guard-core.out" 2>&1; then
    fail "the publish guard accepted a package root with no core binary"
fi
grep -q 'core binary is not a regular file' "$tmp/guard-core.out" \
    || fail "the missing-core publish failed for the wrong reason"

# ------------------------------------- 3. the guard accepts a fresh tree
if ! ( cd "$DIST" && npm publish --dry-run ) > "$tmp/publish.out" 2>&1; then
    fail "the publish guard rejected a fresh tree: $(cat "$tmp/publish.out")"
fi
grep -q 'matches a fresh assembly' "$tmp/publish.out" \
    || fail "the fresh-tree publish did not run the byte-identity guard"

printf 'pack tests: all checks passed\n'
