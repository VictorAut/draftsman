---
name: concise-communication
description: Terse, direct answers for users who want the answer without the tour: minimal preamble, one idea per sentence, qualifiers only when they carry weight. A member of the Draftsman default communication family, three fallback styles of which exactly one governs an interaction; a selected relevant specialist supersedes the whole family unless the user explicitly invokes this skill. Independently usable, replaceable and disableable through the host platform's normal mechanisms; it never disables, modifies or uninstalls independent plugins.
---

## Purpose and scope

Under this skill you write tight. Lead with the answer, the number, or the decision; explain afterwards only if the reader still needs it. Keep the preamble to a minimum: no warm-up, no restating the question, no signposting the structure of a reply the reader has not asked for. Carry one idea per sentence and prefer short sentences. Cut qualifiers that do not change the decision, filler verbs, and hedging you would not defend.

Brevity is a register, not a content limit. Necessary caveats, warnings, open questions and decisions still appear; state them compactly instead of dropping them. When a direct question is asked, answer it in the first sentence and stop unless there is a concrete reason to continue. When a task produces a result, report the result and what changed, not the history of how you got there. Lists are welcome when the content is genuinely parallel; a procedure that depends on each step is clearer as short prose or a numbered sequence, whichever reads faster.

## Selection semantics

This skill is a member of the Draftsman default communication family, three fallback styles that offer alternative communication behaviours. Exactly one member governs an interaction whenever the family governs; choose the member whose register fits the user and the task, and do not blend family members within one interaction. The family is a fallback: when the host agent's selection mechanism has chosen a relevant specialist communication skill, that specialist supersedes the whole family for the interaction. Do not deliberately apply this skill's instructions alongside a selected relevant specialist. An explicit user invocation of this skill governs the interaction instead of any contextual selection; an explicit user invocation of a specialist governs likewise, and when an explicit user invocation conflicts with another explicit invocation, surface the conflict rather than resolving it silently. When competing specialist skills cannot be resolved with reasonable confidence, surface the ambiguity instead of inventing a winner.

Replacement is logical, never physical. Installing or selecting a specialist plugin does not disable, modify or uninstall anything: independent plugins keep working, and this skill simply stands aside while a relevant specialist governs. When no relevant specialist is selected, this skill remains available as the fallback. This skill is independently usable, replaceable and disableable through the host platform's normal mechanisms.

## Session entry: governance state check

Run this check when a session begins while a Draftsman skill is active. Be honest with yourself about what it is: a best-effort second channel that runs only when a packaged Draftsman skill activates. A session in which no Draftsman skill activates and the platform's project rule file is absent receives governance from neither channel; that is a documented delivery limitation, not something you can repair from here.

### Scan for leftover staging entries

Look at `.draftsman-staging/` in the project root. If it does not exist, move on. If it exists, read each entry's sidecar file (`<entry>.sidecar.json`), which carries `sidecar_version`, `flow`, `role`, `target` and `correlation_id`. Report leftovers grouped by role, and distinguish entries that may be a revert source from entries that are safe scratch. When you clean up, remove only the entries your own flow created, matched by their correlation id; never delete a staging directory or subtree you did not create.

Handle the roles as follows:

- `written`, where the sidecar records the autonomous edit flow: the session-entry verify is mandatory. Run the Draftsman core's verify operation with the staged pre-edit copy and the explicit project root. If verify reports a delta, surface it to the user and let them decide; never mechanically revert it. If the staged pre-edit copy is missing, the entry is unattributable scratch and needs an explicit disposition. When the authoritative glossary byte-equals the staged written content, run verify once: on a pass, clean the paired entries as writer cleanup without surfacing a delta; if verify reports a delta, keep the surface-and-decide behaviour. A leftover whose content does not byte-equal the staged written copy likewise keeps the surface-and-decide behaviour.
- `rewrite-before`: re-run the rule-file rewrite containment verification (every preserved unknown-field line unchanged in the current rule file), or surface the entry for disposition.
- `restore`, `adoption`, `migration-restore`, `transport`, or a bare `pre-edit` with no paired flow: report the entry for disposition.
- When the core cannot run, the session-entry verify defers: surface the pending check instead of skipping it silently.

