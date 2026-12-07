#!/bin/sh
# Assembles the OpenCode plugin package's skills and commands.
#
# Copies each shared skill and command document from the repository's shared
# content tree verbatim and appends the platform addendum (src/addendum.md)
# after it: one identical addendum section on all nine documents, with the
# addendum file supplying its own leading blank-line separator. No other
# transformation happens: no normalisation, no whitespace fixing.
#
# The assembled files are the shipped package content and are committed; the
# shared content tree is never modified.
#
# POSIX sh + coreutils only.

set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
PACKAGED="$REPO/packaged"
ADDENDUM="$PKG/src/addendum.md"

[ -f "$ADDENDUM" ] || { echo "assemble.sh: missing addendum: $ADDENDUM" >&2; exit 2; }
[ -d "$PACKAGED/skills" ] || { echo "assemble.sh: missing $PACKAGED/skills" >&2; exit 2; }
[ -d "$PACKAGED/commands" ] || { echo "assemble.sh: missing $PACKAGED/commands" >&2; exit 2; }

# The addendum begins with a blank line, so appending it directly after a
# document that ends in a newline yields exactly one blank separator line.
case $(head -c 1 "$ADDENDUM") in
    '') : ;;
    *) echo "assemble.sh: addendum must begin with a blank line" >&2; exit 2 ;;
esac

for id in concise-communication structured-communication accessible-communication \
    technical-documentation user-facing-prose commit-and-review-writing; do
    src="$PACKAGED/skills/$id/SKILL.md"
    [ -f "$src" ] || { echo "assemble.sh: missing skill source: $src" >&2; exit 2; }
    mkdir -p "$PKG/skills/$id"
    cat "$src" "$ADDENDUM" > "$PKG/skills/$id/SKILL.md"
done

for cmd in seed seed-auto seed-pedantic; do
    src="$PACKAGED/commands/$cmd.md"
    [ -f "$src" ] || { echo "assemble.sh: missing command source: $src" >&2; exit 2; }
    mkdir -p "$PKG/commands"
    cat "$src" "$ADDENDUM" > "$PKG/commands/$cmd.md"
done

printf 'assembled skills/ and commands/ in %s\n' "$PKG"
