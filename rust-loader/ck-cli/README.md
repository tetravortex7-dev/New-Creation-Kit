# Standalone CK loader CLI · 2026-12-27

Full selection stopped at Validate. The CLI returned 1 and Session published nothing. The installed regression checks this refusal. No CK launch, hooks, UI, CKPE build, changes to game files, merge or push.

Worktree `C:\Users\Almas\Documents\CKPE-Rust-CLI-20261227`, branch `feat/rust-loader-cli`. Clean starting commit `6973ff4ffb8ac62386929a6315a8d254c7f3effe` from `feat/rust-loader`, master `21d35e18c0331c1088fd522630c2384465a09907`. Initial CLI `0102c3f0230685b884062f1b4fcf627fe18f8f65`, bounded profile and diagnostics `de510a11e2eaa2a13977322cba51c02b3db8de72`, tested code `fa887944f37fae15926a744ee8f15f2ad5835f69`. Rust 1.100.1, Cargo 1.100.1, Windows x64. Times are individual observations in the dev profile including input, diagnostics and teardown, with no controlled cache or performance comparison.

The [follow-up investigation](FLST-EVIDENCE.md) compares both lists with an isolated FO4Edit export and records the remaining native evidence gap.

## Reproduce in PowerShell

```powershell
Set-Location 'C:\Users\Almas\Documents\CKPE-Rust-CLI-20261227\rust-loader'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$d='C:\Program Files (x86)\Steam\steamapps\common\Fallout 4\Data'
$exe="$PWD\target\debug\ck-cli.exe"
$small="$PWD\target\samples\Fallout4.esm"
$f="$d\Fallout4.esm"
$c="$d\DLCCoast.esm"
$n="$d\DLCNukaWorld.esm"
$s="$d\SimSettlements.esm"
$copy="$PWD\target\samples\SimSettlements.esm"
$env:CARGO_TARGET_DIR="$PWD\target"
$env:CARGO_PROFILE_DEV_OPT_LEVEL='1'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
$m='ck-cli/Cargo.toml'

cargo build --offline --locked --manifest-path $m
if ($LASTEXITCODE) {throw 'build failed'}
$dir=Split-Path $small
if (!(Test-Path $dir)) {New-Item -ItemType Directory $dir}
if (!(Test-Path $small)) {
    $src=[IO.File]::OpenRead($f)
    try {
        $buf=[byte[]]::new(449652)
        $src.ReadExactly($buf,0,$buf.Length)
        $dst=[IO.File]::Open($small,[IO.FileMode]::CreateNew)
        try {$dst.Write($buf,0,$buf.Length)} finally {$dst.Dispose()}
    } finally {$src.Dispose()}
}
if ((Get-FileHash $small).Hash -ne 'E388F5A213B82F050485A31EC7BCFADA5CD7CCBD7F4ACF008374B45132CCADFB') {throw 'wrong prefix'}
$hash=(Get-FileHash $s).Hash
if (!(Test-Path $copy)) {[IO.File]::Copy($s,$copy,$false)}
if ((Get-FileHash $copy).Hash -ne $hash -or (Get-FileHash $s).Hash -ne $hash) {throw 'copy mismatch'}
Get-FileHash $f,$c,$n,$s
& $exe $small
& $exe "$d\JuneNoteTest.esp"
& $exe $f
& $exe --full --english-tables $d $small
& $exe --full --english-tables $d $f
& $exe --full --english-tables $d $f $c $n $copy
$LASTEXITCODE
```

Use an existing prefix and copy only after verification. The small sample contains the original TES4 and the first two complete GRUPs through KYWD. HEDR remains unchanged. It is an explicitly incomplete byte prefix, never a substitute master for other plugins. The first CLI run on the prefix published 5,578 NativeOnly forms from 5,579 physical records in 33 ms. The separate 689-byte JuneNoteTest.esp correctly failed at Masters without Fallout4.esm. All small installed plugins inspected had dependencies.

Original SHA-256 values matched before and after. Actual plan order was as follows. Records include one TES4 per file.

| File | Bytes | Records | GRUP | Compressed | MAST | SHA-256 |
|---|---:|---:|---:|---:|---|---|
| Fallout4.esm | 330776576 | 1549277 | 112381 | 56399 | none | A3FA1E66D75F80F33F864BF471D25B27F48C1CDBB97ACB55C4DF83B64CCEE1D9 |
| DLCCoast.esm | 74565260 | 309240 | 11081 | 11474 | Fallout4.esm | B8817779595F3576F6268E46B8295C85BC682D1C60C199191B5600CF5941680A |
| DLCNukaWorld.esm | 64313805 | 269370 | 13499 | 8219 | Fallout4.esm | 8ADB27458D10B1F09C5CD5C564AF995A9D5A2E45B664418445B8063D3C8F7FB9 |
| SimSettlements.esm | 25386742 | 43316 | 832 | 217 | Fallout4.esm | F6E72114DA0A8745E5491075A7BCF42CD268A22F6CDBF485BFA64ADCFA9FC796 |

SimSettlements.esm was the available kinggath 4.2.9b file. Vortex directory and archive stem were `Sim Settlements-21872-4-2-9b-1609472985`. The specific 3-in-1 distribution identity was unconfirmed. Direct original input failed at snapshot with MultipleHardLinks (2), confirmed by `fsutil hardlink list "$s"`. A new byte-identical single-link file in target/samples preserved the exact filename and passed coherence checks. The other three files were opened directly.

## Limits and outcomes

Stock PrepareStore stopped after 351 ms on Fallout4.esm FACT, record 9662, event 9683, payload offset 828443. StructuralBudgetExceeded requested 16778568 against 16777216. The same refusal occurred on the four-file selection after isolating the hard-linked mod. Store default 256 MiB and 2,000,000 forms were also below the measured requirement. Raising Session alone cannot fix these limits.

The explicit `--full` profile retains all parsed records including TES4 and FLST v131 with opaque subfield spans. Entirely opaque bodies use the existing compact summary, physical spans and group tree. Links reports FieldsNotRetained for those versions. Their unknown semantics remain unavailable. Stock field retention is unchanged. On the prefix the logical registry charge went from 15,223,864 to 5,540,456 bytes for the same forms. Retaining even the stock prefix average for 2.17M records would require about 5.5 GiB before graph, validation or source memory. The machine had 16,869,548,032 physical bytes and 6,282,301,440 available at preflight.

| Limit | CLI full | Observed four-file run |
|---|---:|---:|
| Coherent plugin snapshots combined | 512 MiB | 495042383 B |
| Registry charge | 3072 MiB | 2270118339 B |
| Forms | 2200000 | 2169344 |
| Versions | 4000000 | 2171199 |
| Groups across files | 1000000 | 137793 |
| Owned structural | 64 MiB | 36231552 B |
| Copied | 16 MiB | 39 B |
| Prep, W=1 | 16 MiB | 2277809 B peak reserved |
| Retained Session, one generation | 3584 MiB | no publication |

2.2M covers the physical record upper bound of these inputs. 3 GiB covers the measured registry with headroom. The extra 512 MiB accommodates snapshot arrays subject to the final charge check. Structural 64 MiB covers measured retention, while copied stays at its default. Other limits include 64 MiB EDID, per-file 2M records, 500k groups, 32 levels (observed 6), 2 GiB declared decoded and 16 MiB single record/decoder/stream. These budgets exclude process overhead and several transient allocations. A separate run with English tables before adding the safe bridge flag comparison sampled PeakWorkingSet64 every 200 ms. Observed peaks were 2924589056 and 4323753984 bytes for the master and combined run respectively, elapsed 21897 and 34301 ms.

## Recorded CLI results at fa88794

| Inputs with English tables | Published | Forms | Partial FLST | NativeOnly | Inactive | Blocked | Diagnostics | Tables / entries | Total ms |
|---|---|---:|---:|---:|---:|---:|---:|---|---:|
| Prefix | yes, partial | 5578 | 0 | 5578 | 0 | 0 | 0 | 3 / 123645 | 79 |
| Whole Fallout4.esm | no | 1549276 | 273 | 1549002 | 0 | 1 | 9 | 3 / 123645 | 18412 |
| All four | no | 2169344 | 929 | 2167900 | 513 | 2 | 173 | 9 / 156658 | 31296 |

Four-file cumulative ms from CLI start were 370 after framing, 458 after catalog setup, 459 entering PrepareStore, 27929 after registration, 27999 after Strings, 28650 after Links, 28651 entering Init, 28992 entering Validate and 29467 at the validation event. Failure reached the caller after temporary data dropped at 31296 ms. Of 2171203 records, 935 had parsed bodies including TES4, 2170268 stayed opaque, zero unkeyed, 36908 links. Counts before publication describe a private candidate only.

- Fallout4.esm FLST v131 HC_Rules, record 1514811, header offset 324660886, FormID 00000876. All nine LNAM slots use high byte 01, first 0100080D. ck-keys returns MasterIndexOutOfRange for index 1 with zero MAST. A later selected DLC is outside the source file's declared mapping. The same failure occurs with only the base selected.
- SimSettlements.esm FLST v131 kgSIM_AVTester, record 40767, header offset 24755663, FormID 01006349. Of 523 LNAM slots, 164 distinct base IDs in 000002BC–00000389 are absent from the selected record headers, first 00000310. Link result AbsentFromRegistry.
- Next evidence needed is an authoritative rule for those out-of-range source references and a verified source of the low-numbered targets, including any editor-provided definitions. The CLI neither remaps nor creates targets. No corruption claim or native outcome follows from this rejection.

Independent read-only check of the two uncompressed records and base-namespace membership on these exact four files. Each non-base input declares only Fallout4.esm. The separate check uses Python and does not generate loader input.

```powershell
@'
from pathlib import Path
from struct import unpack_from
import sys
root=Path(sys.argv[1])
def flst(name, at):
    with (root/name).open("rb") as f:
        f.seek(at)
        h=f.read(24)
        tag,size,flags,form=unpack_from("<4sIII",h)
        assert tag==b"FLST" and not flags&0x40000 and h[20:22]==b"\x83\x00"
        b=f.read(size)
    ids=[]
    i=0
    while i<len(b):
        k,n=unpack_from("<4sH",b,i)
        v=b[i+6:i+6+n]
        assert len(v)==n
        if k==b"EDID": print(name,hex(form),v)
        if k==b"LNAM":
            assert n==4
            ids.append(int.from_bytes(v,"little"))
        i+=6+n
    print("LNAM",len(ids),"first",hex(ids[0]))
    return ids
a=flst("Fallout4.esm",324660886)
b=flst("SimSettlements.esm",24755663)
print("high byte 1",sum(x>>24==1 for x in a))
want=set(b)
found=set()
for name in ["Fallout4.esm","DLCCoast.esm","DLCNukaWorld.esm","SimSettlements.esm"]:
    buf=(root/name).read_bytes()
    i=0
    count=0
    while i<len(buf):
        tag,size,flags,form=unpack_from("<4sIII",buf,i)
        i+=24
        if tag!=b"GRUP":
            count+=1
            if form in want and form>>24==0:found.add(form)
            i+=size
    assert i==len(buf)
    print(name,count)
missing=[x for x in b if x>>24==0 and x not in found]
print("absent base slots",len(missing),"distinct",len(set(missing)),"range",hex(min(missing)),hex(max(missing)))
'@ | python - $d
```

