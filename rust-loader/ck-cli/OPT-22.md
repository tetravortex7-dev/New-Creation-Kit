# OPT-22: standalone loader compiler profile experiment

Base: 57665fa7b9ac21f37cc07d9a7f9d59794729b2c5; both arms use identical application sources. Historical controlled dev-profile experiment only. Keep ordinary dev unchanged; see the release-only decision below. Do not compare against a historical best run.

Only input changed: CARGO_PROFILE_DEV_OPT_LEVEL (1 for A, 3 for B). Build from the same checkout with separate empty CARGO_TARGET_DIRs: cargo build --manifest-path rust-loader/ck-cli/Cargo.toml --profile dev --offline --locked -vv. Set CARGO_PROFILE_DEV_DEBUG=0, CARGO_INCREMENTAL=0, CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=true, CARGO_PROFILE_DEV_OVERFLOW_CHECKS=true, CARGO_PROFILE_DEV_LTO=false for **both**. Standard library shipped with the toolchain is unchanged. Rust 1.100.1 (20ddd0171), LLVM 23.1.5, x86_64-pc-windows-gnu. Verbose output verifies opt level for ck-cli plus 21 dependencies (including flate2 and zlib-rs), debug assertions on, stripped debug info, and no incremental path. Individual crate speedups are not attributed.

Fixture SHA-256 (Fallout4.esm, DLCCoast.esm, DLCNukaWorld.esm, isolated SimSettlements.esm respectively), verified by the runner before and after each block: a3fa1e66d75f80f33f864bf471d25b27f48c1cdbb97acb55c4df83b64ccee1d9, b8817779595f3576f6268e46b8295c85bc682d1c60c199191b5600cf5941680a, 8adb27458d10b1f09c5cd5c564af995a9d5a2e45b664418445b8063d3c8f7fb9, f6e72114da0a8745e5491075a7bcf42cd268a22f6cdbf485bfa64adcfa9fc796.
Binary SHA-256 A/B: 1bd9b753f9d90dfde42b8f36b933167a351ac9e558dc1a382ab3d7762dcb1188, 3108c9462de81df53d19cd33d1409c23822a4308caddf582993d29c4ca6af314.

Same full CLI load, --workers 4 --batch 128 --full --ck-1.11.246 --english-tables DATA; affinity 0x5f inherited and checked. External Windows perf_counter/process exit, GetProcessTimes, peak working set/private commit. Sequential, warm OS cache, not a cold-start benchmark. Pre-run minimum free RAM 4400 MiB, within 256 MiB of the block reference, system busy <=1.5 cores over two seconds; quiet start does not prevent background work during a run. Both blocks and all runs included.

|Block|Run|Arm|Wall ms|CPU ms|Other CPU ms|Free before MiB|Peak WS MiB|Peak private MiB|
|---|---|---|---:|---:|---:|---:|---:|---:|
|1|1|A|6317|7688|19078|5066|2995|4112|
|1|2|B|5228|6609|16875|4867|2996|4112|
|1|3|B|4515|6234|5094|4813|2996|4112|
|1|4|A|5055|6953|6672|5016|2995|4111|
|1|5|B|4508|6062|6484|5075|2995|4112|
|1|6|A|4939|6594|5047|4950|2996|4112|
|1|7|A|5109|6875|7891|5034|2996|4112|
|1|8|B|4517|6078|4828|5151|2996|4112|
|2|1|B|4406|5891|2750|5082|2996|4112|
|2|2|A|4997|6625|4156|5216|2997|4112|
|2|3|A|4910|6766|3656|5157|2996|4111|
|2|4|B|4323|5938|2156|5166|2996|4112|
|2|5|A|4925|6594|3906|5151|2995|4112|
|2|6|B|5167|6453|11000|5114|2996|4112|
|2|7|B|4532|6312|8688|4827|2996|4112|
|2|8|A|4846|6516|2141|4905|2996|4112|

Block 1: 5355.00 / 4692.00 ms, B vs A -12.38%. Block 2: 4919.50 / 4607.00 ms, B vs A -6.35%.
Combined: wall_ms: 5137.25 / 4649.50; cpu_ms: 6826.38 / 6197.12; prepare_ms: 3267.75 / 2972.62; peak_ws_mib: 2995.75 / 2995.88; peak_private_mib: 4111.75 / 4112.00. B faster in 7/8 adjacent pairs; mean saving 487.75 ms (9.49%). First block starts with a noisy A; reversed confirmation is reported separately.

All 16 exited 0 and published the same counts: 2,169,344 forms, 2,171,199 versions, 36,908 edges, 931 partial FLST, 2,167,900 native-only, 513 inactive, 0 blocked and 0 diagnostics; retained 2,281,145,947 bytes. Coverage remains partial; usage evidence unavailable. Strict unsupported mode exited 1, 2 blocked, 173 diagnostics and no publication on each arm.

