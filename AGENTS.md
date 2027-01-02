# NCK contributor rules

## Documentation layout

- Keep the complete task register, backlog, completion records, evidence index and detailed cards in [tasks/](tasks/). Keep standalone task/review reports in [reports/](reports/). Update the corresponding links and indexes when adding a document. The root `TASKS.md` is a compatibility pointer only, not the live register.

## Coordination

- For first-alpha priorities read [tasks/ALPHA-ROADMAP.md](tasks/ALPHA-ROADMAP.md); A01–A40 are planning slots, not claimable canonical IDs. Preserve the full roadmap, all mandatory tests and actual scope limitations. From A21 onward use the six execution clusters: one coherent implementation, one canonical issue/branch/owner, one final independent review and consolidated applicable E2E per cluster. Group related verified fields of a record type instead of separate tasks for each field; never weaken scope or safety.
- Read `tasks/TASKS.md`, `ROADMAP.md`, API references and applicable crate contracts. Check live Issues (open and closed), assignees, claims and PRs for overlap. Follow [claim rules](tasks/TASKS-BACKLOG.md#taking-a-task). One canonical issue per stable ID, one owner per task; never start a task because an index row is available.
- Existing Ready issue: comment exactly `CLAIM <ID>` in that issue. For an eligible unassigned catalog ID with no issue, submit the development-task form once; wait for maintainer triage, then claim the canonical issue. Blocked cards are not claimable. A contributor must not assign ownership or change the status themselves.
- **Warning: already claimed means stop.** Only a maintainer may confirm ownership, after rereading the latest issue state and ensuring no other owner. The maintainer records the single contributor, branch and UTC date in the issue, assigns them when GitHub permits, and sets `status: in progress` instead of `status: ready`. Do not begin until this confirmation is visible. Pending requests, automation replies and a lack of warning are never ownership. Release abandoned claims through the maintainer; only then return to Ready when eligible.
- Work in one bounded feature branch or fork from current `origin/main`. Keep unrelated changes out. External contributions are welcome by PR, not direct writes to main.
- Prioritize the core editor functionality. Queue external PR reviews until the core functionality is established; do not merge unreviewed contributions. Review any eventual PR independently against the same acceptance criteria as maintainer work.

## Implementation

- Do not add source-code comments, including inline, block and documentation comments, in authored code or tests. Use clear names and put explanations in Markdown documentation. Check touched source with a language-aware comment scan; distinguish comments from literals and preserve required third-party license notices.
- Keep it simple, bounded and evidence-driven. Record observed physical versions, selected field widths, order, optional cases and physical provenance in `reverse.md`; never infer support across unobserved gaps.
- Preserve existing contracts, diagnostics, opaque bytes, immutability and memory limits. Recheck the raw GMST DATA/STAT budget boundaries when typed outcomes change.
- Never redistribute proprietary binaries, game assets, credentials, private logs or other sensitive data. Use legally installed fixtures read-only; save disposable copies and verify originals.
- Update `API.md` and `API_ERRORS.md` for every changed external operation: purpose, inputs and limits, returns, errors, causes and caller recovery. Mark unsupported/planned behavior explicitly; verify both files if no contract changes.

## Verification and release

- Preserve existing tests; add meaningful negative, boundary and regression coverage. Follow [TESTING.md](TESTING.md): focused cloud Debug/Release and necessary Windows Release E2E per accepted task/cluster (one consolidated gate for its covered slices); full regression every fifteen accepted numbered stages (next NCK-105; run once before publication if a cluster crosses it), before release, after changes to critical shared mechanisms, or when rechecking a detected full-regression failure. Verify nonzero test counts, report exact SHA, scope and deferred checks. Reuse verified immutable fixture copies, copy only required assets, and minimize SSD writes. Do not weaken tests or fabricate evidence.
- Measure optimizations with controlled A/B runs on equivalent fixtures; distinguish measured results from hypotheses and avoid claims about native CK or GUI without measurements.
- Merge only after independent review and successful tests/E2E. Push accepted main immediately to the existing origin, verify the remote SHA, and branch the next task from that main. Never mark a rejected, unverified or local-only candidate Done.
- Update `tasks/TASKS.md` and `ROADMAP.md` with accepted scope, commit/test evidence and limitations; mark the issue Done and close it after verified publication. Clean only disposable artifacts.
- Keep the alpha progress bars at the beginning of all five README translations consistent with the accepted slice count in `tasks/ALPHA-ROADMAP.md`; count only acceptance-ready publication, never unaccepted work or feature parity.
