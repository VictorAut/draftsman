#!/bin/sh
# Assembly test: every assembled document byte-equals its shared source plus
# the platform addendum, and the addendum is byte-identical across all nine
# documents. Also verifies the shared content tree is untouched.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
PACKAGED="$REPO/packaged"
ADDENDUM="$PKG/src/addendum.md"

fail() {
    printf 'assembly test: FAIL: %s\n' "$1" >&2
    exit 1
}

addendum_len=$(stat -c %s "$ADDENDUM")

# Each document: the shared source prefix plus the identical addendum suffix.
check_appended() { # shared-source assembled-doc label
    src_size=$(stat -c %s "$1")
    doc_size=$(stat -c %s "$2")
    [ "$doc_size" -gt "$src_size" ] || fail "$3 is not longer than its source"
    [ $((doc_size - src_size)) -eq "$addendum_len" ] \
        || fail "$3 suffix length differs from the addendum"
    head -c "$src_size" "$2" | cmp -s - "$1" \
        || fail "$3 differs from its shared source before the addendum"
    tail -c +"$((src_size + 1))" "$2" | cmp -s - "$ADDENDUM" \
        || fail "$3 suffix is not the byte-identical platform addendum"
}

for src in "$PACKAGED/skills"/*/SKILL.md; do
    id=$(basename "$(dirname "$src")")
    check_appended "$src" "$PKG/skills/$id/SKILL.md" "skill $id"
done
for cmd in seed seed-auto seed-pedantic; do
    check_appended "$PACKAGED/commands/$cmd.md" "$PKG/commands/$cmd.md" "command $cmd"
done

# The addendum opens with its blank-line separator, so appending it to a
# document that ends in a newline yields exactly one blank separator line.
[ "$(head -c 1 "$ADDENDUM" | wc -l)" -eq 1 ] \
    || fail "addendum does not begin with a blank-line separator"

# The shared content tree is untouched.
[ -z "$(git -C "$REPO" status --porcelain packaged/)" ] \
    || fail "the shared packaged/ tree has been modified"

printf 'assembly tests: all checks passed\n'