## Coverage and UI handoff

- 01–09 use ck-io/PAL autonomous read handles and bounded snapshots, Format framing, safe Rust Bridge flag comparison, Session master/key resolution, Prep/Decode/Fields and Store. No C ABI call or native object creation. File revision tokens are local to this invocation. Framing record totals include TES4. Registry versions exclude it and distinct forms collapse layers.
- 10–11 are opt-in. `--english-tables DATA` selects Fallout4 - Interface.ba2, DLCCoast - Main.ba2 and DLCNukaWorld - Main.ba2 for the corresponding localized files and requests STRINGS, DLSTRINGS and ILSTRINGS in English. Other localized names are unsupported by this preset. Table verification covers requested entries only. Full runs stopped before publication rebind. The small selection exercised rebind. No field localization or general precedence claim.
- 12–16 retain strict standalone winners, typed links, partial FLST v131 root LNAM initialization and validation. 13 has no native usage stream in these files. Usage is NotSupplied, never assumed empty. Separate tests include the historical owner 43 replay. No usage synthesis from links. NativeOnly is a scope marker. It never runs CK.
- 17–18 use `ck-cli --save-copy <masters...> <active.esp>` on an eligible selection. The last input is active, the unedited Editor is pinned, Save creates a new exclusive ck-cli-PID directory under the process temp root, verifies bytes and reloads before publishing. Existing outputs cannot be overwritten. Verifier Session retains default stage caps. External tables and localized inputs are unsupported. The CLI test saved a new 42-byte test ESP in a private temporary directory, compared input and output, then removed only its own files. No installed plugin was exported or edited. No test fixture replaced real input in a full run.
- For the UI, coalesce the existing load_observed boundaries and CLI framing totals. Prepared has per-file and aggregate facts, Strings reports request coverage, Linked counts edges and Validated reports statuses and diagnostics. Show real completed files and stage elapsed time. Keep progress indeterminate inside a stage with no measured denominator. Format and registration have separate totals. Do not retain borrowed candidate rows. Summarize them outside the ingestion loop. CLI prints at most eight failing form examples plus total counts. Coverage warnings and unavailable evidence differ from errors with phase, file, offset, identifier and reason. Only return of a published View signals standalone success.
- UI and real CK E2E remain future stages. After those, evaluate 01–05 alone and in combination, repeated framing and header/plan construction for tables, and sharing only for identical identity, order, lifetime and invalidation semantics. No speedup inferred.

## Verification and scratch

```powershell
cargo check --offline --locked --manifest-path $m --tests
cargo fmt --manifest-path $m --check
cargo fmt --manifest-path ck-session/Cargo.toml --check
rustfmt --edition 2021 --check --config skip_children=true ck-store/src/limits.rs ck-store/src/input.rs ck-store/src/estimate.rs ck-store/src/ingest.rs ck-store/src/pipeline.rs
foreach($crate in 'ck-store','ck-session','ck-usage','ck-edit','ck-save','ck-cli') {
    cargo test --locked --offline --manifest-path "$crate/Cargo.toml" --quiet
    if($LASTEXITCODE){throw $crate}
}
$env:CK_CLI_DATA=$d
$env:CK_CLI_SIM_COPY=$copy
cargo test --offline --locked --manifest-path $m --test installed -- --ignored --nocapture
```

76 regular tests passed (23, 17, 17, 8, 9, 2) plus the explicitly invoked installed negative regression. The latter requires exit 1 and absence of Publish. The ignored target directory held 191404155 bytes at measurement including build products, target/samples (449652 and 25386742 bytes), full.log and master-en/full-en .out and .err reports from earlier runs. No game data committed.

## Opt-in CK 1.11.246 list bindings

The standalone CLI defaults to the strict, file-only registry. Add `--ck-1.11.246` on Windows to use the [observed compatibility profile](NATIVE-FLST.md). The SHA-256 is computed with Windows CNG on the same immutable, 330776576-byte Fallout4.esm snapshot used by the registry. A different base is not accepted by this mode. A concrete MemorySource is recognized through a crate-private probe; the registry records that exact source after successful preparation. A caller-supplied ByteSource with matching identity metadata is not sufficient and no second snapshot is allocated. The profile models 204 observed built-in Actor Values, not the entire native object catalog. The 40 that also have base records use physical winners. A built-in-only target has no physical version or record to save.

Only the original base HC_Rules v131 record with no masters and the complete exact nine-LNAM sequence gets its nine observed physical GLOB bindings. Original field bytes and the ordinary master resolver are unchanged. `--list-bindings` optionally prints each projected slot's owner, raw value, target namespace, local ID, type and origin; omit it for timing. No native editor callback runs. Zero diagnostics mean this **partial FLST projection** passed, not that all record types have been implemented or that native loading is faster.

With the environment and source paths above:

```powershell
& $exe --full --ck-1.11.246 --english-tables $d "$d/Fallout4.esm"
& $exe --full --ck-1.11.246 --english-tables $d "$d/Fallout4.esm" "$d/DLCCoast.esm" "$d/DLCNukaWorld.esm" "$PWD/target/samples/SimSettlements.esm"
```

The installed-data tests compare all 532 bindings to the native observations and repeat the four-file strict refusal without the flag. Saving is still refused for active ESMs, active localized plugins, and sessions with external tables. A non-localized, unmodified active ESP can be copied byte-for-byte with read-only localized dependencies that have the effective-master role under the verified profile; no modified plugin is authorized by that exception. An isolated ESP tests on-disk preservation and absence of published state or output for an unknown reference.

## Document-script Object Window commands

`--document-script` supports read-only Object Window browsing, selection, and inspection backed by `ck-document` (`catalog.rs` and `inspector.rs`) without altering existing commands or contracts:

- `catalog [<gen>:<seq>] [ns=<name>] [type=<FOURCC>] [scope=<partial_flst|native_only|inactive|blocked>] [local=<hex>] [winner=<name>] [edid=<text> [mode=contains|exact|prefix]] [limit=<1..=256>] [candidates=<1..=8192>]`: paged canonical catalog scan (default 100 rows, max 256 rows, max 8192 scanned candidates per call, `<= 1 MiB` checked result budget). Preserves exact namespace bytes without trimming (case-folded per registry naming policy), distinguishes `ActiveOwn`, `ActiveOverride`, `ActiveInjected`, and `ActiveOverrideOfInjected`, and uses proven EditorIDs only.
- `next [<gen>:<seq>] [...]`: resumes from the last opaque cursor (invalidated by reload, edit, undo or close. A filter mismatch preserves the cursor).
- `select [<gen>:<seq>] <namespace>:<local_hex>`: selects a form via the registry stable-key index (preserving exact namespace bytes including leading spaces and `=`, respecting regular/light namespace widths) and logarithmic canonical row lookup.
- `inspect [<gen>:<seq>] [<namespace>:<local_hex>] [offset=<N>] [limit=<1..=256>]`: inspects structural winner/source/raw ID/type/version/flags/scope/versions/proven EDID, bounded `PartialFormList` LNAM slots with draft `Document::changes` overlays, and explicit unsupported boundaries (`native_only_opaque`, `no_slots_to_replace`, etc.). Supports plugin names containing `=` or quoted leading spaces.
- `incoming [<gen>:<seq>] [<namespace>:<local_hex>] [ns=<source_ns>] [limit=<1..=256>] [forms=<1..=8192>] [slots=<1..=8192>]`: bounded read-only scan of incoming physical `FLST` v131 `LNAM` references targeting the explicit form or current selection, preserving canonical source order, duplicate slot indices, exact namespaces (spaces and `=`), and draft `Document::changes` overlays. Reports explicit `coverage=partial_physical_flst`, `scan_status=complete|incomplete`, and `target_usage` without claiming full Use Report coverage or known-empty usage.
- `incoming-next [<gen>:<seq>] [<namespace>:<local_hex>] [ns=<source_ns>] [limit=<1..=256>] [forms=<1..=8192>] [slots=<1..=8192>]`: resumes from the last opaque incoming cursor (invalidated by reload, edit, undo, redo, close, or changed target/source namespace filter).
- `changes [<gen>:<seq>] [ns=<source_ns>] [limit=<1..=256>]`: bounded read-only preview of unsaved active-own `FLST` v131 `LNAM` slot edits directly over `Document::changes()` in canonical `(row, slot)` order (`coverage=partial_active_own_flst_lnam`, default `100`, max `256`, `<= 1 MiB` result budget). Reports dirty status, total changed forms/slots, affected canonical source key/type/scope/proven EDID, LNAM slot index, active-plugin byte offset, and physical/builtin before/after target identity and proven evidence without guessing opaque semantics.
- `changes-next [<gen>:<seq>] [ns=<source_ns>] [limit=<1..=256>]`: resumes from the last opaque pending-changes cursor (invalidated by changing edit, undo, redo, reload, close, or changed normalized `ns` filter; preserved by no-op/failed edits, failed/cancelled open, and non-reopening `save_as`).
- `redo <gen>:<seq>`: replays the next LIFO undone draft step (`ReplaceListSlot`, `BatchCopyListSlots`, `CopyCurrentListSlot`, `SwapListSlots`, `MoveListSlot`, `RevertFormChanges`, or `RevertAllChanges`) via `ck-document` (`Command::Redo`), advancing `edit_sequence`, clearing selection, invalidating prior cursors/selections, and preserving `undo_depth + redo_depth <= history_limit`; returns `error=Edit reason=NoHistory` when empty. `status` appends `redo_depth=<r>` after `forms=<n>` while preserving all existing output fields.
- `swap-slots <gen>:<seq> <namespace>:<local_hex> <index-a> <index-b>`: resolves the exact canonical stable key (preserving leading spaces and `=`) and atomically swaps the current projected active-own `FLST` v131 `LNAM` values at `index-a` and `index-b` (`Command::SwapListSlots`) as one logical undo/redo step, preserving exact physical/builtin targets and file offsets, coalescing against original base values, and sharing the cumulative `<= 1 MiB` grouped undo budget with `move-slot`, `revert-form`, and `revert-all` (`SWAP_GROUP_HISTORY_ENTRY_BYTES` = `size_of::<[SwapSlotPrior; 2]>()` per swap; `(hi - lo + 1) * MOVE_GROUP_HISTORY_SLOT_BYTES` per move-slot; `count * size_of::<Change>()` per revert-form; `count * REVERT_ALL_GROUP_HISTORY_SLOT_BYTES` per revert-all). Same-index, identical-current-value no-ops, and failed swaps preserve revision, dirty state, redo stack, selection, and cursors.
- `copy-current-slot <gen>:<seq> <namespace>:<local_hex> <from> <to>` — Copy the current projected raw ID and exact physical or builtin target from one existing zero-based LNAM index to another in the same writable, uniquely active-owned, uncompressed, zero-flag FLST v131. Only the destination can change. Count and offsets stay fixed. Matching the destination base removes its overlay. Equal projected slots (including the same valid index) preserve all state, including redo. A change costs one logical step and zero grouped-history bytes. Success prints `line=<line> cmd=copy-current-slot status=ok generation=<g> edit_sequence=<s> form=<ns>:<local_hex> from=<from> to=<to> dirty=<bool> changes=<n> undo_depth=<u> redo_depth=<r>`.
- `move-slot <gen>:<seq> <namespace>:<local_hex> <from> <to>`: resolves the exact canonical stable key (preserving leading spaces and `=`) and atomically moves the current projected active-own `FLST` v131 `LNAM` value from `<from>` to `<to>` while shifting every inclusive intermediate slot value once (`Command::MoveListSlot`) as one logical undo/redo step, preserving fixed physical slot count, exact physical/builtin targets, non-overlapping file offsets, duplicates, and prior overlays, coalescing against original base values, and sharing the cumulative `<= 1 MiB` grouped undo budget (`(hi - lo + 1) * MOVE_GROUP_HISTORY_SLOT_BYTES` where `MOVE_GROUP_HISTORY_SLOT_BYTES = size_of::<Option<Change>>()`). Same-index, identical-sequence no-ops, and failed moves preserve revision, dirty state, redo stack, selection, and cursors.
- `revert-form <gen>:<seq> <namespace>:<local_hex>`: resolves the exact canonical stable key (preserving leading spaces and `=`) and atomically reverts all pending active-own `FLST` v131 `LNAM` slot changes for that single writable form (`Command::RevertFormChanges`) as one logical undo/redo step, leaving other forms untouched and sharing the cumulative `<= 1 MiB` grouped undo budget (`count * size_of::<Change>()` per revert-form). No-op (`reverted_slots=0`) and failed reverts preserve revision, dirty state, redo stack, selection, and cursors.
- `revert-all <gen>:<seq>`: atomically reverts every pending active-own `FLST` v131 `LNAM` slot change across all modified forms (`Command::RevertAllChanges`) as one logical undo/redo step without closing, reloading, saving, or modifying original files, printing `cmd=revert-all status=ok generation=<g> edit_sequence=<s> reverted_slots=<k> dirty=<bool> changes=<n> undo_depth=<u> redo_depth=<r>`. Draws `count * REVERT_ALL_GROUP_HISTORY_SLOT_BYTES` (`size_of::<(Key, Change)>()`) from the shared cumulative `<= 1 MiB` grouped undo budget (`DEFAULT_GROUP_HISTORY_BUDGET_BYTES`). Clean no-op (`reverted_slots=0`) and failed calls (`NoDocument`, `StaleRevision`, `InvalidSelection`, `Edit(NoActiveFile)`, `Edit(UsageNotRebuildable)`, `Edit(HistoryLimit)`, `Edit(HistoryBudgetExceeded)`, `RevisionExhausted`) preserve revision, dirty state, redo stack, selection, and cursors. Restricted to current writable active-own uncompressed zero-flag `FLST` v131 `LNAM` overlays; no `NativeOnly` mutation or general save expansion.

