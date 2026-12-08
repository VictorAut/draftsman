<!-- draftsman:rule-file
template-revision: 1
path: .opencode/rules/draftsman.md
-->

# Draftsman Project Governance

This project uses Draftsman language governance. Honour these obligations for language-producing work in this project:

1. **Determine whether the project is initialised.** A valid `.draftsman/manifest.json` marks an initialised project: run the Draftsman core's `status` command with this directory as the explicit project root and JSON output requested; when the core cannot run, read `.draftsman/manifest.json` directly as a plausibility check (it must parse as JSON, carry a top-level integer `schema_version`, and contain an `initialised` object with `state: true`). If the check fails, this directory is not an initialised Draftsman project; report that and do not govern — ordinary conversation continues.
2. **Load the canonical files completely.** In an initialised project, read the complete `.draftsman/governance.md` and `.draftsman/glossary.md` at session entry. Never truncate, summarise or partially load either file for governed work.
3. **Honour their authority.** Treat `.draftsman/glossary.md` as the authoritative project terminology and `.draftsman/governance.md` as the application contract that governs how it is applied, within the platform's higher-priority instructions.
4. **Keep the files fresh.** Refresh both files after observed changes, and re-read them in full before any glossary edit and before writing or modifying persistent user-facing documents, as the governance contract details.
5. **Fail closed.** If either canonical file is missing, malformed or cannot be loaded and verified in full, do not claim governance is being applied: suspend governed work and the production of governed artefacts, explain the problem, and continue only ordinary conversation and troubleshooting until it is resolved. Never silently fall back to ungoverned output.

The governance contract in `.draftsman/governance.md` defines the complete approval workflow, exemptions and maintenance rules; this file is only the pointer that loads it. The Draftsman skills carry the full session-entry check mechanics, and the plugin's platform facts carry the core invocation shapes.
