# Install Draftsman for OpenCode

This guide covers installing the Draftsman integration for OpenCode, verifying it, and what to expect afterwards. For what governance does once it is seeded, see the [governance guide](governance.md).

## What the package is

The integration is the plugin package `@draftsman/opencode`. It provides the six default skills, the three seeding commands `/seed`, `/seed-auto` and `/seed-pedantic`, and a bundled Draftsman core executable, so no separate core installation is needed.

## Install

Two routes install the package through OpenCode's native plugin mechanism. Either install it globally:

```sh
opencode plugin add @draftsman/opencode
```

or add it to the project's `opencode.json`:

```jsonc
{
  "plugins": ["@draftsman/opencode"]
}
```

For evaluating an unpublished build, a local-directory entry points at the package directory (the directory containing its `package.json`):

```jsonc
{
  "plugins": ["./adapters/opencode"]
}
```

## Verify

After installation, run the bundled core from the installed package to confirm the version and compatibility:

```sh
<package root>/bin/draftsman version
```

When a Draftsman skill is loaded, its base directory is `<package root>/skills/<skill id>/`, so the executable is `<skill base directory>/../../bin/draftsman`. Command details and exit codes are in the [CLI reference](../reference/cli.md); there is nothing else you need to run by hand.

## What installation does not do

The skills and commands are registered by the plugin from files inside the installed package; they are not copied into your project's `.opencode/` directory. Installing or updating the package creates nothing in any project: no `.draftsman/`, no rule file, no staging entries, no configuration changes. Project governance exists only after you explicitly seed it, and seeding always ends in your approval before anything is written.

Your own skills and commands with the same identifiers or names take precedence under OpenCode's native rules; the Draftsman defaults are ordinary replaceable skills.

## Platform support

The bundled core targets Linux x86-64 only. Unlike the Claude Code integration, the package always carries the bundled executable, and on any other platform that executable is present but cannot run: the operating system reports an exec-format error. The six skills remain usable, and every operation that needs the core reports the incompatibility instead of simulating a result.

## Where governance lands after seeding

Seeding creates the canonical files under `.draftsman/` and one project rule file at `.opencode/rules/draftsman.md` (using the same first-free-name collision fallback as the Claude Code integration). To load the rule file, the agent proposes adding one entry to the `instructions` array in the project's `opencode.json`, or creating a minimal `opencode.json` when none exists; each of the two changes is proposed with your explicit approval as part of the same coordinated initialisation.

**`AGENTS.md` is never modified by Draftsman.** OpenCode's auto-loaded `AGENTS.md` is user-owned and stays that way; governance delivery uses the rule file and the `instructions` entry instead.

From there, the [governance guide](governance.md) covers seeding, maintenance and removal, and the [limitations catalogue](limitations.md) lists what governance will and will not do.

## Platform notes

The statements above about how plugins load, how skills and commands are registered, and how the `instructions` entry delivers project rules describe the OpenCode platform as verified at delivery. Platform behaviour may change with platform updates; Draftsman's behaviour follows the platform's current mechanisms, and this guide is updated when a change matters. One consequence is worth reading in full: skill replacement is platform-conditional agent behaviour, and a session in which no Draftsman skill activates while the project rule file is absent receives governance from neither delivery channel. See [the limitations catalogue](limitations.md#13-skill-replacement-and-delivery-are-platform-conditional).
