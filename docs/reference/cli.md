# Draftsman CLI reference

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
| `--contract-range <min>..<max>` | `validate`, `generate`, `status`; also accepted by `version` | The inclusive closed range of core contract versions the caller supports, given as `min..max` or a single integer (which means `n..n`). The core validates its own contract version against this range whenever the argument is present; `version` reports the verdict instead of failing on it. |
| `--json` | All commands (accepted before or after the command name) | Request the JSON contract envelope instead of human-readable output. |

There is no `--verbose` or `--quiet` option, and no shell completion.

## Output modes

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

## Exit codes

Every invocation exits with one of four stable numeric values, by category:

| Category | Code |
|---|---|
| `success` | 0 |
| `invocation_failure` | 2 |
| `validation_failure` | 3 |
| `operational_failure` | 4 |

`invocation_failure` covers invalid invocations, arguments and compatibility
failures. `validation_failure` covers invalid input data.
`operational_failure` covers filesystem and internal failures. In JSON mode
the envelope reports the same category in its `exit_category` field.
