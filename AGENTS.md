# New Creation Kit development rules

## External API documentation

- After implementing each module, update the root `API.md` and `API_ERRORS.md` to match the actual external API before independent review and merge into `main`.
- Document each added or changed external operation: purpose, accepted parameters and constraints, return values, error variants, their causes, and concrete caller recovery actions. Keep descriptions concise and consistent with the implementation.
- Cover only externally callable APIs used by the CLI and intended for future UI/MCP integration; do not document private crate internals as public interfaces. Explicitly identify any unsupported or planned behavior.
- A module is not complete until its external API and error documentation have been checked against the code. If no external contract changes, verify both files and record that no update is needed; do not invent API changes.

## Physical record evidence

- For typed FACT reads, keep the observed versions and field widths, omissions and duplicates in `reverse.md`. Check the physical header of each contribution before decoding and retain its provenance. Do not infer support across gaps in the version list.
- When a typed result enum grows, check the public raw GMST DATA budget boundary and document any shift without increasing the limits.

## Integration and Git publication

- Before starting work, read `TASKS.md`, `ROADMAP.md`, `API.md`, and the applicable crate contracts. Check existing GitHub Issues and PRs; claim the exact scope in an issue and change its queue status from Ready to In progress **before implementation**. Record the contributor and branch or issue link; do not duplicate accepted or assigned work. This rule applies to maintainers and AI-assisted contributors as well. If work is abandoned, release the claim back to Ready.
- Only mark a task Done and close its issue after independent review, successful tests/E2E and verified merge and push to main. Update `TASKS.md` and `ROADMAP.md` with the accepted scope, commit/test evidence and outstanding limitations. A failed, canceled or unmerged candidate is not Done.
- After every accepted module, update `ROADMAP.md` with the implemented scope, supported versions/fields or workflows, verified tests and remaining limitations. Keep accepted work, partial coverage, open work and active tasks distinct. Never mark a candidate as completed before independent review and tests/E2E pass. Include the accepted update as part of releasing the module; an unchanged scope must be explicitly checked rather than silently left stale.
- Implement each module on a separate branch created from the verified, up-to-date local `main` synchronized with `origin/main`.
- After the module passes the appropriate tests, real E2E checks, and independent review, merge it into `main` and immediately push `main` to the existing `origin`. Verify that local `main` and remote `origin/main` resolve to the accepted commit. Do not treat a local-only commit as completed or start the next module before this verification.
- Do not merge or push an unverified module; correct any failed checks in its feature branch before acceptance.
