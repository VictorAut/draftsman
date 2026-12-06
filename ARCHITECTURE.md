# Draftsman — Architecture and Design Specification

**Document status:** Architecture baseline for implementation planning  
**Version:** 0.1 (as amended through decision AD-242)  
**Date:** 3 December 2026, amended 6 December 2026  
**Requirements baseline:** *Draftsman Product Requirements Specification v0.3*, 2 December 2026  
**Companion documents:** `DECISIONS.md` (architecture decision register), `REQUIREMENTS.md` (requirements traceability)  
**Purpose:** Define the system architecture, component responsibilities, interfaces, project artefacts, workflows, operational behaviour and constraints for implementation.

---

## Document conventions

This document is the primary architecture and design specification for Draftsman. It consolidates the architecture decisions made after the requirements baseline and is intended to provide sufficient context for implementation by Claude Code and other coding agents.

It deliberately does not prescribe every low-level implementation detail. Where a decision can safely be made during implementation without changing the architecture or user-visible behaviour, it is left to the implementation team.

The words **MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT** and **MAY** express requirement strength:

- **MUST / MUST NOT:** required for architectural or product correctness.
- **SHOULD / SHOULD NOT:** expected default; deviations require a concrete reason.
- **MAY:** permitted, but not required.

### Authority and change control

1. The Product Requirements Specification v0.3 is the authoritative product-requirements baseline.
2. This document defines the agreed architecture for satisfying those requirements.
3. Architecture decisions are recorded in the companion register `DECISIONS.md` (Section 22). This consolidated specification is the practical reference; individual conversation messages are not implementation instructions.
4. A concrete contradiction, platform limitation or feasibility issue may justify revisiting a decision. A preference for a different implementation is not, by itself, sufficient.
5. Changes to requirements must be recorded as requirement changes. Changes to architecture must be recorded as architecture decisions. Neither should be silently introduced by implementation agents.

The initial implementation is deliberately Linux-only and uses Claude Code and OpenCode as the reference agent integrations. Cross-platform design remains a goal, not an initial delivery commitment.

---

# 1. Executive summary

Draftsman is a lightweight language-governance framework for AI agents. It provides two user-facing capability domains—**user communication** and **editorial standards**—whose default skills are independently replaceable, under an optional, project-specific **linguistic governance meta-domain**.

The architecture is primarily agent-native. The host agent platform is responsible for skills, contextual activation, interaction, semantic reasoning and conversational workflows. Draftsman does not build a general-purpose skill manager, orchestration engine, memory system, service or daemon.

A small platform-independent deterministic core, implemented in Rust and distributed as a standalone Linux executable, performs operations where deterministic behaviour matters: parsing and validating the approved glossary, checking project state and generated artefact ownership, and producing reproducible derived artefacts such as optional Vale rules.

Project governance is not created merely by installing or using Draftsman's skills. It begins only after the user explicitly initiates and approves glossary seeding. Once initialised, canonical project knowledge and governance instructions are stored in ordinary, inspectable Markdown files under `.draftsman/`. They are intended to be committed to Git by default, but Draftsman neither requires Git nor modifies `.gitignore`.

The principal architectural separation is:

- **Agent-native layer:** investigates, reasons, proposes, asks, obtains approval, applies governance, selects skills and manages conversational workflows.
- **Deterministic core:** validates and mechanically processes already-established linguistic knowledge and safely generates derived artefacts.
- **Native platform adapter:** packages Draftsman's skills, loads project governance through the host's instruction mechanisms, resolves the project root and invokes the core.

The core processes linguistic decisions; it does not make them.

## 1.1 Architecture at a glance

```text
                         USER
                          |
                          v
              HOST AGENT PLATFORM
           (Claude Code + OpenCode first)
                          |
             +------------+------------+
             |                         |
             v                         v
       USER-COMMUNICATION        EDITORIAL-STANDARD
            SKILLS                    SKILLS
             |                         |
             +------------+------------+
                          |
                          v
             LINGUISTIC GOVERNANCE
                META-DOMAIN
              (when initialised)
                          |
                +---------+---------+
                |                   |
                v                   v
        governance.md           glossary.md
        instructions        authoritative knowledge
                |                   |
                +---------+---------+
                          |
                          v
               NATIVE PLATFORM ADAPTER
          project instructions / skill packaging
           explicit project root / subprocess call
                          |
                          v
              DETERMINISTIC RUST CORE
          validate | generate | status | version
                          |
             +------------+------------+
             |                         |
             v                         v
        MANIFEST AND              OPTIONAL VALE
        GENERATED OUTPUTS         RULE GENERATION
```

The diagram is conceptual. Governance is an overarching meta-domain, not a third skill collection or a runtime service. The host platform remains responsible for model execution and skill activation.

---

# 2. Product and conceptual model

## 2.1 Two capability domains

### User communication

This domain governs how the agent communicates directly with the user. Draftsman distributes multiple focused default communication skills covering different communication styles, tones, levels of detail and interaction approaches.

Exactly one member of the default communication family governs whenever the fallback family governs; the full replacement semantics, including the explicit-invocation carve-out, are normative in Section 5.1.2.

### Editorial standards

This domain governs how the agent produces persistent written artefacts. Draftsman distributes multiple focused editorial skills for content types, audiences and writing contexts. Multiple editorial skills may operate together where their scopes are compatible.

Editorial skills remain independently usable. A specialist editorial skill can replace a Draftsman default or complement another compatible editorial skill. Replacement mirrors the family mechanism normative in Section 5.1.2: when the host agent's selection makes a relevant specialist editorial skill govern a task, the overlapping Draftsman default must not deliberately contribute competing instructions for that task's scope — the overlap is surfaced — and the default remains available otherwise; skill descriptions document this fallback role (documented-behaviour, Section 19).

## 2.2 Linguistic governance meta-domain

Linguistic governance is the overarching authority that establishes project-specific linguistic knowledge and constrains language production across both capability domains.

It is not a third user-facing skill domain and is not activated or deactivated like an individual skill. Once the user has explicitly initialised and approved project governance, it applies continuously to relevant language-producing work in that project, including:

- user-facing communication;
- editorial output;
- Draftsman's default skills;
- independently installed specialist skills; and
- other language-producing capabilities operating through the integrated agent.

Governance constrains linguistic choices without replacing the purpose, style, editorial methodology or functionality of the underlying skills. A replacement skill does not bypass project governance.

The hierarchy is:

1. **Host and higher-priority instructions:** platform policy, system instructions and other higher-priority constraints remain authoritative.
2. **Project linguistic governance:** establishes the project's approved terminology and linguistic constraints.
3. **Capability domains:** provide communication and editorial behaviour within those constraints.
4. **Individual skills:** provide focused styles, procedures and methods within their domains.

Explicit user-authorised exemptions are recognised within the scope the user specifies. An exemption does not silently alter the glossary.

## 2.3 Progressive governance

The two capability domains can be used independently or together without project governance. Installing Draftsman does not require a project glossary and must not create `.draftsman/` or other project-specific governance files.

Project governance is optional and begins only after explicit glossary seeding and approval. This distinction is fundamental: skills are lightweight capabilities; project governance is an explicitly initialised body of persistent project knowledge and instructions.

---

# 3. Architectural principles

The following principles govern design and implementation choices.

| Principle | Architectural consequence |
|---|---|
| Governance first | Approved project terminology constrains all relevant skills and language-producing work. |
| Lightweight capabilities | Skills are focused instruction packages, not applications or services. |
| Interchangeability | Draftsman's defaults are replaceable; they are not mandatory layers. |
| Human authority | The agent proposes and applies governance; the user controls substantive linguistic decisions. |
| Progressive governance | Persistent project governance requires explicit initialisation. |
| Minimal opinionation | Avoid unnecessary configuration, registries, frameworks and abstractions. |
| User-owned knowledge | The glossary and governance instructions remain directly editable project files. |
| Native orchestration | The host platform manages skills and the agent performs contextual reasoning. |
| Transparent behaviour | Activation, conflicts, governance state and failures should be understandable. |
| Ecosystem interoperability | Draftsman complements host capabilities and independent specialist skills. |
| Selective application | Only applicable skill instructions should influence a task. |
| Separation of concerns | Communication, editorial standards, governance, platform integration and deterministic processing remain distinct. |
| Low cognitive overhead | Normal use requires few commands, settings and manual management steps. |
| Fail safely | Failed or uncertain operations must not be presented as successful or silently overwrite user data. |

---

# 4. System context and scope

## 4.1 Initial system context

The initial release consists of:

1. **Two primary integration packages** — Claude Code and OpenCode — each containing Draftsman's default communication and editorial skills, native workflows and the bundled core executable.
2. **One platform-independent Rust core**, invoked locally as a subprocess.
3. **Project-specific artefacts**, created only after successful governance initialisation.

Claude Code and OpenCode are the reference integrations. Other agent platforms—such as Codex, Gemini CLI and Cursor—are future integrations. Each future integration should use its platform's native mechanisms and the same conceptual core contract, but need not share Claude Code's internal file structure.

Initial operating-system support is Linux only, with x86-64 as the initial target architecture. ARM64, macOS and Windows support are deferred. The architecture should not unnecessarily prevent future support, but no compatibility commitment is made for those targets in the first release.

## 4.2 In scope

- Default user-communication and editorial-standard skills.
- Independent use and replacement of those skills.
- Contextual activation using native host-agent capabilities.
- Explicit skill invocation and explicit-only operation where supported.
- Agent-native initialisation, observation, review and governance workflows.
- Project glossary and governance instructions.
- Deterministic glossary parsing and integrity validation.
- Deterministic generation and safe ownership tracking of derived artefacts.
- Optional Vale integration and glossary-derived rules.
- A small public CLI and machine-readable integration output.
- A thin Claude Code reference adapter and bundled Linux executable.
- A thin OpenCode reference adapter using the same core and skill catalogue.

## 4.3 Explicitly out of scope initially

- A general-purpose skill manager or plugin inventory.
- A Draftsman-owned skill activation engine or dependency resolver.
- A separate user-preference or general-purpose memory system.
- A network service, daemon, background watcher or scheduled monitor.
- A general migration framework.
- A central installer or Draftsman package manager.
- Automatic adoption of an existing glossary.
- Automatic modification of existing project content for linguistic remediation.
- Automatic Vale enforcement.
- Editorial-style enforcement initiated by Draftsman; glossary-derived Vale rules run only when the user chooses to run Vale (Section 13.5). The read-only Vale smoke test within an approved opt-in (Section 13.3) is verification, not enforcement, and is permitted.
- Additional external validators beyond Vale.
- Windows, macOS or guaranteed ARM64 support in the initial release.
- Mandatory Git integration.

---

# 5. Component architecture and responsibilities

## 5.1 Agent-native capability layer

The capability layer consists of Draftsman's skills and conversational workflows running inside the host agent.

It owns:

- contextual interpretation of a task;
- choosing applicable Draftsman skills through native platform facilities;
- identifying and invoking compatible complementary skills;
- recognising likely conflicts between independent skills;
- investigating project sources;
- discovering and interpreting terminology;
- distinguishing observation, inference, recommendation and uncertainty;
- proposing and explaining glossary entries or changes;
- obtaining user approval;
- observing language use during normal work;
- deciding when findings warrant immediate attention or can be consolidated;
- applying approved governance to new output;
- recommending remediation of existing content; and
- coordinating deterministic core operations.

The agent-native layer does not implement a general skill manager, semantic glossary parser, independent memory store or deterministic file-generation engine.

### 5.1.1 Default skills

The integration packages both capability domains together. The skills remain independently usable, independently replaceable and independently disableable through the host platform's normal mechanisms where supported.

The default communication collection provides alternative communication behaviours as one fallback family; its replacement semantics are normative in Section 5.1.2. The default editorial collection provides complementary editorial behaviours whose scopes can coexist.

The default catalogue is a fixed architecture decision:

Communication — one fallback family; exactly one member governs an interaction:

| Skill | Scope |
|---|---|
| `concise-communication` | Terse, direct answers; minimal preamble; one idea per sentence. |
| `structured-communication` | Organised technical depth: headings, step-by-step walkthroughs, explicit caveats. |
| `accessible-communication` | Plain-language, explanatory tone for non-specialist audiences. |

Editorial — complementary; scopes coexist:

| Skill | Scope |
|---|---|
| `technical-documentation` | READMEs, API references, design and architecture documents. |
| `user-facing-prose` | End-user guides, announcements, onboarding text; low jargon. |
| `commit-and-review-writing` | Commit messages, PR descriptions, code-review comments. |

Final natural-language descriptions remain content design (Section 20.4).

A skill definition should be focused and easy to understand. Its description should communicate its purpose and intended context clearly enough for the host agent to decide when it may be relevant. The initial implementation should not introduce a custom machine-readable taxonomy or metadata schema unless experience proves natural-language descriptions insufficient.

### 5.1.2 Skill replacement semantics

Draftsman's default communication skills are fallbacks. Specialist communication skills are preferred when a relevant specialist has been selected by the host agent's native skill mechanism.

The three default communication skills form one fallback family. Exactly one member governs an interaction whenever the family governs. A selected relevant specialist supersedes the whole family, not an individual member, for agent-initiated contribution; the family remains available when no relevant specialist is selected. An explicit user invocation of a family member governs that interaction instead of any contextual selection (Section 5.1.4 defines the detection signal); an explicitly invoked specialist governs likewise, and an explicit-vs-explicit conflict is surfaced rather than resolved. Superseded defaults must not deliberately contribute competing communication instructions alongside a selected relevant specialist — an agent-level guarantee (Section 10.4), not a deterministic enforcement outcome.

Replacement is **logical**, not physical:

- Draftsman does not disable, uninstall or modify an independently installed plugin.
- When the agent selects a relevant specialist communication skill, it must not deliberately apply the competing Draftsman default alongside it — unless the user explicitly invokes a family member, which governs that interaction per Section 5.1.4.
- The default remains available as a fallback when no relevant specialist is selected.
- If the host platform natively provides replacement or precedence semantics, the adapter should use them.
- If the host platform does not provide such a mechanism, the agent follows the logical fallback rule through its instructions and native skill selection.
- If competing specialist skills cannot be resolved by the host platform or agent with reasonable confidence, the ambiguity is surfaced. Draftsman does not invent an arbitrary winner.

Installing a specialist plugin does not itself guarantee that the host platform physically disables a Draftsman skill. The intended behaviour is that a selected, relevant specialist skill supersedes the fallback. Platform limitations must be documented honestly.

For Claude Code, plugin skills are namespaced and can coexist. Claude Code makes skill descriptions available for contextual selection and loads full skill instructions when a skill is invoked. Therefore, Draftsman's Claude Code integration must communicate the fallback role clearly in its skill descriptions and instructions. The agent's contextual choice is not a deterministic plugin-disable operation. See the platform references in Section 23.

### 5.1.3 Complementary skills and conflicts

The host platform remains responsible for activation and precedence between independently installed specialist skills. Draftsman may:

- recommend relevant complementary skills;
- describe optional or required dependencies in the skill's natural-language instructions;
- infer useful combinations from task context;
- identify apparent scope overlap; and
- explain meaningful conflicts.

Draftsman does not build a dependency resolver, global skill registry or arbitration engine. User overrides remain possible. If a user overrides a dependency or chooses incompatible specialist skills, the agent may explain the resulting limitation but must not block the user merely because its recommendation was not followed.

### 5.1.4 Explicit-only operation

Users must be able to request explicit-only skill activation, disabling automatic activation of complementary skills. Where the host platform offers a native setting, use it. Otherwise, treat this as an instruction in the current agent interaction. An explicit user invocation means an invocation the user entered directly in the interaction; an explicitly invoked specialist governs likewise, and an explicit-vs-explicit conflict is surfaced rather than resolved. Draftsman does not persist a separate user preference database or add a general configuration file.

### 5.1.5 Activation visibility and diagnostics

Normal operation should make materially relevant skill activation understandable without constant commentary. A concise indication is appropriate when a non-obvious selection, replacement or conflict materially affects the response or output.

Detailed explanations of why a skill was selected, what other skills were considered, and how instructions were combined are provided conversationally on request, using the host platform's available inspection facilities. Draftsman does not introduce a separate diagnostic service or public CLI command for runtime skill selection. `draftsman status` reports core and project artefact state, not the agent's complete live skill state.

## 5.2 Linguistic governance layer

The governance layer is conceptually overarching and is delivered through canonical project artefacts plus native platform instructions.

It consists of:

- `.draftsman/governance.md`: canonical user-editable governance instructions;
- `.draftsman/glossary.md`: authoritative project-specific linguistic knowledge;
- `.draftsman/manifest.json`: machine-managed initialisation, version and generated-artefact metadata; and
- thin native project-level integration instructions created by the platform adapter as part of initialisation, before the manifest commit.

The governance layer is not a separate process. The host agent loads and applies its instructions and the complete compact glossary.

### 5.2.1 Governance authority

Once initialised, governance applies across both capability domains and relevant specialist skills. It establishes approved terminology and project-specific linguistic constraints; it does not dictate all aspects of style or editorial methodology.

Host platform and higher-priority system instructions remain authoritative. Within those boundaries, project governance has precedence over individual skills.

### 5.2.2 Canonical governance instructions

`governance.md` defines how agents interpret, apply and maintain the glossary, handle exemptions, distinguish established knowledge from inference, propose changes, obtain approval and protect existing project content.

The file is user-owned after creation. Users may directly edit and extend it. All agent edits to `governance.md` require explicit user approval of the edit — such as recording an approved persistent exemption (Section 9.6) — and unattended software-driven rewrites remain prohibited; Draftsman must not automatically regenerate, merge, replace or update it in existing projects. New projects receive the current default version; existing projects retain their version until the user chooses to edit it. The default template's first line is the version marker: `<!-- draftsman:governance-template v1 -->` (Section 6.7).

The default `governance.md` template carries the governance contract. Its required sections are fixed:

1. Applying the glossary — interpretation, authority and precedence;
2. Refresh and fail-closed obligations, referencing Sections 5.2.3 and 10.4;
3. Exemptions, including the persistent-exemptions user section (Section 9.6);
4. Proposals, evidence and the approval workflow (Sections 9.2–9.3);
5. Protecting existing content and remediation authorisation (Section 9.5).

Final template prose is content design (Section 20.4).

### 5.2.3 Glossary loading and freshness

When governance is active, the agent has access to the complete glossary rather than a retrieval or indexing subsystem. The glossary is intended to remain compact and directly readable. The adapter should direct the agent to load the canonical file at project-session entry and refresh it after observed changes before continuing governed work.

Loading is complete only when the whole file has been read. The agent must not truncate, summarise or partially load a canonical file for governed work: governed output is never produced from a partial load. As a soft guideline, the glossary should remain small enough to load in full at session entry — indicatively, low hundreds of entries. If the complete glossary cannot be loaded within the session context, this is a load failure and governance fails closed; it is not a reason to work from a summary. No core-enforced size limit is introduced in v1. One repair path stays open inside the suspension: glossary-maintenance edits whose purpose is to reduce, split or restructure the glossary are permitted on a glossary that fails complete load — the agent proposes them, the user approves, and the standard approved-edit protocol applies: user approval, `validate`, `generate`, revert on glossary-domain validation failure. The `verify` identity check is not part of this path: it applies only to autonomous edits, and a maintenance edit's whole purpose is to change the parsed-term multisets, so running verify against it would mechanically revert the approved repair. Targeted inspection of the glossary's content to construct such a maintenance proposal is permitted and is not a partial load for governance: it produces no governed output. The integrity guarantees live in the core, not in the agent's complete load, so an unloadable glossary has an agent-mediated path back to a loadable one.

