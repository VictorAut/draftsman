#!/bin/sh
# Assembles the OpenCode plugin package's skills, commands and rule template.
#
# Copies each shared skill and command document from the repository's shared
# content tree verbatim and appends the composed platform addendum after it:
# one identical addendum section on all nine documents, separated by a single
# blank line supplied here. The addendum and the rule-file template are
# composed from the shared platform sources; the contract range is read from
# packaged/compatibility.json. No other transformation happens: no
# normalisation, no whitespace fixing.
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
SHARED="$REPO/adapters/shared/platform"

[ -d "$PACKAGED/skills" ] || { echo "assemble.sh: missing $PACKAGED/skills" >&2; exit 2; }
[ -d "$PACKAGED/commands" ] || { echo "assemble.sh: missing $PACKAGED/commands" >&2; exit 2; }

addendum=$(mktemp)
cleanup() { rm -f "$addendum"; }
trap cleanup EXIT INT TERM

range=$(sh "$SHARED/range.sh")
sh "$SHARED/compose.sh" --template "$SHARED/addendum.md" \
    --platform "$SHARED/opencode" --contract-range "$range" \
    --output "$addendum"

# The composed addendum must not begin with a blank line: the separator is
# supplied explicitly when it is appended below.
[ -n "$(head -c 1 "$addendum")" ] \
    || { echo "assemble.sh: composed addendum must not begin with a blank line" >&2; exit 2; }

for id in concise-communication structured-communication accessible-communication \
    technical-documentation user-facing-prose commit-and-review-writing; do
    src="$PACKAGED/skills/$id/SKILL.md"
    [ -f "$src" ] || { echo "assemble.sh: missing skill source: $src" >&2; exit 2; }
    mkdir -p "$PKG/skills/$id"
    { cat "$src"; printf '\n'; cat "$addendum"; } > "$PKG/skills/$id/SKILL.md"
done

for cmd in seed seed-auto seed-pedantic; do
    src="$PACKAGED/commands/$cmd.md"
    [ -f "$src" ] || { echo "assemble.sh: missing command source: $src" >&2; exit 2; }
    mkdir -p "$PKG/commands"
    { cat "$src"; printf '\n'; cat "$addendum"; } > "$PKG/commands/$cmd.md"
done

# The rule template is generated from the shared source. governance.md and
# glossary.md remain the committed byte-copies of packaged/templates/.
mkdir -p "$PKG/templates"
sh "$SHARED/compose.sh" --template "$SHARED/rule-file.md" \
    --platform "$SHARED/opencode" \
    --output "$PKG/templates/rule-file.md"

printf 'assembled skills/, commands/ and templates/rule-file.md in %s\n' "$PKG"
