Everything the integration runs lives inside the installed plugin package, relative to its package root:

- Core executable: `<package root>/bin/draftsman`
- Transport helper: `<package root>/bin/draftsman-transport.sh`
- Packaged templates: `<package root>/templates/` — `governance.md`, `glossary.md`.

Resolve the package root through whichever anchor is available:

1. When a Draftsman skill is loaded, its base directory is `<package root>/skills/<skill id>/`, so the executable is `<skill base directory>/../../bin/draftsman` and the helper is `<skill base directory>/../../bin/draftsman-transport.sh`.
2. Prompts submitted by the `/seed`, `/seed-auto` and `/seed-pedantic` commands begin with a line naming the resolved package root: `Draftsman integration package root: <absolute path>`. Use that path as `<package root>`.
3. Otherwise, locate the installed `@draftsman/opencode` package (see the package README for how). If no anchor resolves the executable, the skills remain usable, every operation that needs the core fails clearly, and nothing is simulated.
