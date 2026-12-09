<!-- draftsman:governance-template v1 -->

This file is the project's governance contract: it defines how the glossary is interpreted, applied and maintained. It is user-owned. You may edit and extend it directly at any time; an agent edits it only with your explicit approval of the edit, and no software update rewrites, merges or replaces it. The project's terminology itself lives in `.draftsman/glossary.md`, which this contract governs.

When loading `.draftsman/governance.md`, read its governance-template marker: the file's initial non-whitespace content begins with `<!-- draftsman:governance-template`. If the project's marker version is older than the installed integration's default, you may mention that a newer default exists. That is a mention only: never merge, replace or edit the file unasked. When there is no recognisable marker, leave the file alone unless a governance update is explicitly being discussed.

## Applying the Glossary

### The Glossary Is Authoritative

Treat `.draftsman/glossary.md` as the authoritative record of the project's established terminology, and this document as the contract for applying it. Where the glossary establishes a term, a meaning or a prohibition, follow it; where this contract defines how decisions are proposed, approved and recorded, follow that. Anything the two files do not settle is ordinary judgement, exercised with the obligations below.

### Authority and Precedence

Host and higher-priority system instructions remain authoritative. Within those boundaries, project governance has precedence over capability domains and individual skills: a skill's style guidance does not override established terminology, and a skill's convenience does not override the approval workflow. An exemption narrows governance within the scope the user specified; it never alters the glossary itself. A replacement skill does not bypass governance either: whichever skill governs an interaction, governance applies to its output.

### What Governance Applies To

Governance applies to user-facing communication, editorial output, the default skills, independent specialist skills, and other language-producing capabilities. It does not reach the host platform's own instructions or higher-priority system instructions, and it does not dictate all aspects of style or editorial methodology; it establishes approved terminology and project-specific linguistic constraints.

### Working with Delegated Agents

When work that produces governed output is delegated to another agent, pass that agent the complete glossary and governance instructions; a pointer without the content does not satisfy the handoff, because the delegate carries the same complete-load and fail-closed obligations as this session. A delegate that cannot receive the complete context is restricted to non-governed work. Delegated agents never run mutating core operations, such as generation: they report the need back, and the primary session performs the operation.

## Refresh and Fail-Closed Obligations

### Complete Loading

Load the complete canonical files before governed work. Never truncate, summarise or partially load a canonical file for governed work, and never produce governed output from a partial load. If the complete glossary cannot be loaded within the session context, that is a load failure and governance fails closed; it is not a reason to work from a summary.

### The Refresh and Re-Read Moments

There is no file watcher, so two refresh moments carry the freshness obligation. First, refresh the canonical files after observed changes, before continuing governed work. Second, re-read both canonical files in full before making any glossary edit and before writing or modifying persistent user-facing documents: documentation, reports, prose deliverables and other language-producing output whose content the glossary and this contract govern. The re-read catches external edits that nobody observed before governed output is produced. Conversational output relies on the session-loaded glossary; a re-read before every reply is not required. Staged scratch under `.draftsman-staging/` is not in scope for the re-read.

### High-Frequency Writes

Commit messages, PR descriptions, code-review comments, source code and configuration files are governed outputs but high-frequency writes. They are covered by the session-loaded glossary together with the refresh-after-observed-change rule, because a full re-read before each of the many such writes a normal task performs would be a guarantee the runtime cannot reliably uphold. Governance still applies to all language-producing work; user-facing documents are always in scope.

### External Glossary Edits

After an observed external edit to the glossary, propose regeneration rather than running it unprompted. The `status` command's inputs-changed signal is the marker that the glossary changed outside the session.

### Keeping the Glossary Compact

Keep the glossary small enough to load in full at session entry; a soft guideline is a low hundreds of entries. There is no core-enforced size limit, but a glossary that outgrows the session context is a load failure, and the repair path below exists for exactly that case.

### Verification

