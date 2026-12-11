# adapters/shared

Content consumed by both adapter builds (Claude Code and OpenCode) and therefore authored once.

`rule-file.md` is the shared body of the project rule-file template: every fact true for both platforms, ending where the platform-specific values begin. At assembly time each adapter concatenates it with its own `platform/rule-file-block-close.md` — core executable path, project root, conventional rule-file path, governance delivery, user-owned instruction file — into `templates/rule-file.md` inside the shipped package. The seed flow then writes that composed template verbatim into the project (`.claude/rules/draftsman.md` or `.opencode/rules/draftsman.md`) once the user approves, and the host loads it as project instructions every session, where it points the agent at `.draftsman/governance.md` and `.draftsman/glossary.md`.
