# Module 14 standalone initialization: allocation experiment

Base: `401d4f15fb21cbf8de8e5889fe6a39317b52e453`. This is a module-local release benchmark, **not** a native editor startup or full master benchmark.

- A: reserve the remaining row count once in `run()`, not in `start()`; incremental `step()` stays lazy and the published prefix is preserved.
- B: reserve the direct-link upper bound on the first successfully bound slot; early failures before that do not allocate, but a late failure or non-LNAM links can over-reserve. No additional field scan.
- AB: both edits.
- C: not retained or measured. `NativeOnly` already only contains the six-byte kind/version payload, whereas the largest diagnostic variants require the 96-byte enum. The full row is 176 bytes. Merely shortening the two fields cannot reduce the fixed-size row; streaming would abandon or reconstitute the required `rows()`/`pending()`/`step()` semantics, and no downstream equivalent consumer is established. Revisit it at integrated review, not as a purported equivalent.

## Input and oracle

Read the original Fallout4.esm SHA-256 `a3fa1e66d75f80f33f864bf471d25b27f48c1cdbb97acb55c4df83b64ccee1d9` (330,776,576 bytes). Independently read the complete KYWD and FLST top-level groups at byte offsets 146290 and 324655362 with sizes 303362 and 101004 respectively. Check header tags, group type, length, unique IDs, and physical FLST v131 LNAM sequence with a simple byte parser, separate from the Rust parser and graph. Original records are wrapped in synthetic TES4/GRUP envelopes; no game bytes are persisted. 3539 KYWD + 586 FLST, of which 274 FLST have version 131. Expect 3851 NativeOnly, 220 first absent target, 1 first unresolved target, 53 projected FLST and 273 ordered bound slots. Confirmed exact raw IDs and target winner handles, first unbound physical occurrence and resolution, all rows, state transitions including pending, and the partially advanced drain for all variants before timing.

## Measurements

Each figure is the median across eight alternating pairs, each sample 128 independent complete executions on the same already-built immutable graph. Timer wraps construction, drain and drop; output is passed through black_box without logging, comparison or digest in timer. Warmups, physical file decode, graph build and equality checks outside timer. Two separate series per comparison. No concurrent build/benchmark/review during the series. CPU sampled for 1 s beforehand was 2.42–5.65%; total RAM 16,869,548,032 bytes, available 5,618,679,808–5,752,815,616 bytes. Raw metadata, nanoseconds per batch, execution order and repeat ids are in `raw.txt`. No affinity/clock locking, system allocations are subject to noise.

| Left vs right | Repeat | Median left ms | Median right ms | Median paired gain ms | Median paired gain % | Right wins |
|---|---:|---:|---:|---:|---:|---:|
| base : A | 1 | 0.596939 | 0.312275 | 0.288087 | 47.78 | 8/8 |
| base : A | 2 | 0.621246 | 0.293793 | 0.317211 | 56.70 | 8/8 |
| base : B | 1 | 0.642330 | 0.660818 | -0.016725 | -2.66 | 2/8 |
| base : B | 2 | 0.652645 | 0.637905 | 0.009397 | 1.44 | 4/8 |
| base : AB | 1 | 0.607156 | 0.335894 | 0.272878 | 44.78 | 8/8 |
| base : AB | 2 | 0.604359 | 0.305649 | 0.301032 | 49.94 | 8/8 |
| A : AB | 1 | 0.269614 | 0.203831 | 0.004368 | 1.90 | 5/8 |
| A : AB | 2 | 0.327693 | 0.314087 | 0.008495 | 2.65 | 6/8 |
| B : AB | 1 | 0.583861 | 0.316094 | 0.266007 | 45.59 | 8/8 |
| B : AB | 2 | 0.570123 | 0.321142 | 0.249260 | 43.77 | 8/8 |

Gain is median of individual paired (left-right), and relative gain the median of paired (left-right)/left. These need not equal the subtraction or ratio of the marginal medians. Every A/base pair wins. B alone reverses sign between series, AB vs A has small and inconsistent margins; do not retain B. A avoids repeated growth/copy of 176-byte rows when the exact number to drain is known, while keeping incremental execution behavior. A's absolute gain is only about 0.3ms here; do not extrapolate to all forms, native CK, full E2E or other machines. Production receives only A.

## Reproduction

From ck-init, run as PowerShell with Rust/Cargo and Python installed:

```powershell
$p = 'C:\Program Files (x86)\Steam\steamapps\common\Fallout 4\Data\Fallout4.esm'
.\bench\run.ps1 -Source $p -BuildOnly
foreach ($rep in 1,2) {
    foreach ($cmp in 'base:a','base:b','base:ab','a:ab','b:ab') {
        .\bench\run.ps1 -Source $p -Comparison $cmp -Repeat $rep
    }
}
```

Script generates the candidate sources from a pinned baseline commit and exact replacements, builds only the temporary example with locked/offline dependencies, then removes those generated sources. It preserves the executable in target for independent verification; the benchmark driver and raw numbers remain in Git. Stop other workloads before measurements.
