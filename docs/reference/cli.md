# Draftsman CLI Reference

The `draftsman` executable is the command-line interface of the deterministic
core. It is a standalone native binary; every invocation is a single
synchronous process.

## Commands

The public command surface is exactly four commands:

| Command | Responsibility | Side effects |
|---|---|---|
| `validate` | Validate glossary structure and integrity. | Read-only. |
| `generate` | Validate the glossary and refresh the manifest's generation record. | Writes only the manifest. |
| `status` | Report initialisation, compatibility and preserved-artefact health. | Strictly read-only. |
| `version` | Report core version and compatibility information. | Read-only; does not require a project root. |

### Arguments

| Argument | Applies to | Meaning |
|---|---|---|
| `--project-root <path>` | `validate`, `generate`, `status` | Required. The project root must already exist; it is resolved against the current working directory when relative, then canonicalised including symbolic-link resolution. The directory is never created implicitly and parent directories are never searched. Spaces and non-ASCII characters are supported. |
| `--json` | All commands (accepted before or after the command name) | Request the JSON contract envelope instead of human-readable output. |

There is no `--verbose` or `--quiet` option, and no shell completion. There
is no contract-range argument and no runtime compatibility negotiation:
compatibility is guaranteed by release lockstep (each integration bundles the
core it supports). The `compatibility` object in JSON output keeps its shape,
with `compatible` always `true`; `version` reports it without any verdict line.

### Generate Behaviour

`generate` validates the glossary before writing anything: an invalid or
missing glossary exits `validation_failure` and the manifest is untouched.
It produces no artefacts and writes no file other than the manifest. On
success it refreshes the manifest's generation record (`glossary_hash` and
`generator_version`), reports `artefacts: []` and `generation:
{generator_version}`, and renders the fixed line
`generation: no artefacts are generated in this version; the manifest
generation record was refreshed` in human output. Generation is idempotent:
identical inputs produce identical manifest bytes, and a run that would
change nothing rewrites nothing.

A manifest written by an earlier version may carry artefact records. They are
preserved verbatim as unknown kinds and are inert: `generate` never creates,
rewrites or removes the files they name. `status` is the observation surface
for their cheap health; removed validator configuration is no longer created,
inspected or updated.

## Output Modes

- **Human-readable (default):** concise output for direct use. Machine state
  and action vocabulary is rendered in plain words, for example `non-regular`
  as "not a regular file (a directory or symbolic link)".
- **JSON (`--json`):** one JSON object per invocation, the contract envelope
  defined by the Draftsman architecture (operation status, findings,
  preserved-artefact health, compatibility). Machine consumers must use this mode and must not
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
