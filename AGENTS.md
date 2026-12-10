# Project Instructions

## Standing Effort and the Addition Gate

**Standing effort:** for the foreseeable future, work on this project
maintains current quality or removes machinery. It does not add machinery.
The user changes this instruction when that stops being true — until then,
treat it as the project's primary direction in every session.

**The asymmetry rule:** removing, simplifying or deleting a component needs
no justification. Adding a new *kind* of thing — a component, protocol,
version counter, schema field, abstraction, configuration surface, process
document, or any other new category of machinery — requires the user's
explicit approval and must name the user need it serves. Adding more of an
existing kind (a helper function, a test, a documentation sentence) needs no
gate. When in doubt about whether something is a new kind, ask.

## Source of Truth

- The code and its tests are the authority on what the system does.
- `.dev/SYSTEM.md` is a short, non-authoritative orientation map: what the
  system is, where things live, and the load-bearing invariants. Where it
  disagrees with the code, the code wins — fix the map when noticed.
- `.dev/DECISIONS.md` is the closed decision register (history intact;
  AD-045 froze it). A new durable decision is recorded in the work item that
  makes it.
- `.dev/ROADMAP.md` tracks project-level work and progress.
- `.dev/WORKFLOW.md` defines the development lifecycle.
- `.dev/archive/` holds historical specifications. Provenance only — never
  implement from them.

Never silently add machinery. Never break a load-bearing invariant listed in
`.dev/SYSTEM.md`.

## Engineering Principles

- Prefer deleting a component over fixing it; prefer the simplest thing that
  satisfies an actual, current user need.
- No speculative machinery: no abstractions, frameworks or versioning for
  hypothetical future needs.
- Follow existing conventions; avoid unrelated refactoring.
- Use the environment and dependencies managed by mise.
- Do not install project dependencies or development tools globally when
  they belong in the project environment.

## Testing and Verification

- Identify and run the appropriate project checks for every change.
- Add tests for new functionality and relevant regression cases.
- Do not claim a check passed unless it was actually executed and passed.
- Report failures and known limitations accurately.
- Do not substitute successful compilation for meaningful verification.

## Agent Conduct

- Read `.dev/WORKFLOW.md` before undertaking development work.
- Respect the responsibilities and permissions of your assigned agent role.
- Do not modify project-management artefacts unless explicitly authorised by
  your role.
- Do not silently expand assigned scope.
- Do not include references to internal agent workflows or development
  artefacts in application comments, docstrings, commit messages or
  user-facing documentation.

## Git and Delivery

- The Lead owns final acceptance, project-level state updates and commits.
- Do not push, publish or perform other external release operations without
  explicit authorisation.
- Keep changes attributable to their respective work items.
