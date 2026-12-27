# OPT-23: overlap the base fingerprint with registry preparation

**Decision: GO for independent review on this workload.** This measures the standalone loader; no claim for live CK, a different machine, a cold disk, or single-worker loads. Main did not change during the experiment. The improvement below is measured against a freshly built and freshly timed control, not added to Opt22.

Base: `82933a6042a0c305a9d87c13e31255e70c3c7881`. Candidate source and tests: `365f5e06915f478aa400f8d96a893e8a7e1b0b56` on `opt23-early-base-hash`.

## Exclusive cost and implementation

Read the installed Fallout4.esm fully into one immutable 330,776,576-byte buffer outside the timer. Called the same Windows BCryptHash SHA-256 service as ck-pal, checked every result against the expected digest. Warm-up 160.828 ms; subsequent samples 159.014, 159.836, 157.725, 158.271 and 158.594 ms; median 158.594 ms. These numbers are exclusive elapsed times on a warm buffer, not loader speedups.

After the unchanged source/key checks and PrepareStore gate, an optional scoped worker computes the same fingerprint from the concrete immutable base borrowed by the session. Only the CK 1.11.246 profile, a base of the expected size, and preparation configured with more than one worker take this path. The independent foreground registry preparation uses its unmodified W4/B128; one additional transient SHA thread (requested stack 128 KiB) joins by the end of that stage. No input copy, mutable cache, persisted hash, or digest supplied by callers.

The proof holds a borrow of the exact concrete MemorySource, which cannot move, mutate its backing or advance generation while the borrow exists. Links still checks registry/source identity, length, full digest, then physical rows and native bindings. Only pointer identity with the exact immutable instance admits the precomputed result. No proof, different snapshot, failure to create a worker, or worker panic falls back to the original synchronous calculation. A completed SHA service error stays a digest failure at the original Links boundary. The earlier cancellation/error on the foreground path wins; on mid-preparation failure, thread scope waits for outstanding speculative work before returning (possible cancellation latency, not skipped work). No changes to limits, ordinary development profile, hashes, fallback source contracts, or validation/publication logic.

## Test and measurement

Windows GNU rustc 1.100.1, LLVM 23.1.5; both arms `cargo build --release --locked --offline --manifest-path rust-loader/ck-cli/Cargo.toml`; default opt-level=3, CARGO_PROFILE_RELEASE_DEBUG=0, CARGO_INCREMENTAL=0, CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true, CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true, CARGO_PROFILE_RELEASE_LTO=false. Same checkout path; preserved executable A before compiling B.

Fresh executable SHA-256 A: `5b1b51f4bf21f67beb8a2b24cb573fb0e70511932e02f492049667d48c700460`; B: `328f42f53237ea3fbcab0a1706b773deb639edd1dea5f4cae037b8710e860b04`. Warm four-plugin fixture, unchanged options and fixture SHA-256s per [OPT-22](OPT-22.md); rechecked before/after each block. Sequential chronological observations, phase timing descriptive only; external monotonic clock to process exit and GetProcessTimes decide the result. Inherited/verified processor mask 0x5f. Admission: system busy <=1.5 cores over 2 s; free RAM >=4400 MiB and within 256 MiB of block reference. Existing background work was not forcibly stopped.

|Block|Order|Wall ms A / B|Gain ms|CPU ms A / B|Other CPU ms A / B|Peak WS MiB A / B|Peak private MiB A / B|
|---|---|---:|---:|---:|---:|---:|---:|
|1|ABBABAAB|4612.75 / 4458.50|154.25|6230.50 / 6121.25|5558.75 / 6574.25|2996.25 / 2995.75|4112.00 / 4112.00|
|2|BAABABBA|4482.00 / 4306.75|175.25|6179.75 / 6054.75|4519.50 / 4742.25|2995.50 / 2995.75|4111.75 / 4111.75|

Combined wall ms A/B: **4547.38 / 4382.62**; mean saving **164.75 ms (3.62%)**. CPU ms A/B: 6205.12 / 6088.00; faster in 8/8 adjacent pairs. A−B for each adjacent pair: 175, 350, 43, 49, 146, 179, 155, 221 ms. Variation includes unrelated background CPU; this sample does not establish a universal speedup.

|Block/run|Arm|Wall ms|CPU ms|Other CPU ms|Free before/min MiB|Links ms|
|---|---|---:|---:|---:|---:|---:|
|1/1|A|4596|6078|4453|4530/1543|465|
|1/2|B|4421|6141|4078|4524/1552|283|
|1/3|B|4419|6156|4828|4429/1529|276|
|1/4|A|4769|6188|8266|4423/1521|463|
|1/5|B|4467|6000|7125|4455/1558|332|
|1/6|A|4510|6375|5172|4429/1383|430|
|1/7|A|4576|6281|4344|4443/1442|468|
|1/8|B|4527|6188|10266|4430/1602|323|
|2/1|B|4398|6031|5562|4518/1630|274|
|2/2|A|4544|6125|8234|4529/1519|435|
|2/3|A|4293|5922|2500|4457/1497|446|
|2/4|B|4114|5891|2375|4456/1806|259|
|2/5|A|4386|6297|2422|4556/1678|434|
|2/6|B|4231|6109|3188|4434/1469|272|
|2/7|B|4484|6188|7844|4460/1599|282|
|2/8|A|4705|6375|4922|4540/1574|474|

Tests: 14 ck-links + 21 ck-session + 3 ordinary ck-cli passed; 4 installed ck-cli E2E passed sequentially. Tested same-size byte mutation, different instances at equal and different generations, failed digest vs missing proof, missing base, cancellation with no publication, existing rejection of a custom same-name source borrowing another identity, and all 532 documented bindings. Strict load still exited 1, with 2 blocked, 173 diagnostics and no publication. Supported outputs on all timed runs: 2,169,344 forms, 2,171,199 versions, 36,908 edges, 931 partial FLST, 2,167,900 NativeOnly, 513 inactive, 0 blocked/diagnostics, 2,281,145,947 retained bytes. One additional installed ck-session regression changed one CNAM byte only in the private in-memory copy of the actual base: the completed precomputation reported fingerprint mismatch at Links; cancelling the same load at Prepared returned the earlier PrepareStore cancellation. Neither published. Installed originals read-only; save tests use temporary copies. Linux has no supported native SHA implementation; success-specific SHA test gated to Windows. No live editor or external FO4Edit tests.

Raw block JSON, process logs, runner and two executables were retained locally in the experimental worktree for independent review. Pairwise comparisons are chronological (A then B or B then A); no outlier removal. A generated extra SHA-worker panic is not fault-injected; the platform SHA failure contract is tested with a private failure witness rather than modifying BCrypt.
