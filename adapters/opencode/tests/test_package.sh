#!/bin/sh
# Structural and behavioural checks on the assembled OpenCode plugin package.
#
# Runs against the assembled dist/ (built fresh here from DRAFTSMAN_BIN or a
# previous assembly's core). npm is used by the tarball section (skipped when
# absent) and node by the registration section (that section skipped when
# node is absent). Every check is mechanical; any failure exits non-zero.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PKG=$(CDPATH= cd -- "$HERE/.." && pwd)
DIST="$PKG/dist"
REPO=$(CDPATH= cd -- "$PKG/../.." && pwd)
PACKAGED="$REPO/packaged"
SHARED="$REPO/adapters/shared"

SKILL_IDS="concise-communication structured-communication accessible-communication
technical-documentation user-facing-prose commit-and-review-writing"
COMMAND_NAMES="seed"

fail() {
    printf 'package test: FAIL: %s\n' "$1" >&2
    exit 1
}

tmp=$(mktemp -d)
scratch="$PKG/.dist-guard-test"
cleanup() { rm -rf "$tmp" "$scratch"; }
trap cleanup EXIT INT TERM

# The assembly consumes the core as a build input, and build mode removes
# dist/. Copy the input out of the tree first: it is a previous assembly's
# copy when this script is run standalone after an assembly.
core=${DRAFTSMAN_BIN:-$DIST/bin/draftsman}
[ -x "$core" ] || fail "no core binary: set DRAFTSMAN_BIN, or assemble once with scripts/assemble.sh --core-bin <path>"
cp "$core" "$tmp/core"
core="$tmp/core"

listing() { # dir
    (CDPATH= cd -- "$1" && LC_ALL=C ls -A | LC_ALL=C sort | tr '\n' ' ')
}

# ---------------------------------------------------------------- check 1
# Assembly: build dist/ fresh from the core input, then prove the composition
# is byte-exact: each seeding command is its packaged source plus the
# separator and platform bootstrap, the rule template is the shared body and
# the platform block closing, and the packaged templates are byte-verbatim.
sh "$PKG/scripts/assemble.sh" --core-bin "$core" > /dev/null || fail "assembly failed"
cmp -s "$DIST/bin/draftsman" "$core" \
    || fail "dist/bin/draftsman is not the --core-bin input"

bootstrap="$HERE/../platform/seed-bootstrap.md"
[ -s "$bootstrap" ] || fail "the OpenCode seed bootstrap is missing or empty"
suffix="$tmp/suffix"
{ printf '\n'; cat "$bootstrap"; } > "$suffix"
suffix_len=$(stat -c %s "$suffix")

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
for cmd in $COMMAND_NAMES; do
    check_appended "$PACKAGED/commands/$cmd.md" "$DIST/commands/$cmd.md" "command $cmd"
done

expected_rule="$tmp/rule-file.md"
{
    cat "$SHARED/rule-file.md"
    cat "$HERE/../platform/rule-file-block-close.md"
} > "$expected_rule"
cmp -s "$expected_rule" "$DIST/templates/rule-file.md" \
    || fail "templates/rule-file.md is not the shared body plus OpenCode closing"

cmp -s "$PACKAGED/templates/governance.md" "$DIST/templates/governance.md" \
    || fail "templates/governance.md is not a byte-identical copy"
cmp -s "$PACKAGED/templates/glossary.md" "$DIST/templates/glossary.md" \
    || fail "templates/glossary.md is not a byte-identical copy"

[ -z "$(git -C "$REPO" status --porcelain packaged/)" ] \
    || fail "the shared packaged/ tree has been modified"

# ---------------------------------------------------------------- check 2
# Assembly behaviour: a fresh assembly passes --check, a rebuild is
# deterministic, --check rejects stale, empty and missing trees, and the
# core input is mandatory (exit 2 in every misuse).
sh "$PKG/scripts/assemble.sh" --check --core-bin "$core" > /dev/null \
    || fail "--check rejected a fresh assembly"

hash_dist() {
    (cd "$DIST" && find . -type f | LC_ALL=C sort \
        | while IFS= read -r f; do sha256sum "$f"; done) | sha256sum | cut -d' ' -f1
}
before=$(hash_dist)
sh "$PKG/scripts/assemble.sh" --core-bin "$core" > /dev/null || fail "second assembly failed"
after=$(hash_dist)
[ "$before" = "$after" ] || fail "assembly is not deterministic"