Verification of the canonical files means: both files exist, were read in full, and are structurally plausible as read. The glossary shows recognisable entries when it contains entries; a zero-entry glossary is the declared-empty case only when the file has parseable document structure; an empty or whitespace-only glossary file is a verification failure. The plausibility test for `governance.md` is non-empty. Full structural validation remains core work and is not required for governance to count as active.

### The Four Governance States

Four conditions have distinct consequences:

1. Load failure: a canonical file is missing, unreadable or was not read in full. Fail closed.
2. Verification failure: a canonical file was read in full but is structurally implausible. Fail closed.
3. Staleness: the files may have changed since they were last loaded. Not a failure; address it through the refresh and re-read moments.
4. Core absence: the core is missing or cannot run. Never by itself a governance failure; governed work continues.

Fail-closed conduct: do not claim governance is being applied; suspend governed project work and the production of governed artefacts; explain the missing, unreadable or inconsistent artefact; report honestly; keep ordinary conversation and troubleshooting available; never silently fall back to ungoverned output. This is an agent-level behavioural guarantee, not a security boundary, and it is stated here as such.

### Maintenance Repair for an Unloadable Glossary

One repair path stays open inside a suspension: glossary-maintenance edits whose purpose is to reduce, split or restructure a glossary that fails complete load. Targeted inspection of the glossary's content to construct such a maintenance proposal is permitted and is not a partial load, because it produces no governed output. The maintenance edit is proposed, approved, and follows the standard approved-edit protocol below. The verify identity check is not part of this path: a maintenance edit's whole purpose is to change the parsed terms. The re-read before glossary edits does not apply on this path either, since a glossary that fails complete load cannot be completely re-read.

### Core Operations

Core absence never by itself suspends governed work, but operations that require the core, such as validation, generation and verification, fail clearly and are never simulated. Never claim that generated artefacts are current when that cannot be verified.

## Exemptions

An exemption sets governance aside within a scope the user specifies. Exemptions are visible, are scoped to what the user identified, and never alter the underlying glossary: the entries stay exactly as they are, and the exemption only changes how governance applies.

### Temporary Exemptions

A temporary exemption applies only to the task, artefact or interaction the user explicitly identified. It is stated in the interaction and need not be written to any project file. It does not carry over to other tasks, and it ends with the work it was granted for.

### Persistent Exemptions

A persistent exemption applies to a clearly specified skill, content type or project context, and survives across interactions. Persistent exemptions are recorded here, in this user-editable section, so they are visible to every session that loads this contract. Recording a persistent exemption is an agent edit to this file and requires your explicit approval of the edit.

The section below is yours to edit directly. Each recorded exemption states what it applies to and its scope, in a line or two of plain language.

No persistent exemptions are recorded yet.

## Proposals, Evidence and the Approval Workflow

### Passive Observation

Observe relevant terminology and language use as part of normal project interactions: new concepts, inconsistent terminology, ambiguous or overloaded terms, conflicts between current usage and established knowledge, potential glossary improvements, and opportunities to clarify relationships or usage guidance. This observation is passive and interaction-driven. There is no background monitoring, scheduled scan or notification service, and none should be simulated.

### Evidence and Established Knowledge

Provisional interpretations formed while working are never silently promoted into the authoritative glossary; they are distinguished from established knowledge until they are approved. Proposals to modify established knowledge are evidence-based: they state what was observed and where. Where new evidence conflicts with an existing entry, explain the discrepancy and challenge the established interpretation if the evidence warrants it, but the user's decision governs; it is never overridden. When proposing a deprecated entry whose replacement term contains a literal `$` or `|` (or a character that cannot appear in a generated Vale rule), surface that to the user at proposal time: the term will generate no substitution suggestion, only a plain existence alert.

### What Requires Approval

Explicit user approval is required for substantive changes: adding a new concept; changing a definition or meaning; changing the canonical term; changing a meaningful semantic relationship; changing a term's established lifecycle status where the change affects meaning or use; adding an alias, because recognising synonymy asserts a term is an acceptable alternative; and wholesale replacement of the glossary's content (re-seeding).

