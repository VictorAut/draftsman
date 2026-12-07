# Release history

This file records what changed in each released Draftsman version, newest first. A new section is added at the top for each released version, describing user-visible changes only.

## 0.1.0 — 2026-12-07

### Added

- The Draftsman framework: a lightweight language-governance layer for AI agents, with two capability domains of default skills, three user-communication skills (`concise-communication`, `structured-communication`, `accessible-communication`) and three editorial skills (`technical-documentation`, `user-facing-prose`, `commit-and-review-writing`). The defaults are independently usable, replaceable and disableable through the host platform's normal mechanisms, and installing Draftsman creates nothing in any project.
- Optional project governance: three seeding workflows (guided, autonomous and entry-by-entry pedantic), each ending in explicit user approval before anything is written. An initialised project carries `.draftsman/glossary.md`, `.draftsman/governance.md` and `.draftsman/manifest.json`, plus one platform rule file that points the agent at the canonical files.
- The deterministic core CLI with the four public commands `validate`, `generate`, `status` and `version`, in human-readable and JSON output modes, with documented exit codes.
- The optional Vale integration: an explicitly opted-in, glossary-derived `Draftsman` style with the two fixed rules `Draftsman.DeprecatedSubstitution` and `Draftsman.DeprecatedExistence`, generated at `suggestion` severity and controllable through user-owned Vale configuration. Governance works fully without Vale, and generating rules enables no automatic enforcement.
- The Claude Code and OpenCode integration packages, each bundling the Linux x86-64 core so no separate core installation is needed.
- The documented limitations catalogue (`docs/guide/limitations.md`), stating plainly that governance is instruction-following and not a security sandbox, together with every other documented limitation.
