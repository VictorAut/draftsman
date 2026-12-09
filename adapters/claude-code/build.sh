#!/bin/sh
# Assembles the Draftsman Claude Code plugin package.
#
# Usage:
#   build.sh --version <string> --contract-range <min>..<max> \
#            --core-bin <path> [--skip-checks]
#
# All three parameters are required; there are no silent defaults. The
# shared packaged/ content tree is copied verbatim and never modified; the
# platform addendum and rule-file template are composed from the shared
# sources and the addendum is appended to the nine instruction documents at
# assembly time. Output: target/claude-code-plugin/.
#
# POSIX sh + coreutils only.
set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=$(CDPATH= cd -- "$HERE/../.." && pwd)
PACKAGED="$REPO/packaged"
SHARED="$REPO/adapters/shared/platform"
OUT="$REPO/target/claude-code-plugin"

version=
range=
core_bin=
skip_checks=no

while [ "$#" -gt 0 ]; do
    case $1 in
        --version)
            [ "$#" -ge 2 ] || { echo "build.sh: --version needs a value" >&2; exit 2; }
            version=$2; shift 2 ;;
        --contract-range)
            [ "$#" -ge 2 ] || { echo "build.sh: --contract-range needs a value" >&2; exit 2; }
            range=$2; shift 2 ;;
        --core-bin)
            [ "$#" -ge 2 ] || { echo "build.sh: --core-bin needs a value" >&2; exit 2; }
            core_bin=$2; shift 2 ;;
        --skip-checks)
            skip_checks=yes; shift ;;
        *)
            echo "build.sh: unknown argument: $1" >&2; exit 2 ;;
    esac
done

[ -n "$version" ] || { echo "build.sh: --version is required" >&2; exit 2; }
[ -n "$range" ] || { echo "build.sh: --contract-range is required" >&2; exit 2; }
[ -n "$core_bin" ] || { echo "build.sh: --core-bin is required" >&2; exit 2; }

case $range in
    *[!0-9.]*|"" ) echo "build.sh: --contract-range must be <min>..<max>: $range" >&2; exit 2 ;;
esac
case $range in
    [0-9]*..[0-9]*) : ;;
    *) echo "build.sh: --contract-range must be <min>..<max>: $range" >&2; exit 2 ;;
esac
dots=$(printf '%s' "$range" | tr -cd '.' | wc -c)
[ "$dots" -eq 2 ] || { echo "build.sh: --contract-range must be <min>..<max>: $range" >&2; exit 2; }

# The two values are substituted with sed; restrict them to the characters a
# version or digit range can legitimately contain so substitution cannot
# misbehave.
case "$version$range" in
    *[!A-Za-z0-9._+~-]*)
        echo "build.sh: --version/--contract-range contain unsupported characters" >&2
        exit 2
        ;;
esac

[ -f "$core_bin" ] || { echo "build.sh: core binary is not a regular file: $core_bin" >&2; exit 2; }
[ -d "$PACKAGED/skills" ] || { echo "build.sh: missing $PACKAGED/skills" >&2; exit 2; }
[ -d "$PACKAGED/commands" ] || { echo "build.sh: missing $PACKAGED/commands" >&2; exit 2; }
[ -d "$PACKAGED/templates" ] || { echo "build.sh: missing $PACKAGED/templates" >&2; exit 2; }

# The addendum and rule-file template are composed from the shared sources;
# the addendum carries one contract-range value baked into every copy.
addendum=$(mktemp)
rule_file=$(mktemp)
cleanup() { rm -f "$addendum" "$rule_file"; }
trap cleanup EXIT INT TERM
sh "$SHARED/compose.sh" --template "$SHARED/addendum.md" \
    --platform "$SHARED/claude-code" --contract-range "$range" \
    --output "$addendum"
sh "$SHARED/compose.sh" --template "$SHARED/rule-file.md" \
    --platform "$SHARED/claude-code" --output "$rule_file"

# Fresh output tree.
rm -rf "$OUT"
mkdir -p "$OUT/.claude-plugin" "$OUT/skills" "$OUT/commands" \
    "$OUT/templates" "$OUT/scripts" "$OUT/core"

# Skills: copy each packaged SKILL.md verbatim, then append the addendum
# under a single blank-line separator.
for src in "$PACKAGED/skills"/*/; do
    id=$(basename "$src")
    mkdir -p "$OUT/skills/$id"
    cp "$src/SKILL.md" "$OUT/skills/$id/SKILL.md"
    printf '\n' >> "$OUT/skills/$id/SKILL.md"
    cat "$addendum" >> "$OUT/skills/$id/SKILL.md"
done

# Seeding entry points: copy verbatim, then append the addendum.
for cmd in seed seed-auto seed-pedantic; do
    cp "$PACKAGED/commands/$cmd.md" "$OUT/commands/$cmd.md"
    printf '\n' >> "$OUT/commands/$cmd.md"
    cat "$addendum" >> "$OUT/commands/$cmd.md"
done

# Templates: the two packaged templates byte-verbatim (the §8.4 stream-2
# source and the empty-result skeleton), plus the adapter rule-file template.
cp "$PACKAGED/templates/governance.md" "$OUT/templates/governance.md"
cp "$PACKAGED/templates/glossary.md" "$OUT/templates/glossary.md"
cp "$rule_file" "$OUT/templates/rule-file.md"

# Transport helper (executable bit preserved) and the bundled core.
cp "$HERE/scripts/draftsman-transport.sh" "$OUT/scripts/draftsman-transport.sh"
chmod +x "$OUT/scripts/draftsman-transport.sh"
cp "$core_bin" "$OUT/core/draftsman"
chmod +x "$OUT/core/draftsman"

# Manifest: substitute the two placeholders in the JSON template.
sed -e "s|__VERSION__|$version|g" -e "s|__CONTRACT_RANGE__|$range|g" \
    "$HERE/packaging/plugin.json.template" > "$OUT/.claude-plugin/plugin.json"

printf 'assembled %s\n' "$OUT"

if [ "$skip_checks" != yes ]; then
    sh "$HERE/tests/package.test.sh"
fi
