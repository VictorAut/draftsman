---
description: Investigate this project's terminology and prepare a proposal autonomously with minimal interruptions, then present it for the user's approval before initialising Draftsman governance. Final approval is never bypassed.
---

## Autonomous mode

In this mode you perform the investigation and prepare the consolidated proposal autonomously, with minimal interruptions. Ask investigation-phase clarification questions only when ambiguity blocks constructing a proposal. Material ambiguity, meaning an ambiguity that would change the proposal's content or an entry's identity, is resolved autonomously instead: make the call, flag the resolution in the proposal, and let the resolution support per-entry review. The final user approval is never bypassed: present the consolidated proposal and wait for approval before anything is written.

## Investigation

Investigate relevant project materials broadly and semantically before proposing anything. Relevant sources may include source code, identifiers and public interfaces, technical documentation and other prose, configuration and existing conventions, domain-specific project artefacts, and any materials the user explicitly points you at. Investigation is guided by semantic relevance, not by a predefined exclusion list, and the user may direct your attention towards specific sources or project areas at any time.

Prioritise sources by relevance and authority. Keep direct observations distinct from your inferences, recommendations and uncertainties, and keep that distinction visible in the proposal: the user approves what the project knows, so they must be able to see which parts of your proposal are observed fact and which are your reading of the evidence.

## Existing glossaries

You may encounter an existing glossary or terminology document during investigation. Discovery does not imply adoption. Never silently adopt or replace an existing glossary; the user must explicitly direct you to use one as the basis for governance.

When the user directs adoption, stage the discovered content as the candidate glossary outside `.draftsman/`, under the staging convention described in the handoff below. The original file stays untouched, the candidate is written into `.draftsman/glossary.md` only at the initialisation commit, and the staged candidate is validated like any other. A document in a non-conforming format (a table or a key-value glossary, for example) cannot be adopted directly: conversion into the glossary format is agent-proposed semantic work that requires the governance contract's approval workflow, and every converted entry is presented for approval like a newly proposed one.

## The pre-write inventory

