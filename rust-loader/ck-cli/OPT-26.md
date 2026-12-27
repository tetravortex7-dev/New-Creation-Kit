# Opt26: graph-bound canonical row access for Init and Validate

**NO-GO.** The preregistered requirement was a repeatable >=40 ms whole-loader wall gain without higher long-lived memory. The evidence does not establish that.

Base main: `8d7b9b7237d78e9fda6a9dd95aaa9116cbacc2ed`. Candidate `1e4ee1bb221f4d18e82caf7744da192589a181bc`, branch `NCK-OPT26`. No changes to main or push.

## Change and scope

LinkGraph makes a view of the exact borrowed graph, canonical form handle and SourceLinks. The handle comes from that graph's own immutable registry; its construction inserts every one of those forms in its own dense/sparse table. Dense slot indexing is therefore behind the provenance boundary, not proof of validity for an arbitrary caller. Ranges for direct links are resolved against the same graph. Arbitrary row/direct handles stay fully validated, including RepairPlan preflight and InitPlan::prepare. Active-version lookup, generation/owner validation, type and retained-body checks, diagnostic ordering, supplied InitRow identity and winner checks remain. The public two-step Init transition and partial publication are unchanged. No new parallelism, flags, instrumentation, version/classification table or unrelated optimization.

An initial implementation, `dd17ced`, called nth on the mapped canonical iterator when advancing Init. Its first installed save E2E was stopped after excessive CPU before completing; no baseline comparison was made for it. The final candidate indexes the underlying slice first in O(1), then creates just one view. Validate uses the single forward iterator.

## Correctness

Checked-release tests: ck-links 16/16, ck-init 12/12, ck-validate 15/15, ck-session 21/21, ck-cli 3/3, installed 4/4. Existing assertions preserved. Differential checks compare canonical index/iteration to arbitrary-handle lookup, dense and deliberately forced sparse storage, foreign owner/same generation and replacement with a new generation, ordered Init projection/defer results for unknown version/inactive/missing fields, and ordered Validate diagnostics on changed winner, truncated and swapped InitRows. The sparse test forces the representation, not a claim that normal fixtures have holes. Installed strict E2E exits 1, 2 blocked / 173 diagnostics, no publication; full compatibility publishes with 2,169,344 forms, 2,171,199 versions, 36,908 edges, 931 partial FLST, 2,167,900 native-only, 513 inactive, 0 blocked/diagnostics, 2,281,145,947 retained bytes. Game files read-only.

## End-to-end benchmark

Identical builds: same worktree and target path, locked offline release default opt-level 3, debug=0, incremental=0, debug assertions=true, overflow checks=true, LTO=false; dev untouched. W4/B128, inherited mask 0x5f verified each run. External monotonic wall through exit, child CPU, peak working set and peak private/pagefile charge. Each arm waits for a 2-second preflight: <=1.5 occupied cores, available RAM >=4400 MiB and within 256 MiB of the block reference, no enumerated compiler processes. Each input and both executables rehashed before and after each block. No discarded outliers. Not a live Creation Kit measurement; Windows desktop not reserved. No graph/store/Init/Validate table, cache or persisted field added. Only stack borrows; measured peak counters are allocator/OS observations, not retained-object proof.

| Block | Arm | Mean wall ms | CPU ms | Other system CPU ms | Peak WS MiB | Peak private MiB |
|---|---|---:|---:|---:|---:|---:|
| 1 | A | 4263.75 | 6078 | 2933.5 | 2996 | 4111.75 |
| 1 | B | 4292.75 | 6097.5 | 4164.25 | 2996.75 | 4112 |

Block 1: A minus B -29.00 ms (-0.68%); chronological adjacent-pair A minus B ms: [94, 67, -43, -234].

| Block | # | Arm | Wall ms | CPU ms | Free before MiB | Peak WS MiB | Peak private MiB |
|---|---:|---|---:|---:|---:|---:|---:|
| 1 | 1 | A | 4386 | 6156 | 5053 | 2996 | 4111 |
| 1 | 2 | B | 4292 | 6094 | 5069 | 2997 | 4112 |
| 1 | 3 | B | 4215 | 6234 | 5172 | 2997 | 4112 |
| 1 | 4 | A | 4282 | 6188 | 5159 | 2996 | 4112 |
| 1 | 5 | B | 4219 | 5953 | 5140 | 2996 | 4112 |
| 1 | 6 | A | 4176 | 5984 | 5146 | 2996 | 4111 |
| 1 | 7 | A | 4211 | 5984 | 5175 | 2996 | 4113 |
| 1 | 8 | B | 4445 | 6109 | 5176 | 2997 | 4112 |

Executable SHA-256 A: `9c50fb065f8a83c8c25cd76ff7dc3cb55847c15474ef3a12e6789c504060d755`; B: `86f4e92f267a18869dcb25c96e6ff9ccf180adb7b490bd4f91cf6edf72ab20e2`.

Four fixture SHA-256 (Fallout4.esm, DLCCoast.esm, DLCNukaWorld.esm, isolated SimSettlements.esm copy): `a3fa1e66d75f80f33f864bf471d25b27f48c1cdbb97acb55c4df83b64ccee1d9`, `b8817779595f3576f6268e46b8295c85bc682d1c60c199191b5600cf5941680a`, `8adb27458d10b1f09c5cd5c564af995a9d5a2e45b664418445b8063d3c8f7fb9`, `f6e72114da0a8745e5491075a7bcf42cd268a22f6cdbf485bfa64adcfa9fc796`.

Raw series JSON, per-run CLI logs, runner, test/build logs and measured binaries kept under the isolated worktree's agent-audit/evidence/opt26 for independent review. No native quota measurements. Removed isolated build target (110472037 bytes / 105.35 MiB logical) and interrupted E2E fixture (143 bytes). Measured binaries and diagnostic evidence retained.
