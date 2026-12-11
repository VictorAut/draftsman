# Draftsman

**Lightweight language-governance framework for AI agents.** 

![Draftsman](assets/draftsman.png)

## Overview

```text
+-----------------------------------------------------+
|                                                     |
|                  PROJECT GOVERNANCE                 |
|                      (Optional)                     |
|                                                     |
|     glossary + governance contract + manifest       |
|      (exists only after you explicitly seed it)     |
|                                                     |
+-----------------------------------------------------+
                           |
                           | applies to
                           v
+-----------------------------------------------------+
|                                                     |
|                    DEFAULT SKILLS                   |
|                (Immediately available)              |
|                                                     |
| +-----------------------+  +----------------------+ |
| |   User Communication  |  | Editorial Standards  | |
| |                       |  |                      | |
| |     How the agent     |  |     How the agent    | |
| |       writes to       |  |         writes       | |
| |          YOU          |  |     DOCUMENTATION    | |
| +-----------------------+  +----------------------+ |
|                                                     |
+-----------------------------------------------------+
```
## Skills

Draftsman comes with ready-to-use writing and communication skills.

### User Communication

Three default skills cover how the agent talks to you. Their scopes coexist, and a relevant specialist communication skill supersedes a default for the overlapping scope.

- `concise-communication`: terse, direct answers with minimal preamble.
- `structured-communication`: organised technical depth with headings and explicit caveats.
- `accessible-communication`: plain language for non-specialist audiences.

### Editorial Standards

Three default skills cover how the agent produces written artefacts. Their scopes coexist, and a relevant specialist editorial skill supersedes a default for the overlapping scope.

- `technical-documentation`: READMEs, API references, design and architecture documents.
- `user-facing-prose`: end-user guides, announcements, onboarding text.
- `commit-and-review-writing`: commit messages, PR descriptions, code-review comments.

## Project Governance

Governance is not switched on by default upon installation, albeit being draftsman's more powerful feature. 

It begins only after explicit seeding: the agent investigates the project's terminology, proposes a glossary, and writes the canonical files upon your approval. 

After that, `.draftsman/` holds a glossary, a governance contract and a manifest, all as ordinary Markdown and JSON files. See [governance guide](docs/guide/governance.md).

## Installation

<details>
<summary><b>Claude Code</b></summary>

[Claude Code installation guide](docs/guide/installation-claude-code.md)
</details>

<details>
<summary><b>OpenCode</b></summary>

[OpenCode installation guide](docs/guide/installation-opencode.md)
</details>

## Why Draftsman?

There are fantastic agent skills out there that manage an agent's language production. These tools are great ways to manage an agent's:

- Tone
- Style
- Verbosity
- Pedantry
- Token usage

However, such skills lack the ability to converge the agent's language to a specific sub-set, or "allowed" semantics.

Draftsman was conceived to solve this with a managed glossary and governance contract.

## Where to Next

- [Governance guide](docs/guide/governance.md): seeding, day-to-day obligations, maintenance, updates and removal.
- [CLI reference](docs/reference/cli.md): commands, arguments and exit codes.
- [Limitations](docs/guide/limitations.md): everything Draftsman will not do.

