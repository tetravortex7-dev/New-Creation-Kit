# OPT-24: specialize strict resolution for forms with a single version

**Decision: NO-GO; repeatable gain not established.** Compared with a fresh checked-release Opt23 control on the same warm four-plugin fixture. Not a live CK timing or an estimate for other workloads. No changes to main or push.

Base: 156ae91cebe8a5a03cfa261fb1616b9b87268391. Candidate source and tests: 96caa8389fe4d55e59bb7439cd1d0e8f62d2c0bb (NCK-OPT24).

## What changes

The prior grouped path reads the same sole version for the group owner, injection check, eligibility flags and final tombstone check and iterates two slices. The new private branch recognizes an exact strict_last_eligible policy and a single handle. It retrieves VersionRecord once, checks unverified contribution first, then ignored, then deleted, otherwise returns the active handle. The caller still validates handles, chooses the correct authority and enforces confirmed-rule requirements. Type conflicts still take precedence. No change to other policies or non-singleton chains, store layout, links encounter order, prepare W1 fallback, hashing, or dev profile. This eliminates a different cost from Opt07 (inline version-handle storage) or Opt11 (type indexing). Physical calls emitted by the compiler and their individual savings are not claimed.

Given 2,169,344 nonempty forms and 2,171,199 versions, excess versions bound the number of nonsingletons by 1,855: at least 99.914% of forms are eligible by cardinality, before the policy guard.

## Correctness

All 47 ck-store tests, including the new differential matrix, three ordinary CLI tests and four sequential installed CLI E2E passed in the checked-release settings. The matrix ingests the complete plan and the patch alone; across the two registries it exercises initial definitions, confirmed injections and unverified foreign contributions, 16 combinations of four record flags and both explicit and confirmed authorities. It compares strict results both with hand-expected outcomes and the unchanged grouped resolver selected by two duplicate policies that are equivalent for a singleton. Permissive policy, missing confirmed rule and cross-registry form handles are checked. Existing layered, duplicate and type-conflict tests are unchanged. Installed E2E includes 532 profile bindings, isolated saves, strict failure (exit 1; two blocked, 173 diagnostics; no publication). Installed originals are read only. No live editor or external FO4Edit run.

Four-plugin compatible output each timed run: 2,169,344 forms, 2,171,199 versions, 36,908 edges, 931 PartialFLST, 2,167,900 NativeOnly, 513 inactive, zero blocked/diagnostics, 2,281,145,947 retained bytes, 9 tables / 156,658 entries. W1 functional cross-check: A and B each published identical required counters and retained bytes with W1/B128, exit 0 (functional check only).

## External measurements

A and B built at the same worktree path via cargo build --release --locked --offline --manifest-path rust-loader/ck-cli/Cargo.toml. Release opt-level=3 default; debug=0, incremental=0, debug assertions and overflow checks enabled, LTO=false in both. Executable SHA-256: A 9266e400b65895a4abfba853d682b97c06a891ae411a36d2ce623e713747769a, B 6e00a499a1647da23dcf83041ebd83e5426afa0b45747be5b45010e14c347cfe. Same 4 fixture hashes as OPT-22 (verified before/after each complete block); no edited game data. Mask 0x5f, W4/B128, external monotonic clock through exit, CPU via GetProcessTimes, process peak WS and peak pagefile/private charge. Wait for <=1.5 busy cores over two seconds, >=4400 MiB available and within 256 MiB of starting reference. No parallel builds or agent jobs intentionally launched during measurement; system not reserved exclusively.

|Block|Order|Wall A/B ms|Wall A-B ms|CPU A/B ms|Other CPU A/B ms|Peak WS A/B MiB|Peak private A/B MiB|
|---|---|---:|---:|---:|---:|---:|---:|
|1|ABBABAAB|4393.5 / 4350|43.5|6218.5 / 6113|3992.25 / 4910.25|2996 / 2995.75|4111.5 / 4111.75|
|2|BAABABBA|4422.75 / 4424.25|-1.5|6031 / 6125.25|5238.25 / 6871|2996.25 / 2995.75|4112 / 4111.75|
|Combined||4408.125 / 4387.125|21|6124.75 / 6119.125|4615.25 / 5890.625|2996.125 / 2995.75|4111.75 / 4111.75|

Wall gain 0.476%; process CPU difference A-B 5.625 ms. B faster in 4/8 adjacent pairs (chronological A-B ms: 152, 38, -39, 23, -29, -149, -29, 201). No winsorization or removal of slow individual runs.

|Block|Run|Arm|Wall ms|CPU ms|Other CPU ms|Free before MiB|Min free MiB|Peak WS MiB|Peak private MiB|
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|
|1|1|A|4359|5984|2984|4712|1830|2994|4110|
|1|2|B|4207|5984|1969|4733|1703|2996|4112|
|1|3|B|4361|6234|7500|4600|1708|2995|4111|
|1|4|A|4399|6406|3219|4665|1862|2996|4112|
|1|5|B|4497|6250|3031|4770|1779|2996|4112|
|1|6|A|4458|6375|5469|4786|1889|2997|4112|
|1|7|A|4358|6109|4297|4723|1744|2997|4112|
|1|8|B|4335|5984|7141|4672|1627|2996|4112|
|2|1|B|4356|5938|4672|4661|1736|2996|4112|
|2|2|A|4327|6062|4047|4630|1620|2996|4111|
|2|3|A|4305|5781|2562|4763|1784|2997|4113|
|2|4|B|4454|6219|9062|4789|1755|2995|4112|
|2|5|A|4619|6047|4953|4653|1774|2996|4112|
|2|6|B|4648|6188|6719|4769|1717|2997|4112|
|2|7|B|4239|6156|7031|4530|1547|2995|4111|
|2|8|A|4440|6234|9391|4573|1865|2996|4112|

An initial incomplete block was stopped by the unchanged memory comparability guard before run 8; raw A/B wall/CPU ms in order: A 4462/6234, B 4407/5969, B 4207/6031, A 4603/6266, B 4234/5797, A 4506/6031, A 4369/6094. No failed loader validation. That incomplete block is retained but not pooled. After functional tests, allowance for *waiting* at unchanged admission bounds was extended from 15 attempts to 120 and full blocks restarted. Full raw JSON, runner, stdout and A/B binaries kept in agent-audit/evidence/opt24 for independent review; transient compilation target removed. Review should consider background-process variance. This is an empirical gain/loss for the complete loader rather than a standalone cost claim for a single call.
