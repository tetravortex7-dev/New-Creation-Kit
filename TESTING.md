# Verification tiers

NCK maintains its existing tests. Selection reduces repeated work and disk writes; it does not remove or weaken coverage. Every accepted change still requires independent review, successful applicable tests and real end-to-end (E2E) checks on legally installed fixture copies when file-backed behavior is affected.

## Stage-level gate (default)

1. Before development, record the exact base SHA, affected crates, external operations, dependencies, test filters, fixture requirements and expected behavior. Derive the selection from the diff and contracts, not solely the changed file names. Explicitly account for shared data structures and downstream callers.
2. In cloud, run formatting and compilation checks for affected crates and the focused Debug/Release synthetic tests, including all new/changed tests, negative/boundary cases and directly affected existing regressions. Review unchanged assertions against the base; do not treat a Linux locality refusal as a successful functional test.
3. On Windows, run only the required Release tests for actual file-backed behavior, including the exact affected installed document catalog and CLI entry point, and focused tests that could not run in cloud because of the known locality refusal. Do not run both Windows profiles or every unrelated installed E2E for a narrow change. Expand the selection when changes affect another operation or dependency. When typed dispatch, budgets or representation change, independently check the existing raw GMST DATA and STAT limit regressions, adjacent family behavior, diagnostics and shared type sizes.
4. Verify nonzero test execution for each intended filter; record exact command, SHA, profile, passed/failed/ignored counts, required fixture hashes before/after, any skipped/deferred coverage and independent review result. A zero-match filter is a failure, not a pass. A previous successful baseline is not evidence that an untested changed behavior passed.
5. Merge and push only after independent GO and all required stage-level gates pass. For an [alpha execution cluster](tasks/ALPHA-ROADMAP.md#remaining-execution-clusters-approved-2-january-2027), run the union of affected checks and consolidated real E2E on its exact final candidate; preserve a separately auditable result for each covered A-slot. Do not repeat a complete suite or open a new review session for each internal field/step. Do not describe a targeted run as a full regression.

For example, the exact installed DEBR tests on Windows can be run separately:

```powershell
cargo test --manifest-path rust-loader/ck-document/Cargo.toml --release --locked --offline --lib -- --ignored --exact debr_tests::installed::installed_debr_catalog_read_only --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test gmst_cli -- --ignored --exact debr::installed_debr_read_only --test-threads=1
```

Set the documented fixture environment variables for the selected tests first. Each command must run one test and pass. Use the matching test names for the actual stage, not DEBR for unrelated changes.

## Full regression checkpoints

Run the full formatting/check/Debug/Release regression across all current crates (21 at NCK-95) plus installed E2E every fifteen accepted numbered stages (next scheduled checkpoint: NCK-105, then NCK-120), before release, after actual changes to critical shared parser, loader, storage, save/transaction, memory or safety mechanisms, or when rechecking a detected full-regression failure. If a cluster crosses a numbered checkpoint, run the full checkpoint once on its exact final candidate before accepting the batch. Otherwise use the focused stage/cluster-level gate; a feature-block boundary alone is not a full-regression trigger. Run the suites in separate sequential groups when helpful. A failed checkpoint blocks further feature progression until resolved. Never skip a required gate due to quota or disk pressure; report the blocker and resolve it.

## Windows fixture and build footprint

- Use one maintainer-managed, git-ignored local cache of verified single-link copies of the eight ESMs, approximately 0.47 GiB. Verify the complete fixture hash manifest and originals before and after each real run; never edit the cached files or original game files. For tests that write, use disposable copies in isolated scratch paths. No concurrent runs may share a mutable scratch path; access the shared fixture cache sequentially.
- Copy only the archives or additional evidence actually required by the selected test. BA2 archive copies and full four-file evidence duplicates are not needed for ordinary typed-record catalog/CLI tests. Keep full archive/evidence copies only for relevant tests/checkpoints, then remove them.
- Compile and run synthetic suites in cloud. Use focused Release-only Windows test targets rather than a fresh full Debug and Release tree each time. A small bounded reusable target may be retained only while needed; remove obsolete outputs and verify disk usage. Preserve evidence logs and required results; clean disposable worktrees and copies, not main or unique files.
- For every completion report the fixture and build cleanup, net space freed, retained reusable cache and exact verification scope.

Baseline measurement, stage 51: full Windows run 13 min 52 s; installed E2E totals 550.55 s (9 min 10 s). Fixture copies occupied 4.001 GiB and duplicate evidence another 0.461 GiB; the eight ESMs alone are 507,336,734 bytes. These observations justify targeted E2E and reuse of a small immutable fixture corpus; future wall-time savings must be measured, not inferred.
