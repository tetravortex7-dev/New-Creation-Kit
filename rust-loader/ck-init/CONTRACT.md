# 14 Init: first autonomous read-only projection

`ck-init` binds the ordered contents of a Fallout 4 form list, not the state of a native Creation Kit form. The first supported family is **FLST, internal version 131, root LNAM scalar occurrences**. Each slot keeps the original u32 and the winning registry version handle. Duplicates, order, self-links and cycles are preserved. Lists that contain other lists are not flattened. Even success is named `PartialFormList`: EDID, FULL, scripts, callbacks and other effects are not initialized. No inference that the entire form or editor is ready.

## Contract and dependencies

1. Install `flst_projection_schema()` as an explicit additional partial field schema if this projection is wanted. Build the module 09 store with retained fields, then module 12's immutable `LinkGraph` using the caller's winner/target-type policy. The graph already selected all winners before any initialization. For this projection there are no file-resource, localization, or CELL usage prerequisites; modules 10/11/13 must not be run or duplicated solely to initialize an LNAM. Other families requiring those facts remain unsupported.
2. `InitPlan::new(&graph)` borrows the snapshot and its canonical source order, without re-sorting or copying it. `prepare(form)` computes a single form's pure facts, validating the handle with the graph. It does not publish or modify anything. Retained LNAM occurrences must match the graph's exact source field, one scalar link per occurrence. Partial ingestion, missing body, undecoded LNAM, wrong version, unresolved/null/ambiguous/deleted/type-mismatched target, or a nonactive source cannot turn into an empty initialized list. In contrast, a retained, parsed FLST with no root LNAM may project an empty list. Null is a deliberately unsupported slot, not a native error classification. A failure after valid slots drops the entire tentative vector; the first issue in physical field order is reported with path, raw ID and resolution for a failed link.
3. `plan.start().step()` checks one source and stages an `InitRow` without publishing it (`Checked`); the next step publishes exactly that row (`AppliedProjection`) or records its reason (`Deferred`). Eligibility and handle errors do not silently advance the cursor. No callback is invented or run. Only newly registered, standalone facts are changed; the registry, links, usage, strings, resources and source file stay immutable. `rows()` is the published prefix; `pending()` exposes only a read-only staged row. `run()` drains the same executor, including a previously checked row. At end, repeated run or step cannot duplicate a row or binding. Public order is the registry's canonical order, not a claim about native BSJobs or postload scheduling.
4. Repair, changed active winners or a new revision requires building a fresh graph and executor. A graph from a different registry rejects the old handle even with the same numeric session generation. Two independent runs on an unchanged snapshot are equivalent, not intended to be concatenated. Results for module 15 retain source handles and winner outcomes; inspect them only against the originating immutable registry. This is not module 16 publication, native state mutation, or on-disk editing.

## Evidence and reproduction

- `native-buffer-abc/source/CKPE.Fallout4/Include/EditorAPI/B/BGSListForm.h` exposes the native array of form pointers; it does not specify the native callback sequence. `BGSDefaultObjectManager.h` separately documents an ID-before-`InitItemImpl` lifecycle for DOBJ. Neither header proves exact callback success semantics, multi-file ordering, or what to do with null/absent LNAM, so no native callback is modeled.
- Native callbacks that lack standalone evidence, including DOBJ, are `NativeOnly`. The plan addresses ASTRA-FINAL-PLAN §6.3 as an ordered standalone computation; it does not modify or redirect the native CK pipeline.
- Mandatory synthetic tests exercise actual TES4/GRUP parsing, field retention, winner selection and the link graph, not a mock resolver. Cases cover slot order/multiplicity, transitions, idempotence, cycles, null and missing forms, deleted winners, type mismatch, unknown and opaque records, unsupported field representation, partial catalog, failure atomicity, rebind and old handles.
- The reproducible real-input check reads six original records from an installed **Fallout4.esm** (330,776,576 bytes, SHA-256 `a3fa1e66d75f80f33f864bf471d25b27f48c1cdbb97acb55c4df83b64ccee1d9`). The verifier wraps these unmodified record bytes in minimal synthetic TES4/GRUP envelopes. Three FLSTs and their complete five LNAM references resolve against those three lists plus three KYWD targets. The reference tuples below are independent expected values, not derived by the Rust decoder during the assertion. This establishes physical field order and bounded Rust behavior on those records only. It does not measure speed, reproduce native Init output, validate the entire master, or cover DLC/mod overrides. No game data is committed.

| File offset | Size | Source | Expected target IDs, in order |
|---:|---:|---|---|
| 146504 | 115 | KYWD 0024A405 | not initialized |
| 173001 | 102 | KYWD 0024A1C2 | not initialized |
| 173103 | 115 | KYWD 0024A1BF | not initialized |
| 324657233 | 99 | FLST 0024A404 | 0024A405 |
| 324657547 | 99 | FLST 0024A1C6 | 0024A1BF |
| 324657646 | 106 | FLST 0024A1C0 | 0024A1C2, 0024A1C6, 0024A404 |

```powershell
cargo fmt --check
cargo check --locked --offline --tests --examples
cargo test --locked --offline
$p = 'C:\Program Files (x86)\Steam\steamapps\common\Fallout 4\Data\Fallout4.esm'
if ((Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash -ne 'a3fa1e66d75f80f33f864bf471d25b27f48c1cdbb97acb55c4df83b64ccee1d9') { throw 'Different source build' }
cargo run --locked --offline --example verify_capture -- $p
```

## Cost and remaining questions

Inputs are borrowed; the executor holds one staged row, one diagnostic or projection per source, and O(successful slots) output. Supported source fields and links are walked linearly in lockstep rather than searching a whole list per slot. No recursive target initialization, graph rebuild, source hashing, logging or native handoff on the path. Baseline retains rows for unsupported forms too: for the integrated consumer, first measure streaming consumption or a compact status side table vs retaining one enum per source. If FLST forms are sparse, measure an opt-in family-only plan using an existing type bucket; it would need to preserve the distinction between omitted native-only rows, partial catalog and inactive winners. An incremental repair could exploit the reverse graph, but winner/revision/catalog changes require full invalidation until proved against fresh rebuilds. All are hypotheses; no editor speedup has been measured.

A separately authorized module-only timing experiment, with the original KYWD/FLST groups and a complete bounded-output oracle, is recorded in [bench/RESULTS.md](bench/RESULTS.md). Only exact reserve of the remaining rows in `run()` survived both alternating-pair series. Incremental stepping remains lazy and the native editor is not measured.