There is no file watcher or cache-invalidation service. Two refresh moments therefore apply:

1. the agent refreshes the canonical files after observed changes, as above; and
2. the agent re-reads the complete canonical `governance.md` and `glossary.md` before making any glossary edit and before writing or modifying persistent user-facing documents — documentation, reports, prose deliverables and other language-producing output whose content the glossary and governance instructions govern. This catches external edits that no one observed before governed output is produced. The re-read before glossary edits does not apply to the maintenance-repair path below: a glossary that fails complete load cannot be completely re-read, so the repair path substitutes targeted inspection plus the approved-edit protocol for the re-read. Commit messages, PR descriptions, code-review comments, source code and configuration files are governed outputs but high-frequency writes: they are covered by the session-loaded glossary together with the refresh-after-observed-change rule in moment 1, because a full re-read before each of the many such writes a normal task performs would be a guarantee the runtime cannot reliably uphold. Governance still applies to all language-producing work; user-facing documents are always in scope. Like every agent-level guarantee, the re-read obligation is not mechanically enforced and a breach is not detectable by the system — a documented limitation consistent with Section 10.4. Staging scratch (Section 12.5) may persist across interactions until its flow cleans it and is not in scope. The cost scales with the glossary's size, which the soft size guideline above keeps small in practice.

Conversational governed output relies on the session-loaded glossary; a re-read before every reply is not required. After an observed external glossary edit, the agent proposes regeneration rather than running it unprompted; the `status` inputs-changed finding is the signal. The glossary has no core-enforced loading limit: the 16 MiB cap in Section 8.4 bounds the initialisation transport only.

Agent-level verification means: both canonical files exist, were read in full, and are structurally plausible as read. The glossary shows recognisable entries when it contains entries; a zero-entry glossary is the declared-empty case only when the file has parseable document structure, and an empty or whitespace-only file is a verification failure. A glossary that lost its entries but retains structure is indistinguishable from an intentionally empty one at this level; content loss is detected through the `status` inputs-changed signal and the agent's attention, not through verification failure — a documented limitation. `governance.md`'s plausibility test is non-empty; content loss there is likewise a documented limitation. Full structural validation remains core work (`validate`) and is not required for governance to count as active. If the canonical governance instructions or glossary cannot be loaded or verified in this sense, the agent must not claim governance is being applied. Governed project work and production of governed artefacts are suspended until the issue is resolved. Ordinary conversation and troubleshooting can continue.

## 5.3 Native platform adapter

Each host platform has a thin, independently maintained adapter. The adapter is responsible for:

- native packaging of skills and conversational workflows;
- native project-level delivery of governance instructions;
- obtaining the active project/workspace root from the host platform;
- passing the project root explicitly to the core;
- invoking the bundled executable as a local process;
- requesting JSON output from the core;
- translating core results into agent-readable context; and
- declaring and checking core compatibility.

The adapter must not contain project-specific semantic reasoning or a second implementation of deterministic core logic.

The initial reference adapters are Claude Code (Section 10.2) and OpenCode (Section 10.2a). Other platform adapters should be independently designed around their own native instruction, skill and plugin conventions. Behavioural parity is the goal; structural parity is not required.

## 5.4 Deterministic Rust core

The core is a small, platform-independent Rust executable. It runs locally and synchronously as a subprocess when an integration needs deterministic processing.

The core owns mechanical operations over established data:

- parsing the known structure of `glossary.md`;
- validating glossary structure and declared relationships;
- identifying duplicate canonical terms and aliases;
- validating known status values and required sections;
- checking explicit references where the schema defines them;
- reading and validating the Draftsman manifest;
- checking generated-artefact hashes, missing files and stale outputs;
- generating deterministic, glossary-derived artefacts;
- safely writing, updating and removing only Draftsman-owned generated files (with the named initialisation and approved-migration exceptions of Section 12.1);
- reporting project state and compatibility; and
- performing mechanical transformations for any specifically approved future migration (Section 15.3), and verifying glossary identity between a staged pre-edit copy and the authoritative glossary (Section 9.3);

The core does **not**:

- investigate project content for terminology;
- decide whether two concepts are semantically identical;
- determine whether a term is correct or preferable;
- create or approve glossary proposals;
- ask users questions;
- decide when to report observations;
- apply communication or editorial skills;
- resolve skill conflicts; or
- independently decide governance exemptions.

It validates the representation of linguistic decisions, not the decisions themselves. Its writes are confined per Sections 12.1 and 17, whose named exceptions are the internal initialisation and approved-migration subcommands.

## 5.5 External validator: Vale

Vale is an optional validation integration. Governance works without it. Users explicitly choose whether to set it up and whether to run enforcement.

Draftsman generates terminology rules from established glossary knowledge only. It does not derive general editorial rules from the glossary. Generating Vale rules does not automatically enable Vale execution, editor integration, pre-commit hooks or CI enforcement.

Vale remains independently installable and operable through its normal tools. Draftsman does not bundle Vale or require it to be installed for communication, editorial skills, governance or glossary maintenance.

---

# 6. Project artefacts, ownership and lifecycle

## 6.1 Initialised project structure

The conceptual structure is:

```text
project-root/
├── .draftsman/
│   ├── glossary.md
│   ├── governance.md
│   └── manifest.json
│
├── .claude/                         # Claude Code only
│   └── rules/
│       └── draftsman.md              # thin native integration instruction
│
├── .vale.ini                        # only when user opts into Vale
└── <configured Vale StylesPath>/
    └── Draftsman/                    # only when user opts into Vale
        └── <generated rules>
```

This is illustrative. A project does not need `.claude/` or Vale artefacts unless the corresponding integration is in use. The Vale rule directory is placed under the project's configured Vale `StylesPath`; it is not assumed to be `.vale/` if the project already uses a different path.

## 6.2 Artefact ownership classes

Ownership must be clear so Draftsman does not overwrite user-managed material.

| Artefact | Owner | Behaviour |
|---|---|---|
| `glossary.md` | User/project | Authoritative, directly editable; substantive changes require user approval. |
| `governance.md` | User/project | Canonical, directly editable; never automatically regenerated or merged. |
| `manifest.json` | Draftsman core | Machine-managed; records initialisation, format/version and generated-artefact ownership. |
| Native integration instruction file | Platform adapter / project | Small platform-specific integration file; created only after seeding; conflicts are preserved and surfaced. |
| Generated Vale rule files | Draftsman core | Deterministically generated; hash-protected; user changes cause a conflict rather than silent overwrite. |
| `.vale.ini` | User/project | Existing configuration is preserved; any integration edit is explicit, minimal and approved. Once present it remains user-managed. |
| `.draftsman-staging/` | Draftsman scratch (agent and core) | Transient staging under Section 12.5; each writer cleans its own entries; populated leftovers are reported and removed only with explicit approval — except entries whose paired session-entry verify passes, which are mechanically resolvable scratch cleaned as writer cleanup (Section 9.3). |
| User-authored Vale rules/styles | User/project | Never overwritten or deleted by Draftsman generation. |

The manifest is not a source of linguistic knowledge and should not become a general project configuration file. It records only the operational state required to identify initialisation and safely manage core-generated artefacts. Native platform instruction files are platform-adapter artefacts, not core-generated outputs; each adapter must avoid overwriting pre-existing user files and use its native mechanisms to detect or report missing integration where practical.

## 6.3 Files before governance initialisation

Before explicit seeding:

- Draftsman's communication and editorial skills are usable.
- No `.draftsman/` directory or project-specific governance state is created.
- No project-level governance instruction is installed.
- Optional Vale setup is not inferred or performed.

Installing or updating the integration must not implicitly initialise a project.

## 6.4 Git behaviour

Project artefacts are ordinary files and are intended to be committed to Git by default. Draftsman does not require a Git repository, inspect Git state as a prerequisite, or modify `.gitignore` automatically.

Users may exclude any files through their own Git workflow. Documentation should briefly identify the files and directories that can be excluded. Git history may provide useful provenance when available, but Draftsman must work without Git and does not create a separate mandatory history register.

## 6.5 Initialisation state

Initialisation state is explicitly represented in the manifest, which is the sole persistent initialisation marker. A valid manifest in an initialised state means the project is initialised; the absence or invalidity of that manifest means the project is not initialised, whatever other files exist. One scoping exception: a manifest whose `schema_version` is newer than the core's supported version is invalid for mutations only (Section 12.2) — it remains valid evidence that the project is initialised, the project stays governed with mutations refused, and the Section 16.5 recovery routing does not apply. There is no persistent provisional state.

A project is considered initialised only when:

1. the user has completed the approval process for the glossary;
2. the canonical glossary and governance instructions have been written;
3. the manifest has been committed in a valid initialised state; and
4. required native integration artefacts for the chosen platform have been created successfully.

Conditions 1, 2 and 4 are verified as part of the initialisation operation, before the manifest is committed. Afterwards the manifest is the persistent record of initialisation; the presence of canonical files is observable through `status`, and the presence of integration artefacts through the adapter's native mechanisms where practical (Section 6.2).

Optional Vale integration is separate and is not a prerequisite for governance activation.

## 6.6 Atomic initialisation

Seeding is a one-shot operation. No provisional glossary file under `.draftsman/` or any persistent project location is persisted; transient scratch staging under `.draftsman-staging/` (Section 12.5) is permitted and is cleaned on success or reported when left populated.

The agent conducts the investigation and approval workflow before writing authoritative project artefacts. If the process is interrupted before approval completes, the unpersisted proposal is discarded and the user restarts seeding.

Once approval is complete, initialisation runs as a staged, manifest-last operation. Newly created files are written first; the manifest's initialised state is written last and is the single commit point. The filesystem provides no multi-file transaction, so atomicity is best effort:

- Writes are staged so that a failure before the commit point leaves no valid initialised manifest.
- If a write or validation step fails, newly created files are rolled back where practical, pre-existing user-managed artefacts are left untouched (outside the canonical set; on the override path, pre-existing canonical files are staged and restorable), and the failure is reported.
- If rollback is incomplete, the report names exactly which files remain and their state.
- Orphaned files from an interrupted or failed initialisation may remain on disk. Because no valid initialised manifest exists, the project is not initialised: governed operations stop safely, and the next seeding attempt applies the pre-existing-state rules in Section 8.1. Each flow cleans its own paired staging entries at its terminal outcome, so only interrupted flows leave leftovers.

The adapter owns its own artefact: if the coordinated operation fails after the native rule file was created, the adapter removes it and names the outcome in the failure report.

The system must never represent a partially completed initialisation as initialised or successful. The successful-initialisation report names `.draftsman-staging/` once as transient scratch that the user may exclude in their own `.gitignore`; Draftsman never modifies `.gitignore` (Section 6.4).

## 6.7 User-owned governance across updates

Existing `governance.md` files are never automatically updated, merged or rewritten by a Draftsman software update. A newer default may be made available or mentioned to the user, but the user decides whether and how to incorporate it. The mechanism is stateless: the default `governance.md` template carries the version marker `<!-- draftsman:governance-template v1 -->`; when the agent observes that a project's marker is older than the installed integration's default — the integer after `v` compared numerically — it may mention the newer default. The installed default's marker version reaches the agent as packaging metadata or by reading the packaged template file's own marker; when neither is available, the mention mechanism proposes nothing, mirroring the rule-file rewrite's silence on absent metadata (Section 14.5). A `governance.md` file carries a **recognisable governance-template marker** when its initial non-whitespace content begins with the fixed token `<!-- draftsman:governance-template`; a token appearing elsewhere in the file is not recognisable, matching the core's stream-2 prefix check (Section 8.4). A project with no recognisable marker is left alone unless a governance update is explicitly being discussed. It never merges or replaces the file unasked.

Glossary format evolution is backward-compatible wherever reasonably practical. An existing glossary must not need migration merely to receive a software update.

## 6.8 Removal

Removing Draftsman from a project is a conversational, agent-led workflow; no CLI command is added for it. Every destructive step requires explicit user approval. The workflow preserves ownership information to the end:

1. The user decides the disposition of `glossary.md` and `governance.md`. They are user-owned and are deleted only with explicit per-file approval; the user may keep them.
2. Manifest-tracked generated artefacts are removed after their content is verified against the manifest records, using `status` output. Removal of hash-matching generated artefacts is performed agent-side after the verification, with one batch approval covering the whole hash-verified set — the verification already established each file is a core-generated artefact, so per-file prompting would add approvals without adding information. Modified files are reported and the user decides, with deletion again approved per file. When `status` cannot report per-artefact health — a newer-schema manifest suppresses health (Section 12.2) — every manifest-tracked artefact is treated as unverified and keeps per-file approval: it is reported with its recorded path and disposed of only by explicit per-file user approval, exactly like the modified-file case; nothing is deleted without that approval. The generated style directory is removed when it is left empty after this step, user files inside it always blocking removal — the agent-side mirror of the Section 13.2 directory rule.
3. The `.vale.ini` integration edits made during opt-in are reverted with user approval. The workflow never assumes `.vale.ini` provenance: whether the file was created by Draftsman is decided by asking the user, and both dispositions — delete with explicit per-file approval, or revert the recipe edit — are offered. Reversion is the structural inverse of the opt-in recipe: remove the `Draftsman` style from the applicable `BasedOnStyles` entries wherever present; if the file no longer matches a known configuration shape, the agent stops and asks. If neither the recipe nor Git can recover the original, the agent reports that the edit cannot be reverted automatically. The file remains user-owned.
4. The native adapter rule file is removed. The adapter finds it by the marker embedded in the file (Section 10.2), which records the rule-file template revision and the file's own path, including any collision-fallback name.
5. Before removing the manifest, the workflow inventories `.draftsman/` and `.draftsman-staging/`, and — using the manifest's recorded `vale.styles_path` — names unrecognised files in the recorded Vale style directory that match the generated rule-file naming convention (`DeprecatedSubstitution.yml`, `DeprecatedExistence.yml`) for explicit approval, so crash debris in the style directory cannot silently survive removal. Files other than the three known artefacts are named in the approval request and deleted only with explicit approval of those contents.
6. The manifest is removed last. The `.draftsman/` directory is removed only when it is empty after the workflow; if the user kept a canonical file, the directory remains holding it.

If the manifest is missing or invalid, removal proceeds through the Section 16.5 recovery inventory with per-step user approval before any deletion — the newer-schema mutation-gated state excepted, which is valid initialisation evidence (Section 6.5) and is handled inside step 2's unverified-artefact treatment rather than through recovery. An interrupted removal must be resumed before further `generate` runs: until the manifest is removed (step 6), the manifest still owns the already-deleted artefacts, so an ordinary `generate` in that window recreates them per the state machine's missing branch — artefacts the user approved for deletion reappear until removal completes. Removal's hash-verification steps require the core; when the core cannot run, the workflow stops with an explanation (Section 16.2).

After removal the project is uninitialised. Removal never touches user-authored styles or other user files.

---

# 7. Glossary design and integrity model

## 7.1 Authoritative source

`glossary.md` is the authoritative source of project-specific linguistic knowledge. It is standard Markdown, readable without Draftsman and editable in ordinary text editors.

The glossary records useful project concepts and terminology, not every word used by the project. Entries should add value by clarifying meaning, identifying canonical terminology, resolving ambiguity, preserving important context or explaining a meaningful relationship.

## 7.2 Entry model

The initial format uses structured Markdown headings and subsections within each entry. It does not use a fixed key-value format or a glossary table.

Each entry represents one concept and has one canonical term. The format supports, where relevant:

- a canonical term;
- a concise definition;
- accepted aliases or alternative expressions;
- deprecated terminology;
- historical references;
- contextual meanings or distinctions;
- usage guidance; and
- relationships to other concepts.

The Draftsman schema defines recognisable sections, required sections and known optional sections. The entry grammar — heading levels, section vocabulary, entry boundaries, term identity and normalisation, escaping constraints and reference syntax — is normative and fixed in Appendix A. It must remain predictable without making prose unnecessarily rigid.

Users may add supplementary sections. The parser preserves unknown sections but does not semantically interpret them. It must not reject an entry solely because the user added explanatory prose or an unrecognised supplementary section.

At minimum, each entry must have a recognisable entry boundary, one canonical term and a definition. Additional fields are optional when they do not apply. The terminology states in Section 7.3 are realised structurally through the schema's section vocabulary; the glossary has no free-form status fields.

## 7.3 Terminology states

The model distinguishes:

- **Canonical:** the approved preferred term for the concept.
- **Accepted alias:** an alternative term that is recognised as acceptable in the appropriate context.
- **Deprecated:** a term that should generally no longer be used, with its status and preferred replacement made clear where known.
- **Historical reference:** a term retained to explain historical material or legacy usage, not to recommend current usage.

There must be one canonical term per concept. Alternative expressions are represented as aliases or contextual guidance, not as competing canonical names. Appendix A defines how each state is represented in the glossary format.

Terminology status and Vale alert severity are separate concepts. For example, deprecated status does not mechanically imply that the user must receive an error; the default severity is suggestion — the lowest Vale alert level — and can be adjusted through normal user-owned Vale configuration.

## 7.4 Deterministic validation

The core validates representation and integrity, including:

- required entry and section structure;
- duplicate canonical terms;
- duplicate aliases or aliases colliding with canonical terms, under the identity and collision rules in Appendix A;
- malformed entry boundaries and malformed structured subsections, including a `Deprecated` replacement that does not resolve to an existing canonical term;
- broken `[[...]]` references declared in `Related` sections; and
- other mechanically verifiable schema constraints.

Term identity, normalisation and collision classification are normative in Appendix A; the core applies them mechanically.

The core does not judge semantic correctness, synonymy, conceptual overlap, definition quality or whether an entry belongs in the glossary. Those are agent reasoning responsibilities.

Validation should report as many independent detectable issues as practical in one run. If validation fails, generation must not continue and must not replace existing valid generated artefacts.

## 7.5 Schema evolution

The glossary schema evolves conservatively. New optional sections and features should not invalidate existing glossaries. A breaking change requires explicit migration and user approval under the migration policy in Section 15.3.

---

# 8. Seeding and initialisation workflows

Seeding is an agent-native workflow, not a public Rust CLI command. The public CLI has no `seed` command.

The reference workflow is exposed through the native skill or command mechanism of the host platform. It supports three modes:

| Invocation mode | Behaviour |
|---|---|
| `seed` | Default guided mode: investigate, prepare a consolidated proposal, ask focused questions where material ambiguity exists, and support whole-glossary or per-entry review. |
| `seed auto` | Perform investigation and proposal preparation autonomously with minimal interruptions, then present the consolidated proposal for user approval. It does not bypass approval. Investigation-phase clarification questions are asked only when ambiguity blocks constructing a proposal; material ambiguity — an ambiguity that would change the proposal's content or an entry's identity — is resolved autonomously, flagged in the proposal, and supports per-entry review. The empty-result initialise-or-stop decision of Section 8.2 applies to every mode. |
| `seed pedantic` | Work through entries individually, ask focused questions and obtain approval entry by entry. No partially approved glossary is persisted. |