Tests: per arm 3 ordinary CLI cases passed; all 4 opt-in installed E2E cases passed sequentially (includes native slot comparison, unsupported strict case, localized saves and refusal). Store: 46 tests on B. Separate physical native and external FO4Edit fixture tests not requested or run; no live editor test. No source or assertion edits. Actual game files read only.

Dev decision: no development profile change. These are historical evidence only; do not use as the release baseline. No default profile mutation, source change, merge or push. This measures the whole standalone loader with all runtime crates optimized together; no claim for CK editor, other machines/mods, or cold-cache loading.

## Release-only decision and separate validation

Ordinary dev is deliberately unchanged. There is no release opt-level override in the repository. Rust/Cargo defaults differ: ordinary dev normally builds at opt-level 0 with assertions, overflow checks, debug information and incremental compilation; ordinary release already uses opt-level 3 with assertions and overflow checks normally off, debug info off and incremental off. The preceding dev A/B used an explicit nondefault diagnostic benchmark recipe, not ordinary dev.

For this independent release A/B, use cargo build --release -vv --locked --offline --manifest-path rust-loader/ck-cli/Cargo.toml, same SHA and toolchain as above, identical checked files and CLI args. Set CARGO_PROFILE_RELEASE_DEBUG=0, CARGO_INCREMENTAL=0, CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true, CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true and CARGO_PROFILE_RELEASE_LTO=false. Set CARGO_PROFILE_RELEASE_OPT_LEVEL=1 on A only; leave it **unset** for B. All 22 compiler calls confirmed opt-level 3 for the unoverridden release B vs 1 for A, debug assertions on, and no incremental setting. No Rust source/default dev-profile change. No default release speedup claimed.

Release binary SHA-256 A/B: 89128d268352ee2abafa4186b01e3cfd0bb60ee298775db199cbcdbac86853d6, 4b9cec9e29e7de505a43b7c1dd1ee0ac24032471b59a91a6c12ec7d4164ab62d. Same unsigned Windows GNU toolchain. Same file hashes as above, checked before/after both independent balanced blocks.

|Block|Run|Arm|Wall ms|CPU ms|Other CPU ms|Free before MiB|Peak WS MiB|Peak private MiB|
|---|---|---|---:|---:|---:|---:|---:|---:|
|1|1|A|4939|6547|3875|5055|2997|4112|
|1|2|B|4977|6547|15375|5035|2997|4112|
|1|3|B|4504|6156|3516|4970|2996|4112|
|1|4|A|5060|6531|4109|4985|2996|4112|
|1|5|B|4522|6297|8266|5090|2996|4111|
|1|6|A|5003|6812|4125|5080|2996|4111|
|1|7|A|5174|6812|6016|5104|2995|4111|
|1|8|B|4585|6172|4516|5101|2995|4111|
|2|1|B|4577|6219|3391|5074|2996|4112|
|2|2|A|4924|6625|3188|5206|2997|4112|
|2|3|A|4901|6781|3766|5267|2996|4112|
|2|4|B|4436|6250|2719|5280|2996|4112|
|2|5|A|5343|7141|7266|5252|2996|4112|
|2|6|B|4457|5922|3531|5103|2997|4112|
|2|7|B|4433|6000|4078|5220|2995|4112|
|2|8|A|4856|6578|4172|5107|2996|4112|

Block 1: 5044.00 / 4647.00 ms (7.87% lower). Block 2: 5006.00 / 4475.75 ms (10.59% lower).
Combined checked release means: wall_ms: 5025.00 / 4561.38; cpu_ms: 6728.38 / 6195.38; prepare_ms: 3211.12 / 2903.75; peak_ws_mib: 2996.12 / 2996.00; peak_private_mib: 4111.75 / 4111.75. B faster in 7/8 adjacent pairs; overall delta 463.62 ms (9.23%). 16/16 supported runs returned 0, published matching full counters, retained bytes and partial coverage. Normal release B CLI tests 3/3; explicit installed E2E 4/4; strict validation exit 1, 2 blocked lists, 173 diagnostics and no publication. Native/FO4Edit opt-ins not run. Peak and background CPU measurements above are descriptive, not exclusive isolation.

Recommended release measurement baseline for this machine and fixture: 4561.38 ms (mean of eight opt-3 runs); remeasure concurrent control in future comparisons. Use checked release build for shipping/benchmarks; ordinary developer builds are untouched. Release opt=3 is already the default: no redundant profile setting needed. A/B establishes only the checked opt1-versus-opt3 contrast on this input; not an improvement over a previous default release build, nor an editor speedup.
