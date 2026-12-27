# Module 12 standalone optimization experiment

Baseline `0b4acbf444384760e64266036eb826b3acb07533`. Synthetic 30,000 forms, one ESP, eight non-reference DATA subrecords per form, an opaque field every 11th record, seven reference occurrences per referencing form (one scalar, six array elements including forward/self/duplicate candidates, null, missing key and unresolved raw ID). Sparse variant: every third form has references (70,000 links); rich: every form (210,000 links). Both registry snapshots were built once via real ck-prep/fields/keys/store input path before timing. Registry accounting 315,792,396 / 426,832,396 bytes respectively; this is not OS working set.

Hardware: 12th Gen Intel Core i5-12500H, 16 logical processors. System-level load and free physical RAM could not be sampled: CIM did not return OS counters, Get-Counter rejected the localized counter names. No concurrent task/build was intentionally scheduled by this benchmark; strict CPU/RAM isolation and native editor performance are not established. Wide baseline variability is visible below and makes between-block medians inappropriate for cross-candidate ranking.

Each graph variant compiled in the same module-only offline release binary, same immutable registry, verified edges, coverage, winners, exact path/index/provenance/status, direct rows, reverse rows including missing key, and representative field-presence queries against its comparator outside timing. One warmup per variant then alternating AB/BA, exclusively external Instant around graph construction (allocation included, destruction and assertion excluded). 6 pairs per candidate per run, plus 8 pairs for direct dense→combined check, 112 pairs total. Tested only the module, not full real CK loading. Candidate A: dense table with sparse fallback, ownership still checked at public row lookup. Candidate B: reserve using existing counts and skip only after validated retained/source state and both counts zero. Candidate C: destination lookup by validated session key; stable reverse key untouched. Run 1 combined = A+B+C, run 2/3 combined = A+C.

Reproduction from module directory: `./benchmark.ps1 -Forms 30000 -Pairs 6 -AllThree` and `./benchmark.ps1 -Forms 30000 -Pairs 6`, then `./benchmark.ps1 -Forms 30000 -Pairs 8 -Final`. Script generates transient example from exact baseline and isolated changes; removes its own generated source; do not launch while other heavy work runs. First run used full debug-format comparisons; later runs avoid serializing the identical fact and compare it directly instead (still outside timer). Scripts use checked-in fixture helpers and build a new isolated synthetic data set.

Paired median is median of (B-A)/A, not ratio of independently pooled absolute medians. Negative is better.

| Run/workload/comparator | A median ms | B median ms | Paired median | B faster |
|---|---:|---:|---:|---:|
| s1 dense | 80.583 | 66.785 | -16.4% | 5/6 |
| s1 reserve | 79.079 | 73.838 | -6.2% | 6/6 |
| s1 session | 82.275 | 75.948 | -6.3% | 6/6 |
| s1 all | 93.994 | 68.108 | -29.1% | 6/6 |
| r1 dense | 231.940 | 197.346 | -13.9% | 6/6 |
| r1 reserve | 170.912 | 176.342 | 2.1% | 2/6 |
| r1 session | 162.651 | 147.182 | -8.0% | 5/6 |
| r1 all | 128.928 | 106.242 | -20.8% | 6/6 |
| s2 dense | 73.880 | 61.050 | -20.2% | 6/6 |
| s2 reserve | 79.980 | 74.273 | -7.4% | 5/6 |
| s2 session | 80.056 | 77.524 | -1.5% | 4/6 |
| s2 pair | 80.668 | 65.249 | -18.6% | 6/6 |
| r2 dense | 170.576 | 131.469 | -27.3% | 6/6 |
| r2 reserve | 162.590 | 159.593 | -0.3% | 3/6 |
| r2 session | 173.018 | 153.615 | -10.8% | 6/6 |
| r2 pair | 163.513 | 132.962 | -19.4% | 6/6 |
| s3 dense->pair | 65.704 | 64.159 | 1.2% | 4/8 |
| r3 dense->pair | 139.755 | 131.778 | -4.7% | 5/8 |

**Decision:** retain dense and validated session lookup. Dense is a repeated, substantive winner in both regimes. Session alone repeatedly benefits reference-rich workload; direct comparison of dense+session to dense alone is neutral on sparse (+1.2% median pair, 4/8; independent medians can misleadingly suggest speedup) and modestly favorable on rich (−4.7%, 5/8), with no credible sparse slowdown. Dense+session vs original baseline in second run: −18.6% sparse, −19.4% rich (6/6 each). Reserve+skip benefits sparse but is inconsistent on rich (first pass +2.1%, 2/6, repeat −0.3%, 3/6); exclude it. No CK end-to-end estimate can be derived from these tests. Do not sum percentages across separate candidates. Benchmark code is not part of the shipping algorithm.

