# Known limitations

This page is the complete list of things Draftsman deliberately does not do, cannot do, or does in a way you should know about before it matters. Each entry states the limitation, what you may observe, and what to do about it. Nothing here is hidden behaviour: every entry describes the shipped product as it is.

## 1. Governance is instruction-following, not enforcement

Draftsman's governance mechanism works through instructions the agent follows. It is not a security sandbox and it is not an enforcement layer. It cannot guarantee that external programs, independent agents or higher-priority instructions obey the project's terminology, and there is no deterministic enforcement infrastructure: no hooks wired in as enforcement, no middleware that intercepts output. Native instruction files influence model behaviour; they cannot compel it.

What you may observe: an agent that follows the governance instructions in normal work, but also an external build tool, a separate agent or a platform-level instruction that writes or says something the glossary would prohibit. Nothing in Draftsman stops that from happening, and nothing can detect all of it.

What to do: treat governance as a strong convention the agent honours, not a boundary nothing can cross. The agent-level guarantees (failing closed, never silently falling back) are behavioural commitments the shipped instructions carry, and they are stated as such. If a project genuinely needs deterministic enforcement of terminology in build outputs, that enforcement lives outside Draftsman, in whatever checks your project already runs.

## 2. Vale over-matches terms with non-ASCII word edges

Vale decides word boundaries by asking whether a character is an ASCII word character (letters, digits and the underscore). A term whose first or last character is a non-ASCII word character therefore gets no boundary assertion on that edge, so the generated rule can match inside longer words.

What you may observe: a deprecated term such as `Café` also produces alerts inside `Cafés`, or inside any longer word that contains it. The rule file itself is valid; this is how Vale's word boundaries work, not a generation defect.

What to do: there is no automatic surfacing for this case, so check a deprecated term's edges yourself when the distinction matters — a term with a non-ASCII edge also matches inside plurals and longer words that contain it. If the over-match matters to you, consider whether an ASCII-edged alias or spelling can carry the rule, or accept the extra alerts.

## 3. Replacement terms that cannot generate a suggestion

A deprecated term with a known replacement normally generates a substitution rule whose message names the replacement. Two kinds of replacement text cannot be carried that way: a literal `$` (Vale expands `$` patterns in swap values) and a literal `|` (Vale reads it as a separator of alternatives). A replacement containing a character outside YAML's printable set has the same outcome. In all these cases the term generates no substitution entry.

What you may observe: the deprecated term is still flagged by a plain existence alert, but the alert's suggestion does not name the replacement. Nothing is silently wrong: the agent surfaces such terms when it proposes the glossary entry, before anything is generated.

What to do: when the agent surfaces the term at proposal time, either choose a replacement spelling that avoids the character, or accept that the alert will flag the term without suggesting what to use instead.

## 4. `.draftsman-staging/` is transient scratch

Draftsman stages temporary copies of files under `.draftsman-staging/` while it works: pre-edit copies, staged written content and the transport staging used during seeding. Each operation cleans up the entries it created, and a leftover is reported rather than hidden.

What you may observe: a populated `.draftsman-staging/` directory while an operation runs, or left behind after an interruption. It is scratch state, not project content, and it is never committed by Draftsman.