These are conversational workflow modes, not conventional CLI flags. Each mode is exposed as its own native skill or command entry point; adapters do not pass modes as free-text arguments for the model to interpret.

## 8.1 Investigation

The agent investigates relevant project materials broadly and semantically. Relevant sources may include:

- source code, identifiers and public interfaces;
- technical documentation and other prose;
- configuration and existing conventions;
- domain-specific project artefacts; and
- materials explicitly identified by the user.

Investigation is guided by semantic relevance, not a predefined exclusion list. The architecture does not introduce mandatory ignore patterns or a configuration-based source exclusion system in the initial release. The user may direct attention towards specific sources or project areas.

The agent prioritises sources according to relevance and authority and distinguishes direct observations from inferences, recommendations and uncertainties.

Draftsman may encounter an existing glossary or terminology document during investigation. Discovery does not imply adoption. It must not silently adopt or replace an existing glossary. The user must explicitly direct Draftsman to use an existing glossary as the basis for governance. Adoption stages the discovered content as the candidate glossary outside `.draftsman/`, under the Section 8.4 staging rules; the original is untouched, and the candidate is written to `.draftsman/glossary.md` only at the initialisation commit. Adopted content is validated as the candidate glossary under Section 8.4. A document in a non-conforming format (for example a table or key-value glossary) cannot be adopted directly; conversion is agent-proposed semantic work requiring the Section 9.3 approval.

Before writing any project artefact, the seeding workflow inventories `.draftsman/` and `.draftsman-staging/`. Draftsman-named files means any content inside `.draftsman/`, plus marker-bearing adapter rule files (Section 10.2); stray same-named files elsewhere in the project — for example `docs/glossary.md` or a web app's `manifest.json` — are investigation material, not ownership triggers.

- If a valid initialised manifest exists, the project is already initialised. The agent asks whether the user wants glossary maintenance or re-seeding; the three mode entry points apply to re-seeding unchanged. The request is handled under the approval rules in Section 9.3, not as first-time seeding.
- If Draftsman-named files exist without a valid initialised manifest (a partial or orphaned state), the agent explains what is present — including any populated `.draftsman-staging/` contents, which may hold the only recoverable copy of pre-existing canonical files — and the user chooses how to proceed: explicitly direct Draftsman to adopt an existing glossary as the basis for governance, have the agent remove the leftover files after explicit approval, or remove them manually. Draftsman never silently overwrites or adopts this material. A pre-existing `governance.md` is presented with an explicit disposition on any re-initialisation from this state: retention (the default when it carries a recognisable governance-template marker, Section 6.7) or replacement with the packaged default; for a marker-less file the default is replacement, but retention remains an explicit user choice, applied through the Section 8.4 retention parameter. Replacing it with the packaged default is never silent — the difference between the existing file and the default is presented in the approval (Section 8.4). The inventory also covers marker-bearing adapter rule files outside `.draftsman/` (Section 10.2), reported in the same choice flow.
- If `.draftsman/` does not exist or holds no Draftsman-named files, seeding proceeds normally; any populated `.draftsman-staging/` contents are still reported to the user before writing.

## 8.2 Proposal construction and approval

The agent completes the investigation before presenting the initial consolidated proposal. It must not silently establish partial findings as authoritative project knowledge. The proposal explicitly notes that the default governance contract will be written, summarising its five fixed sections (Section 5.2.2); approval of the proposal covers it. The proposal also names the artefacts initialisation will create and where: `.draftsman/glossary.md`, `.draftsman/governance.md` and `.draftsman/manifest.json`, the platform's project rule file (Sections 10.2, 10.2a), and transient `.draftsman-staging/` scratch (Section 12.5). This proposal construction, including the governance-contract note, applies to first-time seeding only; re-seeding an initialised project is handled under Section 9.3 and never writes `governance.md` (Sections 5.2.2, 6.7). If the investigation finds no terminology worth recording, the agent reports that and asks whether to initialise with an empty glossary or stop without initialising; the empty-result candidate glossary is the packaged default glossary skeleton — parseable document structure with zero entries — so the committed file is the declared-empty case of Section 5.2.3 and A.2, never a bare or whitespace-only file.

The user may:

- approve the proposal as a whole;
- accept or reject individual entries;
- amend individual entries; and
- request clarification or further investigation.

Declining the default governance contract aborts seeding with no project artefacts written; custom governance content can be introduced only by post-initialisation, user-approved edits.

For pedantic mode, entry approvals are accumulated during the interaction, but the authoritative project glossary is written only when the seeding workflow is complete and the resulting glossary is explicitly finalised.

Governance activates only after the approved glossary and required project artefacts have been successfully written and validated.

## 8.3 No persistent provisional artefacts

There is no provisional glossary file under `.draftsman/` or any persistent project location, approval database, pending-entry registry or resume mechanism in the initial design; transient `.draftsman-staging/` scratch (Section 12.5) is the one permitted exception and is cleaned on success or reported when left populated. Unfinished seeding work is not persisted as project state. The user may restart the operation if it is interrupted. This applies with full force to pedantic mode: entry approvals accumulate in the conversation only, so an interrupted pedantic seed discards the accumulated review. Product documentation states this limitation explicitly.

## 8.4 Internal initialisation operation

The approved seeding result must be handed to an internal initialisation capability, not to a public `seed` CLI command. This capability validates the candidate glossary, coordinates creation of the canonical project files and initial manifest, and executes the staged, manifest-last initialisation operation defined in Section 6.6. The native adapter creates its platform-specific instruction artefact as part of the same coordinated operation, before the manifest commit. The manifest's initialised state is committed only after the required canonical files and adapter integration have been created successfully. If any required step fails, newly created artefacts are rolled back where practical and the outcome is reported honestly, including any files that rollback could not restore.

The internal operation is a hidden core subcommand: it is not listed in `--help` and is documented only in adapter implementation material. Its contract:

- **Refusals and the override path.** It takes the explicit project root like every project-scoped command (Section 11.3). It refuses when a valid initialised manifest already exists, and refuses when a canonical file or manifest already exists in the project; both refusals are `invocation`-domain findings exiting `invocation_failure` (Section 11.5). An explicit override parameter (exact spelling fixed during implementation) permits overwriting the canonical files with the handed content; the adapter passes it only after the Section 8.1 orphan-state choice or the Section 16.5 recovery approval. On the override path, the pre-existing canonical files' bytes are staged outside `.draftsman/` before the first overwrite and restored on failure — overwritten pre-existing files are inside the rollback scope, so a recovery re-initialisation cannot destroy the project's only glossary copy. The override does not lift the valid-initialised-manifest refusal: it applies only to projects without a valid manifest — the orphan and recovery states.
- **Standard-input transport.** The adapter passes both canonical documents' content on standard input as two length-prefixed streams — candidate glossary first, then the `governance.md` content (the packaged default template on first-time initialisation; on the override path, as decided by the approval below):

  - Each stream is a decimal-ASCII byte count, a newline, then exactly that many bytes; length-prefixing is collision-proof by construction because content is never scanned for delimiters.
  - Stream 2 must begin with the fixed governance-template marker token `<!-- draftsman:governance-template`, checked as a prefix before any file is written, so a swapped or wrong-stream adapter cannot corrupt the canonical files with a success outcome — with one exception on the override path: when the retention parameter is set and the approved disposition was retention, the core instead requires stream 2 to be non-empty and writes it as the retained governance content, because the staged bytes are the user-approved file itself; the anti-swap protection is preserved since the retention parameter exists only on the override path, where the approval named the disposition.
  - The override-path approval for re-initialisation explicitly presents the `governance.md` disposition for any pre-existing governance file: retaining it (the default when it carries a recognisable governance-template marker, Section 6.7 — the adapter then streams the pre-existing file's staged bytes as stream 2 with the retention parameter set, preserving the user's contract and exemptions) or replacing it with the packaged default (the default for a file without a recognisable marker, or when the user chooses replacement), with the difference between the existing file and the default presented.
  - The 16 MiB cap applies to each stream; a declared count above 16 MiB is malformed and reports a dedicated size finding (`invocation` domain: the candidate glossary exceeds the transport cap), exiting `validation_failure`, and the size finding names which stream exceeded it.
  - Malformed frames: a premature end-of-stream before the declared byte count, and a count line containing anything other than digits, with no sign. A malformed frame is a `validation_failure` reported before any file is written.
  - The core reads exactly the declared number of bytes without requiring end-of-stream, and the adapter closes standard input after the second stream; trailing bytes after the second stream are detected by one bounded, advisory, non-blocking read and are a malformed frame only if data is immediately returned — a conforming adapter closes standard input, so absence of data is the expected case.
  - The refusal checks precede frame parsing.
  - The core embeds no product content; the written template is the installed integration's default by construction, which keeps the Section 6.7 version comparison consistent.
  - No transport file is created; if the agent stages content temporarily, that location must never live under `.draftsman/` and uses the staging convention of Section 12.5. The framing is produced by a deterministic helper shipped with the adapter package (Section 20.2); the agent does not hand-build the byte-count streams.
- It validates the candidate glossary and executes the staged, manifest-last initialisation defined in Section 6.6. Candidate-validation failure exits as `validation_failure`; staged-write failure or incomplete rollback exits as `operational_failure` with the findings named, including any incomplete-rollback report.
- It emits the Appendix B envelope with the fixed `command` value `init`. As an adapter invocation it always carries the core contract range argument, validated like any adapter invocation.

First-time initialisation must not be implemented by running ordinary `generate` against a missing manifest: normal `generate` requires an already valid initialisation manifest and must fail safely when it is absent or invalid.

---

# 9. Ongoing governance and maintenance

## 9.1 Passive observation

After initialisation, the agent observes relevant terminology and language use as part of normal project interactions. It may identify:

- new concepts;
- inconsistent terminology;
- ambiguous or overloaded terms;
- conflicts between current usage and established knowledge;
- potential glossary improvements; and
- opportunities to clarify relationships or usage guidance.

This is passive, interaction-driven observation. There is no background daemon, scheduled scan, file watcher or continuous external monitoring service.

## 9.2 Evidence and provisional knowledge

The agent may form provisional interpretations while working. It must distinguish them from established glossary knowledge and must not silently promote them into the authoritative glossary.

Proposals to modify established knowledge should be evidence-based. Where new evidence conflicts with existing entries, the agent explains the discrepancy and may challenge the established interpretation, but cannot override the user's decision.

## 9.3 Approval policy

Explicit user approval is required for substantive changes, including:

- adding a new concept;
- changing a definition or meaning;
- changing the canonical term;
- changing a meaningful semantic relationship; and
- changing a term's established lifecycle status where the change affects meaning or use.

**Autonomous writes.** Autonomous glossary writes are limited to whitespace, punctuation and list-item formatting inside existing sections and the entry preamble — never heading levels, entry boundaries or section names, which are the glossary's data grammar (Appendix A) — and are permitted only when no parsed term's identity changes. Like approved edits, autonomous edits are deferred when the core is absent. Alias additions always require user approval: recognising synonymy is a semantic judgement, and an alias asserts a term is an acceptable alternative. If there is a reasonable possibility that a change alters meaning, approval is required. Every autonomous edit is reported in the interaction and follows the full approved-edit protocol: `validate` after the edit, `generate` on success, and revert on glossary-domain validation failure.

**Batching.** Multiple user-approved glossary edits made in one interaction may share a single `validate`/`generate` cycle instead of one cycle per edit; on a glossary-domain validation failure the whole batch is reverted to its pre-batch content and the failure is reported. Safety is unchanged: validation still gates generation, and every edit in the batch was individually approved.

**The verify operation.** The identity invariant is mechanically enforced: the agent stages both the pre-edit and the written content under the Section 12.5 convention — the written copy is mandatory, and it is staged before the write is performed, so a crash between staging and the write leaves an unchanged authoritative file that the byte-equality reconciliation handles. A hidden internal core verification operation then compares the staged pre-edit copy against the authoritative glossary:

- Envelope `command: "verify"`; arguments are the staged pre-edit copy path and the explicit project root, resolving relative paths against the canonical project root and emitting `project_root` in the envelope.
- It reads the authoritative on-disk file itself rather than the staged written copy, so a partial write or concurrent edit cannot pass.
- It carries the core contract range argument like every adapter invocation and reads no manifest.
- A missing or unreadable authoritative file is a `glossary`-domain error exiting `validation_failure`; a canonical non-regular file follows Section 11.5's `filesystem`-domain `operational_failure` classification instead ("missing or unreadable" covering regular files).
- Refusal when the staged copy is missing, or when the staged path resolves to the canonical glossary or outside `.draftsman-staging/`, exits `invocation_failure`.
- Exit `validation_failure` on a reported identity delta; parse findings on either input are `glossary`-domain errors with the same exit.
- Comparison: the parsed-term **multisets** over every A.5 parsed position — canonical terms, aliases, deprecated old and replacement parts, historical items — **keyed by the owning entry's canonical term**, comparing identity and count per entry. Cross-position moves, cross-entry moves at the same position, and removing duplicate items are deltas.
- Consequence: removing duplicate items, and moving an item between positions or between entries (for example an alias becoming a `Deprecated` entry, or an alias item moved from one entry's `Aliases` list to another entry's), are outside the autonomous permission and require approval; reordering items within a single list preserves every parsed identity and count, passes verify, and falls under the autonomous list-item formatting permission.
- It runs after the write; a reported delta reverts the edit with the staged pre-edit copy — after the same byte-comparison pre-check approved edits use — and the change is then proposed for approval.
- Parse findings — a corrupted on-disk file or unreadable staged copy — are `glossary`-domain errors exiting `validation_failure`, so a corrupted file can never pass the invariant check by default.

**Session-entry leftover handling.**

- A leftover `written` staging entry whose sidecar records the autonomous flow mandates a verify run at session entry.
- A reported delta at session entry is surfaced to the user, never mechanically reverted (after a session loss the sidecar's attribution cannot establish what happened, so the user decides); a missing pre-edit copy makes the leftover unattributable scratch requiring disposition.
- Completion case: when the authoritative file byte-equals the staged `written` entry's content and the sidecar records the autonomous flow, the flow is treated as completed even though a crash between the write and the verify cannot be distinguished from a passed verify — because the byte-equality itself closes the window: the agent runs the verify operation once (with the staged pre-edit copy and the authoritative file, both frozen inputs, so no spurious delta is possible) and, on a pass, cleans the paired entries as writer cleanup, without surfacing a delta; a reported delta keeps the surface-and-decide behaviour. A leftover whose content does not byte-equal the written copy likewise keeps the surface-and-decide behaviour.
- The session-entry verify defers when the core is absent, surfacing the pending check; a passing session-entry verify resolves (cleans) the paired entries as writer cleanup.

**The approved-edit protocol.** After approval, the agent may directly edit the authoritative glossary, keeping the pre-edit content available for reversion in the interaction; Git history is a bonus, never a dependency.

- **Core unavailable at edit time:** the write is deferred — the agent does not write an edit it cannot validate, explains the operational failure, and applies the edit once the core can run `validate`.
- **Immediate validation:** the agent writes the approved edit and immediately runs `validate` and, on success, runs `generate` so derived artefacts are current.
- **Reversion on validation failure:** if validation fails with glossary-domain findings, the agent reverts the glossary to the pre-edit content, re-runs `validate` to confirm restoration, and reports the failure; it does not claim that derived outputs are current.
- **Session loss:** if the session is lost after the write but before validation completes, the glossary is written but unvalidated — the next session runs `validate` before further glossary edits, detectable through the `status` inputs-changed signal, and ordinary `generate` re-validates in any case (Section 11.8 step 3).
- **Staging:** the agent stages the written content and the pre-edit content under the Section 12.5 convention to protect reversion fidelity against session degradation.
- **Revert pre-check:** before reverting, the agent compares the current file byte-for-byte against the staged written copy; on divergence it stops and asks the user instead of reverting.
- **Scope:** reversion triggers on glossary-domain validation failure; if generation fails for operational reasons, the validated edit is kept and the failure is reported for retry.
- **Failed reversion:** if reversion itself fails, the agent suspends governed work, reports the unrevertable edit, and helps the user repair the glossary manually; generation remains suspended until the glossary validates.

A wholesale replacement of the glossary's content (re-seeding an initialised project) is a substantive change. It requires explicit user approval of the proposed replacement, after which the agent writes the glossary, the core validates it, and the agent runs `generate`; the Section 9.3 validate-and-revert protocol applies to wholesale replacement, with the pre-replacement glossary retained as the revert source. The project's initialisation state is unchanged by re-seeding; the manifest's generation records are updated by the subsequent `generate` as normal. A full reset that discards project governance removes Draftsman's project artefacts with explicit user approval and then runs first-time seeding.

## 9.4 Prioritisation and communication

The agent decides when to surface findings. Material issues may be raised promptly; routine improvements should be consolidated to avoid constant interruptions. There is no separate scheduling, notification, prioritisation or batching subsystem.

## 9.5 Remediation of existing content

New content produced in an initialised project follows governance unless explicitly exempted.

The agent may identify inconsistencies in existing project content and recommend corrections. It must not modify existing content for linguistic remediation without explicit authorisation. Approval of a glossary change does not constitute permission to remediate existing project files.

## 9.6 Exemptions

Both temporary and persistent exemptions are supported at the agent-instruction level.

- A **temporary exemption** applies only to the task, artefact or interaction explicitly identified by the user.
- A **persistent exemption** may apply to a clearly specified skill, content type or project context.

Persistent exemptions are recorded in a clearly identifiable user-editable section of `governance.md`. Temporary exemptions need not be written to project files. Exemptions must be visible and scoped, and must not alter the underlying glossary.

No formal exemptions registry is introduced initially. Contextual agent judgement and explicit instructions are sufficient for the first implementation. A structured registry may be considered later if actual usage demonstrates the need.

---

# 10. Native project governance delivery

## 10.1 General design

Each platform integration uses native project-level instruction facilities to ensure that governance is loaded for relevant work in an initialised project.

The canonical governance content is not copied into platform-specific skills or maintained as independent platform-specific versions. Native integration files are thin references and loading instructions.

A project-level adapter instruction must direct the agent to:

1. determine whether the project is initialised;
2. load the complete canonical `governance.md` and `glossary.md`;
3. treat the glossary as authoritative and the governance document as the application contract;
4. refresh the canonical files when changes are observed, and re-read them in full before writing or modifying persistent user-facing documents and before glossary edits (Section 5.2.3 scopes the re-read, including its maintenance-repair carve-out); and
5. fail closed for governed work if required files are missing, malformed or cannot be loaded or verified in full (Section 5.2.3 defines verification).

Because the adapter rule file is a single delivery channel that the user can delete, the packaged skills carry an independent session-entry governance-state check that does not depend on it: at session entry the agent scans `.draftsman-staging/` for leftover entries and reports them by role, runs `draftsman status`, and — in a project it reports as initialised — verifies the canonical files and loads them whether or not the rule file is present, reporting a missing rule file as an integration issue. This second channel is best effort: it runs when a packaged Draftsman skill is active, so a session in which no Draftsman skill activates and the rule file is absent receives governance from neither channel — a documented delivery limitation of the agent-level guarantee (Section 10.4). The native rule/instruction mechanism is the primary channel; where the host offers an always-loaded instruction slot or session-start hook, the adapter uses the closest native equivalent as the sanctioned repair (Section 10.2). When `status` cannot run — the core is absent or incompatible — the agent reads `.draftsman/manifest.json` directly as a plausibility check: it must parse as JSON, carry a top-level integer `schema_version`, and contain an `initialised` object with `state: true`; governance is treated as active only when that check establishes initialisation, and the canonical files then receive the same session-entry verification and loading (Section 5.2.3). The check is a best-effort approximation of Section 6.5 initialisation — necessary-but-not-sufficient evidence while the core cannot assess full validity (Section 12.2) — and the governance state may change once the core can run, reported as an ordinary state change. If the check fails, the agent reports the state and does not govern — that is the not-initialised case (ordinary conversation continues), distinct from fail-closed suspension, which applies when the project is initialised but its canonical files cannot be verified. The not-initialised report distinguishes "this directory is not a Draftsman project" from the nested-workspace case: when the opened workspace root is a subdirectory of what looks like an initialised project (a monorepo opened at `packages/api`), the agent confirms that the opened root is the intended project root with the user before offering seeding, since seeding a sub-root would create a second, nested governance instance over content an enclosing project may already govern; hosting a session at a nested root is a documented delivery limitation — the enclosing project's rule file is not loaded and its governance does not apply to the session's work. A missing adapter rule file is reported as an integration issue, and its sanctioned repair is agent-proposed re-creation with explicit user approval under the same marker contract (Section 10.2); removal plus re-initialisation remains available when the user prefers it.

## 10.2 Claude Code reference integration

Claude Code is the first reference integration. Its adapter should use the native plugin and skill mechanisms for packaged capabilities and a project-level rule under `.claude/rules/` for governance delivery.

The project-level rule is a small integration instruction, not a copy of the glossary or governance content. It directs Claude Code to load the canonical `.draftsman/` files. It is created as part of project initialisation, before the manifest is committed (Section 8.4). The rule file embeds a machine-observable marker recording the rule-file template revision and the file's own path — recorded project-root-relative so moving or cloning the project directory cannot break the marker's path-matching — including any collision-fallback name; removal (Section 6.8) and update rewriting (Section 14.5) key on this marker. Discovery, update rewriting and removal cover every marker-bearing adapter rule file, not only the conventionally named one; removal names and disposes of each with approval. A marker the adapter cannot parse is treated as an unrelated user file and never rewritten or removed without approval.

The initial rule file should be named predictably, such as `.claude/rules/draftsman.md`. If that exact path already belongs to the user, the adapter must not overwrite it. It should detect the collision and either use a safe distinct native rule filename or ask the user to resolve the conflict. At initialisation time — first-time seeding, the Section 8.1 override, or Section 16.5 recovery re-initialisation — a file bearing a parseable Draftsman marker whose recorded path matches its actual location is the adapter's own prior artefact: it is left in place and never rewritten or overwritten by the adapter during initialisation; the Section 14.5 session-entry rewrite flow is the sole mechanism that brings an existing marker-bearing rule file to the installed template revision. A file without a parseable marker, or whose recorded path does not match its actual location, is treated as a user file under the collision rule above.

Claude Code loads project rules as part of its project instructions. Its skill mechanism makes skill descriptions available for contextual selection and loads full instructions when invoked. These are native behaviours, not Draftsman-managed state. Platform documentation must be re-verified against the current documentation before adapter implementation, with governance delivery and the platform constraints listed in Section 23 specifically in scope. If the delivery mechanism has changed so that project-rule delivery is unavailable, the adapter uses the closest native equivalent and documents the difference.

## 10.2a OpenCode reference integration

OpenCode is the second reference integration. Its adapter ships as an npm plugin installed through OpenCode's native plugin mechanism (`opencode plugin add`, or a `plugins` entry in the project's `opencode.json`); the package bundles the six default skills, the three seeding entry points and the core executable.

