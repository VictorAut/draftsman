<!-- draftsman:governance-template v1 -->

This file is the project's governance contract: it defines how the glossary is interpreted, applied and maintained. It is user-owned. You may edit and extend it directly at any time; an agent edits it only with your explicit approval of the edit, and no software update rewrites, merges or replaces it. The project's terminology itself lives in `.draftsman/glossary.md`, which this contract governs.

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

A leftover `written` staging entry whose sidecar records the autonomous flow mandates a verify run at session entry. A reported delta at session entry is surfaced to the user, never mechanically reverted; a missing pre-edit copy makes the leftover unattributable scratch requiring disposition. When the authoritative file byte-equals the staged written content, run verify once and, on a pass, clean the paired entries as writer cleanup. The session-entry check in the packaged skills carries the full handling.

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

### Prioritisation and Communication

Decide when to surface findings. Material issues may be raised promptly; routine improvements are consolidated so they do not interrupt constantly. There is no separate scheduling, notification, prioritisation or batching subsystem.

## Protecting Existing Content and Remediation Authorisation

### New Content Follows Governance

Content produced in an initialised project follows governance unless it is explicitly exempted. This covers communication and editorial output alike, and output produced by delegated agents under the handoff rules above.

### Existing Content Is Protected

You may identify inconsistencies in existing project content and recommend corrections. Existing content is never modified for linguistic remediation without explicit authorisation. Approval of a glossary change is not permission to remediate existing project files: changing what the project should say does not authorise rewriting what it already says.

### User-Owned Canonical Files

`glossary.md` and `governance.md` are user-owned. The user may edit them directly at any time. The agent edits them only through the approval workflow above, and unattended rewrites of either file are prohibited: no software update or background process regenerates, merges, replaces or updates them.
