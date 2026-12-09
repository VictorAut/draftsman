# Draftsman CLI Reference

The `draftsman` executable is the command-line interface of the deterministic
core. It is a standalone native binary; every invocation is a single
synchronous process.

## Commands

The public command surface is exactly four commands:

| Command | Responsibility |
|---|---|
| `validate` | Validate glossary structure and integrity. Read-only. |
| `generate` | Validate the glossary, then regenerate stale artefacts. |
| `status` | Report initialisation, compatibility and artefact state. Strictly read-only. |
| `version` | Report core version and compatibility information. Does not require a project root. |

### Arguments

| Argument | Applies to | Meaning |
|---|---|---|
| `--project-root <path>` | `validate`, `generate`, `status` | Required. The project root must already exist; it is resolved against the current working directory when relative, then canonicalised including symbolic-link resolution. The directory is never created implicitly and parent directories are never searched. Spaces and non-ASCII characters are supported. |
| `--json` | All commands (accepted before or after the command name) | Request the JSON contract envelope instead of human-readable output. |
| `--vale-styles-path <dir>` | `generate` only | The Vale style directory target. It may be absolute or project-root-relative; relative paths resolve against the canonical project root. Passing it puts Vale artefacts in scope for the run: with no recorded Vale state this is the creation run (the `Draftsman` style directory is created even when the glossary produces zero rules, and `vale.styles_path` is recorded); with a recorded state it either equals the record after normalisation (treated as ordinary regeneration) or differs (changed-path reconciliation: the new directory is recorded and the old-directory artefacts flow through that flow's own removal rules (hash-matching files removed with their records dropped, modified files retained and reported)). The directory must resolve within the project root and must not resolve into `.draftsman-staging/` or `.draftsman/`, and must not be the project root itself; a violation exits `invocation_failure`. |
| `--vale-discontinue` | `generate` only | Discontinue the recorded Vale state: each recorded Vale artefact whose content still matches its recorded hash is removed and its record dropped; modified artefacts are preserved and conflict-reported; the `vale` section is omitted from the manifest only when every recorded artefact was removed. With no recorded Vale state the parameter is a no-op reported informationally and the manifest is untouched. Cannot be combined with `--vale-styles-path` (an `invocation_failure`). |

There is no `--verbose` or `--quiet` option, and no shell completion. There
is no contract-range argument and no runtime compatibility negotiation:
compatibility is guaranteed by release lockstep (each integration bundles the
core it supports). The `compatibility` object in JSON output keeps its shape,
with `compatible` always `true`; `version` reports it without any verdict line.

### Generate Behaviour

`generate` validates the glossary before writing anything: an invalid or
missing glossary exits `validation_failure` and no existing artefact is
touched. Generation is idempotent — identical inputs produce identical
artefact bytes, and a run that would change nothing rewrites nothing, not
even the manifest. Modified generated artefacts are never overwritten or
removed: a file whose content differs from the recorded hash is a conflict,
even when the content now byte-equals what generation would produce, and the
documented resolution is to delete it and regenerate. Generation never removes
a file on its own. An artefact the current glossary no longer produces is left
in place, its record kept, and reported informationally: its entry carries
`action: none` with the cheap state, and a `manifest`-domain informational
finding names it. Removing it is an approved agent-led step, not a core
behaviour. A file already occupying
a path the manifest does not record blocks that artefact with an ownership
warning; it is never adopted by comparing content. With no Vale style
directory recorded and none passed, Vale artefacts are out of scope for the
run and an informational note is reported; the generation record (glossary
hash and generator version) is still refreshed.

## Output Modes

- **Human-readable (default):** concise output for direct use. Machine state
  and action vocabulary is rendered in plain words, for example `non-regular`
  as "not a regular file (a directory or symbolic link)".
- **JSON (`--json`):** one JSON object per invocation, the contract envelope
  defined by the Draftsman architecture (operation status, findings, artefact
  changes, compatibility). Machine consumers must use this mode and must not
  parse terminal prose.

Stream discipline:

- JSON output always goes to **stdout**, including envelopes that report a
  failure.
- Human-readable output goes to **stdout** when the operation succeeded and
  to **stderr** when it failed.
- Parse-level failures (an unknown command or flag, a missing or malformed
  argument value) are not command executions: they print an error message on
  **stderr** and produce no JSON output.

## Exit Codes

Every invocation exits with one of four stable numeric values, by category:

| Category | Code |
|---|---|
| `success` | 0 |
| `invocation_failure` | 2 |
| `validation_failure` | 3 |
| `operational_failure` | 4 |

`invocation_failure` covers invalid invocations and arguments.
`validation_failure` covers invalid input data.
`operational_failure` covers filesystem and internal failures. In JSON mode
the envelope reports the same category in its `exit_category` field.
