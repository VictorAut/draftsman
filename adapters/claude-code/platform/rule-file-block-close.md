
### Platform Values (Claude Code)

- Core executable: `${CLAUDE_PLUGIN_ROOT}/core/draftsman`. Packaged templates live in `${CLAUDE_PLUGIN_ROOT}/templates/`: `governance.md`, `glossary.md` and `rule-file.md` (the source template for this project rule file, whose managed block is the comparison target above).
- Project root: the opened project directory, `${CLAUDE_PROJECT_DIR}`.
- Conventional rule-file path: `.claude/rules/draftsman.md`.
- Governance delivery: Claude Code loads project rules under `.claude/rules/` as part of its project instructions automatically; no configuration entry is needed.
- If the host does not substitute `${CLAUDE_PLUGIN_ROOT}` or `${CLAUDE_PROJECT_DIR}` in this file, they name the installed plugin's directory and the opened project directory respectively; resolve them before invoking the core.
- User-owned instruction file: `CLAUDE.md`.
<!-- draftsman:platform-facts end -->