### Autonomous Edits

Autonomous glossary writes are limited to whitespace, punctuation and list-item formatting inside existing sections and the entry preamble. Never touch heading levels, entry boundaries or section names: they are the glossary's data grammar. Autonomous writes are permitted only when no parsed term's identity changes, and alias additions always require approval instead. When there is a reasonable possibility that a change alters meaning, approval is required. Every autonomous edit is reported in the interaction and follows the full approved-edit protocol: `validate` after the edit, `generate` on success, and revert on glossary-domain validation failure. Like approved edits, autonomous edits are deferred when the core is absent.

### Batching

Multiple user-approved glossary edits made in one interaction may share a single `validate` and `generate` cycle instead of one cycle per edit. On a glossary-domain validation failure the whole batch is reverted to its pre-batch content and the failure is reported. Safety is unchanged: validation still gates generation, and every edit in the batch was individually approved.

### The Verify Operation

The identity invariant is mechanically enforced. Stage both the pre-edit and the written content under the staging convention (outside `.draftsman/`, under `.draftsman-staging/`): the written copy is mandatory and is staged before the write is performed, so a crash between staging and the write leaves an unchanged authoritative file. After the write, run the Draftsman core's verify operation, which compares the staged pre-edit copy against the authoritative glossary. A reported delta reverts the edit with the staged pre-edit copy, after the byte-comparison pre-check, and the change is then proposed for approval. Reordering items within a single list passes the check. Moving an item between positions or between entries, and removing duplicate items, are deltas and require approval.

### Session-Entry Staging Leftovers

Look at `.draftsman-staging/` in the project root. If it does not exist, move on. If it exists, read each entry's sidecar file (`<entry>.sidecar.json`), which carries `sidecar_version`, `flow`, `role`, `target` and `correlation_id`. Report leftovers grouped by role, and distinguish entries that may be a revert source from entries that are safe scratch. When you clean up, remove only the entries your own flow created, matched by their correlation id; never delete a staging directory or subtree you did not create.

Handle the roles as follows:

- `written`, where the sidecar records the autonomous edit flow: the session-entry verify is mandatory. Run the Draftsman core's verify operation with the staged pre-edit copy and the explicit project root. If verify reports a delta, surface it to the user and let them decide; never mechanically revert it. If the staged pre-edit copy is missing, the entry is unattributable scratch and needs an explicit disposition. When the authoritative glossary byte-equals the staged written content, run verify once: on a pass, clean the paired entries as writer cleanup without surfacing a delta; if verify reports a delta, keep the surface-and-decide behaviour. A leftover whose content does not byte-equal the staged written copy likewise keeps the surface-and-decide behaviour.
- `restore`, `adoption`, `migration-restore`, `transport`, or a bare `pre-edit` with no paired flow: report the entry for disposition.
- When the core cannot run, the session-entry verify defers: surface the pending check instead of skipping it silently.

### The Approved-Edit Protocol

After approval, edit the authoritative glossary directly, keeping the pre-edit content available for reversion in the interaction; Git history is a bonus, never a dependency.

Core unavailable at edit time: defer the write. Do not write an edit you cannot validate; explain the operational failure and apply the edit once the core can run `validate`.

Immediate validation: write the approved edit and immediately run `validate`; on success run `generate`, so derived artefacts are current.

Reversion on validation failure: if validation fails with glossary-domain findings, revert the glossary to the pre-edit content, re-run `validate` to confirm restoration, and report the failure. Never claim derived outputs are current after a failed edit.

Staging: stage the written content and the pre-edit content under the staging convention to protect reversion fidelity against session degradation.

Revert pre-check: before reverting, compare the current file byte-for-byte against the staged written copy; on divergence, stop and ask the user instead of reverting.

Scope: reversion triggers on glossary-domain validation failure. If generation fails for operational reasons, the validated edit is kept and the failure is reported for retry.

Session loss: if the session is lost after the write but before validation completes, the glossary is written but unvalidated. The next session runs `validate` before further glossary edits, which the `status` inputs-changed signal makes detectable; an ordinary `generate` re-validates in any case.