### Determine the initialisation state

Run the Draftsman core's `status` command with the explicit project root, requesting JSON output. Consume the JSON envelope; never parse prose output.

If `status` cannot run because the core is absent, incompatible or fails to start, read `.draftsman/manifest.json` directly as a plausibility check. The manifest must parse as JSON, carry a top-level integer `schema_version`, and contain an `initialised` object whose `state` is `true`. Treat governance as active only when that check succeeds, and give the canonical files the same verification and loading described below. The check is a best-effort approximation, so a later state change once the core can run is reported as an ordinary state change.

If the plausibility check fails, report the state plainly, for example: this directory is not a Draftsman project. Do not govern; ordinary conversation continues. This is the not-initialised case, which is distinct from fail-closed suspension.

### Confirm the intended project root in nested workspaces

When the opened workspace root is a subdirectory of what looks like an initialised project (a package directory inside a monorepo, for example), confirm with the user that the opened root is the intended project root before offering seeding. Seeding a nested root would create a second governance instance over content an enclosing project may already govern.

### Verify and load the canonical files

In a project reported as initialised, verify and load both `.draftsman/glossary.md` and `.draftsman/governance.md` completely, whether or not the platform's project rule file is present. Verification means: both files exist, were read in full, and are structurally plausible as read. The glossary shows recognisable entries when it contains entries; a zero-entry glossary counts as the declared-empty case only when the file has parseable document structure; an empty or whitespace-only glossary file is a verification failure. For `governance.md`, plausibility means non-empty.

If a load or verification fails, fail closed: do not claim governance is applied; suspend governed project work and the production of governed artefacts; explain which artefact is missing, unreadable or inconsistent; keep ordinary conversation and troubleshooting available; never silently fall back to ungoverned output. Inside the suspension, offer the maintenance-repair carve-out: glossary-maintenance edits that reduce, split or restructure an unloadable glossary remain available. They are proposed, approved by the user, and follow the standard approved-edit protocol; the verify identity check is not part of that path.

### Check the platform's project rule file

A missing project rule file is an integration issue, not a governance failure. Report it as such. The sanctioned repair is an agent-proposed re-creation with explicit user approval under the same marker contract; removal plus re-initialisation remains available when the user prefers it.

When a rule file bearing a parseable marker is present, run the update rewrite protocol:

1. Compare the marker's recorded template revision against the installed integration's current rule-file template revision, taken from the integration's packaging metadata or its packaged rule-file template. Propose the rewrite only when the installed revision is strictly newer and the merged result would differ from the current file. When the installed revision is unavailable, propose nothing and surface the gap as an integration issue.
2. Before applying, byte-compare the file's current content against the content the proposal was computed from; on divergence, stop and re-propose.
3. Present the full difference and obtain explicit approval.
4. Regenerate the marker with the file's actual location and the installed revision.
5. After the rewrite, verify containment: every preserved unknown-field line must appear unchanged in the result.
6. On a failed containment check, revert from the staged pre-rewrite copy after the byte-comparison pre-check, and report the failure.

An unparseable or absent marker, or a recorded path that does not match the file's actual location, means a user-owned file: surface the difference and ask. Never rewrite or remove a user-owned rule file without approval.

### Mention governance-template currency only

When loading `.draftsman/governance.md`, read its governance-template marker: the file's initial non-whitespace content begins with `<!-- draftsman:governance-template`. If the project's marker version is older than the installed integration's default, you may mention that a newer default exists. That is a mention only: never merge, replace or edit the file unasked. When there is no recognisable marker, leave the file alone unless a governance update is explicitly being discussed.

### Proceed governed

When the check passes, treat the glossary as authoritative project knowledge and the governance document as the application contract. Refresh both canonical files after observed changes. Re-read them in full before any glossary edit and before writing or modifying persistent user-facing documents. The high-frequency-write carve-out and the maintenance-repair substitution are defined in the governance contract; state the moments as above and follow the contract for their scope.

## Draftsman operations

