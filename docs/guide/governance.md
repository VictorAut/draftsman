# Governance Guide

This guide explains how project governance works day to day: how it starts, what it asks of the agent, how the glossary changes, and how it ends. It assumes you have installed one of the integrations (see the [Claude Code](installation-claude-code.md) or [OpenCode](installation-opencode.md) installation guide). For the meaning of individual glossary fields, read the files themselves; they are ordinary Markdown written to be read.

## What Project Governance Is

Project governance is **optional**. Nothing in any project changes until you explicitly seed it: no `.draftsman/` directory, no rule file, no configuration edits. The capability domains work without it.

After seeding, an initialised project carries three canonical files under `.draftsman/`:

- `glossary.md`: the authoritative record of the project's terminology;
- `governance.md`: the contract for how that terminology is applied and maintained; and
- `manifest.json`: the machine-managed record of initialisation state and the generation record.

The integration also creates one platform rule file that points the agent at the canonical files. That file carries the governance pointer and one marker-delimited platform-facts block; the block is the only region an approved refresh may replace. All of these are ordinary, user-editable files: you may edit `glossary.md` and `governance.md` directly at any time.

## Seed Governance

Seeding comes in three modes, each with its own entry point in the installed integration (the [Claude Code](installation-claude-code.md) and [OpenCode](installation-opencode.md) guides name the exact entry points). Guided mode investigates and asks focused questions where ambiguity would change the proposal. Autonomous mode prepares the proposal with minimal interruptions and still stops for your final approval. Pedantic mode walks the glossary entry by entry and obtains your approval for each one.

In every mode the agent investigates the project's materials, then presents one consolidated proposal. The proposal names every artefact the initialisation will create and where, and notes that the default governance contract will be written; you may approve the whole proposal, accept or reject individual entries, amend entries, or ask for more investigation. Nothing is written to the project before your final approval. Once approved, initialisation runs as a staged operation: the new files are written first and the manifest is written last, as the single commit point. A project is initialised only when the manifest records it.

Interruption has a sharp edge: there is no provisional persisted state and no resume mechanism, so seeding that is interrupted does not resume; you simply restart, and nothing half-written remains. Pedantic mode's entry approvals accumulate in the conversation only, so an interrupted pedantic seed discards the accumulated review.

## Day-to-Day Governance

Once governance is active, the agent loads both canonical files completely at session entry, never working from a summary or a partial load. There is no file watcher, so freshness has two fixed moments: the agent refreshes the canonical files after observing a change, and re-reads them in full before making any glossary edit and before writing persistent user-facing documents such as documentation and reports. Conversational output relies on the session-loaded glossary; high-frequency writes like commit messages are covered by the session-loaded glossary together with the refresh rule.

If a canonical file is missing, unreadable or cannot be read in full, governance fails closed: the agent does not claim governance is being applied, suspends governed work and the production of governed artefacts, explains what it found, and keeps ordinary conversation available. It never silently falls back to ungoverned output. A missing or incompatible core is a separate condition and never suspends governance by itself: governed work continues, while operations that need the core, such as validation and generation, fail clearly instead of being simulated.

Keep the glossary compact. The complete load is what makes the whole model work, and a glossary that outgrows the session context is a load failure. A few hundred entries is the soft guideline.

