#!/bin/sh
# Assembles the Draftsman Claude Code plugin package.
#
# Usage:
#   build.sh --version <string> --core-bin <path> [--skip-checks]
#
# Both parameters are required; there are no silent defaults. The declared
# contract range is read from packaged/compatibility.json. The shared
# packaged/ content tree is copied verbatim and never modified; the rule-file
# template is assembled from the shared stable head, one blank line, the shared
# block opening and the Claude block closing, and each seeding command gets the
# six-line platform bootstrap appended at assembly time.
# Output: target/claude-code-plugin/.
#
# POSIX sh + coreutils only.
set -eu

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO=$(CDPATH= cd -- "$HERE/../.." && pwd)
PACKAGED="$REPO/packaged"
SHARED="$REPO/adapters/shared/platform"
OUT="$REPO/target/claude-code-plugin"

version=
core_bin=
skip_checks=no

while [ "$#" -gt 0 ]; do
    case $1 in
        --version)
            [ "$#" -ge 2 ] || { echo "build.sh: --version needs a value" >&2; exit 2; }
            version=$2; shift 2 ;;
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
[ -n "$core_bin" ] || { echo "build.sh: --core-bin is required" >&2; exit 2; }

# The declared range is a release fact read from packaged/compatibility.json;
# it is substituted into the plugin manifest below.
range=$(sh "$SHARED/range.sh") \
    || { echo "build.sh: could not read the contract range" >&2; exit 2; }

# The two values are substituted with sed; restrict them to the characters a
# version or digit range can legitimately contain so substitution cannot
# misbehave.
case "$version$range" in
    *[!A-Za-z0-9._+~-]*)
        echo "build.sh: --version or the derived contract range contains unsupported characters" >&2
        exit 2
        ;;
esac

[ -f "$core_bin" ] || { echo "build.sh: core binary is not a regular file: $core_bin" >&2; exit 2; }
[ -d "$PACKAGED/skills" ] || { echo "build.sh: missing $PACKAGED/skills" >&2; exit 2; }
[ -d "$PACKAGED/commands" ] || { echo "build.sh: missing $PACKAGED/commands" >&2; exit 2; }
[ -d "$PACKAGED/templates" ] || { echo "build.sh: missing $PACKAGED/templates" >&2; exit 2; }
[ -s "$SHARED/rule-file-head.md" ] || { echo "build.sh: missing or empty $SHARED/rule-file-head.md" >&2; exit 2; }
[ -s "$SHARED/rule-file-block-open.md" ] || { echo "build.sh: missing or empty $SHARED/rule-file-block-open.md" >&2; exit 2; }
[ -s "$SHARED/claude-code/rule-file-block-close.md" ] || { echo "build.sh: missing or empty $SHARED/claude-code/rule-file-block-close.md" >&2; exit 2; }
[ -s "$SHARED/claude-code/seed-bootstrap.md" ] || { echo "build.sh: missing or empty $SHARED/claude-code/seed-bootstrap.md" >&2; exit 2; }

# Fresh output tree.
rm -rf "$OUT"
mkdir -p "$OUT/.claude-plugin" "$OUT/skills" "$OUT/commands" \
    "$OUT/templates" "$OUT/core"

# Skills: copy each packaged SKILL.md verbatim, with no platform facts.
for src in "$PACKAGED/skills"/*/; do
    id=$(basename "$src")
    mkdir -p "$OUT/skills/$id"
    cp "$src/SKILL.md" "$OUT/skills/$id/SKILL.md"
done

# Seeding entry points: copy verbatim, then append the bootstrap pointer.
for cmd in seed seed-auto seed-pedantic; do
    cp "$PACKAGED/commands/$cmd.md" "$OUT/commands/$cmd.md"
    printf '\n' >> "$OUT/commands/$cmd.md"
    cat "$SHARED/claude-code/seed-bootstrap.md" >> "$OUT/commands/$cmd.md"
done

# Templates: the two packaged templates byte-verbatim (the §8.4
# governance-content source and the empty-result skeleton), plus the adapter
# rule-file template assembled from its three static parts.
cp "$PACKAGED/templates/governance.md" "$OUT/templates/governance.md"
cp "$PACKAGED/templates/glossary.md" "$OUT/templates/glossary.md"
{
    cat "$SHARED/rule-file-head.md"
    printf '\n'
    cat "$SHARED/rule-file-block-open.md"
    cat "$SHARED/claude-code/rule-file-block-close.md"
} > "$OUT/templates/rule-file.md"

# The bundled core.
cp "$core_bin" "$OUT/core/draftsman"
chmod +x "$OUT/core/draftsman"

# Manifest: substitute the two placeholders in the JSON template.
sed -e "s|__VERSION__|$version|g" -e "s|__CONTRACT_RANGE__|$range|g" \
    "$HERE/packaging/plugin.json.template" > "$OUT/.claude-plugin/plugin.json"

printf 'assembled %s\n' "$OUT"

if [ "$skip_checks" != yes ]; then
    sh "$HERE/tests/package.test.sh"
fi
