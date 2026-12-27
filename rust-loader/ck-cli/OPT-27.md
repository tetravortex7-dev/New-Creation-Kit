# Opt27: deterministic two-worker Validate

**GO for the standalone modular Rust loader, pending independent production review.** Mean end-to-end wall across 32 checked-release runs: 4426.19 → 4352.81 ms (73.38 ms, 1.66% faster). All four counterbalanced block means favored B, but only 11/16 adjacent pairs did; the block gains ranged from 8 to 134.75 ms. This is not a fixed per-load guarantee. No absolute millisecond target was used.

Base main: `b5557c57ef0a6fb28e23a194a0670898b42b35a0`. Candidate: `b8262ff66df30e6180c9e6131739348ef57ba4aa`, isolated branch `NCK-OPT27`. Opt26 and all other rejected candidate code excluded.

## Boundaries and implementation

After PrepareStore, Links, and Init complete, the session has an immutable graph and optional Usage and Init rows. Validate begin → Validated callback entry is the closest existing exclusive phase measurement: two CLI timestamps are captured on entry, before the CLI walks the reports. It excludes Init, the callback's own summary scan, session publication checks and Publish; it includes tiny callback/printing overhead at the beginning. Historical eligible A deltas (247, 267, 250, 248 ms) justified the experiment; historical runs are not counted in the comparison.

W1 and inputs below 16,384 forms retain sequential validation. Otherwise the caller and one scoped worker visit disjoint contiguous halves of canonical form order. Requests for more than two workers do not create extra Validate workers. Both halves run the same per-index order and `inspect` checks; the original Init slice is indexed globally. Writes go into disjoint slices of one final Vec prefilled with safe inert rows; no extra full report table, unsafe code, heap allocation per placeholder, or additional registry caches. The extra linear fill is included in all timing. Sparse repair vectors are joined left then right, using global form indices and original per-form slot indices. On errors both halves are joined, the first canonical failing half takes precedence and incomplete output is discarded. A worker spawn failure drops scratch output and takes the sequential path; runtime worker panics are propagated. Empty/partial flags and pre-existing phase-boundary cancellation remain unchanged. No additional cancellation hook, intra-phase preemption, diagnostic skip or change to public report representation. No dev-profile changes.

## Correctness

Default tests, release/locked/offline, one test thread: ck-validate 17/17 (14 original plus 3 new), ck-session 21/21, ck-init 11/11, ck-links 14/14, ck-cli 3/3. Installed CLI E2E 4/4 at W4/B128; extra W1/B128 publication/binding fixture 1/1 (base then four files). Existing tests and assertions unmodified. Differential tests on the same graph compare exact ordered forms/diagnostics, coverage flags and repair groups across all truncation boundaries, known/unknown and stale-session/foreign Usage, non-trivial and foreign InitRows, foreign targets, ordering failures in both halves, extra InitRows and an empty partial catalog; grouped repairs at indices 1 and 3 apply exactly twice, then zero times. Existing session tests cover cancellation at phase boundaries and failure without replacing the published snapshot. OS thread-spawn failure was not injected.

Installed strict fixture: exit 1, no publication, two blocked forms / 173 diagnostics (Fallout4.esm 00000876 first: 9; SimSettlements.esm 01006349 second: 164). Compatible: 2,169,344 forms / 2,171,199 versions, 36,908 edges, 931 partial FLST, 2,167,900 native-only, 513 inactive, 0 blocked / 0 diagnostics, 2,281,145,947 retained bytes, 9 tables / 156,658 entries. This is the standalone loader, not a live native Creation Kit timing.

## Timings

Both executables built in the same isolated target and path with Cargo release default opt-level 3, debug=0, incremental=0, debug assertions and overflow checks enabled, LTO false, identical toolchain, locked and offline. External monotonic launch-through-exit wall, child CPU, peak working set/private commit, observed process/system activity. Both arms used W4/B128 overall and affinity 0x5f; baseline Validate sequential, candidate Validate exactly two workers. Two mirrored block pairs in chronological order: ABBABAAB, BAABABBA, ABBABAAB, BAABABBA. Last two were committed to together after seeing the variable effect of the first two. All 32 runs returned expected counters and exit 0, none discarded. Preflight: min 4400 MiB available, within ±256 MiB of block starting baseline, ≤1.5 busy cores over 2s, no compiler active. Real desktop not reserved; background system CPU averaged 4462.81/4180.75 ms (A/B). Implementation builds/tests ended before the series. No 4-worker Validate experiment.

| Block | Wall A / B ms | A−B ms | Validate A / B ms | CPU A / B ms | Peak WS A / B MiB | Peak private A / B MiB |
|---|---:|---:|---:|---:|---:|---:|
| All | 4426.19 / 4352.81 | 73.38 | 269.25 / 204.44 | 6169.94 / 6221.69 | 2996.13 / 2995.88 | 4112.06 / 4111.88 |
| 1 | 4354.75 / 4333.75 | 21.00 | 259.50 / 200.00 | 6136.75 / 6222.75 | 2996.25 / 2996.00 | 4112.00 / 4112.00 |
| 2 | 4446.25 / 4316.50 | 129.75 | 267.25 / 196.25 | 6117.25 / 6172.00 | 2996.00 / 2996.00 | 4112.25 / 4112.00 |
| 3 | 4432.75 / 4424.75 | 8.00 | 275.25 / 214.50 | 6117.25 / 6320.25 | 2996.25 / 2996.00 | 4112.00 / 4112.00 |
| 4 | 4471.00 / 4336.25 | 134.75 | 275.00 / 207.00 | 6308.50 / 6171.75 | 2996.00 / 2995.50 | 4112.00 / 4111.50 |

Validate itself saved 64.81 ms on average (24.07%), and was faster in each block mean. Average CPU rose 51.75 ms (0.84%), without meaningful growth in peak working set or private charge. This single machine and fixture do not establish behavior on other CPUs or mod sets.

Executable SHA-256 A: `178862cff92b19428f89abad279071a6d663114ff73fe889ea582ce153c7eb27`; B: `fd0f0fe526c0977f553179380f289940f7e29bb7c6160562aa56f75c55c8172f`. Fixtures read-only, ordered SHA-256:
- Fallout4.esm: `a3fa1e66d75f80f33f864bf471d25b27f48c1cdbb97acb55c4df83b64ccee1d9`
- DLCCoast.esm: `b8817779595f3576f6268e46b8295c85bc682d1c60c199191b5600cf5941680a`
- DLCNukaWorld.esm: `8adb27458d10b1f09c5cd5c564af995a9d5a2e45b664418445b8063d3c8f7fb9`
- Isolated SimSettlements.esm copy: `f6e72114da0a8745e5491075a7bcf42cd268a22f6cdbf485bfa64adcfa9fc796`

Raw runner, four series JSON, 32 CLI logs, builds and tests, and both measured executables retained for independent review under `agent-audit/evidence/opt27`. Cleanup: removed only the reproducible isolated Cargo target (103.84 MiB logical); source, inputs and review evidence preserved. Native quota not measurable.

