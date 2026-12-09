
### Platform Values (OpenCode)

- Everything the integration runs lives inside the installed plugin package, relative to its package root.
- Core executable: `<package root>/bin/draftsman`. Packaged templates: `<package root>/templates/` (`governance.md`, `glossary.md` and `rule-file.md`, the source template for this project rule file, whose managed block is the comparison target above).
- Project root: the directory of the project you are working in; pass it as `<root>`.
- Conventional rule-file path: `.opencode/rules/draftsman.md`.
- Resolve the package root through whichever anchor is available:
  1. When a Draftsman skill is loaded, its base directory is `<package root>/skills/<skill id>/`, so the executable is `<skill base directory>/../../bin/draftsman`.
  2. Prompts submitted by the `/seed`, `/seed-auto` and `/seed-pedantic` commands begin with a line naming the resolved package root: `Draftsman integration package root: <absolute path>`. Use that path as `<package root>`.
  3. Otherwise, locate the installed `@draftsman/opencode` package (see the package README for how). If no anchor resolves the executable, the skills remain usable, every operation that needs the core fails clearly, and nothing is simulated.
- Governance delivery: the project loads this rule file through the `instructions` array in the project's `opencode.json` (or `.opencode/opencode.json(c)`). Propose it as a one-entry configuration diff (adding the rule file's project-root-relative path to the existing `instructions` array, or creating a minimal `opencode.json` when none exists) and apply it only after the user approves it, as part of the same coordinated initialisation. If an existing JSONC configuration cannot be edited safely, stop and ask.
- When the rule file or its `instructions` entry is missing, propose re-creating it with explicit user approval from the packaged template.
- User-owned instruction file: `AGENTS.md`.
<!-- draftsman:platform-facts end -->
