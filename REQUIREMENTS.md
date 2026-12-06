# Draftsman — Requirements

**Status:** Requirements reference for `ARCHITECTURE.md`
**Authoritative baseline:** *Draftsman Product Requirements Specification v0.3*, 2 December 2026. This document maps that baseline onto the architecture; it does not restate or replace it.
**Change control:** Changes to requirements must be recorded as requirement changes (see `ARCHITECTURE.md`, "Authority and change control"). This file is updated when the mapping changes, never silently.

## Requirements traceability

The following map provides a practical route from the v0.3 requirements to the architecture design. It is a grouped traceability map rather than a restatement of every requirement row.

| Requirements baseline area | Principal requirements | Design coverage |
|---|---|---|
| User-communication skills | FR001–FR006 | Sections 2, 5.1 and 19.1 |
| Editorial-standard skills | FR007–FR015 | Sections 2, 5.1 and 19.1 |
| Skill replacement and interoperability | FR016–FR021 | Sections 5.1.2–5.1.3 and 19.1 |
| Skill orchestration and visibility | FR022–FR032 | Sections 5.1.3–5.1.5 and 19.1 |
| Governance and glossary | FR033–FR047 | Sections 2, 5.2, 7 and 9.6 |
| Initialisation and seeding | FR048–FR058 | Section 8 |
| Ongoing governance | FR059–FR068 | Section 9 |
| Remediation and consistency | FR069–FR072 | Sections 9.5 and 19.3 |
| Visibility and interaction | FR073–FR078 | Sections 5.1.5, 9.4 and 10 |
| Vale and validation | FR079–FR086 | Sections 5.5, 11, 13 and 19.5 |
| Human readability and portability | NFR001–NFR002 | Sections 6–7 and 18 |
| Low cognitive overhead and domain independence | NFR003–NFR005 | Sections 2–5 and 18 |
| Extensibility and interoperability | NFR006–NFR007 | Sections 4, 5 and 14 |
| Minimal artefact footprint and skill clarity | NFR008–NFR009 | Sections 5–6 and 18 |
| Non-intrusiveness and inspectability | NFR010–NFR011 | Sections 5.1.5, 9.4 and 18 |
| User authority and predictability | NFR012–NFR013 | Sections 3, 6, 9, 12 and 16 |
| Maintainability and Git compatibility | NFR014–NFR015 | Sections 6, 14, 18 and 20 |

## Acceptance criteria

The acceptance scenarios live in `ARCHITECTURE.md` Section 19 and are used alongside the original acceptance criteria AC001–AC022. If an implementation proposal appears not to satisfy a requirement, it must be raised as a design issue rather than silently narrowing the product requirement.