What to do: it is a matter of preference whether you exclude `.draftsman-staging/` in your own `.gitignore`; excluding it is reasonable. Draftsman never modifies `.gitignore`, so the choice and the file remain yours. See [Project files and Git](governance.md#project-files-and-git).

## 5. Interrupted seeding does not resume

Seeding has no provisional persisted state. There is no pending-entry registry and no resume mechanism: the proposal lives in the conversation, and nothing is written to the project before you approve it.

What you may observe: if the session is interrupted mid-seeding, nothing half-written remains, and the work done so far is gone. In pedantic mode this includes the entry-by-entry approvals you already gave.

What to do: simply restart seeding from the beginning. Because nothing was written, there is nothing to clean up beyond the transient staging scratch that the operation reports.

## 6. Simultaneous operations are not serialised

Draftsman has no file locks or session coordination. Work initiated in one session is serialised softly (delegated subagents are told to leave mutating operations to the primary session), but two independent sessions are not coordinated at all.

What you may observe: if two terminals run mutating Draftsman operations against the same project at the same time, or you run the core by hand while an agent session does the same, the manifest stays consistent with the last completed write, but artefact files from an interleaved run may diverge from it, and one run's report may be misleading.

What to do: avoid simultaneous mutating Draftsman operations against the same project. If an interleaved run happens anyway, Git plus a subsequent generation run reconciles or reports the divergence; that is the documented resolution.

## 7. Term identity is pinned to a Unicode version

Term identity (normalisation, whitespace folding and case-insensitive comparison) uses the Unicode tables the core was built with, pinned to Unicode 15.0.0. The `draftsman version` command reports the effective version, so the pin is verifiable.

What you may observe: the reported Unicode version stays fixed across releases until a deliberate change. A future Unicode change that affects term identity would be a deliberate, announced breaking change, never a silent one; the version number is how you would see it.

What to do: nothing is required of you. If identity semantics ever change, the change rides the project's breaking-change process and is announced, and the migration workflow handles affected projects.

## 8. Formatting-only changes re-fire staleness and conflicts

Artefact state is tracked by hash, and the hash covers bytes. A formatting-only edit, such as changing line endings or removing a trailing newline, changes the hash even though the content means the same thing.

What you may observe: after reformatting `.draftsman/glossary.md` in an editor that changes line endings, the `status` command reports the inputs as changed and the staleness signal fires again, settling after one regeneration run. For generated artefacts the same class of edit (an editor or a Git filter changing line endings on save) produces an ownership conflict instead, because the file no longer matches its recorded hash.

What to do: for the glossary, run the normal maintenance flow and the signal settles. For a generated artefact, do not attempt byte-exact manual restoration: delete the conflicted file and run generation again, which recreates it. That delete-and-regenerate path is the documented resolution.

## 9. Nested workspaces do not inherit governance

Governance belongs to the project root the session is opened at. A session opened at a subdirectory of an initialised project, such as a package directory inside a monorepo, does not receive the enclosing project's governance.

What you may observe: at a nested root the agent reports that the directory is not an initialised Draftsman project, even though an enclosing project is. The enclosing rule file is not loaded and its governance does not apply to the session's work.

What to do: open the session at the project root you actually want governed. When the opened root looks like a subdirectory of an initialised project, the agent confirms with you that this root is the intended one before offering seeding, because seeding a nested root would create a second governance instance over content an enclosing project may already govern.

## 10. A user-owned Vale style can shadow the generated one

Vale's search path is a list: platform-default and user-level style locations are read even when the project sets its own `StylesPath`. If a style named `Draftsman` exists at an earlier search location, Vale may read that one instead of the project's generated style.

What you may observe: generated rules that seem to have no effect, or alerts that do not match the current glossary. The agent cannot fully exclude this by reading configuration, because the search-path behaviour belongs to Vale.

What to do: if you keep a user-owned style named `Draftsman` at a user-level or platform-default location, rename it before opting in. The stop-and-ask collision in the opt-in flow covers a user-authored `Draftsman` style found in the project's own configuration; a style at a user-level or platform-default search location is the case the agent cannot fully detect. If Vale is installed, the agent's read-only smoke test surfaces absent expected alerts, which is the practical detection path.

## 11. Content loss is detected by signal, not by load failure

The agent's verification of the canonical files is a read-and-plausibility check, not a structural validation. A glossary that lost its entries but still has valid document structure looks, at that level, exactly like an intentionally empty one.

What you may observe: governance continues to apply after an accidental truncation or overwrite that emptied the glossary's entries, because the file still parses and reads as a declared-empty glossary. Full structural validation is core work, and the load-time check cannot distinguish the two cases.

What to do: the detection path is the `status` command's inputs-changed signal plus the agent's attention: after an unexpected change to the glossary, run `status` and let the agent compare against what it last knew. If you edit the glossary yourself outside an agent session, mention it at the start of the next session so the change is checked rather than assumed.

## 12. Do not hardlink staging copies to canonical files

The verify operation compares a staged pre-edit copy against the authoritative glossary by path. Path resolution cannot see through a hardlink: a staged copy hardlinked to the canonical glossary file is the same file under another name, and the comparison has nothing real to compare.

What you may observe: nothing, if you follow the normal workflows. The limitation only becomes reachable if a staging copy is created as a hardlink to a canonical file outside the shipped flows.

What to do: do not hardlink staging copies to canonical files. The agent's byte-comparison pre-checks before any revert are the defence against indistinguishable staged content, and they work on ordinary copies.

## 13. Skill replacement and delivery are platform-conditional

Skill replacement (a selected specialist superseding the Draftsman defaults) is logical, decided by the host platform's native selection mechanism; Draftsman does not disable anything. Delivery has two channels: the platform's project rule file and the packaged skills' own session-entry check. Both depend on platform behaviour.

What you may observe: a session in which no Draftsman skill activates and the project rule file is absent (deleted, not loaded, or the platform changed its delivery mechanism) receives governance from neither channel. There is no way for Draftsman to detect that combination from inside the session.

What to do: keep the platform rule file in place, and rely on the session-entry check the packaged skills carry as the second channel. If you suspect a session ran ungoverned, compare its output against the glossary afterwards. The per-platform notes are in the [Claude Code](installation-claude-code.md#platform-notes) and [OpenCode](installation-opencode.md#platform-notes) installation guides.

## 14. Skipping more than one release routes to recovery

Each release carries a migration path from the schema versions its predecessor wrote. A project skipped forward across releases may therefore find that no direct migration exists for the gap it crossed.

What you may observe: an untouched project updated across more than one integration release, whose manifest schema is older than the current core's predecessor version, is refused by the migration operation with a report naming the gap.

What to do: follow the recovery routing the report points to: restore the manifest from Git history or a backup if one exists, or use the agent-assisted recovery workflow, which inventories what is present and asks your approval before each destructive or re-initialising step. Updating one release at a time avoids the situation entirely.
