# Draftsman build and release reference

How the Draftsman core is built for release, what the release artifact is,
and the packaging metadata integrations consume. The core is a standalone
native binary: a release build has no runtime dependency on Rust, Python or
any other language runtime (architecture §14.3, §20.1).

## Supported target

The release artifact targets **Linux x86-64** (`x86_64-unknown-linux-musl`).
It is a fully static ELF executable.

On any other platform — a different operating system or a different
processor architecture — the executable cannot run: the operating system
refuses to execute it. For that reason no incompatible executable is ever
distributed. Each integration ships only the Linux x86-64 binary; on hosts
where it does not apply, the core is simply absent from the installation and
the integration reports the core as unavailable rather than attempting to
run an incompatible binary (architecture §14.3, §16.2). The core performs no
runtime operating-system or architecture detection: on every system where it
exists, the target is already correct, so such detection would be dead code.

## Linking strategy and ABI baseline

The release build links **fully statically against musl libc**. The target
is `x86_64-unknown-linux-musl` with the `crt-static` target feature pinned
in `core/.cargo/config.toml`, so the linkage does not drift with Rust
toolchain defaults.

Rationale (architecture §14.3, §20.1): a fully static binary has no minimum
glibc or musl ABI floor at all. It runs on any Linux x86-64 kernel that can
execute an ELF binary, which makes it trivially portable across
distributions — exactly what independently distributed integration packages
need. A glibc baseline would trade that portability for marginally smaller
binaries and native DNS behaviour the core does not use.

The strategy is verified mechanically on every release build:

- `file` on the binary reports a statically linked ELF, e.g.
  `ELF 64-bit LSB pie executable, x86-64, ..., static-pie linked, stripped`.
- `ldd` reports no dynamic linking (`statically linked`, or on older
  toolchains `not a dynamic executable`).

A release build that fails either check is not shipped: the release script
fails before staging.

## Building

The build runs through the mise-managed toolchain against the committed
`mise.toml`; no global tool installation is involved. From the repository
root:

```sh
mise exec -- sh -c 'cd core && cargo build --release --target x86_64-unknown-linux-musl'
```

The command runs from `core/` so that `core/.cargo/config.toml` applies; it
pins the musl target's static linkage. The dependency tree is vendored
(architecture §20.1), so builds are hermetic — the same command with
`--offline` succeeds without registry access. The canonical output path is
`target/x86_64-unknown-linux-musl/release/draftsman`.

## Release procedure

`scripts/build-release.sh` performs the full release run: build, mechanical
static-linking checks, a smoke run of `draftsman version --json`, and
staging:

```sh
sh scripts/build-release.sh
```

It stages two files under `dist/` (gitignored; reproducible at any time):

- `dist/draftsman-linux-x86_64` — the release executable, under a fixed
  unversioned name. The version lives in the binary and the provenance
  record, not the file name. Integrations bundle this artifact (architecture
  §14.1, §20.2).
- `dist/provenance.txt` — the build provenance record (below).

## Provenance

`dist/provenance.txt` is a plain-text record with key/value header lines and
the version envelope:

- `artifact` — the staged artifact path;
- `target` — the build target triple;
- `commit` — the git commit the tree was built from;
- `tree_state` — `clean` or `dirty`;
- `toolchain` — the `rustc --version` output of the build toolchain;
- `built_at_utc` — the build timestamp;
- `sha256` — the SHA-256 hash of the staged artifact;
- `version_envelope` — the verbatim `draftsman version --json` output of the
  staged binary, appended unmodified.

The version the binary reports is the crate version in `core/Cargo.toml` of
the working tree it was built from (the `version` command has no
build-time version injection). The provenance record pins that build to a
commit and a toolchain, which is what makes a distributed artifact
attributable.

## Packaging compatibility metadata

`packaged/compatibility.json` declares what a packaged release supports:

```json
{
  "supported_core_contract_range": { "min": 1, "max": 1 },
  "packaged_core_target": "x86_64-unknown-linux-musl"
}
```

- `supported_core_contract_range` is the range of core contract versions the
  packaged core supports. Each integration declares this range and passes it
  to the core as `--contract-range`; the core validates its own contract
  version against it (architecture §14.2). Additive core changes never bump
  the contract version (§15.1), so the range stays correct across additive
  releases; a breaking change updates the file in the same release that
  ships the new core.
- `packaged_core_target` names the platform of the bundled executable — the
  statement of the platform constraint described above.

The file is JSON so that packaging tooling can read it without extra
parser dependencies. It evolves additively: unknown fields are ignored, and
integrations may add their own fields on copy. A test in the core suite
guards the file against drifting out of sync with the core's contract
version and target.

## Distribution and updates

There is no central installer and no update framework (architecture §14.4).
Each integration distributes the bundled core through its host platform's
native distribution mechanisms. Because the executable is bundled inside the
integration package, the core is updated only when the integration that
carries it is updated (architecture §14.2).