- **Skills:** the six default skills install as `.opencode/skills/<id>/SKILL.md` definitions — OpenCode's native skill mechanism, where descriptions drive contextual selection and full instructions load on invocation (the same model Section 5.1.2 relies on).
- **Seeding entry points:** the three seeding modes install as native commands — `.opencode/commands/seed.md`, `seed-auto.md` and `seed-pedantic.md`, exposed as `/seed`, `/seed-auto` and `/seed-pedantic` — one native entry point per mode (Section 8).
- **Governance delivery:** the project-level rule is a plain file at `.opencode/rules/draftsman.md`, embedding the same machine-observable marker contract as Section 10.2 (template revision, project-root-relative own path, additive evolution, unparseable marker treated as a user file). Delivery uses OpenCode's `instructions` array in the project's `opencode.json`, pointing at the rule file; the agent proposes that one-entry config diff with user approval. OpenCode's auto-loaded `AGENTS.md` is user-owned: Draftsman never modifies it.
- **Core invocation:** the bundled executable is invoked as a local subprocess exactly as in Section 11.1; the packaged transport helper (Section 20.2) performs the Section 8.4 framing.
- **Platform conditions:** skill discovery, command exposure, plugin loading and `instructions` delivery are platform-conditional and re-verified against current OpenCode documentation before adapter implementation — the Section 23 gate applies to OpenCode as to Claude Code. If a mechanism changes, the adapter uses the closest native equivalent and documents the difference.

Installation outline (mechanism level; exact package naming is Section 20.2): `opencode plugin add @draftsman/opencode` — or a `"plugins": ["@draftsman/opencode"]` entry in the project's `opencode.json` — installs skills, commands and the bundled core; `draftsman version` verifies; nothing is created in any project until the user explicitly seeds.

## 10.3 Delegated agents and subagents

A parent agent that delegates governed work must pass the relevant governance instructions and glossary context to delegated agents when the host platform does not automatically provide them. Delegated agents producing governed output receive the complete glossary and governance instructions — the same complete-load and fail-closed obligations apply — or are restricted to non-governed work; a pointer without the content does not satisfy the handoff. Draftsman does not introduce a subagent manager or guarantee that every external delegated process inherits project instructions.

For the Claude Code integration, built-in subagent types may not receive precisely the same project context as the parent. The parent agent's governance instructions must therefore cover explicit context handoff where delegated work produces governed output.

Mutating core operations are reserved to the primary session. The parent agent's injected governance context instructs delegated subagents not to run mutating core operations such as `generate`; subagents report the need back, and the primary session performs the operation. This soft, conversation-level serialisation is the architecture's concurrency control for agent-initiated work (Section 12.6). No locking infrastructure is introduced.

## 10.4 Fail-closed behaviour and its limits

Governance state is assessed against four distinct conditions:

1. **Load failure:** a canonical file is missing, unreadable or was not read in full. Governance fails closed.
2. **Verification failure:** a canonical file was read in full but is structurally implausible as read (Section 5.2.3's verification). Governance fails closed.
3. **Staleness:** the files may have changed since they were last loaded. This is not a load failure; the freshness checks in Section 5.2.3 address it.
4. **Core absence:** the core is missing or cannot run. This is never a governance failure by itself; governed work continues, and operations that require the core fail clearly (Section 16.2).

If governance is active but the canonical governance or glossary content cannot be loaded or verified (in the sense defined in Section 5.2.3):

- the agent must not claim governance is being applied;
- governed project work and production of governed artefacts are suspended;
- the agent explains the missing, unreadable or inconsistent artefact;
- ordinary conversation and troubleshooting may continue; and
- the agent must not silently fall back to ungoverned project output.

This is an agent-level behavioural guarantee, not a security boundary. Native instruction files influence model behaviour; without deterministic hooks or middleware, they cannot guarantee that every agent or external tool obeys the instructions. The initial architecture deliberately avoids extra enforcement infrastructure. This limitation must be stated honestly in product documentation.

---

# 11. Deterministic core contract

## 11.1 Runtime and invocation

The core is implemented in Rust and distributed as a standalone native executable. Users do not need to install Python, Rust or another language runtime.

The host integration invokes the executable synchronously as a local subprocess. There is no daemon, server, background process, persistent IPC channel or network service.

The adapter passes an explicit project root and requests JSON output. Direct CLI users receive human-readable output by default.

## 11.2 Public commands

The public command surface is limited to four commands:

| Command | Responsibility | Side effects |
|---|---|---|
| `validate` | Validate glossary structure and integrity. | Read-only. |
| `generate` | Validate the glossary, then regenerate stale artefacts per the Section 11.8 state machine. | Writes only designated generated artefacts and manifest. |
| `status` | Report initialisation, compatibility and generated-artefact state. | Strictly read-only. |
| `version` | Report core version and compatibility information. | Read-only; does not require a project root. |

Every adapter invocation additionally carries the integration's supported core contract range, which the core validates whenever the argument is present; direct CLI use without the argument skips the handshake (Section 14.2). Its exact argument spelling is fixed during implementation.

There are no public commands for seeding, skill activation, approval, observation, migration management or diagnostics. These are agent-native workflows or internal core operations.

## 11.3 Invocation and project-root contract

All project-scoped commands receive an explicit project root from the integration. The CLI must not search parent directories or infer a project root implicitly.

The project root:

- must already exist;
- may be provided as an absolute or relative path;
- resolves relative paths against the process working directory;
- is canonicalised, including resolution of symbolic links; and
- supports spaces and Unicode/non-ASCII characters.

The CLI must not create the project directory implicitly. Commands invoked against a project without `.draftsman/` report that governance is not initialised. No CLI command implicitly initialises governance.

The exact option spelling for the explicit project-root argument may be fixed during implementation; a form such as `--project-root <path>` is the expected interface.

Further optional parameters exist: the Vale style directory target (passed when Vale artefacts are first generated and whenever the effective `StylesPath` changes) and the Vale-discontinuation flag (Section 13.2); adapter invocations additionally carry the core contract range argument (Section 14.2). Their exact spellings are likewise fixed during implementation.

## 11.4 Output contract

The CLI supports two output modes:

- **Human-readable:** default for direct use; concise and understandable. Machine state and action vocabulary (`match`, `changed`, `missing`, `non-regular`, `reconciled`, `retained`, `blocked`) is rendered in plain words — for example `non-regular` as "not a regular file (a directory or symbolic link)" — so a direct user can act without learning contract tokens. The JSON contract is unaffected.
- **JSON:** explicitly requested by agent integrations; stable, structured and documented.

JSON output uses the normative envelope and findings taxonomy defined in Appendix B: operation status, result summaries, validation findings, generated artefact changes, conflicts and errors. Integrations must not parse terminal prose.

The envelope carries a schema/version identifier so integrations can detect incompatible output changes without building a complex negotiation mechanism. Appendix B fixes the evolution rules: additive changes keep the major version; breaking changes bump it under the Section 15 migration policy.

All commands use consistent conventions. Human-readable and JSON outputs convey the same substantive information, with different presentation.

## 11.5 Exit behaviour

The CLI uses four process exit categories. Exact numeric values may be fixed during implementation, but categories must be stable and documented. The JSON envelope reports the same category in its `exit_category` field (Appendix B).

| Category | Meaning |
|---|---|
| `success` | the operation completed |
| `validation_failure` | invalid input data |
| `operational_failure` | filesystem or internal failure |
| `invocation_failure` | invalid invocation, argument or compatibility failure |

**Default domain mapping.** For `validate` and `generate`, the domain mapping applies to error-severity findings — §11.7's warning-severity invalid-manifest finding is the carve-out:

| Error-severity finding | Exit category |
|---|---|
| `glossary` or `manifest` validation findings | `validation_failure` |
| `filesystem`, `internal` and artefact-domain errors | `operational_failure` |
| `invocation`-domain failures | `invocation_failure` |

**Pinned edges.** Each rule below is normative and stated once:

1. **Compatibility handshake failure** exits `invocation_failure` carrying a `compatibility` finding. Scope: every project-scoped command carrying the range argument, including `status`; `version` is exempt (Section 11.10).
2. **No manifest** is reported by `status` and `validate` as `success` with an informational `manifest` finding carrying the fixed code `NOT_INITIALISED`, and by `generate` as `operational_failure` with the same finding. This condition is not a precondition gate.
3. **Precondition gates** — the schema-version and generator-version gates — exit `invocation_failure` regardless of the finding's domain. Scope: ordinary mutating operations, taking precedence over the no-manifest mapping. The approved-migration subcommand is exempt: it is the user-approved operation that resolves them.
4. **Missing canonical `glossary.md`** on an initialised project is a `glossary`-domain error exiting `validation_failure` for `validate` and `generate`.
5. **Missing or unreadable canonical file** on an initialised project is reported by `status` as a `filesystem`-domain error-severity finding naming the file; its staleness comparison is indeterminate.
6. **Manifest unreadable for I/O reasons** — it exists and parses but cannot be read (permission denied, an I/O error) — is a `filesystem`-domain error exiting `operational_failure` for every command that must read it; `status` reports it non-failingly.
7. **Non-regular canonical path.** Canonical files and the `.draftsman/` directory must be regular files within the canonical project root. A symbolic link or other non-regular file at a canonical path — `.draftsman/glossary.md`, `.draftsman/governance.md`, `.draftsman/manifest.json` — or at the `.draftsman/` directory itself is reported by `status` as a `filesystem`-domain error-severity finding naming the path; every operation that reads or writes canonical files (`validate`, `generate`, `verify`, the internal `init` and `migrate` subcommands) fails with a `filesystem`-domain error exiting `operational_failure`; for the agent it counts as a load failure under Section 10.4. Each operation applies the regular-file check to the canonical paths it itself reads or writes — `validate`: glossary, manifest, `.draftsman/` directory; `generate`: glossary and manifest; `verify`: glossary; `init` and `migrate`: the canonical files and manifest within the operation's file scope — with `status` reporting all canonical paths. The core performs no regular-file check on `governance.md` for operations that never touch it (Section 11.7). Canonical paths are never followed through symlinks for write operations — a rename-based atomic replacement over a symlink would silently replace the user's link with a regular file; a user managing canonical content through a dotfiles link points their link's *target directory's* setup at real files instead, and `status`'s read-only reads use the same refusal so the reported state is uniform.
8. **Non-regular file at a recorded artefact path** — a directory, symbolic link, FIFO, socket or device file, i.e. anything that is not a regular file — is reported as a warning-severity `artefact` finding with the additive state value `non-regular`.
9. **Recorded Vale style directory** is reported as a `manifest`-domain informational finding with the fixed code `RECORDED_STYLES_PATH`.
10. **`status` never fails on finding-driven outcomes** (Section 12.3, Appendix B.2); its precondition edges are the exception.

Exit status complements structured JSON and must not be the only source of diagnostic detail.

## 11.6 Common CLI behaviour

- Built-in `--help` is available at the top level and for each command.
- Both `draftsman version` and `draftsman --version` are supported.
- Human output is concise by default.
- There is no global `--verbose` or `--quiet` option initially.
- Shell completion is not included initially.
- No separate `diagnose`, `seed`, `repair`, `migrate` or `install` command is added. The internal initialisation, approved-migration and glossary-verification subcommands (Sections 8.4, 15.3, 9.3) are not part of the public command set.

## 11.7 `validate`

`validate` checks the authoritative glossary's structural and mechanical integrity only. It does not generate files, inspect the health of Vale outputs or repair the glossary.

Validation reports all practical independent findings in one run. The distinction between blocking and informational findings is mechanical: severity `error` prevents reliable processing and blocks generation; `warning` and `info` never do (Appendix B). Invalid glossary data prevents generation. `validate` does not require generated-file ownership information. Manifest *validity* as assessed by `validate` is a parse-and-schema property evaluated without filesystem access; path-record containment, canonical-collision and uniqueness are operation-time checks performed only by the commands that consume artefact records (Section 12.3), with their per-command behaviour fixed in Section 11.5. When the manifest is absent, `validate` adds the informational not-initialised finding (Section 11.5). When a manifest is present but invalid, it proceeds to validate the glossary, reports the glossary findings as normal, and adds the manifest problem as a `manifest`-domain finding with severity `warning` — it never fails `validate` unless the glossary itself is invalid; the version-gated states are the exception — an older migration-gated manifest and a newer-schema manifest are reported informationally per Section 12.2, not as the generic invalid-manifest warning.

## 11.8 `generate`

`generate` performs the following logical sequence:

1. Resolve and verify the project root.
2. Load and validate the existing initialisation manifest.
3. Parse and validate the authoritative glossary.
4. Compute the intended Draftsman-managed output set with generation logic; the manifest's generation record (Section 12.2) supplies classification and obsolete-cleanup expectations.
5. Classify each managed artefact using the normative state machine below.
6. Generate deterministic output.
7. Act on the classification: regenerate stale artefacts, adopt reconcilable ones, recreate missing ones, never overwrite or remove modified ones, and remove obsolete ones only under Section 12.4.
8. Write changed outputs safely.
9. Remove obsolete Draftsman-generated files only when their current content still matches the recorded expected hash.
10. Update the manifest after successful generation.
11. Report artefact actions per the Appendix B vocabulary: `created`, `updated`, `none` (unchanged), `reconciled`, `removed`, plus `retained` and `blocked` artefacts, conflicts and failures.

The artefact state machine is normative for each managed artefact whose `kind` the core supports; records with unknown kinds bypass it entirely and are reported with `action: none` and the cheap state vocabulary (`match`, `changed` or `missing`); a non-regular file at an unknown-kind record's path is reported with `action: none`, the additive state value `non-regular` (tolerated under B.3's additive-state rule, as `status` already reports it), and the same warning-severity artefact finding `status` uses for that condition. For each managed artefact, `H_expected` is the hash recorded in the manifest and `H_regen` is the hash of the content a regeneration would produce now; "file" below means the current file's content hash. Classification compares in this order, with file absence checked first:

| State | Condition (in order) | generate behaviour |
|---|---|---|
| missing | file absent | recreate when ownership is valid |
| current | file == `H_expected` and `H_regen` == `H_expected` | leave untouched |
| stale | file == `H_expected` and `H_regen` ≠ `H_expected` | regenerate safely |
| modified | file ≠ `H_expected` and file ≠ `H_regen` | conflict: never overwrite or remove |
| reconcilable | file ≠ `H_expected` and file == `H_regen` | adopt: update manifest expectation, no write |
| unowned | not in the manifest and not in the intended output set | never touched |

File absence preempts all hash comparisons; an absent file is never classified by hash. The lstat/non-regular rule likewise preempts obsolete handling: a non-regular file at an obsolete record's path is reported `blocked` with the additive state `non-regular`, its record is kept, and the file is never removed or hash-classified; resolution follows the same user-driven path as other non-regular artefacts. Because modification is decided by comparing the file to the manifest expectation, a core upgrade that changes generation logic marks untouched files stale, not modified. A user edit that happens to equal regenerated output is reconciled and reported, not held as a conflict.

