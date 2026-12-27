# Usage isolated CAP replay benchmark

Fixed baseline: 8ffe2c77345e07bfe111969d3c4173c2a42d51df. Variants: 0 baseline; 1 A = last confirmed first-position; 2 B = lazy first-position map once list length ≥128; 3 C = A+B. Same executable, same capture projection, event dispatch, owner identity, and ordered row representation. The vectors are authoritative; the indexes are derived. No CK run, ESP generation or native speed claim.

## Evidence and procedure

- `extract.py` verifies the SHA-256 of the retained historical CAP oracle, uses its original input hash checks, raw format and gating logic to select the admitted ordinary-only known-origin owners, and projects their events plus independent canonical TSV rows and native samples. No new native capture or game data changes. The original script and data remain unmodified. In the projection: 22,277 admitted owner generations, 1,207,397 Adds, 1,229,674 total events including constructors. The full historical raw file had 1,293,607 events and 39,063 owner generations; the subset is not complete capture coverage.
- Before **each** timing session, compare all affected owners' ordered rows after each projected event across all four implementations, check all 194 original pre-event samples, and compare 400,202 final canonical rows (count sum 1,207,397) for every admitted owner in each implementation. PASS both sessions.
- Compile one module-specific default Cargo release example using locked offline dependencies; no full workspace or CK build. Keep input decoding, oracle checks, logging, result destruction and postchecks **outside** the timer. Time from immediately before model creation to completed final event replay using Instant outside the algorithm; same verified event list and one-threaded sequential replay. Warm up once per variant, then 6 alternating A/B pairs per contrast, repeat in a fresh process. 12 pairs per contrast, 72 total, full raw pairs in `pairs.csv` (milliseconds). No other build/review or CK run was requested during timing. Local host sampling before run 1/2: Intel i5-12500H, 16 logical processors, CPU utilization 5%/13%, available physical memory 5,407,720/5,337,016 KiB of 16,474,168 KiB. CPU load/frequency can fluctuate; timings are replay evidence on this host, not invariant guarantees.
- For each contrast, the median paired difference is median(right_ms − left_ms), relative effect is median(100 × (right_ms − left_ms) / left_ms); median individual timings displayed separately.

| Left → right | Left ms | Right ms | Paired Δ ms | Paired Δ % | Paired wins |
|---|---:|---:|---:|---:|---:|
| 0 → A | 272.878 | 237.855 | −37.696 | −13.709 | 12/12 |
| 0 → B | 268.044 | 208.257 | −59.124 | −22.033 | 12/12 |
| 0 → C | 276.678 | 186.476 | −88.240 | −32.390 | 12/12 |
| A → B | 209.533 | 200.402 | −20.789 | −10.272 | 11/12 |
| A → C | 217.127 | 188.141 | −34.761 | −15.841 | 12/12 |
| B → C | 201.628 | 184.946 | −15.110 | −7.346 | 10/12 |

C beats both individual optimizations on paired medians; B→C 4/6 then 6/6, so incremental improvement is smaller and noisier than compared with baseline. Choose C for ordinary replay. A and B are not independent additive estimates. Final code uses exactly the selected candidate lookup with benchmark-only statistics omitted. Tests exercise duplicate positions after erase, snapshot, copy, clear, partial state, destroy/recreate and special-ref ambiguity.

Memory overhead (measured derived lookup payload size per represented owner; not process RSS): A 16 bytes, B 8 bytes for pointer slot plus 513 allocated maps (220,416 reported total capacity), C 24 bytes plus 511 maps (219,968 reported capacity). C payload adds 534,648 bytes for 22,277 owners before owner's map spare capacity/padding and allocated index maps, whose key/index payload, spare buckets, control bytes and allocator overhead are additional. The underlying ordered vectors remain identical. These results do not bound native editor or whole-loader RAM. Unknown, unsupported and incomplete callbacks remain outside this benchmark.

## Reproduce

From the crate directory, with the same local original capture and base commit available (the git object is retained in branch ancestry):

```powershell
New-Item -ItemType Directory -Force target | Out-Null
python -B bench/extract.py target/cap-projected.bin
python -B bench/generate.py
cargo build --locked --offline --release --example usage_bench_generated
& target/release/examples/usage_bench_generated.exe target/cap-projected.bin
```

Run last command twice for the recorded sample size. The generator refuses to overwrite an existing examples/usage_bench_generated directory. Remove its five generated files and its now-empty directory after use; its sources are derived from the retained fixed baseline. The projected binary and release artifacts are disposable target files. The committed fixtures, scripts and pairs.csv remain.
