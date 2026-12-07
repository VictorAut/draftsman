# Install Draftsman for Claude Code

This guide covers installing the Draftsman integration for Claude Code, verifying it, and what to expect afterwards. For what governance does once it is seeded, see the [governance guide](governance.md).

## What the integration contains

The integration is a Claude Code plugin with three kinds of content:

- the six default skills: the three-member user-communication family and the three editorial skills;
- the three seeding entry points: `/draftsman:seed`, `/draftsman:seed-auto` and `/draftsman:seed-pedantic`;
- the bundled Draftsman core, a standalone Linux x86-64 executable, so no separate core installation is needed.

## Install

Install the plugin through Claude Code's native plugin mechanism. A Draftsman release is published as a plugin package; the concrete place you install it from, such as a marketplace or a repository, is announced with each release in the [release history](../about/release-history.md).

## Verify

After installation, run the bundled core to confirm the version and compatibility:

```sh
<installed plugin>/core/draftsman version
```

The command reports the core version and its compatibility information. Command details and exit codes are in the [CLI reference](../reference/cli.md); there is nothing else you need to run by hand.

## Platform support

The bundled core targets Linux x86-64 only. On any other platform the executable is not part of the installed plugin: the six skills remain usable, and every operation that needs the core reports it as unavailable instead of simulating a result.

## What installation does not do

Installing or updating the plugin creates nothing in any project: no `.draftsman/` directory, no rule file, no staging entries, no configuration changes. Project governance exists only after you explicitly seed it, and seeding always ends in your approval before anything is written.

## Where governance lands after seeding

Seeding creates the canonical files under `.draftsman/` and one project rule file at `.claude/rules/draftsman.md`, which points the agent at the canonical files. If that path is already occupied by a file that is not Draftsman's own prior artefact, the integration uses the first free name in the sequence `draftsman.md`, `draftsman-2.md`, `draftsman-3.md` and so on rather than overwriting anything; the chosen path is named in the proposal you approve. The rule file carries a machine-readable marker recording its own path, which is how updates and removal find it.

From there, the [governance guide](governance.md) covers seeding, maintenance and removal, and the [limitations catalogue](limitations.md) lists what governance will and will not do.

## Platform notes

The statements above about how plugins install, how project rules load and how skill selection works describe the Claude Code platform as verified at delivery. Platform behaviour may change with platform updates; Draftsman's behaviour follows the platform's current mechanisms, and this guide is updated when a change matters. One consequence is worth reading in full: skill replacement is platform-conditional agent behaviour, and a session in which no Draftsman skill activates while the project rule file is absent receives governance from neither delivery channel. See [the limitations catalogue](limitations.md#13-skill-replacement-and-delivery-are-platform-conditional).