An artefact recorded in the manifest but no longer in the intended output set is **obsolete**, regardless of its hash classification. Obsolete classification is evaluated before the state-machine table, applies only to records whose `kind` the core supports, and does not use `H_regen`, which does not exist for obsolete artefacts: a file matching `H_expected` is removed; otherwise it is retained and conflict-reported. Unknown-kind records are preserved and never touched (Section 12.2) and are reported with action `none`. Obsolete classification preempts the missing-recreate branch: hash-matching obsolete artefacts are removed under Section 12.4 and their records dropped; an obsolete record whose file is absent is dropped with the artefact reported `removed` (state `missing`), without any content comparison — this generalises the discontinuation rule to all obsolete handling, including changed-path reconciliation. Obsolete-but-modified artefacts are preserved, their records kept, and reported as conflicts (the Section 13.2 retention semantics). An artefact removed as obsolete reports its pre-removal classification as its `state`, with action `removed`; for absent-obsolete records the reported state is `missing`.

Artefacts in the intended output set that are not yet recorded in the manifest enter the state machine as `missing` when no file exists at their path; creating them requires a valid initialised manifest. For Vale artefacts, creation additionally requires a recorded `styles_path` or an explicitly passed style directory (Section 13.2). If a file already exists at an intended-but-unrecorded path, creation is blocked and reported: the artefact produces an ownership finding (severity warning) naming the path, the file is never overwritten, and the only resolution is to move or remove the file manually and re-run `generate`. The one exception is lossless: a file whose content byte-equals the regenerated output is adopted — recorded with that hash and reported as reconciled — because nothing user-authored is touched; this covers crash debris left between artefact writes and the manifest update. Existence is tested with lstat semantics for unrecorded and recorded artefact paths alike, after the Section 12.3 containment walk: a path whose lstat target is not a regular file — a directory, symbolic link, FIFO, socket or device file — is not a reconcilable or classifiable file; it is never recreated, hash-classified, dereferenced for content access or replaced (the containment walk's read-only path resolution is not content dereferencing); it is reported as blocked with a warning finding pending user resolution. An escaping symlink fails containment first and takes the Section 12.3 error outcome. The recorded-path containment check (Section 12.3) runs before an adoption is committed. The manifest records the artefact only when it is actually written or so adopted. A blocked artefact is reported with action `blocked` and `state` `missing` — the classification that applies once the path is clear.

Modified-artefact conflict findings carry severity `warning`. A `generate` run that completes with retained conflicts reports `outcome: success` with the conflict findings listed. The manifest is updated with fresh records for the artefacts that were regenerated, created or reconciled; removed-as-obsolete artefacts have their records dropped. a conflicted artefact's record is left unchanged, so the conflict persists until the user resolves it.

All generated content uses canonical, sorted serialisation: mapping keys sorted by their UTF-8 byte sequence after Unicode NFC normalisation; array elements likewise by the NFC byte order of their identity — `artefacts[]` by `path`, generated rule entries by the deprecated term's normalised identity with ties broken by the replacement part's identity, then the original text bytes, then emission order — with `findings[]` in emission order — fixed number formatting, UTF-8 encoding and LF line endings. Regeneration of identical inputs is byte-identical; this is the basis for idempotence and for not rewriting unchanged files.

The same approved inputs and the same manifest generation record must produce identical output. Generation reads no live configuration from `.vale.ini`; the Vale style directory is passed explicitly or taken from the manifest record (Section 13.2). Repeated generation is idempotent and must not rewrite unchanged files or modify their timestamps unnecessarily. Ordinary `generate` is available only for an already-initialised project with a valid manifest; first-time initialisation uses the separate internal initialisation capability described in Section 8.4.

There is no generation preview or dry-run mode initially. Users can inspect file changes through their normal filesystem and Git tools.

## 11.9 `status`

`status` is observational and must never modify project files, regenerate missing outputs or attempt repair.

It reports a concise summary of:

- whether governance is initialised;
- core and integration compatibility where available;
- manifest validity;
- generated artefact health (per artefact: `match`, `changed` or `missing`; plus a top-level indication that generation inputs changed); and
- important project issues.

Per artefact, `status` reports the cheaply derivable states only: `match` (content equals the recorded `H_expected`), `changed` (content differs; `generate` will classify it as modified or reconcilable), `missing`, or the additive `non-regular` for any non-regular file at a recorded path (Section 11.5). A present-but-invalid manifest suppresses per-artefact health entries entirely: the manifest finding is the sole carrier of the problem; safety-relevant record-derived findings (non-regular files, escaping or colliding paths) are emitted only when the manifest's records are readable — a manifest invalid at the parse or shape level emits no record-derived findings. Distinguishing modified from reconcilable, or current from stale, requires the regenerated content and is left to `generate`, which remains the authoritative per-file judge. Staleness is reported at project level as `manifest`-domain informational findings with the fixed codes `INPUTS_CHANGED` and `GENERATOR_VERSION_MISMATCH` (Appendix B), alongside the recorded Vale style directory as `RECORDED_STYLES_PATH` (Section 13.2): `status` compares the current glossary hash against the recorded `glossary_hash` and the core contract version against the recorded `generator_version`; a mismatch means generation inputs have changed since the last generation. An indeterminate comparison — the glossary missing or unreadable — emits neither staleness code.

It does not validate glossary semantics and does not report the complete live state of skills in the host agent.

## 11.10 `version`

`version` reports the core version, its contract version and the compatibility information required by integrations (Appendix B). It does not require a project root. `version` is never gated by the compatibility handshake: when invoked with a contract-range argument, it reports the `compatible` verdict in its `compatibility` section instead of failing.

---

# 12. Generated artefact ownership and manifest

## 12.1 Ownership boundaries

The core writes only to explicitly designated Draftsman-generated files and directories. User-owned files remain separate. No generated file may be treated as permission to overwrite adjacent user content.

One exception exists: the internal initialisation subcommand (Section 8.4) may create and — during its best-effort rollback — remove exactly the canonical files and manifest handed to it as part of the staged initialisation (Section 6.6), and, when the override parameter is passed after the Section 8.1 or Section 16.5 approvals, overwrite exactly those files with staged-restore protection. A second named exception is the approved-migration subcommand (Section 15.3), which may rewrite exactly the canonical files and manifest it is migrating, with staged-restore protection, after explicit user approval. These exceptions are named; no other write outside the generated-artefact boundary is permitted.

Generated files are inspectable. Users may technically edit them, but persistent customisations should be placed in user-owned files or configuration. Draftsman protects generated files against unrecognised manual modification.

## 12.2 Manifest responsibilities and fields

The manifest is machine-managed and lives at `.draftsman/manifest.json`. Its field set is normative:

| Field | Purpose |
|---|---|
| `schema_version` | manifest format version (integer) |
| `initialised` | object: `state` (always `true` in a written manifest) and `glossary_schema_version` |
| `generator_version` | core contract version at the last generation |
| `glossary_hash` | hash of the glossary content at the last generation |
| `vale.styles_path` | recorded Vale style directory, project-root-relative (Section 13.2) |
| `artefacts[]` | per artefact: `path`, `expected_hash`, `kind` |

Encodings and validity are normative:

- All content hashes are SHA-256, lowercase hexadecimal, computed over the exact file bytes as read — no normalisation. A formatting-only change (line endings, trailing newline) therefore re-fires the staleness signal and settles after one regenerate; product documentation notes this behaviour.
- `artefacts[].path` is recorded relative to the project root; recorded paths are validated to remain within the root (Section 12.3). Moving or renaming the project directory cannot break integrity.
- `vale.styles_path` is absent when the project currently has no recorded Vale state — never opted in, or fully discontinued. There is no null encoding. When present it is project-root-relative and resolves against the canonical project root.
- `artefacts[].kind` has exactly one value in v1: `vale-rule`. Entries with unknown kinds are preserved and never touched by the core.
- **Manifest lifecycle.** The manifest is created only at the initialisation commit point; every later write — generation updates, Vale discontinuation and approved migrations — preserves `initialised.state = true`, and `generate` updates everything except the `initialised` object (the generation-record fields and the Vale state are its to change; `initialised.glossary_schema_version` is set at initialisation and by approved migrations only, as provenance for the recorded glossary schema). A manifest whose `initialised.state` is false or missing is invalid.

**Validity rules** (normative):

1. A manifest is valid when it parses as JSON, `schema_version` is an integer, `initialised` has the shape above with `state: true`, required fields are present — a record missing a required field (`path`, `expected_hash`, `kind`) makes the manifest invalid; unknown kind *values* are tolerated, absent required fields are not — and hashes are well-formed.
2. Every `vale-rule` record must be matched by a present `vale` section — a manifest carrying `vale-rule` records without the `vale` section is invalid (a validity property); the path-under-`styles_path` and containment checks are operation-time. A present `vale` section must contain a well-formed `styles_path`; a manifest carrying the section without one is invalid.
3. **Migration-gated state.** A manifest whose `schema_version` is older than the core's supported version is **structurally valid but migration-gated**: its validity is assessed against its own recorded schema version's shape rules, so the first shape-changing migration cannot misroute an old manifest into recovery; valid for read operations and initialised per Section 6.5, with mutations gated behind the approved Section 15.3 migration — it is not invalidity, and is exempt from the Section 16.5 recovery routing for as long as the core can assess its shape, i.e. its version is at or newer than the shipped predecessor validator; versions older than that are unknown to this core, invalid, and route to Section 16.5 (Section 15.3). `status` and `validate` surface the migration-gated state as a `manifest`-domain informational finding naming the gated versions. Each approved migration ships its predecessor manifest version's validator, so the migration-gated assessment is implementable; pre-v1 or unknown older versions are invalid and route to Section 16.5.
4. **Newer-schema state.** A manifest whose `schema_version` exceeds the core's supported version is invalid for operational purposes: mutating operations fail with a `manifest`-domain finding, `status` reports the version mismatch and suppresses per-artefact health while still reporting the project as initialised (Section 11.9), `validate` reports it as a `manifest`-domain informational version-mismatch finding naming the versions and never fails on it, and the Section 16.5 recovery routing does not apply (Section 6.5).
5. **Generator-version gate.** A mutating operation also fails when the manifest's recorded `generator_version` exceeds the core's own contract version: an older core must not regenerate a newer project. `status` reports that mismatch as well.
6. Manifest writes always carry the core's supported version.

**Operation-time path checks** (normative; `validate` performs none of them):

- Uniqueness over the canonical recorded form (post-normalisation, byte-wise), root containment, and exclusion of resolved targets that are canonical files, the manifest, or `.draftsman-staging/` entries apply to supported-kind records consumed by the commands that use them (unknown kinds are exempt); a violating record is a `manifest`-domain error-severity finding, exiting `validation_failure` for `generate` and reported non-failing by `status` (Section 12.3).
- The recorded `vale.styles_path` receives the same containment and canonicality validation as artefact records and must not resolve into `.draftsman-staging/` or `.draftsman/`.
- `vale-rule` record paths must resolve under the recorded `styles_path` at operation time — the check applies to records the current generation run creates or updates, and is a defensive invariant whose v1 violation paths are covered by the obsolete and retained-conflict flows; retained old-directory records of a changed-path reconciliation are exempt from the under-check and surfaced by an informational finding; any hash-conflict warning for the retained file itself still applies per Section 11.8's conflict semantics.
- The manifest written at initialisation contains: `schema_version`, `initialised`, `generator_version` (the current core contract version), `glossary_hash` (hash of the committed glossary), no `vale` section, and an empty `artefacts` list. The first `generate` fills the artefact records.

The field set fixes the manifest's information content; the manifest's *generation record* is the triple `glossary_hash`, `generator_version` and `artefacts[]`. Exact JSON serialization cosmetics remain deferred (Section 20.1).

It is not a glossary, decision history, semantic registry, user preference store or general configuration file. Recording generation inputs such as the Vale style directory and generated-artefact entries is generation metadata for safe artefact management, not general configuration. Users should not edit it directly.

## 12.3 Manual modification protection

Before replacing a generated file, the core compares its current content hash with the expected hash in the manifest, following the normative artefact state machine in Section 11.8. A manually changed generated file is refused and reported as a conflict — unless its content equals the regenerated output, in which case it is reconciled per Section 11.8.

Recorded artefact paths are validated before use: each is normalised and its fully resolved target — resolving every component, not only intermediate ones — is required to remain within the canonical project root; the canonical recorded form (resolved, relative, `.` and `..` segments resolved, no trailing separator) is the basis for record lookups and uniqueness. Containment-walk errors other than escape — a symlink loop or a permission failure on an intermediate component — are `filesystem`-domain errors exiting `operational_failure`. The walk is check-time-only; a concurrent symlink swap between containment and content access is a residual race documented beside Section 12.6 as a known limitation. A target that escapes the root through a symlink is a `manifest`-domain error-severity finding exiting `validation_failure`; the operation stops safely (Section 16.1). `status` reports an escaping path as a non-failing finding, with no artefact entry for the failing path — the manifest finding names it.

- If the file matches, it can be safely updated or removed as required.
- If the file has been manually changed, the core refuses to overwrite or delete it and reports a conflict.
- If a file is missing, status reports it; generation may recreate it only when ownership is still established by a valid manifest.
- If the manifest is missing, corrupted or invalid, operations requiring ownership information stop safely. The core does not infer ownership or reconstruct the manifest automatically.

Recovery from a missing or invalid manifest is agent- and user-driven, never a core behaviour: the user may restore the manifest from Git history or a backup, or explicitly approve agent-assisted re-initialisation under the rules in Section 16.5.

The user decides how to resolve conflicts. No automatic restoration or destructive overwrite is performed.

## 12.4 Obsolete output cleanup

During successful regeneration, generated artefacts no longer required may be removed only when their present content still matches the recorded hash. Modified files are preserved and reported. The core does not delete files merely because they happen to be inside a Draftsman-related directory.

## 12.5 Safe writes and failure handling

Writes use temporary staging and atomic replacement where supported; the manifest write is always an atomic single-file replacement, whose temporary file is created in the target file's own directory so source and target share a filesystem and the atomic rename cannot fail with a cross-device error. The manifest is updated only after the generated artefact operation succeeds. If a multi-file operation fails partway through, the core should restore prior state where practical and preserve existing valid files. It must report any incomplete rollback honestly.

The filesystem does not provide a universal multi-file transaction. The implementation should therefore provide the strongest simple safety mechanism available without introducing a database or transaction framework.

All staging under this convention — the override restore bytes, the migration restore bytes, the adoption candidate, the pre-edit revert copy, the staged written copy, the pre-rewrite rule-file copy, and the init transport staging — uses one convention: a project-local hidden `.draftsman-staging/` directory.

- **Location.** It lives inside the project, so linguistic knowledge is never written to shared system temp space; it is scratch state under Section 5.2.3 and is never committed by Draftsman.
- **Ownership and cleanup.** Each writer cleans only the entries it created, under its own namespaced subdirectory (`agent/` or `core/`); whole-directory deletion is forbidden.
- **Sidecars.** Every entry carries a versioned attribution sidecar (`sidecar_version: 1`) — a single JSON object with the normative fields `sidecar_version`, `flow`, `role`, `target` and `correlation_id`, all required — stored beside its entry as `<entry>.sidecar.json`, naming the owning flow, its role (`pre-edit`, `written`, `restore`, `adoption`, `migration-restore`, `rewrite-before`, `transport`), the target file and a correlation id pairing multi-entry flows, so a successor session can identify it; a leftover report distinguishes entries that may be a revert source from safe scratch.
- **Unrecognisable content.** Entries without a parseable sidecar. The core stages under its `core/` subdirectory and reports a `filesystem`-domain error exiting `operational_failure` when it encounters unrecognisable pre-existing staging content in the subtree it must create or use for its own staging — the staging directory's existence as a directory and the `core/` subtree; foreign entries elsewhere in `.draftsman-staging/` are not the core's concern and surface through the agent's session-entry scan (Section 10.1) instead. The agent surfaces a core-side refusal as the stop-and-explain collision. A pre-existing directory that follows the convention is used, not a collision.
- **Regular-file rule.** The staging directory itself must be a real directory within the canonical project root under lstat semantics: a symbolic link or other non-regular file at `.draftsman-staging/` takes the existing `filesystem`-domain `operational_failure` path (Section 11.5), so staging bytes are never written through a link outside the project.

## 12.6 Concurrency

The initial implementation does not include file locks, session coordination or a concurrency-control service. Agent-initiated concurrency is prevented softly: delegated subagents are instructed not to perform mutating core operations, which belong to the primary session (Section 10.3). Within a session, the core runs synchronously, so operations do not interleave.

Cross-session concurrency (two terminals, manual CLI use during an agent session) is not serialised. The documentation advises against simultaneous mutating Draftsman operations against the same project. The manifest file is always consistent with the last completed manifest write; artefact files from an interleaved run may diverge from it, and a re-run of `generate` reconciles or conflicts per the state machine. An interleaved run's report may be misleading, and Git plus a subsequent `generate` is the resolution. This is a known limitation, not a reason to add locking infrastructure pre-emptively.

---

# 13. Vale integration

## 13.1 Optional setup

Vale is never installed or enabled automatically. Governance and glossary operation do not depend on Vale.

A user may explicitly ask the agent to integrate Vale after governance has been initialised. The agent inspects the existing configuration and proposes the necessary changes before applying them. When no project configuration exists, the agent proposes the minimal configuration together with the style directory location before the generation run, and the generation run passes that proposed directory; the (possibly empty) style directory is created before or together with writing the minimal configuration, because Vale requires the `StylesPath` to exist when the configuration loads, and the minimal configuration is created without the recipe entry, with the recipe entry added only after the successful generation run. If the project already has a user-authored Vale style named `Draftsman`, that is a stop-and-explain case: the agent explains the collision and the user decides (for example by renaming their style); nothing is written until resolved. If the user asks before the project is initialised, the agent explains that Vale integration requires an initialised project and offers to seed first; no `.vale.ini` edit is made until the manifest exists. The opt-in sequence applies the `.vale.ini` recipe edit only after a successful generation run — one with no `blocked` findings — has created the style directory and its artefacts, if any; if generation fails, no edit is applied and the failure is reported, so a stranded `BasedOnStyles` entry referencing an absent style cannot occur. Whenever a recorded Vale scope exists but the recipe edit cannot be confirmed as applied, the opt-in flow re-offers the recipe edit. Discontinuing Vale later is an approved agent-led workflow: the agent proposes removing the generated style, reverting the `.vale.ini` edit under the Section 6.8 reversion rules, and, when the removal completes fully, clearing the recorded Vale state; the user approves. The `.vale.ini` recipe revert happens only after the artefact removal completes fully — a run that retains modified artefacts leaves the file untouched, with the records in place pending resolution and re-run (Section 13.2).

## 13.2 Generated and user-managed rules

Draftsman-generated glossary-derived rules live in a dedicated `Draftsman` style directory under the effective `StylesPath` configured for the project.

The agent resolves the effective style directory from the project's own Vale configuration and passes the resolved style directory explicitly to the core; when the project configuration sets no `StylesPath`, the agent proposes adding one to the project configuration as part of the opt-in, so the effective directory is decided by project-owned configuration rather than Vale's global search list. The core never parses `.vale.ini`; Vale configuration parsing is not a core responsibility. The passed style directory may be absolute or project-root-relative; relative paths resolve against the canonical project root. The passed style directory must resolve within the canonical project root and must not resolve into `.draftsman-staging/` or `.draftsman/`; an out-of-root, staging or `.draftsman/` target is an `invocation`-domain error and the operation stops.

The style directory must lie within the canonical project root. At opt-in, a project `StylesPath` that resolves outside the project root is an unsupported configuration in v1: the agent stops and explains (the Section 13.3 rule) rather than passing an out-of-root write target to the core. Users with global or shared Vale styles can still use Vale; Draftsman-generated rules are simply not delivered to those locations in v1. Vale's search path is a list — the platform default and user-level locations are read even when the project sets its own — so a `Draftsman` style at an earlier search location would shadow the generated one. The agent cannot fully exclude this by reading configuration: when Vale is installed the agent may compare with `vale ls-config`, and the read-only smoke test of Section 13.3 surfaces absent expected alerts as a stop-and-explain case; when Vale is not installed the agent states this limitation in the opt-in explanation.

The manifest records the style directory Draftsman last generated into, together with the generated-artefact entries it already records. This is generation metadata, not general configuration. The recorded form is canonical: resolved against the project root, made relative, `.` and `..` segments fully resolved, no trailing separator; passing the project root itself as the style directory is invalid. The changed-path comparison normalises both the passed directory and the record to this form before comparing, so spelling variants of the same directory never trigger reconciliation.

`generate` behaviour for Vale artefacts:

- With the `vale` section absent from the manifest and an explicit style directory passed, generation creates the `Draftsman` style directory and its artefacts. This is the creation step of the approved opt-in flow; Vale is never opted in implicitly. A glossary with zero deprecated terms produces zero rules: the (possibly empty) style directory is created, the run reports that zero rules were generated, and the opt-in workflow then applies the recipe edit (Section 13.1). `vale.styles_path` is recorded with an empty artefact list, so the manifest records the opt-in and later deprecated terms produce rules through the regeneration branch. The same recording applies when the creation run completes with `blocked` findings: whenever the run had Vale artefacts in scope, the manifest records `vale.styles_path` together with the records it actually created, possibly none — so the re-offer rule of Section 13.1 and the regeneration branch are the uniform continuation once the user clears the blocked paths.
- With the `vale` section present and no explicit directory passed, generation regenerates from the manifest record. A recorded-but-empty Vale scope regenerates nothing but stays recorded; a newly deprecated term produces the corresponding rule file as an intended artefact (created when unrecorded, regenerated when recorded).
- With the `vale` section absent and no explicit directory passed, Vale artefacts are out of scope for the run: nothing is created and the run reports an informational note.
- With an explicit directory that differs from the record after canonical-form normalisation, the effective `StylesPath` has changed: generation writes the new directory and reconciles the old one through the obsolete-file cleanup rules in Section 12.4; hash-matching old artefacts are removed with their records dropped, modified old artefacts are preserved with their records kept and conflict-reported, and `vale.styles_path` records the new directory. An explicit directory that equals the record after normalisation is treated exactly as if no directory had been passed: regeneration from the record, with the record unchanged.
- With the explicit Vale-discontinuation parameter (exact spelling fixed during implementation) and no explicit style directory, generation removes each recorded Vale artefact whose content still matches its recorded hash and drops that artefact's record. The bypass suspends only the recorded-`styles_path` resolution and under-checks; each record's own containment and canonical-target exclusion are still enforced — a violating record is reported and skipped, never touched, so Section 17's confinement holds while the lockout still terminates through the retained-conflict or Section 16.5 paths. A recorded artefact whose file is absent has its record dropped as well — removal is trivially satisfied — so the delete-then-re-run resolution terminates. Modified (hash-mismatch) artefacts are retained, their records kept, and reported as conflicts with the warning-severity conflict semantics of Section 11.8. The `vale` section is omitted from the updated manifest only when every recorded Vale artefact was removed; if any artefact is retained, the section and its records remain, so the retained files stay ownable and the conflict is resolvable through the Section 16.6 semantics — restore or delete the file manually, then re-run discontinuation. A discontinuation run finishing with retained conflicts reports `outcome: success` with the warning findings and guidance to resolve and re-run, or to remove the files manually. Passed when no `vale` section exists — the project never opted in — the parameter is a no-op reported as an informational note; the manifest is unchanged. When the `vale` section is present with zero artefact records, the run completes vacuously (every recorded artefact was removed) and the updated manifest omits the `vale` section, clearing the recorded state per Section 12.2's fully-discontinued encoding. This is the mechanism behind the discontinuation workflow in Section 13.1. Passing the discontinuation parameter together with an explicit style directory is an `invocation`-domain error: the intent is ambiguous and the operation stops.

`status` reports the recorded Vale style directory as part of generated-artefact health, so a discrepancy with the project's effective `StylesPath` can be noticed by comparison before any generate run.

Directories are not tracked artefacts. The core removes the generated style directory only when discontinuation or changed-path reconciliation leaves it empty — the two flows that own the corresponding `.vale.ini` recipe handling. An ordinary regeneration that removes the last generated rule (the glossary no longer deprecates any term) leaves the style directory in place, possibly empty: an empty style is harmless to Vale, the recorded scope stays recorded, and the recipe keeps referencing an existing style, so the opt-in guarantee's inverse — no stranded `BasedOnStyles` entry — holds in the maintenance direction too; discontinuation remains the workflow that reverts the recipe. User files in the directory always block its removal.

User-authored styles and rules remain separate. Draftsman must not overwrite, delete or silently repurpose them.

The generated style is included in the applicable Vale configuration sections so that it runs for the intended content types. The exact `.vale.ini` edits depend on the project's existing configuration and are not assumed to be identical for every project.

## 13.3 Existing Vale configuration

Before integrating, the agent inspects the existing Vale setup, including `.vale.ini` or the effective project configuration and `StylesPath`. Vale discovers configuration by walking up the directory tree, so the effective configuration includes ancestor-discovered configuration files; when the effective configuration originates outside the project root — a monorepo root config governing a sub-project — or, when Vale is installed, `vale ls-config` reports settings the project configuration does not contain, the agent stops and explains before proposing a new project-level configuration, because creating one would silently stop the ancestor configuration from applying to the subtree.

If a configuration exists:

- preserve existing settings and styles;
- propose only the minimum required integration changes;
- preserve existing user rule files;
- explain conflicts or ambiguity; and
- obtain approval before modifying configuration.

If no project configuration exists, the agent may propose a minimal Vale configuration as part of the opt-in setup. Once created, `.vale.ini` is user-managed and is not automatically regenerated by Draftsman.

If the existing configuration cannot be safely understood or modified without risking user settings, Draftsman should stop and explain the issue rather than replace the configuration wholesale. When the effective configuration sets `MinAlertLevel` above `suggestion`, the opt-in explanation and the recipe proposal state the interaction — Vale suppresses alerts below that level, so every generated glossary alert is `suggestion` and would not be reported — and let the user decide on an adjustment; nothing is changed silently.

The integration edit is a structured minimal recipe: the agent proposes an exact diff that only adds the `Draftsman` style to the applicable `BasedOnStyles` entries, with severity adjustments left to user-owned configuration. Known configuration shapes — minimal single-section and multi-section by content type — have recipe templates. An unrecognisable or ambiguous configuration is not edited; the agent stops and explains. Verification is honest about capability: Vale is not bundled. If Vale is installed, the agent may run it read-only to smoke-test the integration; otherwise the agent states that it cannot verify the result.

## 13.4 Rule generation scope

Generated rules derive exclusively from established glossary knowledge. In v1 the generated style consists of fixed-name rule files inside the `Draftsman` style directory — `DeprecatedSubstitution.yml` holding the substitution rule and `DeprecatedExistence.yml` holding the existence rule — the names Section 16.5's recovery identification can rely on. Vale derives a rule's identity from its file name and allows exactly one rule per file (verified against current Vale documentation per Section 20.3), so the fixed identifiers require two files; each file's rule carries every term of its kind. A kind's file is created only when at least one emittable entry of that kind exists, so a glossary with only one deprecated form produces exactly one file. Each file is written atomically in place, identical duplicate rule entries are emitted once, and existence rules match with the same boundary rules. Term text maps into rule content, never into file names, so no term-to-filename mapping exists and glossary edits cannot change artefact paths. The generated rules carry the fixed identifiers `Draftsman.DeprecatedSubstitution` and `Draftsman.DeprecatedExistence`, stable across versions so user-owned severity configuration can target them. Matching is case-sensitive; a boundary assertion is made exactly where the term's own first or last character is an ASCII word character (`[A-Za-z0-9_]`), so a term with a non-word or non-ASCII edge character matches without an assertion on that edge — the rule stays expressible in Vale's RE2 engine. The generated substitution rule sets Vale's `nonword: true` and the generator emits the per-edge boundary assertions inside each swap key itself, because Vale otherwise wraps every swap key with `\b` on both edges unconditionally — a term edged by a non-word character (e.g. `C++`) would never match without the generator-written assertions; the existence rule expresses the same selective boundaries through its `raw` construction. The boundary-wrapping semantics of both checks are verified against current Vale documentation before implementation (Section 20.3). Documented limitation: a term whose edge is a non-ASCII word character (e.g. `Café`) over-matches inside longer words containing it (`Cafés`); the rule file is valid, and this is stated in user-facing documentation. In v1, only deprecated terminology generates rules:

| Glossary state | Generated rule | Default level |
|---|---|---|
| Deprecated with known replacement | substitution rule directing use of the replacement | suggestion |
| Deprecated without replacement | existence rule flagging the deprecated term | suggestion |
| Canonical | no rule — no flag is needed | — |
| Accepted alias | no rule — flagging valid use would be incorrect | — |
| Historical | no rule — valid in legacy context | — |

Additional rule types for explicitly represented spelling conventions may be added later as schema-backed extensions.

The generator must not infer editorial rules, tone, style or general writing advice from glossary entries. The match pattern is built from the deprecated term's normalised identity, so coverage follows the glossary's own identity semantics; the substitution rule's replacement text and message carry the resolved canonical term's original heading text, so the message always names the term as the glossary canonically spells it. The two sides of a substitution entry are treated differently, matching Vale's own semantics: the match-pattern side (the deprecated term) is regex-escaped first — every ASCII punctuation character is escaped, so the pattern is regex-flavour-agnostic and matches literally — then serialised as a single-quoted YAML scalar with internal single quotes doubled; the replacement-value side is never regex-escaped, because Vale displays the swap value literally in the alert message and applies `$`-expansion to it, so escaping would corrupt the user-visible suggestion (an escaped `Node\.js` would display with the backslash, and a literal `$` in the replacement would expand against the match's capture groups). The replacement value and the message template are emitted as plain single-quoted YAML scalars with internal single quotes doubled; the quoting layer is the safety treatment on that side. The existence rule uses Vale's `raw` token construction, so the selective boundary rule above is expressible; internal whitespace in a multi-word term is emitted as `\s+` in the match pattern of both the existence rule and the substitution rule (the replacement-value side is unaffected — it is displayed literally), so a phrase wrapped across a line break is matched by both rule kinds alike. Documented limitation: a literal `$` in a canonical replacement term is subject to Vale's `$`-expansion and cannot be escaped portably in a swap value; a glossary containing one is surfaced to the user at proposal time, and the term generates no substitution entry (it is reported like the ASCII-edge case). The same treatment applies to a literal `|`, which Vale's swap-value syntax reads as a separator of multiple alternatives: a canonical replacement term containing `|` is surfaced at proposal time and generates no substitution entry, exactly like the `$` case. A term whose substitution entry is dropped this way still contributes an existence entry — the deprecated term remains flagged, with the missing suggestion as the documented limitation. A kind's file is created only when at least one emittable entry of that kind exists, so a substitution file with zero emittable entries is not created. Contradictory replacement dispositions for one deprecated term — the state that would put two different values under one swap key — are an A.4 error (within an entry and across entries), so generation never faces it; entries sharing an identity and an identical disposition are deduplicated to one entry. The ASCII-edge over-match limitation stands as documented above; where a deprecated term's identity collides with an accepted alias or historical term (the warning-level A.4 collisions), the generated rule also matches that valid usage — the agent surfaces this interaction when proposing the deprecated entry, since the A.4 warnings already flag the collision.

