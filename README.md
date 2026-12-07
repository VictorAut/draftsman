# Draftsman

Draftsman is a lightweight language-governance framework for AI agents. It helps a project agree on what its terms mean and how the agent should write, then keeps the agent's language-producing work honest against that agreement. It is agent-native: the host agent platform does the reasoning and conversation, and a small deterministic core does the part that must be reproducible, such as validating the glossary and generating derived artefacts.

## What it provides

Draftsman ships two capability domains of default skills, with optional project governance layered on top. Both domains work immediately after installation, with or without governance; what depends on host-platform behaviour is collected under the platform notes in the [Claude Code](docs/guide/installation-claude-code.md) and [OpenCode](docs/guide/installation-opencode.md) installation guides. The defaults are ordinary skills: independently usable, replaceable and disableable through your platform's normal mechanisms. Installing Draftsman never creates files in any project.

### User communication

Three default skills cover how the agent talks to you. They form a fallback family: exactly one member governs an interaction, and a specialist communication skill you have selected supersedes the whole family.

- `concise-communication`: terse, direct answers with minimal preamble.
- `structured-communication`: organised technical depth with headings and explicit caveats.
- `accessible-communication`: plain language for non-specialist audiences.

### Editorial standards

Three default skills cover how the agent produces written artefacts. Their scopes coexist, and a relevant specialist editorial skill supersedes a default for the overlapping scope.

- `technical-documentation`: READMEs, API references, design and architecture documents.
- `user-facing-prose`: end-user guides, announcements, onboarding text.
- `commit-and-review-writing`: commit messages, PR descriptions, code-review comments.

## Optional project governance

Governance is not switched on by installing anything. It begins only after you explicitly seed it: the agent investigates the project's terminology, proposes a glossary, and writes the canonical files only once you approve the proposal. After that, `.draftsman/` holds the glossary, the governance contract and a manifest, all as ordinary Markdown and JSON you can read and edit in any editor. See the [governance guide](docs/guide/governance.md).

## What Draftsman is not

Governance works through instructions the agent follows. It is not a security sandbox: it cannot guarantee that external programs, independent agents or higher-priority instructions obey the project's terminology, and there is no deterministic enforcement layer that makes them do so. Draftsman does not claim otherwise. The complete statement, together with every other documented limitation, is in the [limitations catalogue](docs/guide/limitations.md).

## Installation

Draftsman targets Linux x86-64. Each integration bundles the core, so installing one package is all you need.

- **Claude Code:** a plugin providing the six default skills, the three seeding commands and the bundled core. See the [Claude Code installation guide](docs/guide/installation-claude-code.md).
- **OpenCode:** the `@draftsman/opencode` plugin package with the same contents, installed through OpenCode's native plugin mechanism. See the [OpenCode installation guide](docs/guide/installation-opencode.md).

## Where to go next

- [Governance guide](docs/guide/governance.md): seeding, day-to-day obligations, maintenance, updates and removal.
- [Vale guide](docs/guide/vale.md): the optional glossary-derived Vale rules and how to control them.
- [Limitations](docs/guide/limitations.md): everything Draftsman will not do, stated plainly.
- [CLI reference](docs/reference/cli.md): the core's commands, arguments and exit codes.
- [Build and release reference](docs/reference/build.md): how the core is built and packaged.
- [Release history](docs/about/release-history.md): what changed in each released version.