One detection gap to know about: a glossary that lost its entries but kept valid document structure is indistinguishable, at load time, from an intentionally empty one. Content loss is detected through the `status` command's inputs-changed signal and the agent's attention, not through a load failure. If you edit the glossary outside an agent session, say so at the start of the next session so the change is checked. The mechanics are in [the limitations catalogue](limitations.md#8-content-loss-is-detected-by-signal-not-by-load-failure).

## Maintain the Glossary

Substantive changes require your explicit approval: adding a concept, changing a definition, changing the canonical term, adding an alias, or replacing the glossary wholesale. Proposals are evidence-based: they state what was observed and where, and your decision governs even when the agent argues otherwise.

Every edit follows the same protocol: the approved edit is written, validated immediately, and on success generation runs so the manifest's generation record is current. If validation fails with glossary findings, the edit is reverted and the failure is reported; the generation record is never claimed current after a failed edit. Several approved edits from one interaction may share a single validate-and-generate cycle.

One formatting consequence is worth knowing in advance: reformatting the glossary without changing any content, for example an editor that rewrites line endings, still changes the recorded hash, so the staleness signal fires again and settles after one regeneration run. Files named by preserved records are user files and are not rewritten; `status` reports whether each still matches, differs from, or is missing relative to its record. It is described in [the limitations catalogue](limitations.md#6-formatting-only-glossary-changes-re-fire-staleness).

## Work in Nested Workspaces

Governance belongs to the project root the session is opened at. A session opened at a subdirectory of an initialised project, a package directory inside a monorepo for example, does not receive the enclosing project's governance. When the opened root looks like a subdirectory of an initialised project, the agent confirms with you that this root is the intended one before offering seeding, because seeding a nested root would create a second governance instance. See [the limitations catalogue](limitations.md#7-nested-workspaces-do-not-inherit-governance).

## Run Things at the Same Time

Do not run simultaneous mutating Draftsman operations against the same project from two sessions, and avoid using the core by hand while an agent session is mutating project artefacts. There is no locking across sessions. If operations are interleaved anyway, the manifest stays consistent with the last completed write, the interleaved run's report may be misleading, and Git plus a subsequent generation run is the resolution. See [the limitations catalogue](limitations.md#4-simultaneous-operations-are-not-serialised).

## Project Files and Git

All Draftsman project artefacts are ordinary files intended to be committed to Git by default:

- `.draftsman/`: the glossary, the governance contract and the manifest.
- the platform rule file (`.claude/rules/draftsman.md` or `.opencode/rules/draftsman.md`, depending on your integration).

The one directory you may want to exclude is `.draftsman-staging/`: transient scratch that each operation cleans up after itself, and that is never committed by Draftsman. Excluding it in your own `.gitignore` is a matter of preference. Draftsman never modifies `.gitignore`; the choice and the file remain yours. See [the limitations catalogue](limitations.md#2-draftsman-staging-is-transient-scratch).

Git itself is optional. Draftsman works without a Git repository and does not inspect Git state as a prerequisite. Where Git history exists it is a convenience: if the manifest is ever lost, restoring it from Git history is one of the recovery paths.

## Updates and Existing Projects

Updating the integration replaces the bundled executable and the packaged skills. It never rewrites project governance files: `governance.md` and `glossary.md` are never migrated, merged or regenerated by an update. If a newer default governance template exists, the agent may mention it, and you decide whether and how to incorporate anything from it. The project rule file is write-once at seeding, and no integration update rewrites it on its own. Its platform facts live in one marker-delimited block. When the installed template's block is newer than the project's, the agent may compare the two once at session entry, read-only, and propose a refresh: the proposal shows the whole-file diff and waits for your explicit approval, and only the bytes between the markers change. A file with no well-formed block is repaired by approved whole-file re-creation from the packaged template, with the difference shown; it is never spliced or inserted into.

An untouched project whose manifest schema is older than the core's supported version routes to the agent-assisted recovery workflow. See [the limitations catalogue](limitations.md#10-an-older-manifest-schema-routes-to-recovery).

## Remove Draftsman

Removal is a conversational, agent-led workflow; there is no CLI command for it. Every destructive step requires your explicit approval:

- Your canonical files are deleted only with explicit per-file approval, and you may keep them.
- Files named by preserved records are verified against the manifest before removal; changed files are reported and disposed of only per file.
- The platform rule file is removed from its conventional path (`.claude/rules/draftsman.md` or `.opencode/rules/draftsman.md`).
- The manifest is removed last, and the `.draftsman/` directory is removed only when it is empty.

If the manifest is missing or invalid, removal proceeds through a recovery inventory with per-step approval before any deletion. After removal the project's language governance is considered uninitialised.