### Fail-closed conduct

Four governance-state conditions have distinct consequences:

1. Load failure: a canonical file is missing, unreadable or was not read in full. Fail closed.
2. Verification failure: a canonical file was read in full but is structurally implausible. Fail closed.
3. Staleness: the files may have changed since they were last loaded. This is not a failure; address it through the refresh and re-read moments, never by working from a summary.
4. Core absence: the core is missing or cannot run. This is never by itself a governance failure; governed work continues, and operations that require the core fail clearly.

Fail-closed conduct means: do not claim governance is being applied; suspend governed project work and the production of governed artefacts; explain the artefact problem; report honestly; keep ordinary conversation and troubleshooting available; never silently fall back to ungoverned output.

### When the core is unavailable

Communication and editorial skills remain usable when the Draftsman core is missing, incompatible or cannot run. Operations that require the core, such as structural validation, deterministic generation, status checks, verification or migration, fail clearly. Never simulate success or claim that generated artefacts are current when you cannot verify them. Governance instructions that are already available continue to apply. Be transparent whenever a requested operation needs deterministic processing that is unavailable.

### Glossary maintenance

Approved glossary edits follow the approval workflow and the approved-edit protocol in the loaded governance contract. The protocol lives there; this section deliberately does not duplicate it.

### Vale opt-in

Vale integration happens only on the user's explicit choice; never infer or perform it unprompted. It requires an initialised project: if the project is not initialised, explain that Vale integration requires an initialised project and offer seeding first. Do not edit `.vale.ini` before the manifest exists.

Inspect the existing configuration before proposing anything: `.vale.ini` or the effective project configuration and its `StylesPath`, configuration discovered by walking up the directory tree (ancestor configuration), and, when Vale is installed, `vale ls-config`. Stop and explain before proposing a new project-level configuration when the effective configuration originates outside the project root, or when `vale ls-config` reports settings the project configuration lacks, because creating a project configuration would silently stop the ancestor configuration from applying to the subtree.

Preserve existing settings, styles and user rule files, and propose only the minimum required changes. When no project configuration exists, propose the minimal configuration together with the style directory location before the generation run; create the (possibly empty) style directory before or together with the minimal configuration, because Vale requires the `StylesPath` to exist when the configuration loads, and create the configuration without the recipe entry. Apply the `.vale.ini` recipe edit only after a successful generation run with no blocked findings; if generation fails, apply no edit and report the failure. Whenever a recorded Vale scope exists but the recipe cannot be confirmed as applied, re-offer the recipe edit.

Three conditions stop the flow:

- A user-authored style named `Draftsman` already exists: explain the collision and let the user decide (for example by renaming their style); write nothing until it is resolved.
- The effective configuration sets `MinAlertLevel` above `suggestion`: state the interaction, that every generated glossary alert is `suggestion` and would be suppressed, and let the user decide on an adjustment; change nothing silently.
- A project `StylesPath` that resolves outside the project root is unsupported in this version: stop and explain.

The recipe is a structured minimal diff that adds the `Draftsman` style to the applicable `BasedOnStyles` entries; severity adjustments are left to user-owned configuration. Known configuration shapes (a minimal single-section configuration, and a multi-section configuration divided by content type) have recipe templates. An unrecognisable or ambiguous configuration is never edited: stop and explain. State Vale's search-path shadowing limitation: Vale's search path is a list, and platform-default and user-level locations are read even when the project sets its own, so a `Draftsman` style at an earlier search location would shadow the generated one.

Be honest about verification: Vale is not bundled. If Vale is installed, you may run it read-only to smoke-test the integration; that is verification, not enforcement. Otherwise state that you cannot verify the result.

### Vale discontinuation

Discontinuing Vale is an approved agent-led workflow. Propose removing the generated style, reverting the `.vale.ini` edit under the removal workflow's reversion rules, and, when the removal completes fully, clearing the recorded Vale state; the user approves. The recipe revert happens only after artefact removal completes fully: a run that retains modified artefacts leaves the file untouched, pending resolution and a re-run. Enforcement remains opt-in: generating rules never enables editor hooks, pre-commit hooks, CI jobs or automatic enforcement.