## Raw pairs (ms)
```csv
block,pair,A_ms,B_ms
s1 dense,1,80.750,72.318
s1 dense,2,78.466,81.640
s1 dense,3,81.878,65.107
s1 dense,4,77.656,67.819
s1 dense,5,82.666,65.750
s1 dense,6,80.415,64.195
s1 reserve,1,84.672,80.195
s1 reserve,2,80.320,73.411
s1 reserve,3,78.445,72.507
s1 reserve,4,77.378,72.677
s1 reserve,5,79.283,74.264
s1 reserve,6,78.875,75.154
s1 session,1,74.292,70.980
s1 session,2,83.814,62.464
s1 session,3,83.293,77.982
s1 session,4,84.759,76.839
s1 session,5,81.257,80.000
s1 session,6,80.096,75.057
s1 all,1,62.592,45.069
s1 all,2,90.209,56.494
s1 all,3,97.884,68.059
s1 all,4,101.367,71.660
s1 all,5,97.779,69.601
s1 all,6,75.424,68.158
r1 dense,1,238.177,182.182
r1 dense,2,237.429,209.086
r1 dense,3,203.998,202.989
r1 dense,4,230.433,183.077
r1 dense,5,233.448,196.478
r1 dense,6,213.147,198.213
r1 reserve,1,177.727,176.678
r1 reserve,2,171.849,176.006
r1 reserve,3,151.873,189.781
r1 reserve,4,159.285,205.354
r1 reserve,5,169.976,173.025
r1 reserve,6,179.008,174.442
r1 session,1,162.810,111.457
r1 session,2,110.044,105.140
r1 session,3,108.998,143.237
r1 session,4,162.492,153.454
r1 session,5,170.675,153.027
r1 session,6,170.212,151.127
r1 all,1,162.437,124.021
r1 all,2,107.022,84.056
r1 all,3,113.727,88.462
r1 all,4,109.260,87.170
r1 all,5,144.128,141.660
r1 all,6,162.873,134.382
s2 dense,1,81.490,64.730
s2 dense,2,60.438,58.722
s2 dense,3,60.787,48.099
s2 dense,4,68.663,50.109
s2 dense,5,80.312,66.167
s2 dense,6,79.098,63.377
s2 reserve,1,79.044,74.131
s2 reserve,2,81.010,74.863
s2 reserve,3,80.142,74.416
s2 reserve,4,79.818,71.948
s2 reserve,5,82.616,73.731
s2 reserve,6,79.487,81.113
s2 session,1,80.109,79.605
s2 session,2,94.248,76.929
s2 session,3,80.606,81.170
s2 session,4,80.004,78.119
s2 session,5,63.544,76.332
s2 session,6,79.362,76.824
s2 pair,1,76.629,62.408
s2 pair,2,87.311,64.640
s2 pair,3,79.639,63.172
s2 pair,4,81.611,68.319
s2 pair,5,80.444,66.623
s2 pair,6,80.892,65.857
r2 dense,1,156.064,99.395
r2 dense,2,162.068,132.353
r2 dense,3,179.084,99.771
r2 dense,4,183.182,152.900
r2 dense,5,212.993,130.585
r2 dense,6,160.932,142.292
r2 reserve,1,144.330,159.681
r2 reserve,2,164.441,164.871
r2 reserve,3,174.404,157.188
r2 reserve,4,160.739,159.505
r2 reserve,5,151.241,155.529
r2 reserve,6,181.278,159.805
r2 session,1,163.065,161.248
r2 session,2,177.968,151.409
r2 session,3,162.231,153.292
r2 session,4,168.068,152.464
r2 session,5,189.788,166.489
r2 session,6,192.264,153.938
r2 pair,1,165.684,132.915
r2 pair,2,174.788,133.010
r2 pair,3,161.343,129.276
r2 pair,4,165.764,134.379
r2 pair,5,160.185,131.763
r2 pair,6,159.630,144.186
s3 dense->pair,1,65.784,67.484
s3 dense->pair,2,64.257,63.096
s3 dense->pair,3,62.188,63.833
s3 dense->pair,4,65.906,62.288
s3 dense->pair,5,65.625,67.293
s3 dense->pair,6,64.567,64.484
s3 dense->pair,7,66.661,76.217
s3 dense->pair,8,65.792,62.734
r3 dense->pair,1,149.164,131.067
r3 dense->pair,2,134.712,129.979
r3 dense->pair,3,140.797,132.488
r3 dense->pair,4,146.040,132.506
r3 dense->pair,5,138.712,145.004
r3 dense->pair,6,117.890,118.095
r3 dense->pair,7,145.330,150.829
r3 dense->pair,8,128.627,115.632
```
