#!/bin/sh
# Assembly test: every assembled document byte-equals its shared source plus a
# blank-line separator and the composed platform addendum, and that suffix is
# byte-identical across all nine documents. Also verifies the shared content
# tree is untouched, that a fresh assembly passes --check, that the assembly is
# deterministic, and that --check rejects stale, empty and missing trees.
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

range=$(sh "$SHARED/range.sh") || fail "could not read the contract range"
addendum="$tmp/addendum.md"
sh "$SHARED/compose.sh" --template "$SHARED/addendum.md" \
    --platform "$SHARED/opencode" --contract-range "$range" \
    --output "$addendum" || fail "could not compose the OpenCode addendum"

# The composed addendum must not begin with a blank line; the separator is
# supplied explicitly.
[ -n "$(head -c 1 "$addendum")" ] \
    || fail "composed addendum begins with a blank line"

suffix="$tmp/suffix"
{ printf '\n'; cat "$addendum"; } > "$suffix"
suffix_len=$(stat -c %s "$suffix")

# Each document: the shared source prefix plus the identical separator+suffix.
check_appended() { # shared-source assembled-doc label
    src_size=$(stat -c %s "$1")
    doc_size=$(stat -c %s "$2")
    [ "$doc_size" -gt "$src_size" ] || fail "$3 is not longer than its source"
    [ $((doc_size - src_size)) -eq "$suffix_len" ] \
        || fail "$3 suffix length differs from the separator plus addendum"
    head -c "$src_size" "$2" | cmp -s - "$1" \
        || fail "$3 differs from its shared source before the addendum"
    tail -c +"$((src_size + 1))" "$2" | cmp -s - "$suffix" \
        || fail "$3 suffix is not the byte-identical separator plus addendum"
}

for src in "$PACKAGED/skills"/*/SKILL.md; do
    id=$(basename "$(dirname "$src")")
    check_appended "$src" "$DIST/skills/$id/SKILL.md" "skill $id"
done
for cmd in seed seed-auto seed-pedantic; do
    check_appended "$PACKAGED/commands/$cmd.md" "$DIST/commands/$cmd.md" "command $cmd"
done

# The composed addendum bakes in the build-time range and carries no runtime
# range read.
grep -qF -- "--contract-range $range" "$addendum" \
    || fail "composed addendum does not carry the build-time contract range"
grep -qF 'supported_core_contract_range' "$addendum" \
    && fail "composed addendum still instructs a runtime range read"

# The shared content tree is untouched.
[ -z "$(git -C "$REPO" status --porcelain packaged/)" ] \
    || fail "the shared packaged/ tree has been modified"

# ------------------------------------------------------------ freshness/--check
sh "$PKG/scripts/assemble.sh" > /dev/null || fail "assembly failed"
sh "$PKG/scripts/assemble.sh" --check > /dev/null \
    || fail "--check rejected a fresh assembly"

# ------------------------------------------------------------------ determinism
hash_dist() {
    (cd "$DIST" && find . -type f | LC_ALL=C sort \
        | while IFS= read -r f; do sha256sum "$f"; done) | sha256sum | cut -d' ' -f1
}
before=$(hash_dist)
sh "$PKG/scripts/assemble.sh" > /dev/null || fail "second assembly failed"
after=$(hash_dist)
[ "$before" = "$after" ] || fail "assembly is not deterministic"

# ------------------------------------------- staleness/emptiness are detected
cp -a "$DIST" "$tmp/corrupt"
printf '\n' >> "$tmp/corrupt/skills/concise-communication/SKILL.md"
sh "$PKG/scripts/assemble.sh" --check "$tmp/corrupt" \
    && fail "--check accepted a modified tree"
mkdir "$tmp/empty"
sh "$PKG/scripts/assemble.sh" --check "$tmp/empty" \
    && fail "--check accepted an empty tree"
sh "$PKG/scripts/assemble.sh" --check "$tmp/does-not-exist" \
    && fail "--check accepted a missing tree"

printf 'assembly tests: all checks passed\n'
