# OPT-21: reuse the verified self namespace in Store

Baseline: master 8d8983fdb69148fb45f4f7236141c59428f1058f. Candidate code: 80c209899d077f5b5d142ef3d478b6afea10cd0b. Separate hypothesis; OPT-20 is not included.

Keys resolves a record definition to a target plugin. Only when its local namespace selector equals the source master count does it emit SelfPlugin, select the source index and construct the stable key from that target. Fields separately calls stable_to_session, which looks that same key up to check local policy and produce a generation-bound session key. Store then looked the stable namespace up in another map. In the sealed pipeline, the active plugin already holds the Store index of that very target. OPT-21 removes only this last hash lookup for resolved self definitions. No public proof type, new cache, allocation, key comparison policy or ABI change.

Proof boundary: only pipeline constructs VerifiedStreamRecord from the actual immutable Fields event and the actual binding. Builder validates plan/snapshot/session identity and unique plugin bindings. Store checks builder identity, active source, metadata/revision, raw record/context/MAST version, class, full session slot (including generation) and local. All checks, limits, policies and error paths for public inputs, inherited namespaces, NULL and unresolved facts are unchanged. No slot number is treated as a global array index.

Validation: 46 ck-store tests (45 previous; one new differential/boundary test), 3 portable CLI tests, 4 opt-in installed CLI tests passed. New test exercises consecutive self/master/invalid selectors with the same local number and mixed-case master name through private vs public ingest. Existing coverage includes forged public facts, foreign snapshot, generation binding, light plugins, public alias identity and budgets. No existing assertion removed or weakened. Installed tests cover native-slot comparison, localized save and refusal/byte-exact cases. No separate FO4Edit capture, live editor launch, Windows UI timing or multi-machine trial was performed.

Both binaries were built consecutively from the same path, with the same Rust toolchain, dev opt-level 1, debug=0, incremental=false, offline, and no added timing instrumentation. Four source hashes checked before and after both series: Fallout4.esm, DLCCoast.esm, DLCNukaWorld.esm and the SimSettlements.esm copy. Same W4/B128, mask 0x5f, --full --ck-1.11.246 --english-tables, external Windows wall/CPU timer, sequential warm-cache runs. No game file writes. Baseline was built from tracked source verified against master, not the OPT-20 candidate. Compare only matched binaries in this report.

|Block/run|Variant|Wall ms|CPU ms|PrepareStore ms|Other CPU ms|Free before MiB|Peak WS MiB|Peak private MiB|
|---|---|---:|---:|---:|---:|---:|---:|---:|
|1/1|A|5065|6531|3311|2812|4630|2996|4112|
|1/2|B|4976|6469|3238|3734|4649|2997|4112|
|1/3|B|4850|6672|3218|3031|4650|2996|4112|
|1/4|A|5009|6453|3320|1016|4648|2996|4112|
|1/5|B|4871|6375|3227|2938|4662|2996|4112|
|1/6|A|4788|6609|3147|2672|4650|2995|4112|
|1/7|A|4791|6656|3131|1250|4646|2997|4112|
|1/8|B|4786|6641|3089|1422|4883|2996|4112|
|2/1|B|4838|6234|3240|4609|4856|2996|4111|
|2/2|A|4819|6641|3120|2250|4840|2997|4112|
|2/3|A|4823|6672|3150|1578|4842|2996|4111|
|2/4|B|4799|6688|3119|2281|4845|2995|4112|
|2/5|A|4827|6625|3107|1188|4850|2995|4112|
|2/6|B|4761|6656|3089|1062|4847|2996|4112|
|2/7|B|4668|6750|3054|3250|4778|2996|4112|
|2/8|A|4808|6562|3153|1062|4831|2996|4112|

Mean wall A/B by block: 4913.25/4870.75 ms; 4819.25/4766.50 ms.
Combined A/B means: wall_ms 4866.25/4818.62, cpu_ms 6593.62/6560.62, prepare_ms 3179.88/3159.25, background_cpu_ms_all_cores 1728.50/2790.88, available_before_mib 4742.12/4771.25, peak_ws_mib 2996.00/2996.00, peak_private_mib 4111.88/4111.88.
Paired candidate wins: wall_ms 6/8, cpu_ms 4/8, prepare_ms 6/8.
Binary SHA-256: A 976751601761f1a96eda136931ee9287248f115ee45e580a324234113b63ded3; B 38b4b41ce16943f62ef756386d4218b0de0d75c8297d2d80c09900bc4ddda7ad.
Each run published identical reported totals (2,169,344 forms, 2,171,199 versions, 36,908 edges; 931 partial FLST, 2,167,900 native-only, 513 inactive, 0 blocked, 0 diagnostics). Retained 2,281,145,947 bytes. Raw per-stage logs, counter samples, preconditions and all attempts kept locally in target/opt-21 and target/opt-21-confirm. Benchmarks do not establish a general speedup for other hardware, mods or the full editor.

Decision: candidate for independent review for removing proven repeated work. Both block means favor B (42.5 and 52.75 ms), not a guaranteed per-run improvement. Combined wall change is approximately -0.98%; memory is indistinguishable. No master merge or push performed by the experiment.
