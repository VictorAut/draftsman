# @Draftsman/Opencode

Draftsman language governance for [OpenCode](https://opencode.ai): six default
communication and editorial skills, one seeding command, governance
delivery, and a bundled deterministic core executable.

Draftsman helps a project define its terminology in a glossary and a
governance contract, then keeps the agent's language-producing work honest
against them: canonical files in `.draftsman/`, verified loads, fail-closed
behaviour, and no silent fallbacks.

## Install

Either install the package globally:

```sh
opencode plugin add @draftsman/opencode
```

or add it to the project's `opencode.json`:

```jsonc
{
  "plugins": ["@draftsman/opencode"]
}
```

For unpublished evaluation, build the core, assemble the package, then point
the entry at the assembled directory:

```sh
sh scripts/build-release.sh
sh adapters/opencode/scripts/assemble.sh --core-bin dist/draftsman-linux-x86_64
```

```jsonc
{
  "plugins": ["./adapters/opencode/dist"]
}
```

The core reaches the package only as a build input: `--core-bin` names the
built executable, the assembly copies it to `dist/bin/draftsman`, and there is
no fallback, so an assembly without it fails. The assembly also needs the
repository checkout, because it assembles the shipped skills, commands and rule
template from the repository's shared sources; the rule template is a static
concatenation of a shared head, a shared block opening and the platform block
closing. Installing the package from a
git URL is not supported, because nothing assembles the package on a consumer
machine; install it from npm instead. A registry install receives the
assembled package with its bundled core.

## Verify

Resolve the installed package root (the skills' base directory is
`<package root>/skills/<skill id>/`, so the executable is
`<skill base directory>/../../bin/draftsman`), then run:

Inside this repository the package root is `adapters/opencode/dist` after an
assembly.

```sh
<package root>/bin/draftsman version
```

`version` prints the JSON envelope, which reports the product and Unicode normalisation versions.

## What Installation Does and Does Not Do

- The skills and commands are registered by the plugin from files inside the
  installed package. They use the standard `<id>/SKILL.md` and command-file
  shapes, but they are **not copied into your project's `.opencode/`
  directory** — OpenCode's plugin mechanism registers them from the package,
  and installing or updating the plugin never writes project files.
- Installing or updating creates nothing in any project: no `.draftsman/`,
  no rule file, no staging directories, no configuration changes. Nothing is
  created until you explicitly seed.
- The bundled core executable is a Linux x86-64 binary. On other hosts it is
  present but cannot execute; the skills remain usable and every operation
  that needs the core reports the failure instead of simulating a result.
- Your own skills and commands with the same IDs or names take precedence
  under OpenCode's native rules; the Draftsman defaults are ordinary
  replaceable skills.

## Seed

Run `/seed` in a project to begin: it investigates the project's
terminology, proposes a glossary, and — after your approval — initialises
governance. It first asks one short question about how carefully to review —
guided (the default), autonomous, or entry by entry — and the chosen mode
holds for the rest of the flow.

## After Seeding

Seeding creates the canonical files under `.draftsman/`, a project rule file
at `.opencode/rules/draftsman.md`, and —
with your explicit approval of a one-entry diff — an `instructions` entry in
the project's `opencode.json` that loads the rule file. `AGENTS.md` is never
modified by Draftsman.