cp -a "$DIST" "$tmp/corrupt"
printf '\n' >> "$tmp/corrupt/skills/concise-communication/SKILL.md"
sh "$PKG/scripts/assemble.sh" --check "$tmp/corrupt" --core-bin "$core" \
    && fail "--check accepted a modified tree"
mkdir "$tmp/empty"
sh "$PKG/scripts/assemble.sh" --check "$tmp/empty" --core-bin "$core" \
    && fail "--check accepted an empty tree"
sh "$PKG/scripts/assemble.sh" --check "$tmp/does-not-exist" --core-bin "$core" \
    && fail "--check accepted a missing tree"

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

# ---------------------------------------------------------------- check 3
# Layout: the authored tree holds only authored sources, dist/ matches the
# approved shipped layout exactly, and the copied authored files are
# byte-identical in both trees. bin/draftsman has no authored counterpart:
# it is the --core-bin build input, proven above.
[ -f "$PKG/package.json" ] || fail "package.json missing"
[ -f "$PKG/README.md" ] || fail "README.md missing"

for d in skills commands templates metadata; do
    [ ! -e "$PKG/$d" ] || fail "derived directory present in the authored tree: $d/"
done
top=$(listing "$PKG")
case $top in
    "README.md dist package.json platform scripts src tests "|\
    "README.md package.json platform scripts src tests ") : ;;
    *) fail "unexpected authored top-level entries: $top" ;;
esac
[ "$(listing "$PKG/src")" = "index.ts resources.ts " ] \
    || fail "src/ must contain exactly the server part"
[ "$(listing "$PKG/scripts")" = "assemble.sh " ] \
    || fail "scripts/ must contain exactly assemble.sh"
[ ! -e "$PKG/bin" ] || fail "the authored package must not contain bin/"

[ "$(listing "$DIST")" = "README.md bin commands package.json skills src templates " ] \
    || fail "unexpected dist/ top-level entries"
[ "$(listing "$DIST/src")" = "index.ts resources.ts " ] || fail "dist/src layout"
[ "$(listing "$DIST/bin")" = "draftsman " ] || fail "dist/bin layout"
[ -x "$DIST/bin/draftsman" ] || fail "dist/bin/draftsman is not executable"

[ "$(listing "$DIST/skills")" = "$(listing "$PACKAGED/skills")" ] || fail "dist skills set"
[ "$(find "$DIST/skills" -mindepth 2 -maxdepth 2 -name SKILL.md | wc -l)" -eq 6 ] || fail "six SKILL.md"
[ "$(find "$DIST/skills" -mindepth 2 | wc -l)" -eq 6 ] || fail "no extra files under dist/skills"
[ "$(listing "$DIST/commands")" = "seed.md " ] || fail "dist commands set"
[ "$(listing "$DIST/templates")" = "glossary.md governance.md rule-file.md " ] || fail "dist templates set"
for d in scripts tests; do
    [ ! -e "$DIST/$d" ] || fail "authored-only directory leaked into dist/: $d/"
done

for f in package.json README.md src/index.ts src/resources.ts; do
    cmp -s "$PKG/$f" "$DIST/$f" || fail "dist/$f is not a byte copy of the authored file"
done

# ---------------------------------------------------------------- check 4
# The bundled core runs and reports its version; where file(1) is available
# the executable is a statically linked 64-bit x86-64 ELF.
BIN="$DIST/bin/draftsman"
[ -f "$BIN" ] && [ -x "$BIN" ] || fail "bin/draftsman missing or not executable"
"$BIN" version > "$tmp/env" 2>&1 \
    || fail "draftsman version failed"
grep -q '"command":"version"' "$tmp/env" \
    || fail "version is not a version envelope"
grep -q '"version":"0.1.0"' "$tmp/env" \
    || fail "version envelope does not report the product version"

if command -v file > /dev/null 2>&1; then
    desc=$(file -b "$BIN")
    case $desc in
        *ELF*64-bit*x86-64*)
            case $desc in
                *statically\ linked* | *static-pie\ linked*) : ;;
                *) fail "the executable is not statically linked: $desc" ;;
            esac
            ;;
        *) fail "the executable is not a 64-bit x86-64 ELF: $desc" ;;
    esac
else
    printf 'executable test: file(1) unavailable; ELF check skipped\n'
