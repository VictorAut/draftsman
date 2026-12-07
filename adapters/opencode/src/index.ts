// Draftsman OpenCode plugin — server part.
//
// The entire plugin is this registration: it exposes the packaged skills and
// the three seeding commands through the host's native registries and does
// nothing else. No project-side writes happen at load time; nothing is
// created in any project until the user explicitly seeds.

import { Plugin } from "@opencode/plugin"
import { registerResources, type PluginContextLike } from "./resources"

export default Plugin.define({
    id: "draftsman",
    async setup(ctx) {
        try {
            await registerResources(ctx as PluginContextLike)
        } catch (error) {
            // A broken installation must never take the host down: the
            // affected capabilities are absent, and the skills' session-entry
            // check is the discovery path for the integration issue.
            console.warn("draftsman: registration failed; Draftsman capabilities are absent", error)
        }
    },
})
