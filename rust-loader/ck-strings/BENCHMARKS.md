# Local A/B: directory lookup and offset sort

Baseline: `de640ed9472982268cae297d0322834fbef4abc5`. The separate `measurement-candidates.patch` is an archived, inactive reproduction harness for that exact commit; apply to a disposable checkout of the baseline, not to an integrated branch. Set `CK_STRINGS_FO4_DATA` to the installed Fallout 4 Data directory. Run `cargo test --release --locked --offline --lib measure_ab -- --ignored --nocapture` from ck-strings. No changes to installed game files.

Both variants are const-specialized at compile time in one optimized test binary; no runtime feature dispatch in the inner loop. Identical fixture bytes: 18 local tables (6 table/plugin combinations × EN/FR/RU; Fallout4 Interface and Far Harbor Main BA2), 420,589 directory rows. Before timing, compare both parsers and both lookups against the baseline row bytes/offsets for every present row; compare lookup on the corresponding high-bit-flipped IDs as well. Load and decompression outside the timed workload. Lookup includes 841,178 present/absent queries per pass (one row ID and one absent high-bit-flipped ID for each row), 15 passes per sample. Query order is deterministic source directory order with interleaved absent IDs; this is a synthetic workload over authentic data, not traced CK query frequency. Parse benchmark times 5 sets of all 18 tables; input clone and drop excluded, parser and both directory sorts included. Warm each variant; seven alternating A/B and B/A pairs per series; no hot-path logging, `black_box` inputs/results. CPU i5-12500H, 16 logical processors. No rustc/cargo/cl/CreationKit processes during the measurements. Other user processes were not touched. First series background CPU observation before/after: 7%/3%; RAM not recorded. Second series 5%/13%, free RAM 6.45→6.43 GiB out of 15.71 GiB. Variation between series is why both paired series and medians are retained.

### All results in milliseconds

| Series/pair | Lookup A | Lookup B | Sort A | Sort B |
|--|--:|--:|--:|--:|
| 1/1 |633.306|327.686|143.523|178.050|
| 1/2 |515.106|277.234|150.492|175.768|
| 1/3 |665.963|361.662|181.643|182.645|
| 1/4 |516.016|363.938|154.625|175.239|
| 1/5 |553.993|285.361|181.972|179.441|
| 1/6 |442.597|266.119|129.591|174.741|
| 1/7 |609.362|334.349|170.870|186.512|
| 1 medians |553.993|327.686|154.625|178.050|
| 2/1 |358.181|207.972|116.180|118.647|
| 2/2 |354.957|222.354|117.743|117.297|
| 2/3 |356.709|204.912|118.056|117.347|
| 2/4 |357.089|201.902|117.559|116.378|
| 2/5 |386.577|207.388|122.219|116.378|
| 2/6 |365.405|208.358|121.221|120.752|
| 2/7 |360.934|206.607|120.534|128.159|
| 2 medians |358.181|207.388|118.056|117.347|

Decision: retain lookup B (one lower-bound search, direct 0/1 row fast path, second partition only for duplicate IDs). Median local reduction 40.85% and 42.10%; faster all 14 pairs. 12,617,670 queries per sample are deliberately repeated to amplify measurement, so the raw milliseconds cannot be transferred to one editor load. Discard sort B (test for already-monotonic offset order before sorting). None of the 18 real directories are monotonic. Median +15.15% slower initially, -0.60% on repeat: no credible improvement. Baseline sort retained unmodified. Proposed shared active-revision index deferred to integrated cross-module review; not measured. No native CK or end-to-end speed claim.
