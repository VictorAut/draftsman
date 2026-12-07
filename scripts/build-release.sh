#!/bin/sh
# Build, verify and stage the Draftsman core release artifact
# (architecture §14.3, §20.1).
#
# Verifies that the release binary is fully static (no dynamic linker, no
# shared libc), smoke-runs `draftsman version --json`, then stages the
# artifact and its provenance record under dist/. Fails loudly (non-zero
# exit) on any step failure; nothing is staged unless every check passes.
set -eu

cd "$(dirname "$0")/.."
TARGET=x86_64-unknown-linux-musl
ART=dist/draftsman-linux-x86_64
BIN="target/$TARGET/release/draftsman"

# 1. Build (cwd core/ so core/.cargo/config.toml — vendored sources and the
#    musl rustflags — is honoured).
(cd core && mise exec -- cargo build --release --target "$TARGET")

# 2. Full-static evidence: the release fails if the binary is not static.
#    `file` must report a statically linked ELF; `ldd` must not report any
#    dynamic linking. Message spelling varies between toolchain versions
#    ("statically linked" / "static-pie linked" / "not a dynamic
#    executable"); all accepted forms mean "no dynamic linking".
file "$BIN" | grep -Eq 'statically linked|static-pie linked' || {
    echo "build-release: $BIN is not statically linked (file)" >&2
    exit 1
}
ldd "$BIN" 2>&1 | grep -Eq 'not a dynamic executable|statically linked' || {
    echo "build-release: $BIN is dynamically linked (ldd)" >&2
    exit 1
}

# 3. Smoke: the release binary runs and reports its version envelope.
"$BIN" version --json > /dev/null

# 4. Stage the artifact and record provenance. The version envelope is
#    appended verbatim and unparsed. Every provenance value is captured in
#    a standalone assignment so that `set -e` aborts on any failure before
#    anything is staged (a failure inside `$(...)` used directly as a
#    printf argument would not abort).
mkdir -p dist
cp "$BIN" "$ART"
chmod +x "$ART"
tree=$(git status --porcelain)
if [ -z "$tree" ]; then tree=clean; else tree=dirty; fi
commit=$(git rev-parse HEAD)
toolchain=$(mise exec -- rustc --version)
built_at_utc=$(date -u +%Y-%m-%dT%H:%M:%SZ)
sha=$(sha256sum "$ART" | cut -d' ' -f1)
{
    printf 'artifact: %s\n' "$ART"
    printf 'target: %s\n' "$TARGET"
    printf 'commit: %s\n' "$commit"
    printf 'tree_state: %s\n' "$tree"
    printf 'toolchain: %s\n' "$toolchain"
    printf 'built_at_utc: %s\n' "$built_at_utc"
    printf 'sha256: %s\n' "$sha"
    printf 'version_envelope:\n'
    "$ART" version --json
} > dist/provenance.txt
printf 'staged %s\n' "$ART"