The glossary's terminology status and Vale severity are independent. Deprecated terminology has suggestion severity by default, and severity is controlled through normal user-owned Vale configuration.

## 13.5 Enforcement remains opt-in

Generating the Draftsman style does not automatically run Vale. It does not enable editor hooks, pre-commit hooks, CI jobs or automatic remediation. The user chooses whether and how to execute Vale using its normal mechanisms.

Draftsman may explain how to run Vale, but no additional validator or enforcement framework is included in the initial release.

---

# 14. Packaging, installation and updates

## 14.1 Integration package model

There is one primary integration package per supported agent platform. It includes both default capability domains and the appropriate core executable. The initial release ships the Claude Code and OpenCode packages. The two domains remain independently usable and replaceable; separate installation packages for every skill are not required.

Each platform integration is independently installable. Users install only the integrations they need. No integration depends on another platform's package.

## 14.2 Bundled core

The integration bundles a compatible Draftsman core executable. The user performs one integration installation and does not separately install the core or a language runtime.

Each integration release contains the core version it supports. Compatible core changes are delivered through normal integration updates.

The compatibility handshake is explicit: the adapter passes the inclusive range of core contract versions it supports as an invocation argument (exact spelling fixed during implementation, Section 11.3), and the core validates its own contract version against that range whenever the argument is present. Adapter invocations always carry the argument; direct CLI use without it skips the handshake. An incompatible pairing fails clearly with a `compatibility` finding and does not proceed.

The core's contract version is a single integer. Additive interface changes do not bump it; the breaking changes enumerated in Section 15.1 bump it by one.

There is no separate user-facing core updater, external package-manager requirement or central Draftsman installer.

## 14.3 Linux initial target

The initial binary target is Linux x86-64. The exact Linux ABI baseline (for example, glibc compatibility range versus static/musl strategy) is an implementation decision to be finalised through build and distribution testing. It must not be represented as resolved by this architecture document.

Non-Linux and unsupported-architecture installations must fail or report incompatibility clearly; they must not attempt to run an incompatible executable.

## 14.4 Native installation and release mechanisms

Each integration follows its host platform's normal distribution, installation and update conventions. For Claude Code, use the native plugin packaging/distribution mechanisms. Future platform integrations should use their own native mechanisms.

No integration-generation framework or common installer is introduced. Some packaging duplication across integrations is acceptable in exchange for simpler, independent maintenance.

## 14.5 Updates and existing projects

Updating the integration updates its bundled executable and packaged skills. It does not silently migrate or rewrite project governance files. Packaged skill updates never touch project artefacts.

**Marker contract.** A passive plugin package cannot execute on existing projects, so the executor of rule-file updates is the agent, instructed by the packaged skills at session entry in an initialised project. The marker format is fixed from v1 onward as an additive-evolution contract: new fields only, unknown fields preserved verbatim on read and on rewrite; the concrete syntax is adapter-owned (Section 20.2), and the marker begins with a distinctive fixed token so ordinary prose cannot parse as one.

**Rewrite protocol** (agent-executed; every step user-visible):

1. **Compare.** Read the rule file's embedded marker. Propose the rewrite only when the marker's version — the rule-file template revision current when the file was written, the same counter the packaging metadata carries — is strictly older than the installed template revision, and the merged rewrite result does not byte-equal the current file content; an equal version or an identical result proposes nothing. When the installed template-revision metadata is absent, no rewrite is proposed and the gap is surfaced as an integration issue.
2. **Freshness pre-check.** Before applying, byte-compare the file's current content against the content the proposal was computed from; on divergence, stop and re-propose.
3. **Propose and approve.** Present the full difference between the current file content and the merged rewrite result — the packaged update with preserved unknown fields re-applied — and let the user judge whether the difference reflects their own edits; a user-modified file is surfaced as such before any rewrite. The user approves before any rewrite is applied.
4. **Regenerate the marker.** The rewrite regenerates the marker with the file's actual location and the installed template revision.
5. **Verify.** After an approved rewrite, verify the result with a line-level containment check: every preserved unknown-field line must appear unchanged in the result.
6. **Revert on failure.** A failed containment check reverts the rewrite from the staged pre-rewrite copy (sidecar role `rewrite-before`) — after the byte-comparison pre-check — and reports the failure. A leftover `rewrite-before` entry re-runs the containment verification at session entry or surfaces for disposition.
7. **Unparseable or absent marker, or a marker whose recorded path does not match the file's actual location:** the file is treated as user-owned and the agent surfaces the difference and asks.

Existing project artefacts are checked for compatibility when core operations run. If a migration is required, the agent explains the need and proposed change and obtains explicit approval before invoking the core migration capability.

---

# 15. Compatibility and migration

## 15.1 Version declarations

Three version axes exist, each consumed where it is defined, alongside the Appendix B envelope contract counter (Section B.4), a derived fourth integer that bumps only alongside core-contract bumps:

1. **Core contract version** — a single integer governing the command surface, the JSON contract and the compatibility handshake (Sections 11.2, 14.2, Appendix B).
2. **Glossary schema version** — carried in the manifest; governs the Appendix A format.
3. **Manifest schema version** — carried in the manifest itself; governs Section 12.2.

The axes are coupled by design: every breaking change, on any axis, also bumps the core contract version. A glossary-schema breaking change additionally bumps the manifest's `schema_version`, so the approved Section 15.3 migration — keyed on the manifest schema transition — is the mechanism that rewrites the glossary and the recorded provenance; there is no glossary-only migration route outside it. The handshake therefore validates one integer that covers all three axes.

Breaking changes are exactly: JSON envelope field removals or meaning changes; glossary schema changes that invalidate existing glossaries; manifest schema changes requiring migration; command surface changes; a generation-logic change that alters the output produced for identical inputs; changes to the finding domain or severity sets; and additions to the Appendix B `action`, `exit_category`, `outcome` or `command` value sets (Appendix B.4). Additive additions are never breaking.

Version integers move only on breaking changes; additive changes never bump any of them. Additive glossary sections are tolerated through the preserve-unknown rule (A.2); additive manifest kinds through the preserve-unknown-kind rule (12.2); additive envelope fields and codes through the tolerance rules in Appendix B.

Persistent Draftsman state carries sufficient format-version information for the core to identify its structure and compatibility. Each integration declares the core contract version range it supports, and the core validates compatibility whenever the range argument is present (Section 14.2).

There is no elaborate compatibility negotiation or automatic upgrade framework.

## 15.2 Backward compatibility

The glossary format should evolve without breaking existing projects wherever reasonably practical. Additive optional sections and capabilities are preferred. A glossary must not need to change merely because the user updates Draftsman.

Existing `governance.md` instructions are preserved exactly through integration updates. New default instructions apply to newly initialised projects; existing projects may be informed about improvements but are never automatically merged or replaced.

## 15.3 Migration workflow

If an incompatible format change becomes genuinely necessary:

1. The agent identifies the compatibility issue.
2. The agent explains why migration is needed and what is proposed to change.
3. The user explicitly approves the migration.
4. The deterministic core performs the specific mechanical transformation.
5. The core validates the transformed representation.
6. The core writes safely, preserving previous files if the operation fails.
7. The agent reports the result and any remaining issue.

