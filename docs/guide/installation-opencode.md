# Install Draftsman for OpenCode

This guide covers installing the Draftsman integration for OpenCode, verifying it, and what to expect afterwards. For what governance does once it is seeded, see the [governance guide](governance.md).

## What the Package Is

The integration is the plugin package `@draftsman/opencode` with:

- The default skills
- The seeding command `/seed`
- The bundled Draftsman core executable.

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

For evaluating an unpublished build, build the core and assemble the package,
then point a local-directory entry at the assembled directory (the directory
containing the assembled package's `package.json`):

```sh
sh scripts/build-release.sh
sh adapters/opencode/build.sh --core-bin dist/draftsman-linux-x86_64
```

```jsonc
{
  "plugins": ["./adapters/opencode/dist"]
}
```

The assembly takes the core as a build input: `--core-bin` names the built
executable and the assembly copies it into the package; without it the
assembly fails. The assembly also needs the repository checkout. Installing
the package from a git URL is not supported, because nothing assembles the
package on a consumer machine; install it from npm instead.

## Verify

After installation, run the bundled core from the installed package to confirm the installed version:

```sh
<package root>/bin/draftsman version
```

When a Draftsman skill is loaded, its base directory is `<package root>/skills/<skill id>/`, so the executable is `<skill base directory>/../../bin/draftsman`. Command details and exit codes are in the [CLI reference](../reference/cli.md); there is nothing else you need to run by hand.

## What Installation Does Not Do

The skills and commands are registered by the plugin from files inside the installed package; they are not copied into your project's `.opencode/` directory. Installing or updating the package creates nothing in any project: no `.draftsman/`, no rule file, no staging entries, no configuration changes. Project governance exists only after you explicitly seed it, and seeding always ends in your approval before anything is written.

Your own skills and commands with the same identifiers or names take precedence under OpenCode's native rules; the Draftsman defaults are ordinary replaceable skills.

## Platform Support

Linux x86-64 only.

## Where Governance Lands After Seeding

Seeding creates the canonical files under `.draftsman/` and one project rule file at `.opencode/rules/draftsman.md`, which points the agent at the canonical files. Seeding always writes this file fresh, overwriting whatever occupies the path, and any existing occupant is named in the proposal you approve before anything is written. If the occupant is a directory or a symlink, or the `rules` directory cannot be created, seeding stops and reports instead. The file carries the integration's platform facts — how to invoke the core and where the canonical files live. To load the rule file, the agent proposes adding one entry to the `instructions` array in the project's `opencode.json`, or creating a minimal `opencode.json` when none exists; each of the two changes is proposed with your explicit approval as part of the same coordinated initialisation.

**`AGENTS.md` is never modified by Draftsman.** Governance delivery uses the rule file and the `instructions` entry instead.

From there, the [governance guide](governance.md) covers seeding, maintenance and removal, and the [limitations catalogue](limitations.md) lists what governance will and will not do.

## Uninstall

Remove the package the same way you installed it: if it was added globally with `opencode plugin add @draftsman/opencode`, remove it through the same plugin mechanism; if it was added as a `"plugins": ["@draftsman/opencode"]` entry in your `opencode.json`, delete that entry yourself — Draftsman never edits your configuration. That removes the default skills, the `/seed` command and the bundled core; nothing else needs deleting.

Uninstalling touches no project: it does not remove `.draftsman/`, the rule file under `.opencode/rules/`, or the `instructions` entry in your `opencode.json`. If you seeded governance and want it gone as well, run the removal recipe in [Remove Draftsman](governance.md#remove-draftsman).
