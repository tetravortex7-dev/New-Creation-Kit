# Opt 03: atomic FIFO batch claims

From master 0bac5653a6e7065c474acbb75547f535858c958f, separate opt/03-batch-claim. W1/B1 remains default and uses previous path; copied only experimental worker width wiring, not an opt/02 merge. A --batch experiment accepts 8,32,64,128,256 for W1/2/4/6, and only the concrete immutable MemorySource case. B1 is unchanged for arbitrary ByteSource. No second pool or broker; the shared Gate's next-claim cursor advances once under its existing lock per contiguous range. Workers take disjoint FIFO ranges; each decodes locally with its own reusable zlib state. Caller consumes complete ranges in physical event order, including original begin/end group events. Byte budget leases cover batch capacity and compressed output before admission; no copy of uncompressed source bytes or compressed output in the collector. Oversized records are admitted singly after draining, insufficient budget drains pending work or reduces metadata range capacity; error ordering, cancellation, publication coherence and physical version semantics are retained. Read-only source snapshot and actual header/prefix/decoded-body checks remain in use.

## Measurements

One binary SHA-256: b0d165e573a77e64931f350575a408c280838bbdc7e8ffbf1b2e4ebfadb893e3

Same four verified ESM inputs, dev opt-level=1, debug=0, incremental=0, physical P cores 0/2/4/6 plus SMT siblings 1/3, affinity 0x5f for every CLI. No E cores. No concurrent benchmarks, CK, compilers or external profiling in hot path. Peak WS and available RAM monitored externally ~0.3s; 640 MiB safety guard did not trigger. Background CPU is aggregate system CPU minus child CPU. Peak prep is the existing bounded accounting, not measured working set. The W1/B64 and W1/B128 checks distinguish the new concrete-memory path from a worker benefit. All 15 runs validated 2,169,344 forms, zero blocked/diagnostics and identical charged retained bytes (2,407,766,395).

| Phase | W | B | Wall ms | CPU ms | Prepare ms | Publish ms | Background CPU ms | Prep peak bytes | WS MiB | Private MiB | Min available MiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| screen | 1 | 1 | 14673 | 14375 | 12595 | 14168 | 6625 | 2281449 | 3633 | 4838 | 2876 |
| screen | 1 | 64 | 14621 | 14391 | 12556 | 14170 | 7188 | 1324256 | 3636 | 4840 | 2751 |
| screen | 2 | 8 | 15001 | 17266 | 13026 | 14567 | 6281 | 3470560 | 3635 | 4840 | 2653 |
| screen | 2 | 32 | 13146 | 14547 | 11177 | 12725 | 2141 | 3470560 | 3637 | 4839 | 2781 |
| screen | 2 | 64 | 12974 | 14766 | 11000 | 12528 | 3266 | 3470560 | 3638 | 4840 | 3004 |
| screen | 2 | 128 | 12914 | 14531 | 10846 | 12466 | 6047 | 3572885 | 3639 | 4842 | 2957 |
| screen | 2 | 256 | 13385 | 14969 | 10835 | 12899 | 6828 | 4003850 | 3640 | 4842 | 2668 |
| screen | 4 | 128 | 12520 | 14422 | 10554 | 12106 | 2938 | 6199306 | 3641 | 4845 | 2793 |
| screen | 4 | 64 | 12650 | 14469 | 10606 | 12217 | 2312 | 5768341 | 3639 | 4842 | 2932 |
| screen | 6 | 128 | 12525 | 14172 | 10508 | 12107 | 1922 | 8918985 | 3641 | 4843 | 2869 |
| abba | 1 | 1 | 14953 | 14781 | 12918 | 14504 | 8750 | 2281449 | 3633 | 4838 | 2683 |
| abba | 4 | 128 | 13537 | 14969 | 11438 | 13060 | 7312 | 6199306 | 3641 | 4845 | 2594 |
| abba | 4 | 128 | 12752 | 14109 | 10828 | 12324 | 2344 | 6199306 | 3641 | 4845 | 2752 |
| abba | 1 | 1 | 14613 | 14016 | 12741 | 14186 | 3922 | 2281449 | 3633 | 4837 | 2810 |
| same-path-control | 1 | 128 | 14036 | 13906 | 12053 | 13617 | 2250 | 1324256 | 3638 | 4843 | 2787 |

W2 sweep favors B64–128. W4/B128 led the screening by a small margin over W6/B128 and uses fewer threads, 6.2MB vs 8.9MB peak prep charge. Four confirmation runs A/B/B/A, A=W1/B1 B=W4/B128: mean wall 14.783s→13.145s (−1.639s, 11.1%); PrepareStore 12.830→11.133 (−1.697s); total CPU 14.399→14.539 (+1.0%). Both paired directions improve, peak WS increases by only 8 MiB. Single W1/B128 same-path run 14.036s, so not all observed gain can be attributed to concurrency; it is not a paired estimate of the decomposition. The confirmed optimization is for this standalone CLI projection on this fixture, not the native CK. No default changes without independent review.

## Static split hypothesis

Whole-file W4 fixed contiguous ranges would eliminate even batch claim contention, but the existing framing parser discovers validated boundaries, nesting, groups and record ordinals incrementally. Arbitrary byte cuts can bisect a compressed record or group. Four equal-by-record ranges need another complete framing/index pass (or a separately validated segmented parser plus prefix sums); top-level GRUP partitioning may heavily imbalance a dominant CELL group, and staging all decoded output defeats the bounded 16MiB budget. No static split was implemented or benchmarked here. A future low-risk experiment can derive separate top-level range boundaries using original validated group extents without retaining all records, then use per-range bounded FIFO output and a globally ordered collector. Verify that the saved coordination outweighs the prepass and imbalance.

84 ordinary tests passed across Decode/Prep/Session/Save/CLI. Four installed tests passed at W4/B128: exact 532 native FLST slots, strict 173 diagnostics and no publish, byte-identical active ESP, unknown-reference atomic failure, and localized effective-master/extension cases. Tests cover all selected widths/sizes, complete framing/group events, same bytes without duplicates/gaps, multi-file order, earliest malformed record, cancellation, tight budget fallback/release, and oversized 3 MiB body. Temporary ESPs removed: 984 bytes (~0.001 MB).

Raw logs and JSON: target/opt-03/batch.json and numbered logs. The screening script initially stopped at the transition to ABBA due to a Python name binding error, after all ten successful screening runs; the same executable/fixture hashes were checked before the resumed confirmation. No invalid timing included.