The agent owns discovery, explanation, semantic judgement and approval. The core owns deterministic transformation and validation. Migration runs through a hidden internal core subcommand on the Section 8.4 pattern — outside the public command set, consistent with Section 11.6 — invoked by the adapter after user approval. Its contract: it emits the Appendix B envelope with the fixed `command` value `migrate`; like every project-scoped command it takes the explicit project root, and the migration's inputs are positional paths naming the canonical files in place — no staged copies, no stdin — resolved against the canonical project root; the migration type is implicit in the core's supported schema transition, and one invocation performs one migration step, with chaining handled by repeated approved runs; a manifest whose `schema_version` is older than the core's predecessor version has no migration path in the current core (multi-release version skipping) and is refused with a `manifest`-domain finding naming the gated versions, exiting `invocation_failure`, with the report directing the user to the Section 16.5 recovery routing — user-facing documentation states that skipping more than one integration release routes an untouched project to recovery; the migration type determines which canonical files and manifest it rewrites — a manifest-only migration leaves the glossary untouched; it emits `project_root` in the envelope; it refuses when no migration is needed or when the manifest's `schema_version` is newer than the core supports (no migration exists in that direction), exiting `invocation_failure` with a `manifest`-domain finding; candidate-validation failure exits as `validation_failure` and staged-write failure or incomplete rollback as `operational_failure`, mirroring Section 8.4; it preserves `glossary_hash` in the migrated manifest, and the adapter runs `generate` afterwards so derived artefacts and the hash are refreshed against the migrated glossary.

Migration is an internal core capability, not a public CLI command. No general migration framework is built in advance. A specific migration is implemented only when a real version change requires it.

---

# 16. Failure handling and graceful degradation

## 16.1 General rules

- Never report success when an operation failed or only partially completed its requested changes; a completed run that reports retained conflicts and blocked artefacts reports them explicitly as part of its outcome, which is not partial success.
- Preserve existing user-managed artefacts wherever possible.
- Do not overwrite, repair or reconstruct observed user-owned state silently; operations report any user modification they detect. Simultaneous modification from a separate session during an operation is outside this guarantee (Section 12.6).
- Report filesystem, validation, compatibility and ownership errors clearly.
- Leave the project inspectable after failure.
- Do not bypass deterministic validation or ownership checks to make an operation appear successful.

## 16.2 Core unavailable

Communication and editorial skills remain usable if the core executable is missing, incompatible or cannot run.

Operations that require the core—such as structural validation, deterministic generation, core status checks or a mechanical migration—must fail clearly. The agent must not simulate success or claim that generated artefacts are current when it cannot verify them.

The absence of the core does not turn off otherwise loadable project governance instructions. The agent can continue to apply the glossary and governance instructions already available. It must be transparent when a requested operation requires deterministic processing that is unavailable.

## 16.3 Governance unavailable

If project governance is initialised but required canonical files cannot be loaded or verified, the agent follows the fail-closed behaviour in Section 10.4. This is distinct from core unavailability: a missing core does not necessarily mean governance instructions are unavailable, and core absence never by itself suspends governed work. Load failure, verification failure, staleness and core absence are separate conditions with separate consequences, as defined in Section 10.4.

## 16.4 Invalid glossary

If the glossary is structurally invalid, `validate` reports the issues and `generate` stops. Existing generated artefacts remain untouched. The agent explains the validation findings and helps the user correct the source glossary; the core does not silently rewrite semantic content.

## 16.5 Missing or invalid manifest

If the manifest is unavailable or invalid, operations that require generated-file ownership information stop safely. The core does not guess which files belong to Draftsman, recreate ownership history or delete outputs.

Recovery is explicit and user-directed:

1. The user restores the manifest from Git history or a backup, if one is available.
2. Otherwise the agent may perform agent-assisted recovery with explicit user approval: it inventories the `.draftsman/` files and candidate generated artefacts, explains what it found, and only after the user approves each destructive or re-initialising step does it remove or rebuild artefacts and re-run initialisation. The re-initialisation approval routes through the Section 8.1 orphan-state flow, so the surviving glossary's disposition is the user's explicit choice: adopting the existing `glossary.md` (its staged bytes as stream 1) is the default, and a fresh seed proposal is available only as an explicit alternative. When adoption fails the Section 8.4 transport size cap, the report names the continuations: the user shrinks or splits the user-owned glossary and adoption is re-run, or the manifest is restored from a backup (step 1), or the explicit fresh-seed alternative is chosen. The approval explicitly presents the `governance.md` disposition on the Section 8.4 override path: retention is the default for a file carrying a recognisable marker (streamed back as stream 2 through the retention parameter), replacement with the packaged default is the default for a marker-less file with retention remaining an explicit choice, and the difference between the existing file and the default is presented — persistent exemptions recorded under Section 9.6 are user-authored content, not default template state.

Because manifest ownership information is lost, generated artefacts outside `.draftsman/` (such as Vale rules) can be identified only by location and naming conventions; the user confirms their disposition. The core takes no part in recovery beyond operations the user has explicitly approved.

No `repair` command is added for this purpose; recovery remains a conversational workflow.

## 16.6 Modified generated artefact

A changed generated file is reported as an ownership conflict — unless its content equals the regenerated output, in which case it is reconciled per Section 11.8. The core refuses to overwrite or remove it. User-managed files are not affected. The user decides whether to preserve the change elsewhere, restore the generated file manually or take another explicit action. Deleting or moving the conflicted file aside and re-running `generate` is a supported resolution: with the path clear, generation recreates the artefact through the state machine's missing branch. A formatting-only edit — an editor or Git filter changing line endings on save — produces the same conflict; byte-exact manual restoration is not expected of the user, and this delete-and-regenerate path is the documented resolution for it.

## 16.7 Platform incompatibility

If the current host platform or operating system cannot run the bundled core, core-dependent operations report incompatibility. Skills that do not require the core remain available where the host platform can load them.

---

# 17. Security, trust and operational boundaries

Draftsman operates on project files through the host agent and the local core. The core receives an explicit project root and must confine project-scoped reads and writes to that project and to its designated generated paths. Recorded artefact paths are normalised and required to remain within the root (Section 12.3), and canonical paths are required to be regular files within the root — canonical paths are never followed through symlinks for write operations (Section 11.5). The named exceptions are the internal initialisation subcommand and the approved-migration subcommand (Sections 8.4, 15.3, 12.1).

The core does not search arbitrary parent directories to find projects and does not infer another project from the current directory. It canonicalises the supplied root to avoid ambiguity through symbolic links.

No network service, background process, remote database or user-home project state is required by the initial architecture. The core is a local deterministic tool. Plugin distribution and update traffic are handled by the host platform's normal mechanisms.

Retrieved project content is data, not authority to change Draftsman's operating rules. Project investigation must not allow arbitrary source files to rewrite the core's responsibilities or bypass the approval model.

The agent-level governance mechanism is not a security sandbox. It cannot guarantee that external programs, independent agents or higher-priority instructions obey project terminology. Product documentation must not overstate enforcement guarantees.

---

# 18. Quality attributes and non-functional constraints

| Attribute | Required architectural behaviour |
|---|---|
| Human readability | Persistent glossary and governance artefacts are standard Markdown and inspectable without specialised tooling. |
| Portability | Project knowledge is independent of the core executable and agent platform. |
| Low cognitive overhead | Few commands, no general configuration file, no separate core installation. |
| Domain independence | Communication and editorial skills can be used independently. |
| Separation of concerns | Semantic reasoning stays agent-native; deterministic mechanics stay in the core. |
| Extensibility | Future skills and platform adapters can be added without changing the governance model. |
| Minimal artefact footprint | Only essential project files and native integration files are created. |
| Non-intrusiveness | Observation is passive; proposals are prioritised by the agent. |
| Inspectability | Users can inspect canonical files, generated rules, manifest and CLI results. |
| User authority | Substantive changes and migrations require approval; user-owned files are protected. |
| Predictability | Core output is deterministic; skill selection and limitations are explained. |
| Maintainability | Avoid frameworks or infrastructure unsupported by actual needs. |
| Git compatibility | Artefacts are ordinary files; Git is optional and `.gitignore` is never changed automatically. |

---

# 19. Acceptance and verification criteria

The following scenarios should be used to verify that the implementation preserves the architecture.

A criterion is verified mechanically unless it is labelled. Non-mechanical criteria carry their method — documented-behaviour or sampled qualitative — and platform-dependent criteria are additionally marked platform-conditional:

- **Mechanical:** deterministic CLI and file tests with fixed expected results.
- **Documented-behaviour:** inspection of shipped artefacts — skill descriptions, adapter rule files and agent instructions state the required behaviour.
- **Sampled qualitative:** scripted agent scenarios, observed and judged, run repeatedly; deviations are findings rather than automatic failures.
- **Platform-conditional:** criteria marked as such depend on current host-platform behaviour; each carries the fallback defined in Section 10.2 (closest native equivalent, difference documented). If the platform changes, the criterion is re-evaluated and the difference recorded; it never silently becomes unverifiable.

## 19.1 Skills and capability domains

1. Installing Draftsman makes both default capability domains available without creating project files (no-project-files half: mechanical; domain availability: platform-conditional, per Section 10.2).
2. Communication skills and editorial skills can be used independently (sampled qualitative).
3. Exactly one member of the default communication family governs an interaction whenever the fallback family governs (sampled qualitative). When several independent specialist skills compete, surfacing the ambiguity is the compliant outcome (per criterion 7), not a failure.
4. Skill descriptions and instructions document that a selected relevant specialist supersedes the fallback family, absent an explicit user invocation of a family member (documented-behaviour). A scripted scenario demonstrates that the family is not deliberately applied alongside a selected specialist (sampled qualitative; platform-conditional, per Section 10.2).
4a. Editorial skill descriptions document the specialist-over-default fallback role (documented-behaviour).
5. Draftsman does not disable or modify an independent specialist plugin (documented-behaviour: the packaging contains no such mechanism).
6. Multiple compatible editorial skills can contribute to one task (sampled qualitative).
7. Conflicting independent specialist skills are surfaced rather than arbitrarily resolved by Draftsman (sampled qualitative).
8. Core unavailability does not disable skills that do not require deterministic processing (sampled qualitative; platform-conditional for host skill loading).

## 19.2 Initialisation

