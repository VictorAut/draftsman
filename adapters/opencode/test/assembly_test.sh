#!/bin/sh
# Assembly test: every assembled seeding command byte-equals its packaged source
# plus a blank-line separator and the six-line platform bootstrap, and the rule
# template is the stable head, one blank line, the shared block opening and the
# platform block closing. Also verifies the shared content tree is untouched,
# that a fresh assembly passes --check, that the assembly is deterministic, and
# that --check rejects stale, empty and missing trees.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
PACKAGED="$REPO/packaged"
SHARED="$REPO/adapters/shared/platform"

fail() {
    printf 'assembly test: FAIL: %s\n' "$1" >&2
    exit 1
}

tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT INT TERM

# The assembly consumes the core as a build input, and build mode removes
# dist/. Copy the input out of the tree first: it is a previous assembly's
# copy when this script is run standalone after an assembly.
core=${DRAFTSMAN_BIN:-$DIST/bin/draftsman}
[ -x "$core" ] || fail "no core binary: set DRAFTSMAN_BIN, or assemble once with scripts/assemble.sh --core-bin <path>"
cp "$core" "$tmp/core"
core="$tmp/core"

# The six-line bootstrap is the only suffix on a seeding command.
bootstrap="$HERE/../platform/seed-bootstrap.md"
[ -s "$bootstrap" ] || fail "the OpenCode seed bootstrap is missing or empty"
suffix="$tmp/suffix"
{ printf '\n'; cat "$bootstrap"; } > "$suffix"
suffix_len=$(stat -c %s "$suffix")

# Each document: the packaged source prefix plus the identical separator+suffix.
check_appended() { # packaged-source assembled-doc label
    src_size=$(stat -c %s "$1")
    doc_size=$(stat -c %s "$2")
    [ "$doc_size" -gt "$src_size" ] || fail "$3 is not longer than its source"
    [ $((doc_size - src_size)) -eq "$suffix_len" ] \
        || fail "$3 suffix length differs from the separator plus bootstrap"
    head -c "$src_size" "$2" | cmp -s - "$1" \
        || fail "$3 differs from its packaged source before the bootstrap"
    tail -c +"$((src_size + 1))" "$2" | cmp -s - "$suffix" \
        || fail "$3 suffix is not the byte-identical separator plus bootstrap"
}

for cmd in seed seed-auto seed-pedantic; do
    check_appended "$PACKAGED/commands/$cmd.md" "$DIST/commands/$cmd.md" "command $cmd"
done

# The shipped rule template is the static three-part composition.
expected_rule="$tmp/rule-file.md"
{
    cat "$SHARED/rule-file-head.md"
    printf '\n'
    cat "$SHARED/rule-file-block-open.md"
    cat "$HERE/../platform/rule-file-block-close.md"
} > "$expected_rule"
cmp -s "$expected_rule" "$DIST/templates/rule-file.md" \
    || fail "templates/rule-file.md is not the head plus shared opening plus OpenCode closing"
[ "$(grep -c -x -F '<!-- draftsman:platform-facts begin v1 -->' "$DIST/templates/rule-file.md")" -eq 1 ] \
    || fail "templates/rule-file.md does not carry exactly one begin marker"
[ "$(grep -c -x -F '<!-- draftsman:platform-facts end -->' "$DIST/templates/rule-file.md")" -eq 1 ] \
    || fail "templates/rule-file.md does not carry exactly one end marker"

# The packaged templates are byte-verbatim copies.
cmp -s "$PACKAGED/templates/governance.md" "$DIST/templates/governance.md" \
    || fail "templates/governance.md is not a byte-identical copy"
cmp -s "$PACKAGED/templates/glossary.md" "$DIST/templates/glossary.md" \
    || fail "templates/glossary.md is not a byte-identical copy"

# The shared content tree is untouched.
[ -z "$(git -C "$REPO" status --porcelain packaged/)" ] \
    || fail "the shared packaged/ tree has been modified"

# ------------------------------------------------------------ freshness/--check
sh "$PKG/scripts/assemble.sh" --core-bin "$core" > /dev/null || fail "assembly failed"
cmp -s "$DIST/bin/draftsman" "$core" \
    || fail "dist/bin/draftsman is not the --core-bin input"
sh "$PKG/scripts/assemble.sh" --check --core-bin "$core" > /dev/null \
    || fail "--check rejected a fresh assembly"

# ------------------------------------------------------------------ determinism
hash_dist() {
    (cd "$DIST" && find . -type f | LC_ALL=C sort \
        | while IFS= read -r f; do sha256sum "$f"; done) | sha256sum | cut -d' ' -f1
}
before=$(hash_dist)
sh "$PKG/scripts/assemble.sh" --core-bin "$core" > /dev/null || fail "second assembly failed"
after=$(hash_dist)
[ "$before" = "$after" ] || fail "assembly is not deterministic"

# ------------------------------------------- staleness/emptiness are detected
cp -a "$DIST" "$tmp/corrupt"
printf '\n' >> "$tmp/corrupt/skills/concise-communication/SKILL.md"
sh "$PKG/scripts/assemble.sh" --check "$tmp/corrupt" --core-bin "$core" \
    && fail "--check accepted a modified tree"
mkdir "$tmp/empty"
sh "$PKG/scripts/assemble.sh" --check "$tmp/empty" --core-bin "$core" \
    && fail "--check accepted an empty tree"
sh "$PKG/scripts/assemble.sh" --check "$tmp/does-not-exist" --core-bin "$core" \
    && fail "--check accepted a missing tree"

# ------------------------------------------- a core input is mandatory (AC2)
sh "$PKG/scripts/assemble.sh" > /dev/null 2>&1
rc=$?
[ "$rc" -eq 2 ] || fail "build mode without --core-bin exits $rc, expected 2"
sh "$PKG/scripts/assemble.sh" --check > /dev/null 2>&1
rc=$?
[ "$rc" -eq 2 ] || fail "check mode without --core-bin exits $rc, expected 2"
mkdir "$tmp/not-a-file"
sh "$PKG/scripts/assemble.sh" --core-bin "$tmp/not-a-file" > /dev/null 2>&1
rc=$?
[ "$rc" -eq 2 ] || fail "a directory passed as --core-bin exits $rc, expected 2"
sh "$PKG/scripts/assemble.sh" --core-bin "$DIST/bin/draftsman" > /dev/null 2>&1
rc=$?
[ "$rc" -eq 2 ] || fail "a core inside dist/ exits $rc, expected 2"

printf 'assembly tests: all checks passed\n'
