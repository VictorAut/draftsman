# Vale Guide

Draftsman can generate Vale rules from your project's glossary, so that the deprecated terminology you have recorded is flagged where Vale runs. This guide explains what the integration does, what it deliberately does not do, and how to control the result. It assumes your project is already initialised; see the [governance guide](governance.md) if it is not.

## Vale Is Optional and Never Automatic

Vale is never installed, enabled or inferred by Draftsman. Governance works fully without it, and generating rules enables no editor hooks, no pre-commit hooks, no CI jobs and no automatic remediation. Enforcement remains opt-in end to end: the user chooses whether and how to run Vale through Vale's own mechanisms. Draftsman may explain how to run Vale, but no validator or enforcement framework ships with it.

## Opt in to Vale

Vale integration requires an initialised project. If you ask before seeding, the agent explains that and offers to seed first; no `.vale.ini` edit is made until the project is initialised.

The opt-in is a proposed, approved change, never a silent one. The agent inspects the existing Vale configuration, including any `.vale.ini` and the effective style path, and then proposes the minimal edit: adding the `Draftsman` style to the applicable `BasedOnStyles` entries, or a minimal configuration if none exists. Existing settings, styles and rule files are preserved. The recipe edit is applied only after a successful generation run has created the style, so a configuration entry never points at a style that does not exist.

One collision stops everything: if the project already has a user-authored Vale style named `Draftsman`, the agent stops and asks, and nothing is written until you decide (renaming your style is the usual resolution).

## The Generated Rules

The generated rules live in a `Draftsman` style directory under the project's effective `StylesPath`. The agent resolves that directory from the project's own configuration and passes it to the core as `--vale-styles-path <dir>` (the [CLI reference](../reference/cli.md) documents the parameter); if the project configuration sets no `StylesPath`, the agent proposes adding one, so the effective directory is decided by project-owned configuration rather than Vale's global search list.

The style contains at most two rule files with fixed names, `DeprecatedSubstitution.yml` and `DeprecatedExistence.yml`, carrying the fixed rule identities `Draftsman.DeprecatedSubstitution` and `Draftsman.DeprecatedExistence`. The identities are stable across versions, so your own severity configuration can target them without chasing renames. Only deprecated terminology generates rules: deprecated terms with a known replacement produce substitution suggestions, deprecated terms without one produce existence flags, and canonical terms, aliases and historical terms generate nothing. Every generated alert has `suggestion` severity by default.

## Control Severity

Severities are adjusted with normal Vale configuration targeting the stable rule identities above. Draftsman never edits severity for you; if you want a deprecated-term alert raised to `warning`, you add that to your own configuration and the generated style stays as generated.

One interaction to know about: if the project configuration sets `MinAlertLevel` above `suggestion`, Vale suppresses every alert the generated style can produce, because all of them are suggestions. The opt-in explanation states this when it applies, and you decide whether to adjust the level; nothing is changed silently.

## Keep the Style in Sync

The style is regenerated from the glossary by the normal maintenance workflow. When an approved glossary edit deprecates a new term, the next generation run produces the corresponding rule; there is no separate sync step to remember.

The generated files are core-owned. A manually edited generated file is an ownership conflict that is never overwritten; the documented resolution is to delete the conflicted file and regenerate. On a new opt-in, a glossary with no deprecated terms yields zero rules: the possibly-empty style directory is created and recorded, which is harmless to Vale, and the recipe keeps referencing an existing style.

Generation never deletes a generated rule. When the glossary stops producing one — the last deprecated term of that kind is removed — the file stays and Vale keeps applying it; the run reports it informationally and the manifest keeps its record. Removing it is an approved cleanup step described in [the limitations catalogue](limitations.md#14-generated-rules-outlive-the-glossary-entries-that-produced-them).

Discontinuing Vale later is an approved, agent-led workflow: the agent proposes removing the generated style, reverting the `.vale.ini` recipe edit, and clearing the recorded state; you approve each step. The removal itself runs through the generation operation's discontinuation parameter (`--vale-discontinue`), which removes each generated file whose content still matches its recorded hash and reports modified files as conflicts instead of deleting them.

## What Verification Can Tell You

Verification is honest about its limits. Vale is not bundled with Draftsman. If Vale is installed, the agent may run it read-only after the opt-in to smoke-test the integration; that is verification, not enforcement — never a hook, never automatic enforcement. If Vale is not installed, the agent says it cannot verify the result rather than claiming success. The generated rule files themselves are deterministic core output, and the manifest records each file with a content hash, so any later change to one is detected rather than assumed.

## Known Limitations

Four limitations of the generated rules are documented in the limitations catalogue, each with its observable effect and remedy:

- [Terms with non-ASCII word edges over-match](limitations.md#2-vale-over-matches-terms-with-non-ascii-word-edges): a deprecated term such as `Café` also matches inside `Cafés`.
- [Some replacement terms generate no substitution entry](limitations.md#3-replacement-terms-that-cannot-generate-a-suggestion): a literal `$` or `|` in the replacement, or a character outside YAML's printable set, means the deprecated term is still flagged by a plain existence alert but the substitution suggestion is absent; such terms are surfaced at proposal time.
- [A user-owned style at an earlier search location can shadow the generated one](limitations.md#10-a-user-owned-vale-style-can-shadow-the-generated-one).
- [A generated rule outlives the glossary entry that produced it](limitations.md#14-generated-rules-outlive-the-glossary-entries-that-produced-them): generation never removes the file, so it keeps firing until an approved cleanup deletes it; the manifest record remains, inert.

One v1 constraint on top: a `StylesPath` that resolves outside the project root is unsupported. Users with global or shared Vale styles can still use Vale; the generated rules are simply not delivered to those locations. The agent stops and explains this at opt-in rather than writing outside the project.