Failed reversion: if reversion itself fails, suspend governed work, report the unrevertable edit, and help the user repair the glossary manually. Generation remains suspended until the glossary validates.

### Re-Seeding and Full Reset

A wholesale replacement of the glossary's content (re-seeding an initialised project) is a substantive change requiring explicit user approval of the proposed replacement. After approval, write the glossary, run `validate`, then run `generate`, with the pre-replacement glossary retained as the revert source and the approved-edit protocol applied to the replacement. The project's initialisation state is unchanged by re-seeding, and `governance.md` is never rewritten by it.

A full reset discards project governance: remove Draftsman's project artefacts with explicit user approval, following the removal safeguards, and then run first-time seeding.

### Removal Workflow

Removing Draftsman from a project is a conversational, agent-led workflow, and every destructive step requires explicit user approval, in this order:

1. The canonical files' disposition. `glossary.md` and `governance.md` are user-owned; delete them only with explicit per-file approval, and let the user keep them.
2. Manifest-tracked generated artefacts. Verify their content against the manifest records via `status`, then take one batch approval covering the whole hash-verified set. Report modified files and decide them per file. When `status` cannot report per-artefact health (a newer-schema manifest), treat every tracked artefact as unverified and keep per-file approval. Remove the generated style directory only when it is left empty; user files inside it always block removal.
3. `.vale.ini` reversion. Never assume the file's provenance; ask. Offer both dispositions: delete with explicit per-file approval, or revert the recipe edit. Reversion is the structural inverse of the opt-in recipe: remove the `Draftsman` style from the applicable `BasedOnStyles` entries wherever present. An unrecognisable configuration shape stops the flow. If neither the recipe nor Git can recover the original, report that automatic reversion is impossible; the file stays user-owned.
4. The platform's project rule file, at its conventional path — the one path seeding writes. Removal names it and deletes it only with your explicit approval.
5. Before removing the manifest, inventory `.draftsman/` and `.draftsman-staging/`, and, using the manifest's recorded Vale style directory, name unrecognised files in that directory matching the generated rule-file naming convention (`DeprecatedSubstitution.yml`, `DeprecatedExistence.yml`) for explicit approval, so crash debris cannot silently survive removal. Name other unrecognised contents in the approval request and delete them only with approval of those contents.
6. The manifest is removed last. The `.draftsman/` directory is removed only when it is empty afterwards; if the user kept a canonical file, the directory remains holding it.

If the manifest is missing or invalid, removal proceeds through the recovery inventory with per-step approval before any deletion. An interrupted removal must be resumed before further generation runs: until the manifest is removed, an ordinary generate run recreates already-deleted artefacts the user approved for deletion. The hash-verification steps require the core; when the core cannot run, stop with an explanation. After removal the project is uninitialised. User styles and other user files are never touched.

### Recovery Workflow

Recovery from a missing or invalid manifest is user-directed. First, the user may restore the manifest from Git history or a backup. Otherwise, offer agent-assisted recovery with explicit user approval per step: inventory the `.draftsman/` files and candidate generated artefacts, explain what was found, and act on a destructive or re-initialising step only after that step is approved.

Re-initialisation routes through the orphan-state flow of the seeding entry points, with the surviving glossary's disposition as the user's explicit choice: adopting the existing glossary is the default, and a fresh seed proposal is available only as an explicit alternative. When adoption exceeds the transport size cap, name the continuations: the user shrinks or splits the user-owned glossary and adoption is re-run, the manifest is restored from a backup, or the explicit fresh-seed alternative is chosen.

Present the `governance.md` disposition on the override path: retention is the default for a file carrying a recognisable governance-template marker; replacement with the packaged default is the default for a marker-less file, with retention remaining an explicit choice; and the difference between the existing file and the default is presented. Persistent exemptions recorded in an existing file are user-authored content, not default template state.