fi

# ---------------------------------------------------------------- check 5
# Tarball: dist/ packs exactly the intended 15-file set with one executable
# mode, and the publish guard refuses an incomplete package root and a root
# with no core, and accepts a fresh one.
if command -v npm > /dev/null 2>&1; then
    ( cd "$DIST" && npm pack --dry-run --json ) > "$tmp/pack.json" 2> "$tmp/pack.err" \
        || fail "npm pack --dry-run failed: $(cat "$tmp/pack.err")"
    count=$(node -e 'const fs=require("fs");const d=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));const p=Array.isArray(d)?d[0]:d[Object.keys(d)[0]];console.log(p.entryCount)' \
        "$tmp/pack.json") || fail "could not parse npm pack --json output"
    [ "$count" = "15" ] || fail "entryCount is $count, expected 15"
    node -e 'const fs=require("fs");const d=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));const p=Array.isArray(d)?d[0]:d[Object.keys(d)[0]];for(const f of p.files)console.log(f.mode+" "+f.path);' \
        "$tmp/pack.json" > "$tmp/actual.raw" || fail "could not read the packed file list"
    LC_ALL=C sort "$tmp/actual.raw" > "$tmp/actual.txt"

    cat > "$tmp/expected.txt" <<'EOF'
420 README.md
420 commands/seed.md
420 package.json
420 skills/accessible-communication/SKILL.md
420 skills/commit-and-review-writing/SKILL.md
420 skills/concise-communication/SKILL.md
420 skills/structured-communication/SKILL.md
420 skills/technical-documentation/SKILL.md
420 skills/user-facing-prose/SKILL.md
420 src/index.ts
420 src/resources.ts
420 templates/glossary.md
420 templates/governance.md
420 templates/rule-file.md
493 bin/draftsman
EOF
    LC_ALL=C sort "$tmp/expected.txt" > "$tmp/expected.sorted"
    diff -u "$tmp/expected.sorted" "$tmp/actual.txt" \
        || fail "the packed file set or modes differ from the intended 15 entries"
    grep -Eq ' (scripts|tests|dist|node_modules)/' "$tmp/actual.txt" \
        && fail "the tarball includes an authored-only or build-only directory"

    mkdir -p "$scratch/bin"
    cp -p "$DIST/package.json" "$scratch/package.json"
    cp -p "$DIST/bin/draftsman" "$scratch/bin/draftsman"
    if ( cd "$scratch" && npm publish --dry-run ) > "$tmp/guard.out" 2>&1; then
        fail "the publish guard accepted an incomplete package root"
    fi
    grep -q 'does not hold the assembled file set' "$tmp/guard.out" \
        || fail "the publish guard failed for the wrong reason"

    rm -rf "$scratch"
    mkdir -p "$scratch"
    cp -a "$DIST/." "$scratch/"
    rm -f "$scratch/bin/draftsman"
    if ( cd "$scratch" && npm publish --dry-run ) > "$tmp/guard-core.out" 2>&1; then
        fail "the publish guard accepted a package root with no core"
    fi
    grep -q 'core binary is not a regular file' "$tmp/guard-core.out" \
        || fail "the missing-core publish failed for the wrong reason"

    if ! ( cd "$DIST" && npm publish --dry-run ) > "$tmp/publish.out" 2>&1; then
        fail "the publish guard rejected a fresh tree: $(cat "$tmp/publish.out")"
    fi
    grep -q 'matches a fresh assembly' "$tmp/publish.out" \
        || fail "the fresh-tree publish did not run the byte-identity guard"
else
    printf 'SKIP: tarball and publish-guard section (npm absent)\n'
fi