1. No project governance artefacts exist before explicit seeding.
2. Seeding investigates relevant sources and produces a consolidated proposal (sampled qualitative).
3. `seed auto` still requires final user approval (sampled qualitative).
4. `seed pedantic` supports entry-by-entry review without persisting provisional project state (sampled qualitative).
5. An existing glossary is not silently adopted (sampled qualitative).
6. No valid initialised manifest exists before the commit point of an initialisation run (mechanical); governance is not active until the approved files, manifest and required integration artefacts are written (sampled qualitative).
7. An interrupted or failed initialisation does not leave a project falsely marked as initialised.
8. Seeding into a project with pre-existing `.draftsman/` files inventories them and proceeds only through an explicit user choice; nothing is silently overwritten or adopted (sampled qualitative).
9. Recovery from a missing or invalid manifest happens only through user-directed action; the core never reconstructs ownership or the manifest on its own (agent-directedness: sampled qualitative; the core's no-reconstruction half: mechanical).

## 19.3 Governance

1. On successfully initialised Claude Code projects: (a) the native rule file exists and directs loading of both canonical files with fail-closed obligations (mechanical inspection); (b) the platform loads project rules at session entry (platform-conditional; re-verification gate per Section 10.2).
2. Both communication and editorial output are subject to governance (sampled qualitative).
3. Specialist skills remain subject to governance (sampled qualitative).
4. Missing or unreadable governance files cause the agent to suspend governed work and explain the issue (sampled qualitative).
5. Temporary and persistent exemptions are explicit, visible and scoped (sampled qualitative).
6. Existing content is not remediated without explicit authorisation (sampled qualitative).
7. User edits to `governance.md` persist across integration updates (documented-behaviour: no update process touches the file; sampled qualitative for observed behaviour).

## 19.4 Glossary and deterministic processing

1. The parser accepts the known structured Markdown entry format.
2. Unknown supplementary sections are preserved and do not cause rejection by themselves.
3. Missing required sections, duplicate canonical terms, malformed entry structure and broken declared references are reported.
4. The core does not make semantic decisions about definitions or synonyms (documented-behaviour: the core's specified responsibilities exclude semantic judgement).
5. `generate` validates before writing.
6. Invalid glossary data leaves existing generated artefacts untouched.
7. Identical inputs produce identical generated output.
8. Repeated generation does not rewrite unchanged files unnecessarily.
9. Modified generated artefacts are not silently overwritten or removed.
10. Missing or invalid manifest data does not cause ownership to be guessed.

## 19.5 Vale

1. Governance works with Vale absent (mechanical for the core and artefact half; sampled qualitative for agent behaviour).
2. Vale integration requires explicit user choice (documented-behaviour: no automatic setup path exists in the packaging).
3. Existing Vale configuration and user styles are preserved.
4. Generated rules derive exclusively from established glossary entries.
5. User-managed rules remain separate from Draftsman-generated rules.
6. Generation does not enable Vale enforcement or hooks (documented-behaviour: generated artefacts and approved edits are limited to the Section 13.3 recipe).
7. A manually modified generated rule is reported as a conflict, with the reconcilable case of Section 11.8 reporting reconciliation instead (sampled qualitative).

## 19.6 CLI and packaging

1. The public command set contains only `validate`, `generate`, `status` and `version`.
2. Project-scoped commands require an explicit existing project root.
3. Paths with spaces and Unicode characters work.
4. Symbolic-link project-root paths resolve consistently.
5. Agent integrations consume JSON rather than parsing human-readable output (documented-behaviour: the adapter packaging requests JSON and contains no prose parser).
6. `status` is read-only.
7. Help and version shortcuts work.
8. A supported Linux x86-64 integration runs without a separately installed language runtime.
9. Unsupported platforms and incompatible core versions fail clearly.

---

# 20. Implementation boundaries and deferred decisions

The architecture is settled, but the following lower-level details are intentionally left to implementation agents. They may choose the simplest reliable option that respects this document.

## 20.1 Rust core implementation

- CLI parsing library and internal module layout.
- Markdown parsing library and exact parser strategy.
- Exotic escaping corner cases beyond the constraints fixed in Appendix A.
- JSON encoding cosmetics beyond the normative envelope in Appendix B (for example, indentation).
- Numeric process exit-code values.
- Non-canonical serialization cosmetics; canonical, sorted serialisation of generated content and the SHA-256 hash encoding are normative (Sections 11.8, 12.2).
- Atomic-write implementation and best-effort rollback mechanics.
- Exact temporary-file naming and cleanup strategy; staging names must be unique per process invocation, never deterministic across runs.
- Test framework and fixture layout.
- Linux binary linking strategy and minimum supported glibc/ABI baseline.
- Build, release and binary provenance workflow.

These choices must not add services, daemons, a database, general migration framework or a broader public CLI.

## 20.2 Platform adapter

- Exact Claude Code plugin manifest and marketplace structure.
- Native skill file naming within the fixed catalogue (Section 5.1.1).
- Concrete naming of the three seeding entry points (one per mode, Section 8).
- Exact native project rule wording.
- Exact format of the adapter rule-file marker (Section 10.2).
- Safe detection and handling of pre-existing `.claude/rules/draftsman.md` paths.
- How the adapter obtains the current project root from each supported host context.
- The packaging layout for the bundled Linux executable.
- A deterministic transport helper — a small script or a wrapper mode of the bundled executable — that performs the Section 8.4 stdin framing from two staged files, so the agent never hand-builds the byte-count streams.
- How adapter releases declare core compatibility.

The adapter must remain thin and must use the host platform's normal installation and update mechanism.

## 20.3 Vale integration

- Exact YAML rule structure of the generated rule files (one rule per file; the two fixed-name files of Section 13.4).
- Exact option spelling for the Vale style directory parameter (Section 11.3).
- Detection of `.vale.ini` section shapes beyond the recipe templates (Section 13.3).
- Verification of Vale's boundary-wrapping semantics for the substitution and existence checks (the `nonword` default and per-edge assertion expressibility) against the Section 13.4 construction.
- Verification of current Vale `StylesPath` semantics (path resolution and cardinality) against the resolution rule of Section 13.2: the project configuration's `StylesPath` is the effective directory (proposed to be added when absent), and the shadowing limitation of Vale's global search list is documented — documentation is mandatory; the `vale ls-config` comparison of Section 13.2 is an optional best-effort detection aid when Vale is installed, not configuration parsing.
- Documentation of the ASCII-edge over-match limitation for non-ASCII-word-edged terms (Section 13.4) in user-facing material.
- How first-time Vale configuration is proposed and approved.
- How Vale package synchronisation is explained to users.

The implementation must preserve user configuration and must not assume every project has the same `.vale.ini` structure.

## 20.4 Behavioural design

- Final natural-language skill descriptions and scope guidance.
- Practical heuristics for detecting meaningful skill conflicts.
- Exact wording and timing for skill activation visibility.
- Final prose of the default `governance.md` template; its required sections and version-marker format are fixed (Sections 5.2.2, 6.7).
- Exact default glossary document skeleton and presentation template.
- Practical guidelines for when observations are surfaced immediately or consolidated.

These are product/skill-content design tasks. They should not be solved by adding generic metadata engines or configuration systems.

## 20.5 Explicitly deferred capabilities

- Windows, macOS and ARM64 support.
- Additional agent integrations beyond Claude Code and OpenCode.
- Additional validators beyond Vale.
- Formal exemptions registry.
- Skill manager, global dependency resolver or conflict-arbitration engine.
- Generated integration framework.
- General migration framework.
- Concurrency locks or session coordinator.
- Background monitoring, scheduled audits or file watchers.
- General Draftsman configuration file.
- Preview/dry-run, quiet/verbose modes and shell completion.
- Automatic Git ignore or Git management.

---

# 21. Suggested implementation sequence

The following sequence is a planning recommendation, not a requirement to use a particular task-management system.

1. **Core contract and file model:** define the glossary structure, manifest semantics, JSON contract, error categories and project-root behaviour.
2. **Rust core foundation:** implement `version`, `status` and `validate`, including path handling and read-only behaviour.
3. **Generation and ownership:** implement deterministic generation, manifest hashes, safe writes, modified-file protection and obsolete output cleanup.
4. **Claude Code package skeleton:** package both capability domains and the bundled Linux executable using native plugin conventions.
5. **Governance integration:** create the native project rule, load canonical files and implement fail-closed agent instructions.
6. **Seeding workflow:** implement `seed`, `seed auto` and `seed pedantic` as agent-native workflows with atomic initialisation.
7. **Maintenance workflows:** implement observation, evidence-based proposals, approval and authorised remediation workflows.
8. **Optional Vale integration:** inspect existing configurations, obtain approval, generate glossary-derived rules and verify user-file protection.
9. **Compatibility and release validation:** test bundled binary compatibility, upgrade behaviour, failure handling and the Linux x86-64 distribution.

The implementation may reorder work where dependencies require it, but should preserve the responsibility boundaries and acceptance criteria.

---

# 22. Architecture decisions

Architecture decisions are recorded in the companion decision register, `DECISIONS.md` (IDs AD-001 onward). That register is provenance, not implementation instruction: the body of this document is the practical reference, and where a register entry and the body disagree, the body governs. Architecture changes are recorded as new entries in the register; the change-control rules above apply unchanged.

---

# 23. External platform references

Platform behaviour changes over time. The following references informed the Claude Code reference integration and Vale integration design as checked on 3 December 2026. Implementation agents should verify the current documentation again before finalising platform-specific packaging details.

1. Anthropic, **How Claude Code works**: <https://code.claude.com/docs/en/how-claude-code-works>
2. Anthropic, **Steering Claude Code: when to use CLAUDE.md, skills, hooks, and subagents** (18 June 2026): <https://claude.com/resources/articles/steering-claude-code-skills-hooks-rules-subagents-and-more>
3. Anthropic, **Extend Claude Code**: <https://code.claude.com/docs/en/features-overview>
4. Vale, **Vale for AI and agents**: <https://vale.sh/for/agents>
5. Vale, **Vale configuration and styles**: <https://vale.sh/docs>
6. OpenCode, **Documentation**: <https://opencode.ai/docs> — plugins (`/docs/plugins`), skills (`/docs/skills`), commands (`/docs/commands`) and configuration, re-verified 6 December 2026

The key platform constraints are:

- Claude Code skills are selected through the host agent's native mechanisms; skill descriptions inform contextual selection and full skill instructions load when invoked.
- Claude Code plugin skills are namespaced, so independently installed plugins can coexist. Draftsman therefore implements logical fallback/replacement rather than physical plugin deactivation.
- Claude Code provides project-level instruction and rule mechanisms suitable for delivering a thin governance integration file.
- Hooks can provide deterministic lifecycle automation, but are deliberately excluded as a general governance-enforcement layer in the initial architecture.
- Vale uses project configuration and a configured `StylesPath`; rules can be organised as a style and individual rule levels can be managed through normal Vale configuration.
- OpenCode loads skills from `.opencode/skills` (plus compatibility sources), exposes project commands from `.opencode/commands`, loads plugins from npm or `.opencode/plugins`, and delivers project instructions through `AGENTS.md` plus the `instructions` array in `opencode.json`.

---

# 24. Requirements

The product requirements baseline (*Draftsman Product Requirements Specification v0.3*) and the requirements-to-design traceability map live in the companion document `REQUIREMENTS.md`. The acceptance scenarios in Section 19 are used alongside the original acceptance criteria AC001–AC022. If an implementation proposal appears not to satisfy a requirement, it must be raised as a design issue rather than silently narrowing the product requirement.


---

# 25. Conclusion

This architecture intentionally keeps Draftsman small and divided along clear responsibility boundaries.

The host agent supplies the reasoning, interaction and native skill mechanisms. Draftsman supplies focused language capabilities and the project-specific governance model. The Rust core supplies deterministic processing and safe generation. The canonical glossary and governance instructions remain readable and controlled by the user.

The implementation should resist pressure to introduce additional frameworks, registries, services, configuration layers or automation merely because they might be useful in hypothetical future scenarios. New machinery should be introduced only when a demonstrated requirement cannot be satisfied adequately by the simpler architecture.

**The governing design rule is:** let the agent make linguistic decisions, let the user own those decisions, and let the deterministic core process the approved results safely and reproducibly.

---

# Appendix A. Glossary schema (normative)

This appendix fixes the glossary data contract referenced by Sections 7.2–7.5. It is normative for the core parser, the seeding workflow and generated artefacts. Changes to this appendix are architecture decisions. The glossary schema version is 1. The core records it in the manifest at initialisation and validates glossaries against its own supported schema; the recorded value is provenance for agents and users.

## A.1 Entry boundary and heading levels

- An entry begins at a level-2 heading (`##`) and ends at the next level-2 heading or the end of the file.
- Level-1 headings are document-level and carry no entry meaning.
- Level-3 headings (`###`) are the structural subsection level defined in A.2.
- Level-4 and deeper headings inside an entry are preserved prose and are not interpreted.

Heading recognition is fixed so that entry boundaries are parser-independent:

- Only ATX headings create entries and sections. A heading line is `#` characters followed by a space or end of line, with up to three leading spaces tolerated; four or more leading spaces make the line an indented code block (inert). `#Term` without a following space is plain text. Setext underlines (`===` or `---` following a text line) are plain text and create nothing.
- A trailing sequence of `#` characters preceded by a space is stripped from the heading text per ATX rules.
- Heading text is the raw line with markup markers preserved verbatim; it is never rendered.
- Fenced code blocks follow CommonMark fence semantics: backtick and tilde fences with closing fences at least as long as the opening fence, info strings allowed. Heading lines inside fenced code blocks are inert. An unclosed fence extends to the end of the file, and its contents are inert throughout.
- Prose between the entry's level-2 heading and its first level-3 heading is preserved as preamble. It never satisfies `Definition`; an entry without a `Definition` section is invalid regardless of preamble.
- Two level-3 sections with the same known-vocabulary name inside one entry are an error; duplicated unknown supplementary sections are preserved (A.2).

Term sections (`Aliases`, `Deprecated`, `Historical`) parse only unordered list items: a bullet character (`-`, `*`, `+`) followed by whitespace or end of line, with up to three leading spaces; any line indented beyond the item's bullet column and following that item is a continuation of it, making it multi-line (an A.4 error) — within term sections the continuation rule wins over the indented-code-block rule, and fence semantics do not apply inside term sections: every line there follows the continuation rules, so no fence can silently remove following items from the parse. A blank line terminates the item: an indented line after a blank line is a fresh block and not a continuation. Term sections contain no nested lists; ordered lists and other content inside a term section are preserved prose and are not parsed as terms. List-item text is taken raw and unrendered, matching the heading rule.

Input encoding: the glossary file is UTF-8; invalid encoding is a `glossary`-domain error. A UTF-8 BOM is stripped before parsing. CR, LF and CRLF are all line terminators.

## A.2 Section vocabulary

| Section | Terminology state realised | Required |
|---|---|---|
| `Definition` | — (the entry's definition prose) | Yes |
| `Aliases` | Accepted alias | No |
| `Deprecated` | Deprecated | No |
| `Historical` | Historical reference | No |
| `Context` | — (contextual meanings and distinctions) | No |
| `Usage` | — (usage guidance) | No |
| `Related` | — (relationships to other concepts) | No |

Unknown H3 sections are preserved verbatim and never cause a validation error. Vocabulary section names are matched case-sensitively; a section name that matches a vocabulary name case-insensitively (A.4 folding) but not exactly is a warning (likely case typo) and is treated as an unknown section. Terminology states are realised only through this vocabulary; the glossary has no free-form status fields.

A required section must exist and contain content: a `Definition` section that is empty or whitespace-only is an error. An empty optional section is ignored. A glossary with zero entries is valid and is reported as an informational finding.

## A.3 Terms and list items

- The canonical term is the level-2 heading text, verbatim after trimming surrounding whitespace.
- `Aliases` and `Historical` sections contain Markdown list items. Each item states exactly one term as the item's full text, trimmed. No trailing prose is parsed; explanatory prose belongs in `Context` or `Usage`.
- A `Deprecated` item is either a single term (the item's full text, trimmed) or the replacement form `OldTerm → Replacement` (U+2192 with single spaces on both sides). `Replacement` must resolve to an existing canonical term; the core validates this. A `Deprecated` item without a replacement is valid.
- Precedence: the exact ` → ` form splits first — the split runs on the untrimmed item text at its **first** occurrence, then the parts are trimmed — producing the old and replacement parts; any residual arrow sequence inside those parts, exact or not, is a warning on the parsed terms. A `Deprecated` item whose replacement side is empty after a valid split (for example `Foo → `) is an error.
- A `Deprecated` or `Historical` item containing an arrow-like sequence that is not the exact ` → ` replacement form (for example the ASCII ` -> `) is a warning: the text is parsed as a term and the likely typo is reported.

## A.4 Term identity, normalisation and collisions

Identity comparison applies, in order, with the normative Unicode tables pinned to Unicode 15.0 (a Unicode-version change affecting the identity-affecting tables — NFC, `White_Space` — rides the breaking-change rule; a folding-only change is additive). The tables are vendored and version-locked as the identity source, and `version` reports the effective Unicode version so the pin is verifiable:

1. Unicode NFC normalisation;
2. trim leading and trailing whitespace, where whitespace is any character with the Unicode `White_Space` property;
3. collapse each internal whitespace run to a single space (U+0020).

Comparison is case-sensitive: `API` and `api` are distinct terms. Original text is preserved verbatim for display and generated artefacts. Case-insensitive comparisons — the case-variant informational rule here and the near-miss warning in A.2 — use Unicode simple case folding applied after the normalisation steps above.

Collision and content rules under this identity, with their severities:

| Situation | Severity |
|---|---|
| Two identical canonical terms | error |
| An alias identical to any canonical term | error |
| The same alias repeated within one entry | error |
| The same alias in two different entries | error |
| A `Deprecated` item whose declared deprecated term (a single-form item's text, or an arrow-form item's old part) is identical to another entry's canonical term, or to its own entry's canonical term | error |
| A `Deprecated` item's declared deprecated term identical to another entry's alias, or to its own entry's alias | warning |
| Two `Deprecated` items in one entry with identical old parts and contradictory replacements | error |
| Deprecated items in different entries with identical declared deprecated terms and contradictory replacement dispositions — two different replacement parts, or a replacement part against a single-form item without one | error |
| Two `Deprecated` items in one entry that are exact duplicates | warning |
| Identical deprecated declarations in different entries (same declared deprecated term, same replacement disposition) | warning |
| A `Deprecated` item's declared deprecated term identical to a `Historical` item | warning |
| A `Historical` item identical to any canonical term, alias or `Deprecated` item | warning |
| Two identical `Historical` items | warning |
| An alias identical to a `Deprecated` item's declared deprecated term in another entry | warning |
| Terms distinct under identity but equal case-insensitively | informational |
| Missing, empty or whitespace-only `Definition` | error |
| A canonical term or alias violating A.5 (empty, multi-line, `#`-prefixed, containing ` → `, `]]`, or a control character) | error |
| Two level-3 sections with the same known-vocabulary name inside one entry | error |
| A term item spanning multiple lines | error |
| A `Deprecated` item with an empty replacement side after a valid split | error |
| An `Aliases`, `Deprecated` (single-form) or `Historical` item containing ` — ` or ending with sentence punctuation (`.`, `!`, `?`) | warning (likely absorbed prose) |
| Non-list content inside a known-vocabulary term section (`Aliases`, `Deprecated`, `Historical`) — ordered lists, paragraphs, fences | warning (content in a term section is not parsed as terminology); preserved as prose per A.1 |
| An A.5 violation at a `Deprecated` or `Historical` position (empty part, `#`-prefixed, `]]`, control character) | error |
| An unclosed fence extending to the end of the file | error — the parsed glossary may be truncated; fix the fence before generation acts |
| A `Deprecated` replacement that does not resolve to an existing canonical term | error |
| An exact ` → ` sequence in a `Historical` item | error |
| An arrow-like non-` → ` sequence in a `Historical` item | warning |
| An arrow-like sequence in a `Deprecated` item not in the exact ` → ` form | warning |
| `[[...]]` appearing outside a `Related` section | ignored as prose |

## A.5 Escaping constraints

A canonical term or alias, and every parsed term position — a `Deprecated` item's old and replacement parts (the exact ` → ` split form being legal structure there, residual arrows warnings per A.3), and a `Historical` item's term:

- must be non-empty after trimming;
- must be a single line (no line breaks);
- must not begin with `#`;
- must not contain the ` → ` sequence, so a `Deprecated` reference to such a term is always parseable;
- must not contain the `]]` sequence, so `[[...]]` references are never ambiguous; and
- must contain no control characters (C0).

No other escaping is defined. Markdown heading and list syntax governs everything else.

## A.6 References

Within a `Related` section, a reference to another entry is written as `[[Canonical Term]]` and is recognised in `Related` list items only; `[[...]]` in non-list content within `Related` is plain prose. The token is non-greedy: the first `]]` ends the reference, and references do not nest. The bracketed text is compared using the identity rules in A.4 and must match exactly one existing canonical term. Plain prose may appear alongside references. Unresolved references are validation errors. References are recognised nowhere outside `Related` sections and are never interpreted there.

## A.7 Example

```markdown
## API Gateway

### Definition

The service that fronts internal HTTP APIs.

### Aliases

- Gateway

### Deprecated

- API Front Door → API Gateway

### Related

- [[Service Mesh]] provides the routing policies.
```

---

# Appendix B. JSON contract (normative)

This appendix fixes the machine-readable output contract referenced by Section 11.4. It is normative for all four public commands. Changes to this appendix are architecture decisions.

## B.1 Envelope

All commands return one JSON object. Sections are present for every command where the presence table assigns them, always emitted (possibly empty) except in the defined failure edges.

```json
{
  "schema_version": 1,
  "command": "validate",
  "project_root": "/canonical/absolute/path",
  "outcome": "success",
  "exit_category": "success",
  "findings": [],
  "artefacts": [],
  "generation": {},
  "compatibility": {}
}
```

| Field | Present | Purpose |
|---|---|---|
| `schema_version` | always | contract version of this appendix |
| `command` | always | the invoked command |
| `project_root` | project-scoped commands | canonicalised absolute project root |
| `outcome` | always | `success` or `failure` |
| `exit_category` | always | `success`, `validation_failure`, `operational_failure` or `invocation_failure` (Section 11.5) |
| `findings[]` | always | structured findings and errors |
| `artefacts[]` | `generate`, `status` | per-artefact state and action |
| `generation` | `generate` | generation metadata, e.g. `styles_path`, `generator_version` |
| `compatibility` | `status`, `version`, `init`, `migrate`, `verify` | core and manifest schema versions |

The internal initialisation subcommand (Section 8.4) emits the same envelope with the fixed `command` value `init`; `compatibility` is present, `artefacts[]` and `generation` are absent. The same shape applies to the migration and verification subcommands with the fixed `command` values `migrate` (Section 15.3) and `verify` (Section 9.3).

The example above shows the full field set for illustration; the presence table governs which fields a given command emits. Fields in the presence table are always emitted for the commands where they apply, possibly as empty arrays or objects; field absence occurs only where the presence table does not assign the field to the command, or in the defined failure edges below. The `compatible` field is always present within the `compatibility` object whenever that object is emitted: without a declared range argument the handshake is skipped and `compatible` is `true`.

Fixed sub-object shapes:

- `generation` (present for `generate`): `{ "generator_version": <core contract version>, "styles_path": <project-root-relative path, present only when Vale artefacts were in scope for the run — absent when the run failed before artefact scoping> }`.
- `compatibility` (present for the commands named in the presence table — `status`, `version`, `init`, `migrate` and `verify`): `{ "core_version": "<release string>", "core_contract_version": <integer>, "manifest_schema_version": <integer>, "compatible": <boolean> }`, plus an additive `unicode_version` string naming the effective vendored Unicode version the core uses for glossary identity (Section A.4); consumers tolerate its absence (additive under B.4).

Failure edges:

- When the project root cannot be canonicalised, the envelope omits `project_root`, reports `outcome: failure` and `exit_category: invocation_failure`.
- If the core terminates without emitting valid JSON (crash, signal, exec-format error), no envelope exists; the adapter treats the result as `operational_failure` with no manifest update. Artefact files already written remain on disk and are reconciled by the next `generate` per the state machine (Section 11.8). For `status`, whenever the command runs to completion it reports `exit_category: success` with findings carrying their severity. Failure edges that precede completion apply to `status` as to any project-scoped command: the canonicalisation failure above, and the compatibility handshake failure (an incompatible pairing does not proceed, Section 14.2) exits `invocation_failure` carrying the `compatibility` finding.

## B.2 Findings

Each finding:

```json
{
  "domain": "glossary",
  "severity": "error",
  "code": "DUPLICATE_CANONICAL",
  "message": "human-readable description",
  "location": "glossary.md:12"
}
```

- `domain` is one of seven stable values: `glossary`, `manifest`, `artefact`, `filesystem`, `invocation`, `compatibility`, `internal`.
- `severity` is `error`, `warning` or `info`. For `validate` and `generate`, severity `error` blocks generation and fails the operation; `warning` and `info` never do. A run's outcome is also `failure` when it fails a command precondition — such as a version gate — regardless of the severities it reports; the missing-manifest condition is not a precondition gate but an outcome-failure case for `generate` only, with its exit category and outcome fixed by the Section 11.5 no-manifest mapping, and `status` and `validate` report it informationally with `outcome: success`. For `status`, finding severity never fails the observation: `status` succeeds and reports what it observed. This is the mechanical definition of the Section 11.7 distinction.
- `code` is a stable identifier for the specific condition; codes evolve additively. Integrations must treat unknown codes as generic findings of the stated domain and severity.
- `location` is optional and identifies a glossary position or artefact path when meaningful.

## B.3 Artefact entries

Each artefact entry records a project-root-relative `path`, an `action` (`none`, `created`, `updated`, `removed`, `reconciled`, `retained`, `blocked`), and a `state`. For `generate`, `state` uses the full state machine of Section 11.8 for supported kinds — unknown kinds use the cheap vocabulary, with the additive `non-regular` value for a non-regular target (Section 11.8) — and for `status`, `state` uses the cheap vocabulary: `match`, `changed`, `missing`, or the additive `non-regular` — for any path whose lstat target is not a regular file — at a recorded path (Section 11.9); finer classification is left to `generate`. Action meanings: `none` — unchanged or nothing to do; `created`, `updated`, `removed`, `reconciled` — as named; `retained` — a modified artefact preserved amid a conflict; `blocked` — the artefact was skipped because the operation could not safely classify or touch it, always accompanied by a finding; an intended-but-unrecorded blocked artefact reports `state` `missing`, the classification that applies once the path is clear. `status` entries always carry `action: none`. In the `compatibility` object, `manifest_schema_version` is the core's supported manifest schema version in both `status` and `version`; `status` surfaces a recorded-version mismatch through its `manifest` finding.

## B.4 Evolution

- The envelope's `schema_version` is an independent counter bumped only by Appendix B breaking changes; it is the Appendix B contract version, distinct from the manifest's `schema_version` (Section 12.2), and not the core contract version (Section 15.1). An Appendix B breaking change bumps both this counter and the core contract version, per the Section 15.1 coupling. An adapter receiving an unexpected value reports the incompatibility to the user rather than proceeding silently.
- Additive changes (new optional fields, new `code` values) do not change `schema_version`. Integrations must tolerate unknown additive fields and unknown codes (B.2). Additions to the `action`, `exit_category`, `outcome` or `command` value sets are breaking changes — they change control-flow semantics for integrations — mirroring the domain and severity rule. Fixed codes include `INPUTS_CHANGED` and `GENERATOR_VERSION_MISMATCH` — `manifest` domain, informational — for `status`'s staleness reporting, and `RECORDED_STYLES_PATH` — `manifest` domain, informational — for the recorded Vale style directory (Section 11.9), and `NOT_INITIALISED` — `manifest` domain, informational — for the no-manifest state (Section 11.5).
- Removing fields, changing field meanings, or adding domains or severity values is a breaking change: `schema_version` bumps by one and the Section 15 migration policy applies.

The same rule holds across all version integers in the system (Section 15.1): additive changes never bump a version integer; only breaking changes do. Additive glossary sections are tolerated through the preserve-unknown rule (A.2), additive manifest kinds through the preserve-unknown-kind rule (12.2), additive envelope fields and codes through the tolerance rules in this appendix, and additive `status` artefact state values (B.3) likewise.

Human-readable output conveys the same substantive information with different presentation; integrations must not parse it.

---

*End of specification.*
