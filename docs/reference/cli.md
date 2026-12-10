# Draftsman CLI Reference

The `draftsman` executable is the command-line interface of the deterministic
core. It is a standalone native binary; every invocation is a single
synchronous process.

## Commands

The public command surface is exactly two commands:

| Command | Responsibility | Side effects |
|---|---|---|
| `validate` | Validate glossary structure and integrity. | Read-only. |
| `version` | Report the product version and the Unicode normalisation version. | Read-only; does not require a project root. |

The hidden `init` subcommand writes the canonical files and the manifest. It is
not part of the public surface and is invoked only by the seeding workflow.

### Arguments

| Argument | Applies to | Meaning |
|---|---|---|
| `--project-root <path>` | `validate`, `init` | Required. The project root must already exist; it is resolved against the current working directory when relative, then canonicalised including symbolic-link resolution. The directory is never created implicitly and parent directories are never searched. Spaces and non-ASCII characters are supported. |
| `--glossary-file <path>` | `init` | Required. The staged candidate glossary, inside the project root. |
| `--governance-file <path>` | `init` | Required. The staged governance content, inside the project root. |

There is no `--verbose` or `--quiet` option, and no shell completion. There
is no runtime version negotiation and no schema or contract counter: each
integration bundles the core it supports.

### Manifest

`init` writes exactly one section:

```json
{
  "initialised": {
    "state": true
  }
}
```

A manifest is valid when it is a JSON object containing an `initialised`
object whose `state` is `true`. Every other field, of any JSON shape, is
unknown data: not required, not type-checked, not interpreted, and never
rewritten. A manifest written by an earlier version may still carry legacy
version fields (`schema_version`, `generator_version`,
`initialised.glossary_schema_version`) and an `artefacts` value; all of it is
tolerated, and there is no migration path or version upgrade step. No command
writes the manifest except `init`, and `init` refuses to run when one already
exists.

## Output

Every invocation produces exactly one output format: a single compact JSON
envelope object on **stdout**, terminated by one newline. The envelope carries
the operation status, the project root where applicable, the findings and, for
`version`, the product and Unicode normalisation versions. Success and failure
use the same envelope; the exit code carries the category.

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
