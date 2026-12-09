# Known Limitations


## 1. Governance Is Instruction-Following, Not Enforcement

Draftsman's governance mechanism works through instructions the agent follows. It is not a security sandbox and it is not an enforcement layer. 

It cannot guarantee that external programs, independent agents or higher-priority instructions obey the project's terminology, and there is no deterministic enforcement infrastructure: no hooks wired in as enforcement, no middleware that intercepts output. Native instruction files only *influence* model behaviour.

You may, for example, observe an agent that follows the governance instructions in normal work. But conversely, an external build tool, a separate agent or a platform-level instruction that writes or says something the glossary would prohibit. Nothing in Draftsman stops that from happening, and nothing can detect all of it.

What to do: treat governance as a strong convention the agent honours, not a boundary nothing can cross. The agent-level guarantees (failing closed, never silently falling back) are behavioural commitments the shipped instructions carry, and they are stated as such. If a project genuinely needs deterministic enforcement of terminology in build outputs, that enforcement lives outside Draftsman, in whatever checks your project already runs.

## 2. `.draftsman-staging/` Is Transient Scratch

Draftsman stages temporary copies of files under `.draftsman-staging/` while it works: the staged input files and restore copies used during seeding. Each operation cleans up the entries it created, and a leftover is reported rather than hidden.

What you may observe: a populated `.draftsman-staging/` directory while an operation runs, or left behind after an interruption. It is scratch state, not project content, and it is never committed by Draftsman.

