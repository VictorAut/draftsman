#!/bin/sh
# Draftsman transport helper (Claude Code integration).
#
# Emits the two length-prefixed standard-input streams consumed by the
# Draftsman core's internal initialisation operation: candidate glossary
# first, governance content second. Each stream is a decimal-ASCII byte
# count, one newline, then exactly that many bytes.
#
# POSIX sh + wc/cat/printf/tr only. Creates and modifies nothing: the only
# outputs are stdout, stderr and the exit code.

set -eu
LC_ALL=C; export LC_ALL

usage() {
    echo "usage: draftsman-transport.sh <glossary-file> <governance-file>" >&2
}

[ "$#" -eq 2 ] || { usage; exit 2; }

# Validate both inputs before emitting anything: on failure the caller sees
# a stderr diagnostic, a non-zero exit and empty stdout, so the core reports
# a malformed frame instead of receiving a partial write.
for f in "$1" "$2"; do
    [ -f "$f" ] && [ -r "$f" ] || {
        echo "draftsman-transport.sh: not a readable regular file: $f" >&2
        exit 1
    }
done

# Transport staging never lives under .draftsman/: refuse any input whose
# path contains a component equal to .draftsman. .draftsman-staging is the
# required staging location and is accepted.
for f in "$1" "$2"; do
    rest=$f
    while [ -n "$rest" ]; do
        comp=${rest%%/*}
        [ "$comp" = ".draftsman" ] && {
            echo "draftsman-transport.sh: refusing input under .draftsman/: $f" >&2
            exit 1
        }
        case $rest in
            */*) rest=${rest#*/} ;;
            *) rest='' ;;
        esac
    done
done

emit_stream() {
    count=$(wc -c < "$1" | tr -d ' \t\r\n')
    case $count in
        '' | *[!0-9]*)
            echo "draftsman-transport.sh: cannot determine size: $1" >&2
            exit 1
            ;;
    esac
    printf '%s\n' "$count"
    cat -- "$1"
}

emit_stream "$1"
emit_stream "$2"