See `../ck-document/CONTRACT.md` for full API contracts, unsupported boundaries, and verification commands.

## Batch slot copies

`batch-copy-slots <gen>:<seq> <ns>:<hex> <dest>:<source> ...`: 1..=256 distinct destinations; simultaneous copies of current slots. See the [external API](../../API.md#draft-mutations) for output and limits.

### Inspect a CONT contribution

After opening the reference base, use `inspect-typed Fallout4.esm:247E89` for the winning v131 fields, `inspect-typed-version Fallout4.esm:247E89 0` for provenance and physical offsets, and `compare-typed-versions Fallout4.esm:247E89 0 0` for a known-fields-only self-comparison (`typed_cont`, `kind=cont_v131`). Observed uncompressed legacy CONT versions (`121,127,128,129,130`, e.g. `inspect-typed-version Fallout4.esm:00000E 0`) also print `typed_cont` (with `snam_present=false qnam_present=false`), and comparisons involving any legacy CONT side emit `kind=cont_legacy`. Unlisted CONT versions report `supported_versions=121,127,128,129,130,131 reason=cont_internal_version_not_observed`. These reads neither expose container inventory nor add an edit command.

### Inspect a FURN contribution

After opening the reference base (and optionally `DLCRobot.esm`), use `inspect-typed Fallout4.esm:24A33A` for the winning v131 fields, `inspect-typed-version Fallout4.esm:24A33A 0` or `inspect-typed-version DLCRobot.esm:C579 0` for provenance, preserved header flags and physical offsets, and `compare-typed-versions Fallout4.esm:24A33A 0 0` for a known-fields-only self-comparison (`typed_furn`, `kind=furn_v131`). Observed uncompressed legacy FURN versions (`74,99,101,103,105,106,109,111,112,116,118,119,120,122,123,124,125,126,127,128,129,130`, e.g. `inspect-typed-version Fallout4.esm:04944E 0` for v74 with 2-byte `WBDT` `len=2 raw_hex=00FF` or `Fallout4.esm:225B70 0` for v130 with 1-byte `WBDT`) also print `typed_furn` while preserving deleted/ignored/tombstone/blocked unavailability rules, and comparisons involving any supported legacy FURN side emit `kind=furn_legacy` (comparing raw `WBDT` bytes across 2-byte v74 and 1-byte versions without padding). Unlisted FURN contributions report `supported_versions=74,99,101,103,105,106,109,111,112,116,118,119,120,122,123,124,125,126,127,128,129,130,131 reason=furn_internal_version_not_observed` before decoding. These reads neither interpret furniture flags/markers/SNAM/inventory nor add an edit command.

### Inspect FLOR v131

After opening the base, run `inspect-typed Fallout4.esm:1F24B5`, `inspect-typed-version Fallout4.esm:1F24B5 0` or `compare-typed-versions Fallout4.esm:1F24B5 0 0`. `typed_flor` and `kind=flor_v131` cover EDID, OBND, MODL, PNAM, FNAM, PFIG and SNAM bytes only. FULL and MODT remain opaque. [Limits and diagnostics](../../API_ERRORS.md#flor-v131).

### Inspect GRAS v131

After opening Fallout4.esm, run `inspect-typed Fallout4.esm:23AD22`, `inspect-typed-version Fallout4.esm:23AD22 0` and `compare-typed-versions Fallout4.esm:23AD22 0 0`. The `typed_gras` summary precedes EDID, OBND, MODL and DATA. The last three fields include uppercase raw hex. `kind=gras_v131` compares only those four fields, including string terminators. MODT remains opaque. Only uncompressed v131 with zero flags is supported. See [errors and recovery](../../API_ERRORS.md#gras-v131). No GRAS edits.

### Inspect MSTT

After opening Fallout4.esm, run `inspect-typed Fallout4.esm:249FE1`, `inspect-typed-version Fallout4.esm:249FE1 0` and `compare-typed-versions Fallout4.esm:249FE1 0 0` for v131 (`typed_mstt`, `kind=mstt_v131`). Observed uncompressed legacy MSTT versions (`99,109,119,120,122,126,127,128,129,130`, e.g. `inspect-typed-version Fallout4.esm:23D900 0` for v130 or `Fallout4.esm:024855 0` for v109) also emit `typed_mstt` while enforcing exact per-version [observed complete flag values](../../reverse.md#mstt-legacy) and preserving deleted/ignored/tombstone/blocked unavailability rules; comparisons with any supported legacy MSTT side emit `kind=mstt_legacy`. The `typed_mstt` summary precedes EDID, OBND, MODL and DATA, with uppercase raw hex on OBND, MODL (including terminator), and DATA. Unlisted MSTT versions report `supported_versions=99,109,119,120,122,126,127,128,129,130,131 reason=mstt_internal_version_not_observed` before decoding. MODT remains opaque. See [errors and recovery](../../API_ERRORS.md#mstt-v131). No MSTT edits.

### Inspect SCOL v71, v126 and v131

After opening Fallout4.esm, run `inspect-typed Fallout4.esm:249DF2`, `inspect-typed-version Fallout4.esm:249DF2 0` and `compare-typed-versions Fallout4.esm:249DF2 0 0`. Expect `typed_scol` with `pair_count=4`, EDID, OBND, MODL, four ordered ONAM/DATA pairs and a `kind=scol_v131` self-comparison with `pairs=same`. This is read-only raw inspection.

Try `inspect-typed Fallout4.esm:854A0` for v71 (`modl_present=false`, no MODL line) and `inspect-typed-version Fallout4.esm:537C1 0` for v126 (one 33-byte MODL). Both require zero flags and ordinary uncompressed EDID first and OBND12, with no XXXX, ONAM or DATA. Both print `pair_count=0`. Run `compare-typed-versions Fallout4.esm:854A0 0 0` for `kind=scol_legacy modl=both_absent` and `pairs=same`. With two contributions to the same key, comparing v71 to v126 or v131 reports `modl=added_on_right`, reversed as `removed_on_right`. Unlisted versions report `supported_versions=71,126,131`. See [limits](../../API.md) and [recovery](../../API_ERRORS.md#scol-v131).

### Inspect DEBR v131

After opening Fallout4.esm, run `inspect-typed Fallout4.esm:C1C14`, `inspect-typed-version Fallout4.esm:C1C14 0`, and `compare-typed-versions Fallout4.esm:C1C14 0 0` for a 40/68 debris record (`typed_debr edid_present=true pair_count=7`, `EDID` `len=15`, seven ordered `DATA` 40-byte / `MODT` 68-byte pairs, `kind=debr_v131 edid=same pairs=same`), or `Fallout4.esm:3E252` for a 33/80 record (`pair_count=4`, `EDID` `len=20`, four ordered `DATA` 33-byte / `MODT` 80-byte pairs). Only uncompressed v131 with flags 0 and matching width pairs `(40, 68)` or `(33, 80)` is supported; non-131 versions report `supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131` before decoding. No DEBR edits or inferred semantics. See [limits](../../API.md) and [recovery](../../API_ERRORS.md#debr-v131).

### Inspect TREE v126

With a verified copy of Fallout4.esm open, run

```text
inspect-typed Fallout4.esm:004D13
inspect-typed-version Fallout4.esm:004D13 0
compare-typed-versions Fallout4.esm:004D13 0 0
```

Expect `typed_tree edid_present=true` and six ordinary raw fields in order EDID, OBND, MODL, MODT, PFPC, CNAM. Check uppercase `raw_hex` including both terminal NULs and absolute file offsets. Self-comparison emits `kind=tree_v126` with six `same` results and both labeled sides. Only uncompressed v126 with flags zero is supported. For unavailable or malformed records see [TREE diagnostics](../../API_ERRORS.md#tree-v126). No TREE edits.

### TXST v131

On a verified Fallout4.esm copy with the full-ck-1.11.246 profile, use

```text
inspect-typed Fallout4.esm:10742F
inspect-typed-version Fallout4.esm:10742F 0
compare-typed-versions Fallout4.esm:10742F 0 0
```

Expect `typed_txst edid_present=true` and raw uppercase hex with file offsets in order EDID OBND TX00 TX01 TX04 TX02 TX07 DNAM on the winner, selected version and both comparison sides. The `kind=txst_v131` diff reports eight same and four both_absent. Only the [observed v131 layouts](../../reverse.md#txst-v131) and [version-specific legacy layouts](../../reverse.md#txst-legacy) are supported. For the nine-field v126 example substitute `Fallout4.esm:0A96C1` in the same commands; the diff kind is `txst_legacy` when either eligible contribution is legacy. No edits or path interpretation. See [diagnostics](../../API_ERRORS.md#txst-v131).

### ADDN v131

With the verified Fallout4.esm copy open, run `inspect-typed Fallout4.esm:24A1C7`, `inspect-typed-version Fallout4.esm:24A1C7 0` or `compare-typed-versions Fallout4.esm:24A1C7 0 0`. Expect `typed_addn` followed by physically ordered raw uppercase hex fields, offsets and lengths; self-comparison reports eight same fields for this record. Other [supported layouts](../../reverse.md#addn-v131) can have absent fields. No edits. See [diagnostics](../../API_ERRORS.md#addn-v131).

### SOUN v131 and observed legacy

Use `inspect-typed Fallout4.esm:22BEC0` for the v131 winner, `inspect-typed-version Fallout4.esm:22BEC0 0` for a physical version, and `compare-typed-versions Fallout4.esm:22BEC0 0 0` for same-side comparison after opening the file. Output is raw field hex in source order; `kind=soun_v131` compares EDID, OBND, SDSC and optional REPT. For observed legacy records (the 26 legacy versions and 34 exact tuples in [SOUN legacy](../../reverse.md#soun-legacy), such as v57 bare `Fallout4.esm:03EC20`, v112 REPT8 `Fallout4.esm:03FBA9`, or v113 REPT9 `Fallout4.esm:0422C1`), the same commands emit raw ordered fields and `kind=soun_legacy` for legacy/legacy or legacy/v131 comparisons. This is raw metadata inspection only; no audio resolution, playback, or writes. See [SOUN diagnostics](../../API_ERRORS.md#soun-v131).

### SNDR v131

After opening verified plugin inputs, run `catalog type=SNDR` to list canonical sound descriptor keys, then `inspect-typed <ns>:<hex>`, `inspect-typed-version <ns>:<hex> <index>`, or `compare-typed-versions <ns>:<hex> <left> <right>`. Output prints `cmd=typed_meta`, `cmd=typed_sndr` (`edid_present=<bool> cnam_present=true gnam_present=<bool> onam_present=<bool> lnam_present=<bool>`), raw uppercase `raw_hex` `cmd=typed_field` rows in physical source order for present selected fields, and bounded `cmd=typed_opaque` rows for unselected subrecords (such as `ANAM`, `CTDA`, `DNAM`, and mixed-width `BNAM`). Comparison emits `kind=sndr_v131` across `edid`, `cnam`, `gnam`, `onam`, and `lnam` with `opaque_fields_compared=false`. For a supported pair with a legacy side the diff kind is `sndr_legacy`; EDID is absent, not empty, on a v130 CNAM-only side. Supported uncompressed zero-flag versions are v131 and the [exact legacy layouts](../../reverse.md#sndr-legacy); no audio decoding, playback, semantic inference or writes. See [SNDR diagnostics](../../API_ERRORS.md#sndr-v131).

## Headless GLOB workflow (C06)

From the repository root, use a clean private local workspace on Windows. These [document commands](../../API.md#headless-glob-workflow-c06) require no installed game data. Each script launches a fresh CLI process. [Create](examples/c06/create.txt) opens an empty synthetic ESP and creates an own GLOB. [Edit](examples/c06/edit.txt) strictly opens that saved copy, checks its identity and changes FLTV. [Verify](examples/c06/verify.txt) strictly reopens the final copy and checks physical and effective values. [Reject](examples/c06/reject.txt) demonstrates a failed mutation before any save.

```powershell
$manifest = (Resolve-Path rust-loader/ck-cli/Cargo.toml).Path
$scripts = (Resolve-Path rust-loader/ck-cli/examples/c06).Path
$work = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))
Push-Location $work.FullName
try {
    foreach ($step in 'create','edit','verify','reject') {
        cargo run --manifest-path $manifest --locked --offline --release --bin ck-cli -- --document-script (Join-Path $scripts "$step.txt")
        $expected = if ($step -eq 'reject') { 1 } else { 0 }
        if ($LASTEXITCODE -ne $expected) { throw "Unexpected exit for $step" }
    }
    if (Test-Path rejected) { throw 'Unexpected output from failed creation' }
    Get-FileHash -Algorithm SHA256 -Path seed/Probe.esp,final/Probe.esp
} finally {
    Pop-Location
}
```

The workspace remains at `$work.FullName`. Both copies are 116 bytes. Only FLTV at offsets 112–115 changes from −13.25 to 42.5. The physical owner is `Probe.esp`, local ID 0x800, EDID `C06_Probe`. The expected SHA-256 values are

| Output | SHA-256 |
|---|---|
| seed/Probe.esp | `601d401c24c11b61b20e8cef9ec757cacdf678dbdb7caffd05d8258d8cc265da` |
| final/Probe.esp | `eb49c7ab1b26c5a42d46bad008232631138516f9f3af6d80cbe6d8f239e57269` |

Selected actual Linux Release output from create and reject follows. Elapsed time varies. The rejected case exits 1 and leaves no `rejected` directory.

```text
line=1 cmd=new-esp status=ok generation=1 edit_sequence=0 active="Probe.esp" bytes=42 forms=0 source=memory
line=2 cmd=create-glob status=ok generation=2 edit_sequence=1 form=probe.esp:000800 edid="C06_Probe" effective_bits=C1540000 dirty=true changes=1
line=4 cmd=validate-glob status=ok generation=2 edit_sequence=1 form=probe.esp:000800 edid="C06_Probe" effective_bits=C1540000 groups=1 hedr_count=2 next_form_id=00000801 coverage=target
status=error elapsed_ms=5 phase=DocumentScript line=2 error=Creation reason=EditorIdCollision
```

Expected successful edit and verify excerpts on proven local storage follow. These lines also occurred in separate Linux synthetic controls using `new-esp Probe.esp C06_Probe C1540000` and `new-esp Probe.esp C06_Probe 422A0000` respectively in place of line 1. The controls independently build their inputs and establish no disk reopen.

```text
line=3 cmd=set-glob-fltv status=ok generation=1 edit_sequence=1 form=probe.esp:000800 original_bits=C1540000 effective_bits=422A0000 pending=true dirty=true changes=1 changed_slots=0 changed_globs=1 undo_depth=1 redo_depth=0
line=5 cmd=validate-glob status=ok generation=1 edit_sequence=1 form=probe.esp:000800 edid="C06_Probe" effective_bits=422A0000 groups=1 hedr_count=2 next_form_id=00000801 coverage=target
line=2 cmd=typed_field tag=FLTV index=1 space=file offset=112 len=4 extended=false raw_bits=422A0000 f32_view=42.5
line=3 cmd=validate-glob status=ok generation=1 edit_sequence=0 form=probe.esp:000800 edid="C06_Probe" effective_bits=422A0000 groups=1 hedr_count=2 next_form_id=00000801 coverage=target
```

Linux with unknown storage locality refused both file opens at line 1 with `error=SourceLoad` and `ImmutabilityUnproven`. Keep this [strict gate](../../API_ERRORS.md#headless-glob-workflow-c06). Run `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c06` and repeat with `--release`. Actual Fallout 4 lookup, control without the plugin, profile restoration and hash checks remain a separate [runtime gate](../../tasks/core.md#c06).

## C08 installed combinations

[register_c08](tests/register_c08.rs) exercises [C07 staging](../../API.md#staged-incremental-load-and-reload-c07) and the public document-script executable. It adds no production operations. Only the private 116-byte masterless Probe.esp is editable. Installed selections are read-only. There is no Document reload command, general mod compatibility, localized edit, original replacement, native execution or timing claim.

### Cloud controls

From the repository root run the following on Linux. Record each status separately. Both catalog_e2e cases require successful file opening on Windows when Linux reports SourceLoad / ImmutabilityUnproven / NonLocalOrUnknownStorage. Record that refusal as a failed functional test. Keep the strict source checks enabled.

```bash
cli=rust-loader/ck-cli/Cargo.toml
cargo fmt --manifest-path "$cli" --check
for mode in debug release; do
    flag=
    if [ "$mode" = release ]; then flag=--release; fi
    cargo check --manifest-path "$cli" --locked --offline $flag --tests
    for target in register_c08 catalog_e2e register_c06 native linux_source_refusal; do
        cargo test --manifest-path "$cli" --locked --offline $flag --test "$target"
    done
    cargo test --manifest-path rust-loader/ck-session/Cargo.toml --locked --offline $flag --test register_c07
done
```

Expect two ordinary C08 tests and two explicitly ignored Windows cases per profile. The synthetic root, East and West all define KYWD local 800. The optional fourth input Extra.esm explicitly masters all three. Its FLST local 900 must keep ordered raw slots 00000800, 01000800, 02000800 and physical targets Root, East, West across the East/West swap. Removing Root must report Masters / MissingMaster with its original NUL-terminated MAST name. All original memory inputs must match byte for byte. The memory CLI case checks the independently encoded output below. It cannot establish file reopen.

### Mandatory Windows Release runs

Use the [verified cache policy](../../TESTING.md#windows-fixture-and-build-footprint) and the four SHA-256 values in the File / Bytes table above. Run sequentially on a machine with capacity for two full generations and transient preparation work. The session uses the documented full-ck-1.11.246 profile, 5 GiB retained budget and 512 MiB total source budget. Use independent local single-link immutable copies with exact filenames. No archives or external tables are needed. Keep originals outside the cache and use a trusted local private TEMP for disposable files.

Set CK_CLI_DATA to the absolute verified cache directory and NCK_C08_ORIGINAL_DATA to the absolute original data directory for Fallout4.esm, DLCCoast.esm and DLCNukaWorld.esm. Only with separate permission, set CK_CLI_SIM_COPY and NCK_C08_ORIGINAL_SIM to the absolute copy and original file paths for SimSettlements.esm (the recorded kinggath 4.2.9b sample). Never supply a deployed hard link as the test copy. Do not substitute other releases or distribute files or private paths.

The coordinator verifies the full cache manifest and originals before and after each real run, even on failure. The following additional per-selection gate checks the exact required hashes and requires one passing test. Use it from the repository root with the above environment. Record the candidate SHA, actual filenames, sizes, hashes, profile, counts and diagnostics in private evidence. The opt-in variable only acknowledges external verification. The Rust test checks filename, size, platform and coherent snapshots. It does not replace external original-file verification.

```powershell
$ErrorActionPreference = 'Stop'
$cli = 'rust-loader/ck-cli/Cargo.toml'
$expected = @{
    'Fallout4.esm' = 'A3FA1E66D75F80F33F864BF471D25B27F48C1CDBB97ACB55C4DF83B64CCEE1D9'
    'DLCCoast.esm' = 'B8817779595F3576F6268E46B8295C85BC682D1C60C199191B5600CF5941680A'
    'DLCNukaWorld.esm' = '8ADB27458D10B1F09C5CD5C564AF995A9D5A2E45B664418445B8063D3C8F7FB9'
    'SimSettlements.esm' = 'F6E72114DA0A8745E5491075A7BCF42CD268A22F6CDBF485BFA64ADCFA9FC796'
}
function Test-C08Inputs([bool]$WithMod) {
    foreach ($name in $expected.Keys) {
        if ($name -eq 'SimSettlements.esm') {
            if (!$WithMod) { continue }
            $pair = @($env:NCK_C08_ORIGINAL_SIM, $env:CK_CLI_SIM_COPY)
        } else {
            $pair = @((Join-Path $env:NCK_C08_ORIGINAL_DATA $name), (Join-Path $env:CK_CLI_DATA $name))
        }
        if (!$pair[0] -or !$pair[1] -or $pair[0] -eq $pair[1]) { throw "Missing or reused path for $name" }
        foreach ($path in $pair) {
            $item = Get-Item -LiteralPath $path
            $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
            if ($item.Name -cne $name -or $hash -ne $expected[$name]) { throw "Wrong fixture $name" }
            Write-Output "$name $($item.Length) $hash"
        }
    }
}
function Invoke-C08Selection([bool]$WithMod) {
    Test-C08Inputs $WithMod
    try {
        $case = if ($WithMod) { 'installed_authorized_mod' } else { 'installed_official' }
        $env:NCK_C08_VERIFIED = if ($WithMod) { 'authorized-mod' } else { 'dlc' }
        $lines = cargo test --manifest-path $cli --release --locked --offline --test register_c08 -- --ignored --exact $case --nocapture --test-threads=1
        $exit = $LASTEXITCODE
        $lines
        if ($exit -ne 0 -or !($lines -match 'test result: ok\. 1 passed; 0 failed; 0 ignored;')) { throw "C08 failed or empty $case" }
    } finally {
        Remove-Item Env:NCK_C08_VERIFIED -ErrorAction SilentlyContinue
        Test-C08Inputs $WithMod
    }
}
Invoke-C08Selection $false
```

Run the following separately only with mod authorization. Missing permission, missing data, a hash difference, failed locality, a zero-match filter, an ignored case or an unexecuted mandatory run blocks acceptance. Report exactly which fixture or gate was unavailable. Never count the DLC-only result as mod coverage.

```powershell
Invoke-C08Selection $true
```

Also run the existing two file-backed catalog cases and the exact installed base catalog test with the same verified base cache. Check each exit status, nonzero count and post-run hashes.

```powershell
cargo test --manifest-path $cli --release --locked --offline --test catalog_e2e
cargo test --manifest-path $cli --release --locked --offline --test catalog_installed -- --ignored --exact installed_fallout4_cli_catalog_select_and_inspect_hc_rules --test-threads=1
```

### Required observations

- Start with Fallout4.esm alone at generation 1 and 1,549,276 forms. Append Coast then NukaWorld, plus SimSettlements last only in the separately authorized run. Check exact plugin names, source identities and revisions at generation 2. Removing Fallout4.esm must return Links / missing base because the compatibility profile requires its fingerprint before master resolution. Moving Coast before its master must fail at Masters with the order mismatch diagnostic.
- Cancel at Keys and separately discard a fully prepared reload. Both refusals and both cancellations retain the published registry generation and reader contents. Swap Coast and NukaWorld on retry. Only commit publishes generation 3. Retained old views remain readable and their handles are invalid in the new registry.
- Compare [recorded GRAS identities](tests/gmst_cli/gras.rs) in each applicable view, including base raw 0023AD22, Coast 0100D821 and NukaWorld 0100B8FE. Match the [independent observed lists](NATIVE-FLST.md) by canonical owner, index, raw LNAM, target namespace, local ID and type. HC_Rules 000876 has nine physical GLOB targets. The authorized kgSIM_AVTester 006349 has 523 AVIF slots including 164 built-in bindings from the observed pre-load inventory. These checks cover selected records and partial FLST references only.
- In isolated scratch, reject stale revision 1:1 before writing. Edit C08_Probe raw 00000800 at revision 1:0 from BF800000 to 422A0000 and Save As to a new directory. Compare every output byte with the independently constructed v131 TES4, HEDR count 2, cursor 801 hex, one GLOB group, EDID and FLTV. The seed stays unchanged. A new CLI process must validate the saved file as clean at 1:0. Another process opens the swapped installed selection with the saved ESP read-only, catalogs and inspects HC_Rules, confirms the probe winner and 42.5 value, and inspects the mod list when present. Only disposable test directories are removed.

## Document reload (C14)

In a `--document-script` use `reload <generation>:<edit_sequence> [discard] [active=<filename>] [cancel=<Phase>] <path>...`. Start with `open`. Use the current generation and edit sequence printed by `status`. Reload checks those coordinates before interpreting the remaining open options or accessing files. It requires the complete desired set in master-first order. Include the active filename again if it should remain active. Reload without `active=` selects no active plugin. Normal open still resolves standalone order.

A dirty document refuses replacement or close unless discard is explicit. Discard never saves and takes effect only on success. File inputs must pass fresh strict source checks. Reload uses the same candidate diagnostics as open and the exact-order C07 gate. Output begins with `cmd=reload status=ok generation=<new> edit_sequence=0` and includes the active name, ordered canonical plugins, form and scope counts, diagnostics and retained bytes. On success restart pagination and select again. Failed and cancelled attempts leave the last published generation, revision, draft, history and selections available. An unhandled error exits 1. See the [API](../../API.md#revision-bound-reload-c14) and [error reference](../../API_ERRORS.md#revision-bound-reload-c14).

For a Windows read-only example run the following script from the verified official cache with `ck-cli.exe --profile full-ck-1.11.246 --document-script <absolute-script-path>`. Keep the script outside the cache.

```text
open Fallout4.esm DLCCoast.esm DLCNukaWorld.esm
select fallout4.esm:876
catalog limit=1
expect_err reload 1:0 cancel=Publish Fallout4.esm DLCNukaWorld.esm DLCCoast.esm
inspect
reload 1:0 Fallout4.esm DLCNukaWorld.esm DLCCoast.esm
expect_err reload 1:0 absent.esp
expect_err inspect
expect_err next
status
close
reader_status
```

Expect Publish cancellation at generation 1 with HC_Rules still inspectable. The next reload publishes generation 2 once. The three subsequent refusals must be StaleRevision, StaleHandle and StaleCursor in order. Status must be clean. Close leaves the reader without a view. The [named regression](tests/register_c14.rs) asserts the exact errors and also exercises the direct API, revision ownership, history, source failures and cancellation.

### Verification

From the repository root run the ordinary target in Debug and Release. Linux includes a strict source refusal control. Only Windows runs the successful CLI file replacement case. Run the existing `document_profiles_and_close`, `document_e2e`, `catalog_e2e`, `register_c06`, `register_c08`, ck-document library and `register_c05`, ck-session `publication` and `register_c07` regressions. A Linux locality failure in an existing positive file test requires a Windows rerun.

```sh
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c14 -- --nocapture --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --release --test register_c14 -- --nocapture --test-threads=1
```

For the mandatory installed Windows x64 Release case reuse the [C08 cache and verification function](#mandatory-windows-release-runs). Set CK_CLI_DATA and NCK_C08_ORIGINAL_DATA to absolute independent cache and original directories. Define the C08 expected table and Test-C08Inputs function above. Compare [all three exact sizes and SHA-256 pairs](../../reports/C13.md#ordered-fixture-manifest) before and after, including on failure, and apply the [full fixture policy](../../TESTING.md#windows-fixture-and-build-footprint). The opt-in variable acknowledges this external verification. The test checks sizes and coherent reads. No mod, BA2, additional ESM copies or extra generations are needed. Use local private TEMP, the default full compatible two-generation 5120 MiB retained budget and sufficient RAM for two sets of pinned snapshots and transient preparation. Run sequentially.

```powershell
$ErrorActionPreference = 'Stop'
Test-C08Inputs $false
try {
    $env:NCK_C14_VERIFIED = 'official'
    $lines = cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test register_c14 -- --ignored --exact installed_official_lifecycle --nocapture --test-threads=1
    $code = $LASTEXITCODE
    $lines
    if ($code -ne 0 -or !($lines -match 'test result: ok\. 1 passed; 0 failed; 0 ignored;')) { throw 'Missing or failed C14 installed run' }
} finally {
    Remove-Item Env:NCK_C14_VERIFIED -ErrorAction SilentlyContinue
    Test-C08Inputs $false
}
```

Require exactly 2,126,076 forms in each order and zero blocked forms and diagnostics in the supported partial projection. Missing base must fail at Links, dependent-first order at Masters. Inspect HC_Rules slot zero before and after successful reorder for the physical Fallout4.esm GLOB 00080D. Missing files, missing authorization, hash mismatch, ignored or zero-match execution do not establish installed support.

### C15: inspect an active file and its masters

In a document script, provide the actual paths to all three files:

```text
open NckC15ZParent.esm NckC15AParent.esm NckC15Active.esp active=NckC15Active.esp
active-masters 1:0
```

The query prints `cmd=active-masters`, followed by the ordered published
`selected` names, the ordinary ESP `active=Some("NckC15Active.esp")`, and
`masters=["NckC15ZParent.esm", "NckC15AParent.esm"]` in declared order. An
open selection with no active file returns `active=None masters=[]`. It does
not search for dependencies, modify the files, or change the document revision.

Windows acceptance on verified local storage (run from the checkout root):
set `NCK_C15_FIXTURES` to the directory containing the same three disposable
files observed in stock CK. Run these separately and check nonzero PASS counts:

```powershell
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test register_c15
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test register_c15 windows_stock_observed_selection_cli -- --exact --ignored
```

The opt-in test compares all bytes of the three files to independent synthetic
fixtures before and after the real CLI run and checks the roles and three GLOB
values. The Windows control test uses its own disposable directory. No game
installation writes are needed; keep the independent before/after hash
manifest of the native inputs. Linux synthetic success does not substitute
for this Windows acceptance.

### C16 own identity planning

`plan-own-form <generation>:<edit-sequence>` prints owner, HEDR cursor,
chosen local, persisted raw FormID and published slot projection. The
CLI drops its reservation on return. Repeated calls without edits return
the same candidate; no source bytes or history are changed. The result is
not record creation or evidence of native allocation equivalence.

Windows gate: `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml
--locked --offline --release --test register_c16`. The real file-backed
CLI case writes only its own disposable fixture directory, compares
unchanged bytes, and checks distinct raw and published prefixes.

### C17 declared-master ESP

Use `init-esp <generation>:<sequence> <workspace> <fresh-directory> <destination.esp> [cancel=Publish] <master.esm>...` in a document script. First open a clean read-only selection without an active file. Supply an ordered subsequence of exact published names that contains all dependencies. Only ordinary nonlocalized regular ESM parents with TES4 flags 1 and supported metadata are eligible. This operation exports one empty ESP and leaves the selection unchanged. Use the [API](../../API.md#c17--a06-initialize-an-ordinary-esp-with-declared-masters) for bounds and the [error reference](../../API_ERRORS.md#c17-declared-master-esp) for recovery.

From a private workspace containing the two exact synthetic C15 parents, run this script with `ck-cli.exe --document-script create.txt` on Windows. The directory named out must be absent.

```text
open NckC15ZParent.esm NckC15AParent.esm
active-masters 1:0
init-esp 1:0 . out NckC17Empty.esp NckC15ZParent.esm NckC15AParent.esm
reader_status
```

Expect `cmd=init-esp status=ok generation=1 edit_sequence=0`, 118 bytes and unchanged reader generation 1. In a fresh CLI process run the following script to verify the actual saved output.

```text
open active=NckC17Empty.esp NckC15ZParent.esm NckC15AParent.esm out/NckC17Empty.esp
active-masters 1:0
plan-own-form 1:0
status
```

Expect parent order Z then A, zero edits and raw and published proposals 02000800. The [regression](tests/register_c17.rs) also reopens the exact bytes alongside an unrelated ESM, where the published projection becomes 03000800 and the raw proposal remains 02000800. No record is allocated.

Run `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c17` in Debug and Release. On Windows run Release sequentially. For a disposable stock CK observation use an absolute new directory under a trusted private workspace outside the game. The following explicit test creates that directory exclusively, runs the real CLI, checks the exact bytes, closes and reopens through a fresh process and retains only the synthetic parents and generated child for the coordinator.

```powershell
$env:NCK_C17_NATIVE_DIR = Join-Path $env:TEMP ("nck-c17-" + [guid]::NewGuid())
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test register_c17 -- --ignored --exact prepare_stock_observation --nocapture --test-threads=1
```

Require one passing preparation test. Verify these independent expected lengths and SHA-256 values before and after observation.

| File | Bytes | SHA-256 |
|---|---:|---|
| NckC15ZParent.esm | 120 | `19d8e15776cbfa351e600efc75267c5c6ab55b7c656ce6686fe5b9b148ad550a` |
| NckC15AParent.esm | 120 | `30176a83eeef3e2b21f75b7a415cb68e24401b68a0817c17eeb989bf7955e6a7` |
| out/NckC17Empty.esp | 118 | `d082e1c6cf276cfc3dcd324832d317a41a3a573232b67a35d8e2354e91395ad5` |

For the separate native read gate use verified stock CK 1.11.246.0 in an isolated installation. Deploy only these three files under their exact basenames without overwriting anything. Select only the generated ESP as Active File, independently record the Parent Masters order, actual loaded active identity, parent Global rows and warnings. Close without saving. Verify all original and disposable files and clean only the temporary deployment. Preparation alone proves no native result or writer equivalence.

### C18 GLOB duplicate and override

In a document script use `duplicate-glob <generation>:<sequence> <owner>:<hex-local> <new-edid> [cancel=Publish]` or `override-glob <generation>:<sequence> <owner>:<hex-local> [cancel=Publish]`. See [supported inputs](../../API.md#c18-glob-duplicate-and-override) and [recovery](../../API_ERRORS.md#c18-glob-duplicate-and-override).

Run each example as a separate `ck-cli.exe --document-script <script>` from a private Windows workspace containing the four original synthetic inputs below. Use fresh output directories. The extra selected ESM separates session slots from file indices.

```text
open active=NckC18Child.esp NckC15ZParent.esm Other.esm NckC15AParent.esm NckC18Child.esp
duplicate-glob 1:0 NckC15AParent.esm:800 NckC18Clone
undo 2:1
redo 3:2
save_as 4:3 . copy
```

```text
open active=NckC18Child.esp NckC15ZParent.esm Other.esm NckC15AParent.esm NckC18Child.esp
override-glob 1:0 NckC15AParent.esm:800
save_as 2:1 . inherited
```

The duplicate has raw 02000800 and projected 03000800. The override has raw 01000800 and projected 02000800. Both preserve FLTV 41B40000 (22.5). The original active header contains opaque bytes 96 5A at offsets 22–23. All three ESP images must retain them.

From the repository root run the [regression](tests/register_c18.rs) in Debug and Release on Linux. Strict file refusal there exercises the negative path only. Run these Windows Release commands on a trusted local volume. The second test requires a new absolute path, verifies both real CLI outputs through fresh processes and retains six disposable files.

```powershell
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test register_c18 -- --nocapture --test-threads=1
$env:NCK_C18_NATIVE_DIR = Join-Path $env:TEMP ("nck-c18-" + [guid]::NewGuid())
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test register_c18 -- --ignored --exact prepare_stock_observation --nocapture --test-threads=1
```

| Relative path | Bytes | Expected SHA-256 |
|---|---:|---|
| NckC15ZParent.esm | 120 | `19d8e15776cbfa351e600efc75267c5c6ab55b7c656ce6686fe5b9b148ad550a` |
| Other.esm | 42 | `c9f80b27ddde1de4c165f0fe8ca5ef667ceb02e257f2e9ef4a27eaef04a91c31` |
| NckC15AParent.esm | 120 | `30176a83eeef3e2b21f75b7a415cb68e24401b68a0817c17eeb989bf7955e6a7` |
| NckC18Child.esp | 118 | `8a5f7a3a027fbeaef6de5579ddd80ab6b788fe9dc667579362e88340e240ec38` |
| duplicate/NckC18Child.esp | 194 | `b8687522842f5eeef5b3d7c91de046a47d338f97da85998325dfaa54bedd7822` |
| override/NckC18Child.esp | 196 | `b33b56cb58f167931312e52a8d7c278d0d87970c909b29460e57b34608f674f2` |

Require one passing preparation test. For separate stock CK 1.11.246.0 read-only observations, use isolated runs with just Z, A and one generated child at a time. Preserve basenames, never overwrite anything and omit Other.esm and the initial ESP. Select the child as active. Record parent order, loaded identity, warnings, Global rows and active contributions. Expect NckC15ZGlobal 11.25 and NckC15AGlobal 22.5 in both cases. Only the duplicate should add NckC18Clone 22.5. Check the override against A's existing identity. Equal values alone cannot prove override identity. Close without saving and compare lengths and hashes before and after. Remove only disposable copies. The synthetic test establishes no native behavior.

### C22 declared GLOB growth

[Use the C18 commands](#c18-glob-duplicate-and-override) in fresh processes with [C22 inputs](../../API.md#c22-declared-glob-growth). The older C18 parent count of one only supports an empty child. Growth requires two including the group. Use a private local Windows workspace supporting hard links. The ordinary test exercises both orders. The optional test leaves a forward sequence for isolated stock CK read-only observation.

```powershell
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --release --test register_c22 -- --nocapture --test-threads=1
$env:NCK_C22_NATIVE_DIR = Join-Path $env:TEMP ("nck-c22-" + [guid]::NewGuid())
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --release --test register_c22 -- --ignored --exact prepare_stock_observation --nocapture --test-threads=1
Get-ChildItem $env:NCK_C22_NATIVE_DIR -File -Recurse | Get-FileHash -Algorithm SHA256
```

Require one passing preparation case. Copy only the three generated ESM files into a fresh workspace for manual CLI reproduction. Run each block separately through `ck-cli.exe --document-script`.

```text
open Z22.esm A22.esm
init-esp 1:0 . seed NckC22.esp Z22.esm A22.esm
```

```text
open active=NckC22.esp Z22.esm Other.esm A22.esm seed/NckC22.esp
duplicate-glob 1:0 Z22.esm:800 Clone22
save_as 2:1 . step0
```

```text
open active=NckC22.esp Z22.esm Other.esm A22.esm step0/NckC22.esp
override-glob 1:0 A22.esm:800
save_as 2:1 . step1
```

```text
open active=NckC22.esp Z22.esm Other.esm A22.esm step1/NckC22.esp
inspect-typed A22.esm:800
duplicate-glob 1:0 Z22.esm:800 Again22
save_as 2:1 . step2
```

Other.esm separates raw and projected IDs. Expect `02000800/03000800`, `01000800/02000800` and `02000801/03000801` in order. The final child has HEDR count four, cursor 000802 and group size 168.

| Forward fixture | Bytes | SHA-256 |
|---|---:|---|
| Z22.esm | 114 | `221b363091c187e93b1d7ea80fec93458abecaf459b02db432ddc0a9704ffb0e` |
| A22.esm | 114 | `e37ef59444736119bcdbfbe4b2cd7dfba53ebd2fd55c25f6da2fb36436963da7` |
| Other.esm | 42 | `c9f80b27ddde1de4c165f0fe8ca5ef667ceb02e257f2e9ef4a27eaef04a91c31` |
| seed/NckC22.esp | 98 | `42e9f735d0ba4210769aa026fbb18d7da6737ff7a2193e94a48e97093ed5f578` |
| step0/NckC22.esp | 170 | `1c2516112c9d74d036ab66a2ced6729a4bf808639a2696c532c83d9589dfa296` |
| step1/NckC22.esp | 218 | `3fd7a2f753e383774a3d9732f1de8633bd1f8d0d1e860ab15236c85cba1637e8` |
| step2/NckC22.esp | 266 | `042805f838498f85a30a7658e16b667c068963b47270a4907090357e5d6aa784` |

For isolated stock CK select only Z22.esm, A22.esm and the step2 child in that order. Check Globals NckC22Z `00000800` 11.25, NckC22A `01000800` 22.5, Clone22 `02000800` 11.25 and Again22 `02000801` 11.25. Child physical order is Clone22, NckC22A override, Again22. Verify hashes before and after. Do not save from CK. These expectations require independent observation.

### C23 GLOB EDID edit

Use `set-glob-edid <generation>:<sequence> <namespace>:<local_hex> <replacement> [cancel=Publish]`. See [scope](../../API.md#c23-glob-edid-edit) and [errors](../../API_ERRORS.md#c23-glob-edid-edit). The result reports the current revision, form, raw and published IDs, effective bits, EDID and changed flag. An exact no-op returns changed=false. Pending rows use GLOB.EDID.

```text
open active=NckC23.esp Z23.esm Other.esm A23.esm NckC23.esp
set-glob-edid 1:0 NckC23.esp:800 Longer23
undo 2:1
redo 3:2
save_as 4:3 . out
```

Run the ordinary register_c23 Windows Release tests first. Prepare fresh isolated stock CK observation inputs from the repository root with

```powershell
$env:NCK_C23_NATIVE_DIR = Join-Path $env:TEMP ("nck-c23-" + [guid]::NewGuid())
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --release --test register_c23 -- --ignored --exact prepare_stock_observation
Get-ChildItem $env:NCK_C23_NATIVE_DIR -File -Recurse | Get-FileHash -Algorithm SHA256
```

Require one preparation pass. Select only Z23.esm, A23.esm and out/NckC23.esp in that order with the child active. Expect NckC23Z 00000800 at 11.25, NckC23A 01000800 override at 22.5, Longer23 02000800 at zero and Again23 02000801 at 11.25. Check that Clone23 is absent. The synthetic CLI includes Other.esm so the child's projected slot there is 03. Record warnings and identities, close without saving and compare hashes again. See [C23 report](../../reports/C23.md) for the actual observed results; rerun the independent observation for future changes.

### C24 atomic GLOB EDID pair

Use `set-glob-edid-pair <generation>:<sequence> <namespace>:<hex> <edid> <namespace>:<hex> <edid> [cancel=Publish]`. Two result lines share one revision and follow request order. See [limits and history](../../API.md#c24-atomic-glob-edid-pair) and [errors](../../API_ERRORS.md#c24-atomic-glob-edid-pair).

```text
open active=NckC24.esp Z24.esm Other.esm A24.esm NckC24.esp
set-glob-edid-pair 1:0 NckC24.esp:800 LongerName24 NckC24.esp:801 B24
undo 2:1
redo 3:2
save_as 4:3 . out
```

On Windows from the repository root run the ordinary Release suite then require exactly one preparation pass in a fresh location.

```powershell
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --release --test register_c24
$env:NCK_C24_NATIVE_DIR = Join-Path $env:TEMP ("nck-c24-" + [guid]::NewGuid())
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --release --test register_c24 -- --ignored --exact prepare_stock_observation
Get-ChildItem $env:NCK_C24_NATIVE_DIR -File -Recurse | Get-FileHash -Algorithm SHA256
```

| Expected file | Bytes | SHA-256 |
|---|---:|---|
| Z24.esm | 114 | e1f270ccc38162268a07a3a5bdd4cb567c791cf02aa42206c2047a8cb07a73a0 |
| Other.esm | 42 | c9f80b27ddde1de4c165f0fe8ca5ef667ceb02e257f2e9ef4a27eaef04a91c31 |
| A24.esm | 114 | 1465d40ce551ce3dea43c32d4d5a0a050df9ebf07d75f19194a6889c4d100ac4 |
| NckC24.esp | 266 | 9dfd3c34e670ac62e2ae62490470f8e1c204f473e24aef2e84e4567e1ed31aea |
| out/NckC24.esp | 267 | 7df880d2b5dfd8f19a66fd2bd3b49a4003f5d82160f262a9be6de257a5634d20 |

Use isolated disposable copies in stock CK. Select only Z24.esm, A24.esm and out/NckC24.esp in order with the child active. Expect NckC24Z 00000800 at 11.25, NckC24A 01000800 override at 22.5, LongerName24 02000800 at zero (bits 80000000 in bytes), B24 02000801 at 11.25, no Clone24 or Again24. CLI includes Other.esm so projected own slot is 03. HEDR count 4 and next 00000802. Record actual warnings and identities, close without saving, recheck hashes and original identities. See [C24 report](../../reports/C24.md) for actual native observations; repeat for future changes.

## C25 · Existing FLST reference remap

In `--document-script`, use `remap <generation>:<sequence> <owner>:<local_hex> <zero_based_index> <target_owner>:<local_hex>`. Both forms must be current. A unique physical target may be absent from the original slots. The source must be an active ordinary ESP's own top-level FLST v131 with only ordinary LNAM slots. The command preserves repeated memberships. See [API](../../API.md) and [errors](../../API_ERRORS.md).

Run from the repository root and repeat with `--release`.

```sh
cargo test --offline --locked --manifest-path rust-loader/ck-cli/Cargo.toml --test register_c15 --test register_c24 --test register_c25
cargo test --offline --locked --manifest-path rust-loader/ck-document/Cargo.toml --lib remap_revision_overflow
```

[register_c25](tests/register_c25.rs) compares all 248 bytes, including declared Z25.esm then A25.esm, record IDs and unrelated GLOB. Linux strictly refuses file-backed opening on unknown storage. Memory-backed document tests and CLI refusals are separate. The positive file-backed Windows gate runs the following sequence and opens the result in a fresh process with X25.esm first.

```text
open active=NckC25.esp Z25.esm X25.esm A25.esm NckC25.esp
remap 1:0 NckC25.esp:801 1 A25.esm:800
remap 1:1 NckC25.esp:801 2 NckC25.esp:800
slots NckC25.esp:801
save_as 1:2 . out
```

For the native gate set `NCK_C25_NATIVE_DIR` to a new absolute local Windows directory under a trusted existing parent. Run `cargo test --release --offline --locked --manifest-path rust-loader/ck-cli/Cargo.toml --test register_c25 prepare_stock_observation -- --ignored --exact --nocapture`. Verify SHA-256 before and after observation.

| File | Bytes | SHA-256 |
|---|---:|---|
| Z25.esm | 114 | 054f99097579b416cd680f84486e4dc0ff9f4ac91f3b94fc8a759e31bd6c56d7 |
| A25.esm | 114 | 6f10f40e24741b4ea9c814c3db9b532f79119286eec9c22af763138ee543fd62 |
| X25.esm | 114 | 92a689c990e7c15698ce0cec930305fbe4d76dbab1562a92998440a6809e8cea |
| NckC25.esp | 248 | ac5d8899fbb103d5d86fede959f958cd585ec7586a0ac70742a853b7b8963347 |
| out/NckC25.esp | 248 | 08c6eb81b57406368b6009724514acef2e8d0ee167c8aec353557979b12a643f |

In isolated stock CK 1.11.246.0 use only disposable copies of Z25.esm, A25.esm and out/NckC25.esp in that order, child active. Never overwrite existing files. Find the unnamed FormList by FormID 02000801. Its body has no EDID. Expect three ordered GLOB members NckC25Z 00000800, NckC25A 01000800 and NckC25C 02000800. X25.esm is only a load-plan control. Record actual load indices, identities, warnings and any visibility limitations. Close without saving and recheck original identities and hashes. See [C25 report](../../reports/C25.md) for actual stock CK observations and installed E2E; repeat for future changes.

### C26 bounded Save As and fresh reopen

In a document script, use `save_as <gen>:<seq> <workspace> <directory> [cancel=Publish]`. The literal optional token cancels a valid staged save before verifier reload and publication; bounded byte/identity checks still guard cleanup. Retry the same revision with no token. Other phases and extra arguments are invalid. Use a trusted private workspace and an unused leaf. On `save_as_reopen`, even `cancel=Publish` targets **reopen**. ReopenFailedAfterSave leaves the verified copy and the old draft intact. See [errors](../../API_ERRORS.md#c26-bounded-save-as).

Run from repository root on strict local Windows storage in Release. Use a new absolute path under an existing trusted directory for preparation. The regular target includes `file::windows_fresh_process`, `file::windows_clean_generation`, `file::windows_source_substitution` (identical replacement and same-length in-place changes with restored timestamp for every input) and `file::windows_clean_copy_uses_pin`. Require nonzero execution and no failures. Preparation must run exactly one test. Linux checks memory-backed success and explicit strict file refusal separately.

```powershell
cargo test --release --offline --locked --manifest-path rust-loader/ck-cli/Cargo.toml --test register_c26 -- --test-threads=1 --nocapture
$env:NCK_C26_NATIVE_DIR = Join-Path $env:TEMP ("NckC26-" + [guid]::NewGuid())
cargo test --release --offline --locked --manifest-path rust-loader/ck-cli/Cargo.toml --test register_c26 -- --ignored --exact file::prepare_stock_observation --nocapture
Get-ChildItem $env:NCK_C26_NATIVE_DIR -File -Recurse | Get-FileHash -Algorithm SHA256
```

[The two scripts](tests/register_c26/file.rs) run separate `ck-cli --document-script commands.txt` processes. The first loads Z/X/A/child, remaps slot 1 to A, batches five scalar edits, edits again and undoes, tests both cancellation boundaries, saves and reopens to 2:0, then edits and saves again. The second loads X/Z/A/out-child and checks slots, canonical owners and clean scalars before another edit. Physical master order stays Z/A. Expected bytes come from the [independent test encoder](tests/register_c26.rs). To emit only expected images, set `NCK_C26_ORACLE_DIR` to another new absolute directory and substitute `file::emit_expected_images` for the preparation test. Use the actual CLI output for native observation.

| File | Bytes | Expected SHA-256 |
| --- | ---: | --- |
| Z26.esm | 114 | 6d32ce1b92fcce02a3ae6d54cc7f0ade03f2adbc6300bce9f0da79e3d930bc4f |
| X26.esm | 114 | 9d3bba2a8007cdef193f8d1f3f96a953648d7f0f3f4ee634e2e30823649647c4 |
| A26.esm | 114 | c727e4151361d5293f32ef78ab163ee123572b35f36723a566f0e91028ae96c0 |
| NckC26.esp | 670 | 9bcc24f9804566ac04e906133318184e750389a28dd4c80b48014857b6e3a980 |
| out, kept, reopened / NckC26.esp | 670 | 287db2c07cecdedab65ba3855a49d734e7947815422363759cc46fd15a5196eb |
| next, fresh / NckC26.esp | 670 | 16f7c4269eb55565cf495f3058a7662f3395fbbe2cc5b80ad292a27140b35c40 |

In isolated stock Creation Kit 1.11.246.0 load disposable copies of Z26.esm, A26.esm and **out/NckC26.esp** in that order, child active. Leave X26.esm out. Never overwrite existing files. Inspect the unnamed FormList 02000801 for ordered GLOB members NckC26Z 00000800, NckC26A 01000800 and NckC26Value 02000800. Check NckC26Value for 12.5 (41480000) where safely visible. Record actual indices, warnings and any unavailable observation. Close without saving. Verify file identities and hashes before and after, including installed inputs. No wider native equivalence is implied.

Accepted Windows Release verification: 81 distinct installed E2E PASS, three exact repeat invocations PASS. The read-only original CK observed the expected ordered members and own GLOB 12.500000; all fifteen fingerprints unchanged. See [C26 report](../../reports/C26.md). With CK_CLI_DATA pointing at the verified local fixture copies, include these read-only checks alongside applicable installed coverage and the existing strict CLI controls (document_e2e, redo_e2e and gmst_cli).

```powershell
cargo test --release --offline --locked --manifest-path rust-loader/ck-document/Cargo.toml --lib -- --ignored --exact glob_tests::glob_installed
cargo test --release --offline --locked --manifest-path rust-loader/ck-cli/Cargo.toml --test incoming_installed -- --ignored --exact installed_outgoing_cli_hc_rules_and_mixed_origins
cargo test --release --offline --locked --manifest-path rust-loader/ck-cli/Cargo.toml --test catalog_installed -- --ignored --exact installed_fallout4_cli_catalog_select_and_inspect_hc_rules
```

## C28 document script

After opening a selection, use `diagnose 1:0 Mod.esp:801` to inspect loaded scope and current coverage. Use `validate 1:0 Mod.esp:801` to require a checked FLST v131 LNAM projection. Replace coordinates and owner/local ID with the actual revision and key. Only `current=checked_lnam` indicates this check completed. Script completion alone establishes no validation. See [bounds](../../API.md#c28-selected-projection-diagnostics) and [errors](../../API_ERRORS.md#c28-projection-refusals).

### C29 catalog search

`catalog ns=A.esm winner=Patch.esp type=GLOB edid=Twin mode=exact limit=1` filters canonical owner keys by active physical winner. Use `next` while `has_more=true`, including empty pages. Select by owner and local ID. Explicit `contains`, `prefix` and `exact` modes enable bounded typed evidence from current GLOB and KYWD v131 winners. Omitted mode keeps registry-only substring behavior. See [API and coverage](../../API.md#c29-catalog-search) and [recovery](../../API_ERRORS.md#c29-catalog-search).

### C30 bounded EDID edit

Use `set-edid <gen>:<seq> <owner>:<hex> <edid> [cancel=Publish]` for one current KYWD or GLOB. Output includes type, form, raw and published IDs, name and changed flag. Legacy set-glob-edid remains GLOB-only. See [layouts and limits](../../API.md#c30-bounded-edid-edit) and [refusals](../../API_ERRORS.md#c30-bounded-edid-edit). Example for the synthetic register_c30 input in a disposable Windows directory:

```text
open active=NckC30.esp NckC30.esp
set-edid 1:0 NckC30.esp:801 NckNewKeyword
changes-all 2:1 scope=kywd
save_as_reopen 2:1 . out
catalog type=KYWD edid=NckNewKeyword mode=exact
```

### C31 typed scalar values

Use `scalar <gen>:<seq> <ns>:<hex> FLTV|DATA|CNAM|TNAM` to read effective typed values alongside eight-digit hexadecimal raw bits, or `set-scalar <gen>:<seq> <ns>:<hex> FLTV|DATA|CNAM|TNAM f32|i32|u32|rgb <value>` to edit proven writable v131 GLOB FLTV, numeric GMST DATA (`f`/`i`/`u` by proven EDID kind), KYWD CNAM RGB (preserving the effective fourth byte) and numeric KYWD TNAM. Nonfinite floats read as `value=unavailable reason=nonfinite` and are refused on typed write. Legacy raw commands (`glob-fltv`/`set-glob-fltv`, `gmst-data`/`set-gmst-data`, `kywd-cnam`/`set-kywd-cnam`, `kywd-tnam`/`set-kywd-tnam`) and `batch-set-scalars` retain their contracts. See [API](../../API.md#c31-typed-scalar-values) and [refusals](../../API_ERRORS.md#c31-typed-scalar-values).

```text
open active=C31.esp C31.esp
scalar 1:0 C31.esp:802 DATA
set-scalar 1:0 C31.esp:800 FLTV f32 -0
set-scalar 1:1 C31.esp:801 DATA f32 0.100000001
set-scalar 1:2 C31.esp:802 DATA i32 -2147483648
set-scalar 1:3 C31.esp:803 DATA u32 4294967295
set-scalar 1:4 C31.esp:804 CNAM rgb 0,128,255
set-scalar 1:5 C31.esp:804 TNAM u32 4294967295
undo 1:6 6
redo 1:7 6
save_as 1:8 . saved
```

Run focused verification from repository root (repeat with `--release`):

```sh
cargo test --manifest-path rust-loader/ck-document/Cargo.toml --locked --offline --lib typed_scalar_tests
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c31
```

File-backed `register_c31` cases run on strict local Windows storage and are ignored on non-Windows hosts; isolated stock Creation Kit and Fallout 4 GLOB readback remain separate Windows observation gates on disposable copies without modifying original game files.

### C32 bounded FLST creation and ordered LNAM edits

Use `create-flst <gen>:<seq> <target_ns>:<local_hex>... [cancel=Publish]`, `insert-flst-slot <gen>:<seq> <flst_ns>:<local_hex> <index> <target_ns>:<local_hex> [cancel=Publish]`, `remove-flst-slot <gen>:<seq> <flst_ns>:<local_hex> <index> [cancel=Publish]`, and `set-flst-slot <gen>:<seq> <flst_ns>:<local_hex> <index> <target_ns>:<local_hex> [cancel=Publish]` in `--document-script`. Targets are resolved by canonical owner and local FormID and encoded using the active ESP's declared `MAST` ordinal or own slot. Empty lists, duplicate targets, self-references, `EDID`/extra fields, non-v131 or flagged/compressed FLSTs, and compact/light or undeclared targets are refused. Pending structural FLST edits appear in `changes-all scope=flst` as `FLST.CREATE` or `FLST.EDIT` and report under `changed_slots` on `save_as` / `save_as_reopen`. See [API](../../API.md#c32-bounded-flst-creation-and-ordered-lnam-edits) and [errors](../../API_ERRORS.md#c32-bounded-flst-creation-and-ordered-lnam-edits).

```text
open active=NckC32.esp Z32.esm X32.esm A32.esm NckC32.esp
create-flst 1:0 Z32.esm:800 A32.esm:800
validate 2:1 NckC32.esp:802
undo 2:1
redo 3:2
changes-all 4:3 scope=flst
save_as 4:3 . step1
```

Run focused verification from repository root (repeat with `--release`):

```sh
cargo test --manifest-path rust-loader/ck-document/Cargo.toml --locked --offline --lib register_c32
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c32 --test register_c25 --test register_c28
```

For isolated Windows stock CK 1.11.246.0 read-only verification, set `NCK_C32_NATIVE_DIR` to a new absolute local Windows directory under a trusted existing parent and run `cargo test --release --offline --locked --manifest-path rust-loader/ck-cli/Cargo.toml --test register_c32 prepare_stock_observation -- --ignored --exact --nocapture`. Load only disposable copies of `Z32.esm`, `A32.esm` and `final/NckC32.esp` in that order with `NckC32.esp` active (leave `X32.esm` out), inspect unnamed FormList `02000802` for ordered members `NckC32Z` (`00000800`), `NckC32A` (`01000800`), `NckC32C` (`02000800`), close without saving, and verify before/after SHA-256 hashes.

### C33 bounded MISC v131 EDID edit

Use `set-edid <gen>:<seq> <owner>:<hex> <edid> [cancel=Publish]` in `--document-script` on one active-owned uncompressed zero-flags `MISC` v131 record in a clean masterless ordinary ESP matching the affirmatively observed native layout (`EDID`, `OBND(12)`, non-empty single-NUL opaque `FULL`, opaque `DATA(8)`). Output reports `type=MISC`, `raw`, `published`, `edid`, and `changed`. Pending structural MISC EDID edits appear in `changes-all scope=misc` (and `scope=all`) as `kind=MISC.EDID` and report `changed_miscs=1` on `save_as` / `save_as_reopen`. Legacy `set-glob-edid` remains GLOB-only; `STAT`, numeric value/weight edits (A20), creation, and unobserved layouts are refused. See [API](../../API.md#c33-bounded-misc-v131-edid-edit) and [errors](../../API_ERRORS.md#c33-bounded-misc-v131-edid-edit).

```text
open active=NckC33Native.esp NckC33Native.esp
set-edid 1:0 NckC33Native.esp:800 NckC33RenamedLonger
undo 2:1
redo 3:2
changes-all 4:3 scope=misc
save_as_reopen 4:3 . longer
inspect-typed NckC33Native.esp:800
```

Run focused verification from repository root (repeat with `--release`):

```sh
cargo test --manifest-path rust-loader/ck-fields/Cargo.toml --locked --offline --lib misc_tests
cargo test --manifest-path rust-loader/ck-fields/Cargo.toml --locked --offline --test register_c20
cargo test --manifest-path rust-loader/ck-document/Cargo.toml --locked --offline --lib register_c33
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c33 --test register_c30 --test register_c23
```

For isolated Windows stock CK 1.11.246.0 read-only verification, set `NCK_C33_NATIVE_DIR` to a new absolute local Windows directory under a trusted existing parent (and optionally `NCK_C33_SOURCE_ESP` to the read-only 185-byte stock CK source `NckC33Native.esp` to verify it untouched) and run:

```powershell
$env:NCK_C33_NATIVE_DIR = Join-Path $env:TEMP ("nck-c33-" + [guid]::NewGuid())
cargo test --release --offline --locked --manifest-path rust-loader/ck-cli/Cargo.toml --test register_c33 prepare_stock_observation -- --ignored --exact --nocapture
Get-ChildItem $env:NCK_C33_NATIVE_DIR -File -Recurse | Get-FileHash -Algorithm SHA256
```

| Relative path | Bytes | Expected SHA-256 |
|---|---:|---|
| `NckC33Native.esp` (observed CK source) | 185 | `5c548efac280c8e074546a8a4d12c9e0c314008adde67997cba8c46d5a5b1595` |
| `longer/NckC33Native.esp` (`NckC33RenamedLonger`) | 190 | `2789d6e3f9b4e82914f1a10ac8ef2d1ac9971b38f772c1d240efe25257a701f3` |
| `shorter/NckC33Native.esp` (`NckC33Short`) | 182 | `6df2fd5a6cf958abe35375dccafb057975b24ba7c3652a193ee5804f48edd933` |

Load disposable copies of `longer/NckC33Native.esp` and `shorter/NckC33Native.esp` separately in isolated stock CK 1.11.246.0 as sole active file without masters, confirm FormID `00000800`, changed EDID, unchanged Name `NCK Control`, value `17`, weight `1.2500`, close without saving, and verify all before/after hashes.
