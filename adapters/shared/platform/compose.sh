#!/bin/sh
# Composes a shared platform template for one adapter.
#
# Usage:
#   compose.sh --template <file> --platform <dir> --output <file>
#              [--contract-range <min>..<max>]
#
# Inline tokens __NAME__ are substituted from the platform's `vars` file;
# whole-line block tokens @@name@@ are replaced by <platform>/<name>.md (or
# removed when that file is absent). Any residual token, malformed input or
# unsupported value is a hard error, and nothing is written on failure.
#
# POSIX sh + coreutils only.
set -eu

usage() {
    echo "usage: compose.sh --template <file> --platform <dir> --output <file> [--contract-range <min>..<max>]" >&2
    exit 2
}

template=
platform=
output=
range=

while [ "$#" -gt 0 ]; do
    case $1 in
        --template)
            [ "$#" -ge 2 ] || usage
            template=$2; shift 2 ;;
        --platform)
            [ "$#" -ge 2 ] || usage
            platform=$2; shift 2 ;;
        --output)
            [ "$#" -ge 2 ] || usage
            output=$2; shift 2 ;;
        --contract-range)
            [ "$#" -ge 2 ] || usage
            range=$2; shift 2 ;;
        *)
            echo "compose.sh: unknown argument: $1" >&2
            exit 2 ;;
    esac
done

[ -n "$template" ] || { echo "compose.sh: --template is required" >&2; exit 2; }
[ -n "$platform" ] || { echo "compose.sh: --platform is required" >&2; exit 2; }
[ -n "$output" ] || { echo "compose.sh: --output is required" >&2; exit 2; }
[ -f "$template" ] || { echo "compose.sh: template is not a regular file: $template" >&2; exit 2; }
[ -d "$platform" ] || { echo "compose.sh: platform is not a directory: $platform" >&2; exit 2; }
[ -f "$platform/vars" ] || { echo "compose.sh: platform has no vars file: $platform/vars" >&2; exit 2; }

# Validate the optional contract range with the same rule as the Claude build.
if [ -n "$range" ]; then
    case $range in
        *[!0-9.]*|'')
            echo "compose.sh: --contract-range must be <min>..<max>: $range" >&2
            exit 2 ;;
    esac
    case $range in
        [0-9]*..[0-9]*) : ;;
        *)
            echo "compose.sh: --contract-range must be <min>..<max>: $range" >&2
            exit 2 ;;
    esac
    dots=$(printf '%s' "$range" | tr -cd '.' | wc -c)
    [ "$dots" -eq 2 ] \
        || { echo "compose.sh: --contract-range must be <min>..<max>: $range" >&2; exit 2; }
fi

tmpdir=$(mktemp -d)
cleanup() { rm -rf "$tmpdir"; }
trap cleanup EXIT INT TERM
expanded="$tmpdir/expanded"
sedscript="$tmpdir/sed"
outtmp="$tmpdir/out"

# ---------------------------------------------------------------- sed script
# One substitution per vars entry, plus the optional contract range. Values
# are restricted (below) to characters that are inert in a sed replacement.
: > "$sedscript"
seen=" "
while IFS= read -r line || [ -n "$line" ]; do
    case $line in
        ''|'#'*) continue ;;
    esac
    case $line in
        *=*) : ;;
        *) echo "compose.sh: malformed vars line: $line" >&2; exit 1 ;;
    esac
    key=${line%%=*}
    value=${line#*=}
    case $key in
        ''|*[!A-Z0-9_]*) echo "compose.sh: invalid vars key: $key" >&2; exit 1 ;;
    esac
    case $key in
        [A-Z]*) : ;;
        *) echo "compose.sh: invalid vars key: $key" >&2; exit 1 ;;
    esac
    case $seen in
        *" $key "*) echo "compose.sh: duplicate vars key: $key" >&2; exit 1 ;;
    esac
    seen="$seen$key "
    case $value in
        *'|'*|*'&'*|*'\'*|*__*)
            echo "compose.sh: unsupported character in value for $key" >&2
            exit 1 ;;
    esac
    printf 's|__%s__|%s|g\n' "$key" "$value" >> "$sedscript"
done < "$platform/vars"

if [ -n "$range" ]; then
    printf 's|__CONTRACT_RANGE__|%s|g\n' "$range" >> "$sedscript"
fi

# --------------------------------------------------------- block expansion
# A block token must occupy a line by itself. A present block file is inserted
# verbatim; an absent one removes the token line and its newline.
: > "$expanded"
while IFS= read -r line || [ -n "$line" ]; do
    case $line in
        *@@*)
            case $line in
                @@*@@)
                    name=${line#@@}
                    name=${name%@@}
                    [ "$line" = "@@$name@@" ] \
                        || { echo "compose.sh: malformed block token: $line" >&2; exit 1; }
                    case $name in
                        ''|*[!a-z0-9_]*)
                            echo "compose.sh: malformed block token: $line" >&2
                            exit 1 ;;
                    esac
                    case $name in
                        [a-z]*) : ;;
                        *)
                            echo "compose.sh: malformed block token: $line" >&2
                            exit 1 ;;
                    esac
                    if [ -f "$platform/$name.md" ]; then
                        cat "$platform/$name.md" >> "$expanded"
                    fi
                    ;;
                *)
                    echo "compose.sh: block token must occupy a line by itself: $line" >&2
                    exit 1 ;;
            esac
            ;;
        *)
            printf '%s\n' "$line" >> "$expanded"
            ;;
    esac
done < "$template"

# --------------------------------------------------------- substitution
sed -f "$sedscript" "$expanded" > "$outtmp"

if grep -Eq '__[A-Z][A-Z0-9_]*__' "$outtmp"; then
    echo "compose.sh: unsubstituted token remains in output" >&2
    exit 1
fi
if grep -Fq '@@' "$outtmp"; then
    echo "compose.sh: residual block token remains in output" >&2
    exit 1
fi

mv "$outtmp" "$output"
