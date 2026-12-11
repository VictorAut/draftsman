# Draftsman Build and Release Reference

Maintainer reference: how the core is built, verified and released.

## Target

Linux x86-64 (`x86_64-unknown-linux-musl`), fully statically linked against
musl, with `crt-static` pinned in `core/.cargo/config.toml`. Every release
build verifies the linkage mechanically: `file` must report a statically
linked ELF and `ldd` no dynamic linking; a build failing either check is not
staged.

## Building

The toolchain is mise-managed against the committed `mise.toml`.
Dependencies come from crates.io — no vendored copy, so a fresh build needs
network access or a warm Cargo cache, pinned by the committed `Cargo.lock`.

```sh
mise exec -- sh -c 'cd core && cargo build --release --target x86_64-unknown-linux-musl'
```

The release build runs from `core/` so that config applies.

Day-to-day builds and tests need no extra setup:

```sh
mise exec -- sh -c 'cd core && cargo build'
mise exec -- sh -c 'cd core && cargo test'
```

## Staging

`scripts/build-release.sh` builds the release, verifies static linkage,
smoke-runs `draftsman version`, and stages `dist/draftsman-linux-x86_64`
(gitignored). Integrations bundle this artifact. It publishes nothing.

## Release

A release is one action: push a tag `v<major>.<minor>.<patch>` — no
pre-release or build metadata suffix. Everything else is
`.github/workflows/release.yml`; no branch push and no pull request
publishes anything.

Before tagging, bump both hand-maintained versions — they are not
synchronised:

- `core/Cargo.toml` — the `[package]` version;
- `adapters/opencode/package.json` — the top-level `version`.

The workflow's tag-validation step refuses the run when either disagrees
with the tag.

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

To rehearse the non-publishing stages by hand, from the repository root:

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
without it). The workflow maps it to `NODE_AUTH_TOKEN`. Without the secret
the run fails at publish and nothing is published. The npm scope and the
token's permissions are user prerequisites.

### What a release publishes

| Artefact | Destination |
| --- | --- |
| npm package | `@draftsman/opencode@<version>`, public registry |
| Claude Code plugin | branch `claude-code-dist`, plugin tree at the branch root |

Both come from the same tagged commit. `claude-code-dist` is reserved for a
future marketplace manifest; it is not an installation route.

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
the package on a consumer machine. Install it from npm.

## The Core as a Build Input

No repository path carries a committed executable. Both integrations take
the built core as `--core-bin <path>` — a readable regular file, mandatory.
OpenCode copies it to `dist/bin/draftsman`; Claude Code to
`target/claude-code-plugin/core/draftsman`.
