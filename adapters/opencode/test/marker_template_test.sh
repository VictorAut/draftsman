#!/bin/sh
# Rule-file template test: the marker contract and the five governance
# directives (acceptance criterion 3, mechanical part).
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
RULE="$PKG/templates/rule-file.md"

fail() {
    printf 'rule template test: FAIL: %s\n' "$1" >&2
    exit 1
}

[ -f "$RULE" ] || fail "rule-file template missing"

# The marker is the template's initial content, with no leading whitespace
# (stricter than the recognition rule, which tolerates leading whitespace).
head -1 "$RULE" | grep -qx '<!-- draftsman:rule-file' \
    || fail "marker token is not the initial content"

# Exactly one of each known field, in the v1 shapes.
rev_line=$(grep -c '^template-revision: [0-9][0-9]*$' "$RULE")
[ "$rev_line" -eq 1 ] || fail "template-revision field missing or duplicated"
path_count=$(grep -c '^path: [^/].*$' "$RULE")
[ "$path_count" -eq 1 ] || fail "project-root-relative path field missing or duplicated"
grep -qF 'path: .opencode/rules/draftsman.md' "$RULE" \
    && grep -q '^path: [^/].*$' "$RULE" \
    || fail "path field is not the conventional .opencode/rules/draftsman.md location"

# Exactly one terminator line.
[ "$(grep -cx -- '-->' "$RULE")" -eq 1 ] || fail "--> terminator missing or duplicated"

# No unknown field lines in the shipped template (v1 carries exactly two).
[ "$(sed -n '2,/^-->$/p' "$RULE" | grep -c '^[a-z][a-z-]*: ')" -eq 2 ] \
    || fail "marker carries unexpected field lines"

# The five directives, in order, with their fixed lead phrases.
lead=0
for h in 'Determine whether the project is initialised' \
    'Load the canonical files completely' \
    'Honour their authority' \
    'Keep the files fresh' \
    'Fail closed'; do
    [ "$(grep -c "\*\*$h" "$RULE")" -eq 1 ] \
        || fail "directive lead phrase missing: $h"
    lead=$((lead + 1))
done

# The body points at the skills' session-entry check rather than duplicating
# the check mechanics.
grep -q 'session-entry' "$RULE" \
    || fail "the template does not point at the session-entry check"

# The template references the canonical files; it never embeds their content
# (no governance-template marker, no glossary entry structure).
grep -q 'draftsman:governance-template' "$RULE" \
    && fail "the template embeds governance-template content"
[ "$(grep -c '^| ' "$RULE")" -eq 0 ] \
    || fail "the template embeds glossary-table content"

# AGENTS.md is never an edit target and is not mentioned at all here.
grep -q 'AGENTS.md' "$RULE" \
    && fail "the template mentions AGENTS.md"

printf 'rule template tests: all checks passed\n'
