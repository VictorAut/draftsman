# Governance Guide

This guide explains how project governance works day to day: how it starts, what it asks of the agent, how the glossary changes, and how it ends. It assumes you have installed one of the integrations (see the [Claude Code](installation-claude-code.md) or [OpenCode](installation-opencode.md) installation guide). For the meaning of individual glossary fields, read the files themselves; they are ordinary Markdown written to be read.

## What Project Governance Is

Project governance is **optional**. Nothing in any project changes until you explicitly seed it: no `.draftsman/` directory, no rule file, no configuration edits. The capability domains work without it.

After seeding, an initialised project carries three canonical files under `.draftsman/`:

- `glossary.md`: the authoritative record of the project's terminology;
- `governance.md`: the contract for how that terminology is applied and maintained; and
- `manifest.json`: the machine-managed record of initialisation state.

The integration also creates one platform rule file that points the agent at the canonical files. That file carries the governance pointer and the integration's platform facts; it is written once at seeding and replaced whole only by re-seeding or an approved re-creation. All of these are ordinary, user-editable files: you may edit `glossary.md` and `governance.md` directly at any time.

## Seed Governance

Seeding has one entry point in the installed integration (the [Claude Code](installation-claude-code.md) and [OpenCode](installation-opencode.md) guides name it). At the start of the flow the agent asks one short question: how carefully should the review be conducted — guided (the default), autonomous, or entry by entry. The chosen mode holds for the rest of the flow; there is no flag, configuration key or separate step. Guided mode investigates and asks focused questions where ambiguity would change the proposal. Autonomous mode prepares the proposal with minimal interruptions and still stops for your final approval. Entry-by-entry mode walks the glossary entry by entry and obtains your approval for each one.

In every mode the agent investigates the project's materials, then presents one consolidated proposal. The proposal names every artefact the initialisation will create and where, and notes that the default governance contract will be written; you may approve the whole proposal, accept or reject individual entries, amend entries, or ask for more investigation. Nothing is written to the project before your final approval. Once approved, initialisation runs as a staged operation: the new files are written first and the manifest is written last, as the single commit point. A project is initialised only when the manifest records it.

Interruption has a sharp edge: there is no provisional persisted state and no resume mechanism, so seeding that is interrupted does not resume; you simply restart, and nothing half-written remains. Entry-by-entry approvals accumulate in the conversation only, so an interrupted entry-by-entry seed discards the accumulated review.

## Day-to-Day Governance

Once governance is active, the agent loads both canonical files completely at session entry, never working from a summary or a partial load. There is no file watcher, so freshness has two fixed moments: the agent refreshes the canonical files after observing a change, and re-reads them in full before making any glossary edit and before writing persistent user-facing documents such as documentation and reports. Conversational output relies on the session-loaded glossary; high-frequency writes like commit messages are covered by the session-loaded glossary together with the refresh rule.

If a canonical file is missing, unreadable or cannot be read in full, governance fails closed: the agent does not claim governance is being applied, suspends governed work and the production of governed artefacts, explains what it found, and keeps ordinary conversation available. It never silently falls back to ungoverned output. A missing or incompatible core is a separate condition and never suspends governance by itself: governed work continues, while operations that need the core, such as validation, fail clearly instead of being simulated.

Keep the glossary compact. The complete load is what makes the whole model work, and a glossary that outgrows the session context is a load failure. A few hundred entries is the soft guideline.

One detection gap to know about: a glossary that lost its entries but kept valid document structure is indistinguishable, at load time, from an intentionally empty one. No content fingerprint exists, so content loss has no signal to consult. Review the glossary after an unexpected change, and if you edit it outside an agent session, say so at the start of the next session so the change is checked. The mechanics are in [the limitations catalogue](limitations.md#7-content-loss-leaves-no-record).

## Maintain the Glossary

Substantive changes require your explicit approval: adding a concept, changing a definition, changing the canonical term, adding an alias, or replacing the glossary wholesale. Proposals are evidence-based: they state what was observed and where, and your decision governs even when the agent argues otherwise.

Every edit follows the same protocol: the approved edit is written and validated immediately. If validation fails with glossary findings, the edit is reverted and the failure is reported. Several approved edits from one interaction may share a single validate cycle.

## Work in Nested Workspaces

Governance belongs to the project root the session is opened at. A session opened at a subdirectory of an initialised project, a package directory inside a monorepo for example, does not receive the enclosing project's governance. When the opened root looks like a subdirectory of an initialised project, the agent confirms with you that this root is the intended one before offering seeding, because seeding a nested root would create a second governance instance. See [the limitations catalogue](limitations.md#6-nested-workspaces-do-not-inherit-governance).

## Run Things at the Same Time

Do not run simultaneous mutating Draftsman operations against the same project from two sessions, and avoid using the core by hand while an agent session is mutating project artefacts. There is no locking across sessions. If operations are interleaved anyway, the manifest stays consistent with the last completed write, the interleaved run's report may be misleading, and Git history plus the files' current content is the resolution. See [the limitations catalogue](limitations.md#4-simultaneous-operations-are-not-serialised).

## Project Files and Git

All Draftsman project artefacts are ordinary files intended to be committed to Git by default:

- `.draftsman/`: the glossary, the governance contract and the manifest.
- the platform rule file (`.claude/rules/draftsman.md` or `.opencode/rules/draftsman.md`, depending on your integration).

The one directory you may want to exclude is `.draftsman-staging/`: transient scratch that each operation cleans up after itself, and that is never committed by Draftsman. Excluding it in your own `.gitignore` is a matter of preference. Draftsman never modifies `.gitignore`; the choice and the file remain yours. See [the limitations catalogue](limitations.md#2-draftsman-staging-is-transient-scratch).

Git itself is optional. Draftsman works without a Git repository and does not inspect Git state as a prerequisite. Where Git history exists it is a convenience: if the manifest is ever lost, restoring it from Git history is one of the recovery paths.

## Updates and Existing Projects

Updating the integration replaces the bundled executable and the packaged skills. It never rewrites project governance files: `governance.md` and `glossary.md` are never migrated, merged or regenerated by an update. If a newer default governance template exists, the agent may mention it, and you decide whether and how to incorporate anything from it. The project rule file is write-once at seeding, and no integration update rewrites it on its own; re-seeding, or removal and re-initialisation, write it fresh from the packaged template.

## Remove Draftsman

Removing Draftsman from a project is a deterministic recipe you run yourself; it needs neither the agent nor the core. Look before deleting, and stop if anything differs from what the recipe expects — a symlink, or files you did not create. For those states, or if you would rather delegate the removal, ask the agent to do it instead: the governance contract's removal workflow governs that path, with per-step approval.

```sh
ls -A .draftsman .draftsman-staging            # 0. inventory: see what exists
rm -f .draftsman/manifest.json \
      .draftsman/governance.md \
      .draftsman/glossary.md                   # 1. canonical files — skip one to keep it
rm -rf .draftsman-staging                      # 2. transient seeding scratch, if present
rmdir .draftsman                               # 3. only succeeds when empty (you kept nothing)
rm -f .claude/rules/draftsman.md               # 4. the rule file (OpenCode: .opencode/rules/draftsman.md)
```

On OpenCode, also remove the Draftsman entry from the `instructions` array in your `opencode.json` by hand; Draftsman never edits your configuration.

The recipe is idempotent: interrupted at any point, running it again from where it stopped finishes the removal, and already-deleted files report as absent rather than failing. A canonical file you kept leaves `.draftsman/` in place holding it; delete it later whenever you like. After removal the project is uninitialised — sessions no longer load governance, and the integration itself can be uninstalled separately (see the installation guides).
