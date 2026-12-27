# OPT-25: sequential first-pass LinkGraph winner rows

**Decision: NO-GO.** Keep Opt23 production code. In the first complete 8-run block the candidate took 113.25 ms longer on average (+2.56%); there was no peak-memory reduction. Results were mixed across pairs, so this is not a claim of a reproducible slowdown. No second block: neither the specified 30–40 ms improvement nor a memory benefit was suggested.

Base main: `5b3eb6e5807e011b9177ba9b2089dcbc8af25660` (Opt23 production code, Opt24 result documentation). Source/test candidate: `184db7294510291a8851c59b24b347f60fc403b1`. Independent branch NCK-OPT25. No production integration or push.

## Change and guarantees

The original first pass traverses canonical keys, initially sets all dense entries to None and inserts resolved rows by slot. The candidate allocates capacity only, checks the encounter and canonical lengths, requires each encountered slot to equal the next dense index and appends a resolved row. The store's finalize code derives both orders from the same form_order; the canonical walk uses its entries directly (permutation via traversed ordinals or sorting). Slot alone is never treated as a valid external handle: resolve_winner still validates it with registry.form. Public row/direct checks are unchanged. On any density or resolution failure the partial buffer leaves scope before the old canonical construction, reproducing canonical error priority and dense/sparse behavior. Collecting forward/reverse edges, public ordering, native profile verification, winner policy, and dev settings are unchanged. No second full-size table is live.

## Correctness

Checked release: ck-links 16/16 (including two new differential tests), ck-store 46/46, CLI ordinary 3/3 and installed 4/4 sequential. Existing fixture construction was shared with private tests; existing assertions unchanged. Shuffled encounter vs canonical order compares every row's winner, exact Coverage and range, complete ordered edges, direct and incoming results with the original canonical constructor for the same registry. Includes cycle and forwards. Non-dense handle subset forces true sparse fallback; two deliberately foreign handles (same/different session generations) assert the exact first canonical error instead of encounter error. The hole simulates a sparse published slot sequence and does not claim that the current fixture builder generates holes.

All timed runs published with exit 0: 2,169,344 forms, 2,171,199 versions, 36,908 edges, 931 partial FLST, 2,167,900 native-only, 513 inactive, 0 blocked/diagnostics, 2,281,145,947 retained bytes; English tables 9 / 156,658 entries. Strict E2E: exit 1, 2 blocked / 173 diagnostics, no publication. Installed ESMs were read-only; isolated save tests used temporary output. Not a live-editor measurement.

## Measurements

Both CLIs built at the same worktree/target path, release default opt-level 3, debug=0, incremental=0, debug assertions=true, overflow checks=true, LTO=false, cargo --release --locked --offline. External monotonic wall through process exit, child CPU (GetProcessTimes), peak working set and peak pagefile charge. W4/B128, inherited 0x5f affinity verified per run. Ran after all E2E and compilation; warm consumer Windows desktop, not exclusive/reserved. Admission: <=1.5 busy cores over 2 s, >=4400 MiB free and within 256 MiB of initial accepted RAM. Input and executable SHA-256 verified before/after; same four inputs as Opt23/24 (Fallout4, DLCCoast, DLCNukaWorld, SimSettlements copy). No outliers discarded.

|Arm|Wall ms|CPU ms|Other system CPU ms|Peak WS MiB|Peak private charge MiB|
|---|---:|---:|---:|---:|---:|
|A|4432.25|6105.5|4918|2996|4111.75|
|B|4545.5|6199.25|5718.75|2996|4111.75|

B won 2/4 adjacent pairs (chronological A-B: +36, -216, -420, +147 ms). Background activity was higher on B, hence no strong causal claim about the slowdown.

|Run|Arm|Wall ms|CPU ms|Free before MiB|Peak WS MiB|Peak private MiB|
|---:|---|---:|---:|---:|---:|---:|
|1|A|4308|6203|5340|2996|4111|
|2|B|4272|6094|5201|2996|4111|
|3|B|4591|6297|5243|2996|4112|
|4|A|4375|6078|5148|2996|4112|
|5|B|4806|6297|5116|2996|4112|
|6|A|4386|5953|5122|2996|4112|
|7|A|4660|6188|5121|2996|4112|
|8|B|4513|6109|5115|2996|4112|

Executable SHA-256: A: `d9c8092424d6ddb16dbd77455cfbbc5881423095d59fb3192fc9bc2c2edf4da4`, B: `c9416a7640acea9577f55bc43ee7a9d9008d84b7c2a6700a41353eb3a478a7bd`.

Fixture SHA-256 in input order: `a3fa1e66d75f80f33f864bf471d25b27f48c1cdbb97acb55c4df83b64ccee1d9`, `b8817779595f3576f6268e46b8295c85bc682d1c60c199191b5600cf5941680a`, `8adb27458d10b1f09c5cd5c564af995a9d5a2e45b664418445b8063d3c8f7fb9`, `f6e72114da0a8745e5491075a7bcf42cd268a22f6cdbf485bfa64adcfa9fc796`.

Evidence in the branch worktree: `agent-audit/evidence/opt25/` (runner, raw counters and stdout, test/build logs, both binaries). Removed isolated compiler target: 122283899 bytes (116.62 MiB logical); source, evidence and both measured binaries preserved.
