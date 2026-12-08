
## Platform Integration Facts

This document ships inside the Draftsman OpenCode plugin. The facts below are the OpenCode integration's platform mechanics; where the instructions above defer to "the integration", these facts are the answer.

### Identity and Delivery

- This is the OpenCode integration of Draftsman, delivered as the plugin `@draftsman/opencode` (plugin id `draftsman`).
- Its skills and commands are registered by the plugin itself from files inside the installed package; they are not copied into your project's `.opencode/` directory. Their definitions use the standard `<id>/SKILL.md` and command-file shapes, but they live in the package, and installing or updating the plugin never writes project files.
- Installing or updating this plugin creates no project artefacts: no `.draftsman/`, no rule file, no staging entries, no configuration changes. Project artefacts exist only after the agent-executed workflows below run with your explicit approval.

### Executable and Helper Paths

Everything the integration runs lives inside the installed plugin package, relative to its package root:

- Core executable: `<package root>/bin/draftsman`
- Transport helper: `<package root>/bin/draftsman-transport.sh`
- Packaged templates: `<package root>/templates/` — `governance.md`, `glossary.md`.

Resolve the package root through whichever anchor is available:

1. When a Draftsman skill is loaded, its base directory is `<package root>/skills/<skill id>/`, so the executable is `<skill base directory>/../../bin/draftsman` and the helper is `<skill base directory>/../../bin/draftsman-transport.sh`.
2. Prompts submitted by the `/seed`, `/seed-auto` and `/seed-pedantic` commands begin with a line naming the resolved package root: `Draftsman integration package root: <absolute path>`. Use that path as `<package root>`.
3. Otherwise, locate the installed `@draftsman/opencode` package (see the package README for how). If no anchor resolves the executable, the skills remain usable, every operation that needs the core fails clearly, and nothing is simulated.

### Project Root and Core Invocation Contract

- The project root is the directory of the project you are working in. Pass it explicitly on every core invocation as `--project-root <root>`. Never infer it and never search parent directories.
- Request JSON output with `--json` on every invocation. The JSON envelope is the only output you consume; never parse terminal prose. A missing or non-JSON result is an operational failure — report it, never simulate a result.
- Pass `--contract-range <min>..<max>` on every invocation, with the range taken from the package's `metadata/compatibility.json` (`supported_core_contract_range`; the packaged core declares `1..1`). If the core rejects the range, report the incompatibility honestly.
- Status: `<package root>/bin/draftsman --json status --project-root <root> --contract-range <min>..<max>`
- Validate: `<package root>/bin/draftsman --json validate --project-root <root> --contract-range <min>..<max>`
- Generate: `<package root>/bin/draftsman --json generate --project-root <root> --contract-range <min>..<max>`
- Verify the staged pre-edit copy (positional staged path; relative paths resolve against the project root): `<package root>/bin/draftsman --json verify <staged-copy> --project-root <root> --contract-range <min>..<max>`
- Version: `<package root>/bin/draftsman --json version --contract-range <min>..<max>`
- On a host that cannot execute the bundled binary, report the incompatibility honestly; the skills remain usable and every operation that needs the core fails clearly.
- There is no second implementation of core logic anywhere in this integration, and no project-specific semantic reasoning belongs in its invocation steps.

### Initialisation Handoff

- Usage: `<package root>/bin/draftsman-transport.sh <glossary-file> <governance-file>` — exactly two arguments, candidate glossary first, governance content second.
- The helper performs the length-prefixed framing (decimal byte count, newline, exact bytes, per stream). Never hand-build byte-count streams.
- Stage both files under `.draftsman-staging/agent/` with `transport` sidecars; never under `.draftsman/`. The helper refuses any input path containing a `.draftsman` path component; `.draftsman-staging/` is the required location and is accepted.
- Initialisation runs through the helper, never a public command:
  `<package root>/bin/draftsman-transport.sh <staged-glossary> <staged-governance> | <package root>/bin/draftsman --json init --project-root <root> --contract-range <min>..<max>`
  - Add `--override` only after the orphan-state choice or a recovery approval has been given.
  - Add `--retain-governance` only when the approved disposition was retention of the pre-existing governance file (its staged bytes are then stream 2). Never pass either flag otherwise.
- If the helper fails before producing output, the core reports a malformed frame: consume and report the envelope honestly. Nothing was written.

### Project Rule File and Governance Delivery

- Conventional path: `.opencode/rules/draftsman.md`, created from the package's `templates/rule-file.md` during initialisation, before the core's initialisation operation runs. If the operation fails after the rule file was created, remove it and name the outcome.
- Overwrite at seed: seeding always writes the rule file at the conventional path `.opencode/rules/draftsman.md`, overwriting whatever occupies the path. The seeding proposal names any existing occupant and states that approving the seed will overwrite it; nothing is written before final approval. There is no own-prior-artefact check and no fallback filename. The single hard stop: an occupant that is a directory or a symlink, or `.opencode/rules/` that cannot be created as a real directory — the flow stops and reports; a non-regular entry cannot be overwritten by writing a file.
- Marker: the rule file carries the fixed bare generated-by disclaimer — an HTML comment stating that the file is generated by Draftsman and may be overwritten when the project is re-seeded or when the user asks for it to be regenerated. There is no marker grammar, no fields and no revision to compare.
- Governance delivery: the project loads the rule file through the `instructions` array in the project's `opencode.json` (or `.opencode/opencode.json(c)`). Propose it as a one-entry configuration diff — adding the rule file's project-root-relative path to the existing `instructions` array, or creating a minimal `opencode.json` when none exists — and apply it only after the user approves it, as part of the same coordinated initialisation. If an existing JSONC configuration cannot be edited safely, stop and ask.
- Repair: when the rule file or its `instructions` entry is missing, propose re-creating it with explicit user approval from the packaged template.
- `AGENTS.md` is never modified by Draftsman: it is the user's file, and no step of any workflow reads it as a delivery channel or edits it during seeding, removal or repair.

### Integration Surface

- Commands: `/seed` (guided seeding), `/seed-auto` (autonomous seeding), `/seed-pedantic` (entry-by-entry approval). Prompts they submit carry the package-root line described above.
- Skills: the six Draftsman default skills — concise-communication, structured-communication, accessible-communication, technical-documentation, user-facing-prose, commit-and-review-writing.
- Packaged templates: `templates/governance.md` and `templates/glossary.md` are staged as the candidate initialisation content; installation never copies them into a project.