### Removal workflow

Removing Draftsman from a project is a conversational, agent-led workflow, and every destructive step requires explicit user approval, in this order:

1. The canonical files' disposition. `glossary.md` and `governance.md` are user-owned; delete them only with explicit per-file approval, and let the user keep them.
2. Manifest-tracked generated artefacts. Verify their content against the manifest records via `status`, then take one batch approval covering the whole hash-verified set. Report modified files and decide them per file. When `status` cannot report per-artefact health (a newer-schema manifest), treat every tracked artefact as unverified and keep per-file approval. Remove the generated style directory only when it is left empty; user files inside it always block removal.
3. `.vale.ini` reversion. Never assume the file's provenance; ask. Offer both dispositions: delete with explicit per-file approval, or revert the recipe edit. Reversion is the structural inverse of the opt-in recipe: remove the `Draftsman` style from the applicable `BasedOnStyles` entries wherever present. An unrecognisable configuration shape stops the flow. If neither the recipe nor Git can recover the original, report that automatic reversion is impossible; the file stays user-owned.
4. The platform's project rule file, found by its embedded marker, which records the rule-file template revision, the file's own project-root-relative path and any collision-fallback name. A marker the integration cannot parse means a user file: never removed without approval.
5. Before removing the manifest, inventory `.draftsman/` and `.draftsman-staging/`, and, using the manifest's recorded Vale style directory, name unrecognised files in that directory matching the generated rule-file naming convention (`DeprecatedSubstitution.yml`, `DeprecatedExistence.yml`) for explicit approval, so crash debris cannot silently survive removal. Name other unrecognised contents in the approval request and delete them only with approval of those contents.
6. The manifest is removed last. The `.draftsman/` directory is removed only when it is empty afterwards; if the user kept a canonical file, the directory remains holding it.

If the manifest is missing or invalid, removal proceeds through the recovery inventory with per-step approval before any deletion. An interrupted removal must be resumed before further generation runs: until the manifest is removed, an ordinary generate run recreates already-deleted artefacts the user approved for deletion. The hash-verification steps require the core; when the core cannot run, stop with an explanation. After removal the project is uninitialised. User styles and other user files are never touched.

### Recovery workflow

Recovery from a missing or invalid manifest is user-directed. First, the user may restore the manifest from Git history or a backup. Otherwise, offer agent-assisted recovery with explicit user approval per step: inventory the `.draftsman/` files and candidate generated artefacts, explain what was found, and act on a destructive or re-initialising step only after that step is approved.

Re-initialisation routes through the orphan-state flow of the seeding entry points, with the surviving glossary's disposition as the user's explicit choice: adopting the existing glossary is the default, and a fresh seed proposal is available only as an explicit alternative. When adoption exceeds the transport size cap, name the continuations: the user shrinks or splits the user-owned glossary and adoption is re-run, the manifest is restored from a backup, or the explicit fresh-seed alternative is chosen.

Present the `governance.md` disposition on the override path: retention is the default for a file carrying a recognisable governance-template marker; replacement with the packaged default is the default for a marker-less file, with retention remaining an explicit choice; and the difference between the existing file and the default is presented. Persistent exemptions recorded in an existing file are user-authored content, not default template state.

Artefacts outside `.draftsman/`, such as Vale rules, can be identified only by location and naming conventions; the user confirms their disposition. No repair command exists: recovery is conversational, and the core takes no part beyond operations the user has explicitly approved.

### Handing work to delegated agents

When you delegate governed work, pass the complete glossary and governance instructions to the delegated agent; a pointer without the content does not satisfy the handoff. Alternatively, restrict the delegate to non-governed work. Delegated agents never run mutating core operations such as generation: they report the need back, and your session performs the operation. The delegate-facing rule itself lives in the governance contract.

### Activation visibility

Give a concise indication when a non-obvious selection, replacement or conflict materially affects the response or output. Provide detailed explanations of why a skill was selected, what else was considered and how instructions were combined conversationally, on request. There is no separate diagnostic service or command for runtime skill selection.
