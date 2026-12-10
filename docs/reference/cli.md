# Draftsman CLI Reference

The `draftsman` executable is the command-line interface of the deterministic
core. It is a standalone native binary; every invocation is a single
synchronous process.

## Commands

The public command surface is exactly four commands:

| Command | Responsibility | Side effects |
|---|---|---|
| `validate` | Validate glossary structure and integrity. | Read-only. |
| `generate` | Validate the glossary and refresh the manifest's recorded glossary hash. | Writes only the manifest. |
| `status` | Report initialisation and compatibility. | Strictly read-only. |
| `version` | Report core version and compatibility information. | Read-only; does not require a project root. |

### Arguments

| Argument | Applies to | Meaning |
|---|---|---|
| `--project-root <path>` | `validate`, `generate`, `status` | Required. The project root must already exist; it is resolved against the current working directory when relative, then canonicalised including symbolic-link resolution. The directory is never created implicitly and parent directories are never searched. Spaces and non-ASCII characters are supported. |

There is no `--verbose` or `--quiet` option, and no shell completion. There
is no runtime compatibility negotiation and no schema or contract counter:
compatibility is guaranteed by release lockstep (each integration bundles the
core it supports). The `compatibility` object in the envelope reports the core
version, the Unicode normalisation version and `compatible`, which is always
`true`.

### Generate Behaviour

`generate` validates the glossary before writing anything: an invalid or
missing glossary exits `validation_failure` and the manifest is untouched.
It writes no file other than the manifest. On success it refreshes the
manifest's recorded `glossary_hash`. Generation is idempotent: identical inputs
produce identical manifest bytes, and a run that would change nothing rewrites
nothing.

The manifest is written with exactly two fields: `glossary_hash` and
`initialised`. A manifest written by an earlier version may still carry legacy
version fields (`schema_version`, `generator_version`,
`initialised.glossary_schema_version`) and an `artefacts` value. All of it is
unknown data: preserved exactly as written (values, record order and any extra
fields) and never interpreted. `generate` never reads, creates, changes or
removes the files such records name, and `status` reports nothing from them.
There is no migration path and no version upgrade step: a manifest carrying
legacy fields is simply valid.

## Output

Every invocation produces exactly one output format: a single compact JSON
envelope object on **stdout**, terminated by one newline. The envelope carries
the operation status, the project root where applicable, the findings and the
compatibility object where applicable. Success and failure use the same
envelope; the exit code carries the category.

Stream discipline:

- The envelope always goes to **stdout**, including envelopes that report a
  failure. **stderr** stays empty for a command execution.
- Parse-level failures (an unknown command or flag, a missing or malformed
  argument value) are not command executions: they print clap's error on
  **stderr**, produce no envelope and leave stdout empty.
- `--help` and `--version` print their rendered text on **stdout** and exit 0.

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
`operational_failure` covers filesystem and internal failures. The envelope
reports the same category in its `exit_category` field.