# ---------------------------------------------------------------- check 6
# Runtime registration: the real registration code registers exactly six
# skills and one command from a byte copy of dist/ under a stubbed host.
# A manual live smoke against the OpenCode CLI is recorded separately.
if command -v node > /dev/null 2>&1; then
    reg="$tmp/reg"
    mkdir -p "$reg/node_modules/@opencode/plugin"
    printf '{"name":"@opencode/plugin","type":"module","exports":"./index.js"}\n' \
        > "$reg/node_modules/@opencode/plugin/package.json"
    printf 'export const Skill = {}\nexport const Plugin = { define: (x) => x }\n' \
        > "$reg/node_modules/@opencode/plugin/index.js"
    cp -a "$DIST" "$reg/pkg"

    if ! node --input-type=module -e '
      import { registerResources } from "file://'"$reg"'/pkg/src/resources.ts"
      const skills = [], commands = []
      const ctx = {
        skill:   { transform: async (cb) => cb({ add: (s) => skills.push(s) }) },
        command: { transform: async (cb) => cb({ add: (c) => commands.push(c) }) },
        session: { prompt: async () => {} },
      }
      await registerResources(ctx)
      console.log("SKILLS=" + skills.length + " COMMANDS=" + commands.length)
      for (const s of skills)   console.log("SKILL " + s.id + " " + s.path)
      for (const c of commands) console.log("COMMAND " + c.name)
    ' > "$reg/out" 2> "$reg/err"; then
        cat "$reg/err" >&2
        fail "the runtime registration oracle failed"
    fi

    grep -q '^SKILLS=6 COMMANDS=1$' "$reg/out" \
        || fail "runtime registered a count other than six skills and one command"
    printf 'registration: %s\n' "$(sed -n '1p' "$reg/out")"
    for id in $SKILL_IDS; do
        grep -q "^SKILL $id " "$reg/out" \
            || fail "runtime did not register skill $id"
    done
    for name in $COMMAND_NAMES; do
        grep -q "^COMMAND $name\$" "$reg/out" \
            || fail "runtime did not register command $name"
    done
    awk -v prefix="$reg/pkg/skills/" '
        /^SKILL / { if (index($3, prefix) != 1) { exit 1 } }
    ' "$reg/out" || fail "a registered skill path does not resolve under the package root"

    diff -r "$DIST" "$reg/pkg" > /dev/null \
        || fail "the scratch package root is not a byte copy of dist/"
else
    printf 'SKIP: registration runtime oracle (node absent)\n'
fi

# ---------------------------------------------------------------- check 7
# Structural hygiene: no install-time or pack-time lifecycle script apart
# from the one publish guard, the package is publishable, no executable
# files outside bin/ ship, the authored/derived split holds in git, no
# tracked ELF binary exists anywhere in the repository, dist/ is gitignored
# and clean, and no non-regular file ships.
grep -Eq '"(preinstall|install|postinstall|prepare|prepack|prepublish)"' "$DIST/package.json" \
    && fail "dist/package.json carries an install-time or pack-time script"
[ "$(grep -c -F '"prepublishOnly": "sh ../scripts/assemble.sh --check . --core-bin bin/draftsman"' "$DIST/package.json")" -eq 1 ] \
    || fail "dist/package.json does not carry exactly the publish guard"
grep -q '"private"' "$DIST/package.json" \
    && fail "dist/package.json is marked private and cannot be published"
exes=$(find "$DIST/src" "$DIST/skills" "$DIST/commands" "$DIST/templates" -type f -perm -u=x)
[ -z "$exes" ] || fail "unexpected executable file in the package: $exes"

for d in skills commands templates; do
    [ ! -e "$PKG/$d" ] || fail "derived directory present in the authored tree: $d/"
done
[ -z "$(git -C "$REPO" ls-files -- adapters/opencode/skills \
    adapters/opencode/commands adapters/opencode/templates)" ] \
    || fail "derived files are still tracked by git"
[ ! -e "$PKG/bin/draftsman" ] \
    || fail "the authored package still contains bin/draftsman"
[ ! -e "$PKG/bin" ] \
    || fail "the authored package must not contain bin/"
[ -z "$(git -C "$REPO" ls-files -- adapters/opencode/bin/draftsman)" ] \
    || fail "a core binary is still tracked at adapters/opencode/bin/draftsman"

command -v file > /dev/null 2>&1 \
    || fail "file(1) is required for the repository binary check"
elfs=$(git -C "$REPO" ls-files -z | xargs -0 -r file -- | grep -E ': +ELF' || true)
[ -z "$elfs" ] || fail "tracked ELF binary in the repository: $elfs"

git -C "$REPO" check-ignore -q adapters/opencode/dist/package.json \
    || fail "adapters/opencode/dist/ is not gitignored"
[ -z "$(git -C "$REPO" status --porcelain -- adapters/opencode/dist)" ] \
    || fail "adapters/opencode/dist/ is not clean under git"

[ -z "$(find "$DIST" -type l)" ] || fail "dist/ contains a symbolic link"

printf 'package tests: all checks passed\n'
exit 0
