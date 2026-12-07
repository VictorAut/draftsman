
# Project Instructions

## Source of Truth

- `.dev/ARCHITECTURE.md` is the authoritative architectural specification.
- `.dev/DECISIONS.md` contains durable technical and design decisions.
- `.dev/ROADMAP.md` tracks project-level work and progress.
- `.dev/WORKFLOW.md` defines the development workflow.
- Individual work-item requirements and approved specifications define their respective implementation scope.

Never silently contradict or weaken an established requirement or decision.

## Engineering principles

- Follow the architecture and established project conventions.
- Prefer simple, maintainable and well-tested implementations.
- Avoid unnecessary dependencies, abstractions and unrelated refactoring.
- Preserve existing behaviour unless a requirement explicitly changes it.
- Use the environment and dependencies managed by mise.
- Do not install project dependencies or development tools globally when they belong in the project environment.

## Testing and verification

- Identify and run the appropriate project checks for every change.
- Add tests for new functionality and relevant regression cases.
- Do not claim a check passed unless it was actually executed and passed.
- Report failures and known limitations accurately.
- Do not substitute successful compilation for meaningful verification.

## Agent conduct

- Read `.dev/WORKFLOW.md` before undertaking development work.
- Respect the responsibilities and permissions of your assigned agent role.
- Do not modify project-management artefacts unless explicitly authorised by your role.
- Do not silently expand assigned scope or change acceptance criteria.
- Do not include references to internal agent workflows or development artefacts in application comments, docstrings, commit messages or user-facing documentation.

## Git and delivery

- The Lead owns final acceptance, project-level state updates and commits.
- Do not push, publish or perform other external release operations without explicit authorisation.
- Keep changes attributable to their respective work items.