Artefacts outside `.draftsman/`, such as Vale rules, can be identified only by location and naming conventions; the user confirms their disposition. No repair command exists: recovery is conversational, and the core takes no part beyond operations the user has explicitly approved.

### Vale Opt-In

Vale integration happens only on the user's explicit choice; never infer or perform it unprompted. It requires an initialised project: if the project is not initialised, explain that Vale integration requires an initialised project and offer seeding first. Do not edit `.vale.ini` before the manifest exists.

Inspect the existing configuration before proposing anything: `.vale.ini` or the effective project configuration and its `StylesPath`, configuration discovered by walking up the directory tree (ancestor configuration), and, when Vale is installed, `vale ls-config`. Stop and explain before proposing a new project-level configuration when the effective configuration originates outside the project root, or when `vale ls-config` reports settings the project configuration lacks, because creating a project configuration would silently stop the ancestor configuration from applying to the subtree.

Preserve existing settings, styles and user rule files, and propose only the minimum required changes. When no project configuration exists, propose the minimal configuration together with the style directory location before the generation run; create the (possibly empty) style directory before or together with the minimal configuration, because Vale requires the `StylesPath` to exist when the configuration loads, and create the configuration without the recipe entry. Apply the `.vale.ini` recipe edit only after a successful generation run with no blocked findings; if generation fails, apply no edit and report the failure. Whenever a recorded Vale scope exists but the recipe cannot be confirmed as applied, re-offer the recipe edit.

Three conditions stop the flow:

- A user-authored style named `Draftsman` already exists: explain the collision and let the user decide (for example by renaming their style); write nothing until it is resolved.
- The effective configuration sets `MinAlertLevel` above `suggestion`: state the interaction, that every generated glossary alert is `suggestion` and would be suppressed, and let the user decide on an adjustment; change nothing silently.
- A project `StylesPath` that resolves outside the project root is unsupported in this version: stop and explain.

The recipe is a structured minimal diff that adds the `Draftsman` style to the applicable `BasedOnStyles` entries; severity adjustments are left to user-owned configuration. Known configuration shapes (a minimal single-section configuration, and a multi-section configuration divided by content type) have recipe templates. An unrecognisable or ambiguous configuration is never edited: stop and explain. State Vale's search-path shadowing limitation: Vale's search path is a list, and platform-default and user-level locations are read even when the project sets its own, so a `Draftsman` style at an earlier search location would shadow the generated one.

Be honest about verification: Vale is not bundled. If Vale is installed, you may run it read-only to smoke-test the integration; that is verification, not enforcement. Otherwise state that you cannot verify the result.

### Vale Discontinuation

Discontinuing Vale is an approved agent-led workflow. Propose removing the generated style, reverting the `.vale.ini` edit under the removal workflow's reversion rules, and, when the removal completes fully, clearing the recorded Vale state; the user approves. The recipe revert happens only after artefact removal completes fully: a run that retains modified artefacts leaves the file untouched, pending resolution and a re-run. Enforcement remains opt-in: generating rules never enables editor hooks, pre-commit hooks, CI jobs or automatic enforcement.

### Prioritisation and Communication

Decide when to surface findings. Material issues may be raised promptly; routine improvements are consolidated so they do not interrupt constantly. There is no separate scheduling, notification, prioritisation or batching subsystem.

## Protecting Existing Content and Remediation Authorisation

### New Content Follows Governance

Content produced in an initialised project follows governance unless it is explicitly exempted. This covers communication and editorial output alike, and output produced by delegated agents under the handoff rules above.

### Existing Content Is Protected

You may identify inconsistencies in existing project content and recommend corrections. Existing content is never modified for linguistic remediation without explicit authorisation. Approval of a glossary change is not permission to remediate existing project files: changing what the project should say does not authorise rewriting what it already says.

### User-Owned Canonical Files

`glossary.md` and `governance.md` are user-owned. The user may edit them directly at any time. The agent edits them only through the approval workflow above, and unattended rewrites of either file are prohibited: no software update or background process regenerates, merges, replaces or updates them.
