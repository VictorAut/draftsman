# Install Draftsman for Claude Code

This guide covers installing the Draftsman integration for Claude Code. 

For what Draftsman's governance feature does once it is seeded, see the [governance guide](governance.md).

## What the Integration Contains

The integration is a Claude Code plugin with:

- the default skills;
- the three governance seeding entry points: `/draftsman:seed`, `/draftsman:seed-auto` and `/draftsman:seed-pedantic`;
- the bundled Draftsman core executable.

## Install

Install the plugin through Claude Code's native plugin mechanism. A Draftsman release is published as a plugin package; the concrete place you install it from, such as a marketplace or a repository, is announced with each release.

## Verify

After installation, run the bundled core to confirm the version and compatibility:

```sh
<installed plugin>/core/draftsman version
```

The command reports the core version and its compatibility information. Command details and exit codes are in the [CLI reference](../reference/cli.md); there is nothing else you need to run by hand.

## Platform Support

Linux x86-64 only.

## Where Governance Lands After Seeding

Seeding creates the canonical files under `.draftsman/` and one project rule file at `.claude/rules/draftsman.md`, which points the agent at the canonical files. Seeding always writes this file fresh, overwriting whatever occupies the path, and any existing occupant is named in the proposal you approve before anything is written. If the occupant is a directory or a symlink, or the `rules` directory cannot be created, seeding stops and reports instead. The file carries a marker-delimited platform-facts block with the integration's invocation mechanics. A later integration release may propose replacing only that block, showing the diff and asking for your approval first; the rest of the file is never touched by that refresh.

**`CLAUDE.md` is never modified by Draftsman.** Governance delivery uses the project rule file under `.claude/rules/` instead.

From there, the [governance guide](governance.md) covers seeding, maintenance and removal, and the [limitations catalogue](limitations.md) lists what governance will and will not do.