What to do: it is a matter of preference whether you exclude `.draftsman-staging/` in your own `.gitignore`; excluding it is reasonable. Draftsman never modifies `.gitignore`, so the choice and the file remain yours. See [Project files and Git](governance.md#project-files-and-git).

## 3. Interrupted Seeding Does Not Resume

Seeding has no provisional persisted state. There is no pending-entry registry and no resume mechanism: the proposal lives in the conversation, and nothing is written to the project before you approve it.

What you may observe: if the session is interrupted mid-seeding, nothing half-written remains, and the work done so far is gone. In pedantic mode this includes the entry-by-entry approvals you already gave.

What to do: simply restart seeding from the beginning. Because nothing was written, there is nothing to clean up beyond the transient staging scratch that the operation reports.

## 4. Simultaneous Operations Are Not Serialised

Draftsman has no file locks or session coordination. Work initiated in one session is serialised softly (delegated subagents are told to leave mutating operations to the primary session), but two independent sessions are not coordinated at all.

What you may observe: if two terminals run mutating Draftsman operations against the same project at the same time, or you run the core by hand while an agent session does the same, the manifest stays consistent with the last completed write, but one run's report may be misleading.

What to do: avoid simultaneous mutating Draftsman operations against the same project. If an interleaved run happens anyway, Git plus a subsequent `status` or generation run reports the divergence and lets you resolve it; that is the documented resolution.

## 5. Term Identity Is Pinned to a Unicode Version

Term identity (normalisation, whitespace folding and case-insensitive comparison) uses the Unicode tables the core was built with, pinned to Unicode 15.0.0. The `draftsman version` command reports the effective version, so the pin is verifiable.

What you may observe: the reported Unicode version stays fixed across releases until a deliberate change. A future Unicode change that affects term identity would be a deliberate, announced breaking change, never a silent one; the version number is how you would see it.

What to do: nothing is required of you. If identity semantics ever change, the change rides the project's breaking-change process and is announced.

## 6. Formatting-Only Glossary Changes Re-Fire Staleness

The recorded glossary hash covers bytes. A formatting-only edit, such as changing line endings or removing a trailing newline, changes the hash even though the content means the same thing.

What you may observe: after reformatting `.draftsman/glossary.md` in an editor that changes line endings, the `status` command reports the inputs as changed, and the staleness signal settles after one regeneration run.

What to do: run the normal maintenance flow and the signal settles. Files named by preserved records are user files and are not rewritten; `status` reports their state against the recorded hash.

## 7. Nested Workspaces Do Not Inherit Governance

Governance belongs to the project root the session is opened at. A session opened at a subdirectory of an initialised project, such as a package directory inside a monorepo, does not receive the enclosing project's governance.

What you may observe: at a nested root the agent reports that the directory is not an initialised Draftsman project, even though an enclosing project is. The enclosing rule file is not loaded and its governance does not apply to the session's work.

What to do: open the session at the project root you actually want governed. When the opened root looks like a subdirectory of an initialised project, the agent confirms with you that this root is the intended one before offering seeding, because seeding a nested root would create a second governance instance over content an enclosing project may already govern.

## 8. Content Loss Is Detected by Signal, Not by Load Failure

The agent's verification of the canonical files is a read-and-plausibility check, not a structural validation. A glossary that lost its entries but still has valid document structure looks, at that level, exactly like an intentionally empty one.

What you may observe: governance continues to apply after an accidental truncation or overwrite that emptied the glossary's entries, because the file still parses and reads as a declared-empty glossary. Full structural validation is core work, and the load-time check cannot distinguish the two cases.

What to do: the detection path is the `status` command's inputs-changed signal plus the agent's attention: after an unexpected change to the glossary, run `status` and let the agent compare against what it last knew. If you edit the glossary yourself outside an agent session, mention it at the start of the next session so the change is checked rather than assumed.

## 9. Skill Replacement and Delivery Are Platform-Conditional

Skill replacement (a selected specialist superseding the Draftsman defaults) is logical, decided by the host platform's native selection mechanism; Draftsman does not disable anything. Governance delivery uses a single channel: the platform's project rule file, or its closest native equivalent where the platform offers an always-loaded instruction slot or session-start hook. Delivery is platform-conditional.

What you may observe: a session in which no rule file was delivered (deleted, not loaded, or the platform changed its delivery mechanism) receives no governance. There is no way for Draftsman to detect that from inside the session.

What to do: keep the platform rule file in place. If you suspect a session ran ungoverned, compare its output against the glossary afterwards. The per-platform notes are in the [Claude Code](installation-claude-code.md#platform-support) and [OpenCode](installation-opencode.md#platform-support) installation guides.

## 10. An Older Manifest Schema Routes to Recovery

A manifest whose schema version is older than the core's supported version has no in-core migration path and is treated exactly like an unknown schema version.

What to do: follow the recovery routing the report points to: restore the manifest from Git history or a backup if one exists, or use the agent-assisted recovery workflow, which inventories what is present and asks your approval before each destructive or re-initialising step.

## 11. Records From Earlier Versions Are Inert

Draftsman v1 generates no files. A manifest written by an earlier version may still carry artefact records and a recorded validator configuration. Those records are preserved verbatim as unknown kinds, and the core never touches them or the files they name.

What you may observe: `status` lists each preserved record with `action: none` and its cheap health (`match`, `changed`, `missing`, or `non-regular`). A changed or missing file is a report, not a conflict; the core never repairs, recreates or removes it. Duplicate preserved records simply produce duplicate entries.

What to do: treat the files as ordinary user files. Keep, edit or delete them as you wish; `status` continues to report their state against the recorded hash. The observation is bound to the project root lexically, so a crafted recorded path can alias a file outside the project for this read-only check. To stop the records being reported, use the user-directed recovery workflow to remove the manifest and re-initialise; the core offers no record-dropping operation.

## 12. Platform Facts Are Delivered Through the Rule File

The integration's platform facts (how to invoke the core, where the rule file lives, how to hand off initialisation) are delivered in one place per project: the managed block inside the platform rule file. Three consequences are worth knowing.

When you seed, the agent reads the packaged rule-file template to get those facts, because the project rule file does not exist yet. If a broken installation leaves the template or its block unreadable, seeding stops and reports an integration issue rather than reconstructing the facts from memory.

A rule file without a recognisable managed block carries no platform facts at all. Do not patch it by hand and do not expect the agent to splice one in: it reports the state and offers the approved whole-file re-creation described in the [governance guide](governance.md#updates-and-existing-projects). Re-seeding, or removal and re-initialisation, are the other routes.

The rule file keeps its anchor expressions symbolic (for example `${CLAUDE_PLUGIN_ROOT}` or `<package root>`). When the host has not substituted the expression, the agent resolves it from the installed integration before invoking the core. Rendering the path at seed time would stop the seeded file from being a byte copy of the packaged template and would tie the block refresh to where the project was installed.
