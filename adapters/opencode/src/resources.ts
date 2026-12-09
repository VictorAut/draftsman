// Draftsman OpenCode plugin — resource registration.
//
// This module registers the packaged skills and seeding commands with the
// host through the platform's native skill and command registries. It reads
// the package's own files and adds in-memory registrations only: it never
// creates, copies, modifies or removes any file in any project, never reads
// or writes project configuration, never invokes the core, and never touches
// user-owned instruction files.
//
// Failure behaviour: a packaged file that is missing or unreadable skips its
// registration with a logged warning. Registration never throws; a broken
// installation must not take the host down — the affected capabilities are
// simply absent, and governance is undelivered in sessions where no rule file
// was delivered.

import { readFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"
import { Skill } from "@opencode/plugin"

/** The packaged skill documents, in catalogue order. */
export interface SkillEntry {
    id: string
    relativePath: string
}

/** The packaged seeding command documents, one per mode. */
export interface CommandEntry {
    name: string
    relativePath: string
}

export const SKILLS: readonly SkillEntry[] = [
    { id: "concise-communication", relativePath: "skills/concise-communication/SKILL.md" },
    { id: "structured-communication", relativePath: "skills/structured-communication/SKILL.md" },
    { id: "accessible-communication", relativePath: "skills/accessible-communication/SKILL.md" },
    { id: "technical-documentation", relativePath: "skills/technical-documentation/SKILL.md" },
    { id: "user-facing-prose", relativePath: "skills/user-facing-prose/SKILL.md" },
    { id: "commit-and-review-writing", relativePath: "skills/commit-and-review-writing/SKILL.md" },
]

export const COMMANDS: readonly CommandEntry[] = [
    { name: "seed", relativePath: "commands/seed.md" },
    { name: "seed-auto", relativePath: "commands/seed-auto.md" },
    { name: "seed-pedantic", relativePath: "commands/seed-pedantic.md" },
]

// ---------------------------------------------------------------------------
// Minimal structural views of the plugin context. Only the members this
// package uses are named; anything else is left to the host's own types.

interface SkillEditorLike {
    add(skill: {
        id: unknown
        name: unknown
        description: string
        path: unknown
        content: string
    }): void
}

interface CommandInvocationLike {
    sessionID: string
    prompt: { text?: string; [key: string]: unknown }
    delivery?: unknown
}

interface CommandEditorLike {
    add(definition: {
        name: string
        description: string
        execute(input: CommandInvocationLike): Promise<void>
    }): void
}

export interface PluginContextLike {
    skill?: {
        transform(callback: (editor: SkillEditorLike) => void): Promise<unknown>
    }
    command?: {
        transform(callback: (editor: CommandEditorLike) => void): Promise<unknown>
    }
    session?: {
        prompt(input: {
            sessionID: string
            text: string
            delivery?: unknown
            [key: string]: unknown
        }): Promise<unknown>
    }
}

// ---------------------------------------------------------------------------
// Package-root discovery: the directory containing this package's manifest,
// found by walking up from the module's own location. Resolved once per
// setup; it never depends on the working directory or any project state.

function findPackageRoot(startDir: string): string | undefined {
    let dir = startDir
    for (;;) {
        try {
            const manifest = JSON.parse(readFileSync(join(dir, "package.json"), "utf8")) as {
                name?: unknown
            }
            if (manifest && manifest.name === "@draftsman/opencode") return dir
        } catch {
            // Not here; keep walking up.
        }
        const parent = dirname(dir)
        if (parent === dir) return undefined
        dir = parent
    }
}

/** The installed package root, or undefined when it cannot be resolved. */
export function packageRoot(): string | undefined {
    try {
        return findPackageRoot(dirname(fileURLToPath(import.meta.url)))
    } catch {
        return undefined
    }
}

// ---------------------------------------------------------------------------
// Packaged-document loading.

interface LoadedDocument {
    fields: Map<string, string>
    body: string
}

/**
 * Splits a packaged Markdown document into its frontmatter fields (one
 * `key: value` pair per line; the value is the rest of the line, trimmed)
 * and its body (everything after the closing delimiter, leading blank lines
 * removed). Returns undefined when the document has no well-formed
 * frontmatter block.
 */
function splitFrontmatter(raw: string): LoadedDocument | undefined {
    if (!raw.startsWith("---\n")) return undefined
    const end = raw.indexOf("\n---", 4)
    if (end < 0) return undefined
    const afterDelimiter = raw.indexOf("\n", end + 1)
    if (afterDelimiter < 0) return undefined
    const fields = new Map<string, string>()
    for (const line of raw.slice(4, end).split("\n")) {
        const colon = line.indexOf(":")
        if (colon <= 0) return undefined
        fields.set(line.slice(0, colon).trim(), line.slice(colon + 1).trim())
    }
    return { fields, body: raw.slice(afterDelimiter + 1).replace(/^\n+/, "") }
}

function readDocument(root: string, relativePath: string): LoadedDocument | undefined {
    try {
        return splitFrontmatter(readFileSync(join(root, relativePath), "utf8"))
    } catch {
        return undefined
    }
}

function warn(message: string): void {
    console.warn(message)
}

/**
 * The platform API documents branded value constructors for some skill
 * fields; use them when present and pass plain values otherwise, so the
 * registration works under either runtime shape.
 */
function branded(container: unknown, value: string): unknown {
    const maker = container as { make?: (v: string) => unknown } | undefined
    if (maker && typeof maker.make === "function") return maker.make(value)
    return value
}

function skillFieldValue(value: unknown, fallback: string): unknown {
    const holder = value as { fields?: { path?: unknown } } | undefined
    return branded(holder?.fields?.path, fallback)
}

// ---------------------------------------------------------------------------
// Registration.

/**
 * Registers the packaged skills and commands with the host. Never throws:
 * every registration is guarded, and a failure skips that registration with
 * a warning instead of taking the host down.
 */
export async function registerResources(ctx: PluginContextLike): Promise<void> {
    const root = packageRoot()
    if (!root) {
        warn(
            "draftsman: cannot resolve the installed package root; " +
                "Draftsman skills and commands are not registered. " +
                "See the package README for how to locate the installation.",
        )
        return
    }

    // The command prompts name the resolved package root so the seeding
    // workflows can find bin/ without any project-side state.
    const packageRootLine =
        `Draftsman integration package root: ${root}`

    if (ctx.skill) {
        for (const entry of SKILLS) {
            try {
                const loaded = readDocument(root, entry.relativePath)
                const name = loaded?.fields.get("name")
                const description = loaded?.fields.get("description")
                if (!loaded || !name || !description) {
                    warn(
                        `draftsman: skipping skill ${entry.id}: ` +
                            "packaged document missing, unreadable or lacking frontmatter",
                    )
                    continue
                }
                await ctx.skill.transform((editor) => {
                    editor.add({
                        id: branded(Skill?.ID, entry.id),
                        name: branded(Skill?.Name, name),
                        description,
                        path: skillFieldValue(Skill?.Info, join(root, entry.relativePath)),
                        content: loaded.body,
                    })
                })
            } catch (error) {
                warn(`draftsman: skipping skill ${entry.id}: registration failed`)
                warn(String(error))
            }
        }
    } else {
        warn("draftsman: skill registration is unavailable in this host; skills are not registered")
    }

    if (ctx.command) {
        for (const entry of COMMANDS) {
            try {
                const loaded = readDocument(root, entry.relativePath)
                const description = loaded?.fields.get("description")
                if (!loaded || !description) {
                    warn(
                        `draftsman: skipping command ${entry.name}: ` +
                            "packaged document missing, unreadable or lacking a description",
                    )
                    continue
                }
                const body = loaded.body
                await ctx.command.transform((editor) => {
                    editor.add({
                        name: entry.name,
                        description,
                        execute: async (input) => {
                            // Mirror the platform's file-command argument
                            // fallback: the template as-is, with non-empty
                            // arguments appended after a blank line.
                            let text = `${packageRootLine}\n\n${body}`
                            const args = (input.prompt?.text ?? "").trim()
                            if (args.length > 0) text += `\n\n${args}`
                            if (!ctx.session) {
                                warn(
                                    `draftsman: command ${entry.name} invoked but ` +
                                        "the session API is unavailable; the seeding prompt was not submitted",
                                )
                                return
                            }
                            await ctx.session.prompt({
                                ...input.prompt,
                                sessionID: input.sessionID,
                                text,
                                delivery: input.delivery,
                            })
                        },
                    })
                })
            } catch (error) {
                warn(`draftsman: skipping command ${entry.name}: registration failed`)
                warn(String(error))
            }
        }
    } else {
        warn("draftsman: command registration is unavailable in this host; commands are not registered")
    }
}
