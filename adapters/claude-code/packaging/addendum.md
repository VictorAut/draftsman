## Platform integration facts

This document ships inside the Draftsman Claude Code plugin. The facts below are the Claude Code integration's platform mechanics; where the instructions above defer to "the integration", these facts are the answer.

### Identity and paths

- This is the Claude Code integration of Draftsman.
- Core executable: `${CLAUDE_PLUGIN_ROOT}/core/draftsman`
- Transport helper: `${CLAUDE_PLUGIN_ROOT}/scripts/draftsman-transport.sh`
- Packaged templates: `${CLAUDE_PLUGIN_ROOT}/templates/` — `governance.md`, `glossary.md`, `rule-file.md`.

### Project root

The project root is the opened project directory, `${CLAUDE_PROJECT_DIR}`. Pass it explicitly on every core invocation as `--project-root ${CLAUDE_PROJECT_DIR}`. Never infer it and never search parent directories.

### Core invocation contract

- Request JSON output with `--json` on every invocation. The JSON envelope is the only output you consume; never parse terminal prose. A missing or non-JSON result is an operational failure — report it, never simulate a result.
- Pass `--contract-range __CONTRACT_RANGE__` on every invocation. If the core rejects the range, report the incompatibility honestly.
- Status: `${CLAUDE_PLUGIN_ROOT}/core/draftsman --json status --project-root ${CLAUDE_PROJECT_DIR} --contract-range __CONTRACT_RANGE__`
- Verify (positional staged copy; relative paths resolve against the project root): `${CLAUDE_PLUGIN_ROOT}/core/draftsman --json verify <staged-copy> --project-root ${CLAUDE_PROJECT_DIR} --contract-range __CONTRACT_RANGE__`
- Initialisation (through the transport helper, never a public command):
  `${CLAUDE_PLUGIN_ROOT}/scripts/draftsman-transport.sh <staged-glossary> <staged-governance> | ${CLAUDE_PLUGIN_ROOT}/core/draftsman --json init --project-root ${CLAUDE_PROJECT_DIR} --contract-range __CONTRACT_RANGE__`
  - Add `--override` only after the orphan-state choice or a recovery approval has been given.
  - Add `--retain-governance` only when the approved disposition was retention of the pre-existing governance file (its staged bytes are then stream 2). Never pass either flag otherwise.
- There is no second implementation of core logic anywhere in this integration, and no project-specific semantic reasoning belongs in its invocation steps.

### Transport helper contract

- Usage: `${CLAUDE_PLUGIN_ROOT}/scripts/draftsman-transport.sh <glossary-file> <governance-file>` — exactly two arguments, candidate glossary first, governance content second.
- The helper performs the length-prefixed framing (decimal byte count, newline, exact bytes, per stream). Never hand-build byte-count streams.
- Stage both files under `.draftsman-staging/agent/` with `transport` sidecars; never under `.draftsman/`. The helper refuses any input path containing a `.draftsman` path component; `.draftsman-staging/` is the required location and is accepted.
- If the helper fails before producing output, the core reports a malformed frame: consume and report the envelope honestly. Nothing was written.

### Project rule file

- Conventional path: `.claude/rules/draftsman.md`, created from `${CLAUDE_PLUGIN_ROOT}/templates/rule-file.md` during initialisation, before the core's initialisation operation runs. If the operation fails after the rule file was created, remove it and name the outcome.
- Collision handling: if a candidate path is occupied by a file that is not the adapter's own prior artefact, never overwrite it. Use the first free name in the sequence `draftsman.md`, `draftsman-2.md`, `draftsman-3.md`, … `draftsman-99.md` (any existing entry, including a directory or symlink, occupies the name). If every candidate is occupied, or `.claude/rules/` cannot be created as a real directory, stop and ask the user. The chosen path is named in the proposal and recorded in the created file's marker.
- Own prior artefact: at initialisation time, a file at the candidate path bearing a parseable Draftsman marker whose recorded `path` equals the file's actual project-root-relative location is the integration's own prior artefact. Leave it in place; never rewrite or overwrite it during initialisation. Only the session-entry update rewrite flow changes it.
- Marker: the rule file's initial content is an HTML-comment block beginning with the fixed token `<!-- draftsman:rule-file`, one `key: value` field per line (the value is the rest of the line, trimmed), terminated by a line whose trimmed content is exactly `-->`. Known fields: `template-revision` (decimal digits only) and `path` (non-empty, project-root-relative, not starting with `/`). The marker block spans from the opening token line to the first `-->` line; no terminator means unparseable. A line that is not `key: value` (key: lowercase letters and hyphens, beginning with a lowercase letter), or a duplicate known key, makes the marker unparseable; duplicate unknown keys are preserved as ordinary unknown fields.
- A file bearing the token whose marker cannot be parsed, or whose recorded path does not match its actual location, is a user file: never rewrite or remove it without explicit approval.
- Unknown fields are preserved verbatim, in place, on any rewrite; known fields are regenerated with the file's actual location and the installed revision.
- Installed rule-file template revision: **1** (equal to the packaged template's marker and the manifest metadata). Use `${CLAUDE_PLUGIN_ROOT}/templates/rule-file.md` both for re-creation of a missing rule file (an agent-proposed repair requiring explicit user approval) and as the base of the update rewrite.

### No automatic initialisation

Installing or updating this plugin creates no project artefacts: no `.draftsman/`, no rule file, no staging entries. Project artefacts exist only after the agent-executed workflows above run with explicit user approval.
