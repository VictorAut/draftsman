# Draftsman Build and Release Reference

Maintainer reference: how the core is built, verified and released.

## Target

Linux x86-64 (`x86_64-unknown-linux-musl`), fully statically linked against
musl (`crt-static` pinned in `core/.cargo/config.toml`, so linkage does not
drift with toolchain defaults). A static binary has no glibc or musl ABI
floor and runs on any Linux x86-64 kernel that can execute an ELF binary —
exactly what independently distributed packages need. Every release build
verifies the linkage mechanically: `file` reports a statically linked ELF and
`ldd` reports no dynamic linking; a build failing either check is not staged.

## Building

The toolchain is mise-managed against the committed `mise.toml`; no global
installation. Dependencies come from crates.io — no vendored copy, so a fresh
build needs network access or a warm Cargo cache, pinned exactly by the
committed `Cargo.lock`.

```sh
mise exec -- sh -c 'cd core && cargo build --release --target x86_64-unknown-linux-musl'
```

The build runs from `core/` so the static-linkage config applies. Canonical
artifact: `target/x86_64-unknown-linux-musl/release/draftsman`.

Day-to-day builds and tests need no extra setup:

```sh
mise exec -- sh -c 'cd core && cargo build'
mise exec -- sh -c 'cd core && cargo test'
```

## Staging

`scripts/build-release.sh` builds the release, verifies static linkage,
smoke-runs `draftsman version`, and stages one gitignored file:

- `dist/draftsman-linux-x86_64` — the release executable, under a fixed
  unversioned name (the version lives in the binary). Integrations bundle it.

It publishes nothing.

## Release

One action: push a tag `v<major>.<minor>.<patch>` — no pre-release or build
metadata suffix, and it must point at a commit containing the workflow file
(in practice the current default-branch tip). Everything else is
`.github/workflows/release.yml`; no branch push and no pull request publishes
anything.

Before tagging, bump both hand-maintained versions — they are not
synchronised:

- `core/Cargo.toml` — the `[package]` version;
- `adapters/opencode/package.json` — the top-level `version`.

The workflow's tag-validation step refuses the run when either disagrees with
the tag.

```sh
git tag -a v0.2.0 -m "Draftsman 0.2.0"
git push origin v0.2.0
```

### Workflow stages

| Stage | Steps |
| --- | --- |
| Build | Checkout at the tag and the mise toolchain; `build-release.sh` stages the core |
| Verify | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; the Claude Code build plus `test_package.sh`; the OpenCode package suite with `DRAFTSMAN_BIN` pinned |
| Publish | Assemble and pack `adapters/opencode/dist/`, publish `@draftsman/opencode@<version>` to npm |
| Distribute | Assemble the Claude Code plugin with the tag version, force-push to `claude-code-dist` |

A failed verification stops the run before publishing. Publishing runs the
package's `prepublishOnly` guard, which re-checks the assembled tree against
a fresh assembly built from the bundled core.

There is no local preflight script. To rehearse the non-publishing stages by
hand, from the repository root:

```sh
sh scripts/build-release.sh
( cd core && mise exec -- cargo fmt --check )
( cd core && mise exec -- cargo clippy --all-targets -- -D warnings )
( cd core && mise exec -- cargo test )
sh adapters/claude-code/build.sh --version <version> --core-bin dist/draftsman-linux-x86_64
sh adapters/claude-code/tests/test_package.sh
DRAFTSMAN_BIN="$PWD/dist/draftsman-linux-x86_64" sh adapters/opencode/tests/test_package.sh
DRAFTSMAN_BIN="$PWD/dist/draftsman-linux-x86_64" sh adapters/opencode/tests/test_init.sh
sh adapters/opencode/build.sh --core-bin dist/draftsman-linux-x86_64
( cd adapters/opencode/dist && npm pack )
( cd adapters/opencode/dist && npm publish --dry-run --registry https://registry.npmjs.org/ )
```

The tag/version agreement cannot be rehearsed without creating the tag;
compare the two version numbers by hand before tagging.

### npm credentials

The publish step needs a repository secret `NPM_TOKEN`: a granular or
automation token allowed to publish `@draftsman/opencode` and able to
automate publishing (bypasses two-factor authentication, or an account
without it). The workflow maps it to `NODE_AUTH_TOKEN` and writes it to a
temporary npm configuration outside the repository. Without the secret the
run fails at publish with `NODE_AUTH_TOKEN is empty` and nothing is
published. The npm scope and the token's permissions are user prerequisites.

### What a release publishes

| Artefact | Destination |
| --- | --- |
| npm package | `@draftsman/opencode@<version>`, public registry |
| Claude Code plugin | branch `claude-code-dist`, plugin tree at the branch root |

Both come from the same tagged commit; the run uploads the core, the npm
tarball and the plugin tree as run artefacts. `claude-code-dist` is the
published plugin tree, reserved for a future marketplace manifest — not an
installation route, and no marketplace manifest ships yet.

### Verifying a release

```sh
npm view @draftsman/opencode@<version> version dist.tarball
git fetch origin claude-code-dist
git show origin/claude-code-dist:.claude-plugin/plugin.json
```

The manifest's version must equal the tag's version, and
`<package root>/bin/draftsman version` from the installed package must report
the same core version.

Installing the npm package from a git URL is not supported: nothing assembles
the package on a consumer machine, so the installed tree would lack the
derived skills, commands and templates. Install it from npm.

## The Core as a Build Input

No repository path carries a committed executable. Both integrations take the
built core as `--core-bin <path>` — a readable regular file, mandatory.
OpenCode copies it to `dist/bin/draftsman`; Claude Code to
`target/claude-code-plugin/core/draftsman`.

The OpenCode build's `--check` mode compares a tree against a fresh assembly;
the publish guard runs `sh ../build.sh --check . --core-bin bin/draftsman`
from `dist/`, proving the tree is complete and current. The OpenCode tests
obtain a core from `DRAFTSMAN_BIN`, otherwise from
`dist/draftsman-linux-x86_64`,
`target/x86_64-unknown-linux-musl/release/draftsman` or
`target/release/draftsman`.

The shipped rule-file template is a two-part static composition: a shared
body (generated-by comment, session-entry obligations, platform facts common
to both) and the platform closing (that platform's expressions, paths and
filenames). There is no composer and no token substitution; each build
concatenates the parts and fails if either is missing or empty. The seeding
command also receives a short bootstrap pointing at the packaged template,
because the project rule file does not exist until seeding writes it.

## Distribution and Updates

No central installer and no update framework: each integration distributes
the bundled core through its host platform's native mechanisms, and the core
is updated only when the integration carrying it is updated.