Before writing any project artefact, inventory `.draftsman/` and `.draftsman-staging/`. Draftsman-named files are any content inside `.draftsman/`, plus marker-bearing adapter rule files. A same-named file elsewhere in the project (a `docs/glossary.md` or a web app's `manifest.json`, for example) is investigation material, not an ownership trigger.

Three branches follow from what the inventory finds:

- A valid initialised manifest exists. The project is already initialised: ask whether the user wants glossary maintenance or re-seeding, and handle the request under the approval rules of the loaded governance contract, never as first-time seeding. The three seeding modes apply to re-seeding unchanged. `governance.md` is never written in this branch.
- Draftsman-named files exist without a valid initialised manifest (a partial or orphaned state). Explain what is present, including any populated `.draftsman-staging/` contents, which may hold the only recoverable copy of pre-existing canonical files. The user then chooses how to proceed: explicitly direct you to adopt an existing glossary as the basis for governance, have you remove the leftover files after explicit approval, or remove them manually. Nothing is silently overwritten or adopted. A pre-existing `governance.md` gets an explicit disposition on any re-initialisation from this state: retention (the default when it carries a recognisable governance-template marker) or replacement with the packaged default (the default for a marker-less file, with retention remaining an explicit choice). The difference between the existing file and the packaged default is presented. Persistent exemptions recorded in the existing file are user-authored content, not default template state. The inventory also covers marker-bearing adapter rule files outside `.draftsman/`; report them in the same choice flow.
- No Draftsman-named files exist. Seeding proceeds normally; any populated `.draftsman-staging/` contents are still reported to the user before writing.

## Nested workspaces

When the opened workspace root looks like a subdirectory of an initialised project (a package directory inside a monorepo, for example), confirm with the user that the opened root is the intended project root before offering seeding. Seeding a nested root would create a second governance instance over content an enclosing project may already govern.

## The proposal

Complete the investigation before presenting the initial consolidated proposal. Never silently establish partial findings as authoritative project knowledge: what has not been investigated is labelled as such.

The proposal explicitly notes that the default governance contract will be written, summarises its five fixed sections (applying the glossary; refresh and fail-closed obligations; exemptions; proposals, evidence and the approval workflow; protecting existing content and remediation authorisation), and states that approving the proposal covers that contract. This governance-contract note applies to first-time seeding only; re-seeding an initialised project is handled under the loaded contract's approval rules and never writes `governance.md`.

Name every artefact the initialisation will create and where: `.draftsman/glossary.md`, `.draftsman/governance.md`, `.draftsman/manifest.json`, the platform's project rule file, and transient `.draftsman-staging/` scratch.

When a proposed entry deprecates a term whose replacement contains a literal `$` or `|` (or a character that cannot appear in a generated Vale rule), surface that in the proposal: the term will generate no substitution suggestion, only a plain existence alert.

The user may approve the proposal as a whole, accept or reject individual entries, amend individual entries, or request clarification or further investigation. Declining the default governance contract aborts seeding with no project artefacts written; custom governance content can be introduced only by post-initialisation, user-approved edits.

If the investigation finds no terminology worth recording, report that and ask whether to initialise with an empty glossary or stop without initialising. The empty-result candidate glossary is the packaged default glossary skeleton, a parseable document with zero entries, so the committed file is the declared-empty case and never a bare or whitespace-only file.

Governance activates only after the approved glossary and required artefacts have been successfully written and validated.

## No persistent provisional state

There is no provisional glossary file under `.draftsman/` or any other persistent project location, no approval database, no pending-entry registry and no resume mechanism. `.draftsman-staging/` is transient scratch: each flow cleans its own entries on success, and leftovers are reported when left populated. Unfinished seeding work is not persisted as project state; if seeding is interrupted, it is simply restarted from the beginning. Pedantic entry approvals accumulate in the conversation only, so an interrupted pedantic seed discards the accumulated review.

## Handoff to initialisation

The approved result is handed to the internal initialisation operation through the integration's transport helper, never by invoking a public command-line command, and never by hand-building the byte streams: the transport helper performs the length-prefixed framing, candidate glossary first and governance content second.

The integration defines the platform-specific facts of this step: the platform's project rule file (its native location, name and marker contract) and the transport helper's invocation shape. Follow the integration's platform instructions for both.

Work the step in this order:

1. Stage the candidate glossary and the governance content as two files outside `.draftsman/`, under `.draftsman-staging/agent/`, each with a transport sidecar. Never stage transport content under `.draftsman/`.
2. Create the platform's project rule file before the initialisation operation runs.
3. Invoke the transport helper to hand both staged files to the internal initialisation operation. Pass the override parameter only after the orphan-state choice or a recovery approval, and pass the retention parameter only when the approved disposition was retention of the pre-existing governance file.
4. Consume the operation's JSON envelope; never parse terminal prose.
5. On success, clean your flow's own transport staging entries and report success, naming `.draftsman-staging/` once as transient scratch the user may exclude in their own `.gitignore` (the integration never modifies `.gitignore`).
6. On failure, report the envelope's findings honestly, remove the platform rule file if the operation failed after creating it, and name the outcome: the project is not initialised unless the manifest was committed.

## Platform integration facts

This document ships inside the Draftsman OpenCode plugin. The facts below are the OpenCode integration's platform mechanics; where the instructions above defer to "the integration", these facts are the answer.

### Identity and delivery

- This is the OpenCode integration of Draftsman, delivered as the plugin `@draftsman/opencode` (plugin id `draftsman`).
- Its skills and commands are registered by the plugin itself from files inside the installed package; they are not copied into your project's `.opencode/` directory. Their definitions use the standard `<id>/SKILL.md` and command-file shapes, but they live in the package, and installing or updating the plugin never writes project files.
- Installing or updating this plugin creates no project artefacts: no `.draftsman/`, no rule file, no staging entries, no configuration changes. Project artefacts exist only after the agent-executed workflows below run with your explicit approval.

### Executable and helper paths

Everything the integration runs lives inside the installed plugin package, relative to its package root:

- Core executable: `<package root>/bin/draftsman`
- Transport helper: `<package root>/bin/draftsman-transport.sh`
- Packaged templates: `<package root>/templates/` — `governance.md`, `glossary.md`.

Resolve the package root through whichever anchor is available:

1. When a Draftsman skill is loaded, its base directory is `<package root>/skills/<skill id>/`, so the executable is `<skill base directory>/../../bin/draftsman` and the helper is `<skill base directory>/../../bin/draftsman-transport.sh`.
2. Prompts submitted by the `/seed`, `/seed-auto` and `/seed-pedantic` commands begin with a line naming the resolved package root: `Draftsman integration package root: <absolute path>`. Use that path as `<package root>`.
3. Otherwise, locate the installed `@draftsman/opencode` package (see the package README for how). If no anchor resolves the executable, the skills remain usable, every operation that needs the core fails clearly, and nothing is simulated.

### Project root and core invocation contract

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

### Initialisation handoff

- Usage: `<package root>/bin/draftsman-transport.sh <glossary-file> <governance-file>` — exactly two arguments, candidate glossary first, governance content second.
- The helper performs the length-prefixed framing (decimal byte count, newline, exact bytes, per stream). Never hand-build byte-count streams.
- Stage both files under `.draftsman-staging/agent/` with `transport` sidecars; never under `.draftsman/`. The helper refuses any input path containing a `.draftsman` path component; `.draftsman-staging/` is the required location and is accepted.
- Initialisation runs through the helper, never a public command:
  `<package root>/bin/draftsman-transport.sh <staged-glossary> <staged-governance> | <package root>/bin/draftsman --json init --project-root <root> --contract-range <min>..<max>`
  - Add `--override` only after the orphan-state choice or a recovery approval has been given.
  - Add `--retain-governance` only when the approved disposition was retention of the pre-existing governance file (its staged bytes are then stream 2). Never pass either flag otherwise.
- If the helper fails before producing output, the core reports a malformed frame: consume and report the envelope honestly. Nothing was written.

### Project rule file and governance delivery

- Conventional path: `.opencode/rules/draftsman.md`, created from the package's `templates/rule-file.md` during initialisation, before the core's initialisation operation runs. If the operation fails after the rule file was created, remove it and name the outcome.
- Collision handling: if a candidate path is occupied by a file that is not the integration's own prior artefact, never overwrite it. Use the first free name in the sequence `draftsman.md`, `draftsman-2.md`, `draftsman-3.md`, … `draftsman-99.md` (any existing entry, including a directory or symlink, occupies the name). If every candidate is occupied, or `.opencode/rules/` cannot be created as a real directory, stop and ask the user. The chosen path is named in the proposal and recorded in the created file's marker.
- Own prior artefact: at initialisation time, a file at the candidate path bearing a parseable Draftsman marker whose recorded `path` equals the file's actual project-root-relative location is the integration's own prior artefact. Leave it in place; never rewrite or overwrite it during initialisation. Only the session-entry update rewrite flow changes it.
- Marker: the rule file's initial content is an HTML-comment block beginning with the fixed token `<!-- draftsman:rule-file`, one `key: value` field per line (the value is the rest of the line, trimmed), terminated by a line whose trimmed content is exactly `-->`. Known fields: `template-revision` (decimal digits only) and `path` (non-empty, project-root-relative, not starting with `/`). The marker block spans from the opening token line to the first `-->` line; no terminator means unparseable. A line that is not `key: value` (key: lowercase letters and hyphens, beginning with a lowercase letter), or a duplicate known key, makes the marker unparseable; duplicate unknown keys are preserved as ordinary unknown fields.
- A file bearing the token whose marker cannot be parsed, or whose recorded path does not match its actual location, is a user file: never rewrite or remove it without explicit approval.
- Unknown fields are preserved verbatim, in place, on any rewrite; known fields are regenerated with the file's actual location and the installed revision.
- Installed rule-file template revision: the value of `rule_file_template_revision` in the package's `metadata/compatibility.json` (currently **1**), equal to the packaged template's marker. Use the packaged `templates/rule-file.md` both for re-creation of a missing rule file (an agent-proposed repair requiring explicit user approval) and as the base of the update rewrite.
- Governance delivery: the project loads the rule file through the `instructions` array in the project's `opencode.json` (or `.opencode/opencode.json(c)`). Propose it as a one-entry configuration diff — adding the rule file's project-root-relative path to the existing `instructions` array, or creating a minimal `opencode.json` when none exists — and apply it only after the user approves it, as part of the same coordinated initialisation. If an existing JSONC configuration cannot be edited safely, stop and ask.
- Repair: when the rule file or its `instructions` entry is missing, propose re-creating it with explicit user approval under the same marker contract.
- `AGENTS.md` is never modified by Draftsman: it is the user's file, and no step of any workflow reads it as a delivery channel or edits it during seeding, removal or repair.

### Integration surface

- Commands: `/seed` (guided seeding), `/seed-auto` (autonomous seeding), `/seed-pedantic` (entry-by-entry approval). Prompts they submit carry the package-root line described above.
- Skills: the six Draftsman default skills — concise-communication, structured-communication, accessible-communication, technical-documentation, user-facing-prose, commit-and-review-writing.
- Packaged templates: `templates/governance.md` and `templates/glossary.md` are staged as the candidate initialisation content; installation never copies them into a project.
