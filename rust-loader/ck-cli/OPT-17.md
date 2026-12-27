# Opt 17 - verified Store GRUP path

Base 20163ed57c33b209def5afcce0d655f45773164b.

## Invariant

Both stacks start empty per plugin. In ck-fields/src/prep.rs Begin pushes a validated frame and lends that exact frame to the callback. Store verifies the context, source, sequential ID, depth, parent, geometry, cursor, bounds and label facts before storing a clone. End pops the same group in each stack, checking ID, parent, depth, header and span, with Store also requiring the body to be exhausted. A failure stops publication. Records leave ancestor frames unchanged. Cursors live outside the frames.

Only ck-store/src/pipeline.rs constructs VerifiedStreamRecord, synchronously from the ordered Fields callback with an exclusive local builder. The record borrows the Fields stack. Thus all preceding frames already agree by induction. Store still compares depth and the complete immediate frame, constant work in path depth. The builder identity, active plugin, source, slot, revision, event and record sequence, contiguous cursor and end limit checks remain. Group events advance the expected event counter and records check their explicit index. Public view and owned inputs still compare every frame. A new test changes only the outer header tail on both public paths.

## Standalone CLI

Offline dev opt-level 1, debug 0, incremental 0. W4/B128 mask 0x5f, --full --ck-1.11.246 --english-tables with Fallout4, DLCCoast, DLCNukaWorld and the SimSettlements copy. External timer and raw results in local target/opt-17. Both series verified binary and fixture hashes before and after. Two rejected pre-launch windows, zero discarded launches. No instrumentation.

A 0522b3b050c24099516147ec03642f2f59d2091f020a983c3339e5a608f1dc23

B 1032af76ddbeb47104ccf13f80f2299d56f4911036dacd769beb41a0231cf77b

|Run|Wall ms|CPU ms|PrepareStore ms|Publish ms|Other CPU ms|Free start MiB|Free min MiB|Peak WS MiB|
|---|---:|---:|---:|---:|---:|---:|---:|---:|
|ABBA A|5186|6750|3415|4941|3656|5384|2423|2997|
|ABBA B|5062|6734|3265|4812|4312|5422|2598|2996|
|ABBA B|4964|6734|3251|4772|7453|5443|2464|2996|
|ABBA A|5152|7031|3407|4955|3406|5467|2474|2997|
|BAAB B|4985|6578|3285|4785|4500|5511|2531|2996|
|BAAB A|5199|6844|3489|5004|2297|5533|2542|2996|
|BAAB A|5312|6828|3520|5069|3391|5533|2594|2996|
|BAAB B|5148|6609|3337|4937|3141|5424|2487|2996|

Mean wall 5212.25 to 5039.75 ms (-3.31%), CPU 6863.25 to 6663.75 (-2.91%), PrepareStore 3457.75 to 3284.5 (-5.01%). All three improved in each adjacent pair. Other CPU averaged 3187.5 to 4851.5 ms. Background variation and four pairs limit precision. No isolated timing of the comparison. All eight published with 2169344 forms, 2171199 versions, zero blocked and diagnostics, 2281145947 retained bytes and 4112 MiB peak private. Partial coverage only.

Offline tests passed for ck-store (45), ck-cli (3 ordinary, 4 installed sequentially). External reader and separate native fixture tests skipped. Native CK was outside scope.
