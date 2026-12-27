# Stock Creation Kit FormList observations · 2026-12-27

On branch `feat/rust-loader-cli` at `6256eed9c1a83d746f357f0bcda0b2b8500b1822`, CK 1.11.246.0 displayed all 532 members. [Observation test](tests/native.rs) `385bc357dd8f2b3002751f5efece8abc7b5d6c8a`. No production Rust change. Standalone validation still blocks publication.

## What the editor displayed

The [ordered table](tests/ck-1.11.246.tsv) contains list name, zero-based slot, Type, NumericID, EditorID and the pre-load Actor Value name if present. Its SHA-256 with LF endings is `23EB0FBCE557B7FBBF009E9B16BACF8F0D48DD514A31BFAA9DCD386F02CB1060`. It was generated from the editor's own lists and checked against physical records independently of [the previous FO4Edit observation](FLST-EVIDENCE.md).

| Verified session | Actor Value | HARDCODED | Global | FormList | HC_Rules | kgSIM_AVTester |
|---|---:|---:|---:|---:|---|---|
| Empty, before File > Data | 204 | 204 | 7 | 2 | absent | absent |
| Fallout4.esm alone | 523 | 208 | 1347 | 586 | 00000876, 9 GLOB | absent |
| Fallout4.esm, DLCCoast.esm, DLCNukaWorld.esm, SimSettlements.esm | 631 | 208 | 2134 | 1243 | 00000876, 9 GLOB | 03006349, 523 AVIF |

Counts are Object Window rows with the header excluded. These are different from standalone loader counters. `DataFiles.txt` confirmed both selections. Extra attempts loaded the base with SimSettlements and the base with both DLC. Those attempts were excluded from the two requested selections. The former also showed the same nine globals. The final four checkmarks were independently read back in `ticks8.png`.

### HC_Rules

The base has no MAST. Record 1514811 at byte 324660886, FLST v131, carries the following physical references. Both runs displayed identical types, names, order and numeric IDs. Each target exists as a physical Fallout4.esm GLOB and appears in both loaded Global catalogs. None appeared in the empty Global catalog.

| Slot | Raw LNAM | CK NumericID | CK Type | CK EditorID |
|---:|---|---|---|---|
| 0 | 0100080D | 0000080D | GLOB | HC_Rule_NoFastTravel |
| 1 | 01000810 | 00000810 | GLOB | HC_Rule_AdrenalineOn |
| 2 | 01000812 | 00000812 | GLOB | HC_Rule_SleepEffects |
| 3 | 01000846 | 00000846 | GLOB | HC_Rule_NoLimbConditionHeal |
| 4 | 01000848 | 00000848 | GLOB | HC_Rule_DamageWhenEncumbered |
| 5 | 0100084C | 0000084C | GLOB | HC_Rule_ScaleDamage |
| 6 | 01000854 | 00000854 | GLOB | HC_Rule_SustenanceEffects |
| 7 | 0100088A | 0000088A | GLOB | HC_Rule_DiseaseEffects |
| 8 | 010008B1 | 000008B1 | GLOB | HC_Rule_CompanionNoHeal |

Far Harbor occupies load slot 01 in the full run. All nine targets remain in 00. This establishes the bound result for this record. The UI cannot determine where the file index was translated, whether a special repair ran, or how the editor treats arbitrary out-of-range indices.

### kgSIM_AVTester

SimSettlements.esm 4.2.9b, record 40767 at byte 24755663, FLST v131, file ID 01006349, one master Fallout4.esm. The 3-in-1 product label remains unconfirmed. Every one of 523 distinct LNAM values matched the CK numeric ID in its original slot. Every Type was AVIF. The base-only Actor Value catalog already contained every target, with the same names as in the full list.

| Before loading plugins | Physical AVIF in base | Count | Meaning |
|---|---|---:|---|
| Yes | No | 164 | Existing CK Actor Values with no corresponding record in any of the four files. Includes 00000310 AbsorbChance. |
| Yes | Yes | 40 | Existing values with a base record, including 000002D5 ActionPoints. One identity per ID. |
| No | Yes | 319 | Physical values first seen after selecting the base. |

All 204 pre-load values retained their IDs and EditorIDs. The four additional HARDCODED rows after loading the base were 0018C355 Freeze, 001AEE94 REFactionShared_IsAttacker, 0024A03A WorkshopCanBePoweredAV and 0024A013 WorkshopMustBeSnappedAV. The loaded flag alone cannot identify the bootstrap set. One case difference was observed among physical targets, 0012A935 `overheating` on disk and `Overheating` in CK. The test checks both spellings explicitly. These observations establish existence before ESM selection, without attributing an internal constructor or a virtual file to CK.

## Collection and replay

- Stock CreationKit.exe SHA-256 `88ABBB8DD6CB9E3F81DF62E25B7878463CCF22B2D56A656D92074DDA20127E1A`. Original and copied executable and all four [documented ESM hashes](README.md) matched before and after the experiment.
- Used independent read-only ESM copies under `target/ck-native/run/Data`. Copied the stock executable, dependency DLLs, supporting files, CDX, LSData, geometry, startup/interface/shaders, animations, materials, meshes, misc and both DLC Main archives. No installed winhttp.dll, CKPE, custom hooks or active plugin. Copied CreationKit.ini with bUseMyGamesDirectory=0, bUseVersionControl=0 and bAllowMultipleMasterLoads=1 added in General. Test INI SHA-256 `293607F589A3DF56E064D9F4FFB2D53A8640F15943B7D3FF4B931A0D8A7C8109`. Fresh preferences and fresh process per load. Only the base ESM was available in the base control.
- Start the isolated CK in its own directory. In Object Window read Actor Value and Global before selecting any ESM. For each run select the required masters through File > Data, verify the actual DataFiles.txt order, then read unfiltered Actor Value, Global and FormList. Filter FormList by each EditorID and open the matching row. Read its member list, then Cancel. Exit without saving. The experiment used PID, executable path and start-time guards, editor-local control messages and standard Windows accessibility. No process memory inspection or system-wide input.
- Read SysListView32 in Object Window (control 1041) or FormList (2445) via MSAA. [Read-CkList.ps1](Read-CkList.ps1) extracts the same columns. Pass the current handles from a trusted window inspector. Use a new Windows PowerShell process per read, saving UTF-8 in the capture directory. Use `empty-av.txt`, `empty-global.txt`, then `base-` and `four-` with suffixes `av.txt`, `global.txt`, `flst.txt`, `hc.txt`, plus `four-kg.txt`. The reader is bounded at 3500 rows. The comparison expects a single non-data row per list and checks member indices. No hand-entered links.
- Native warnings were present. Startup reported missing textures in the reduced archive set. During load the base and four-file EditorWarnings logs had 1576 and 7990 lines respectively, including existing editor-ID conflicts and asset warnings. Neither log mentioned the two list names or loaded IDs. Log line counts do not measure broken links. This test covers the displayed lists only. No Save, script execution test, rendering verification or CK speed measurement.

From `rust-loader` in PowerShell, using the original verified Data path in `$data`. Supply `$editorProcess` and `$listHandle` only for optional live inspection. Use the saved captures for offline replay.

```powershell
$obs = "$PWD\target\ck-native"
if ($editorProcess -and $listHandle) {
    powershell.exe -NoProfile -File ck-cli\Read-CkList.ps1 $editorProcess $listHandle
}
python -B ck-cli/compare_native.py $obs
Get-FileHash "$obs\native.tsv"
$env:CARGO_TARGET_DIR="$PWD\target"
$env:CARGO_PROFILE_DEV_OPT_LEVEL='1'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
$env:CK_NATIVE_DATA=$data
$m='ck-cli/Cargo.toml'
cargo check --offline --locked -j 2 --manifest-path $m --tests
cargo test --offline --locked -j 2 --manifest-path $m
cargo test --offline --locked -j 2 --manifest-path $m --test native -- --ignored --nocapture
$env:CK_CLI_DATA=$data
$env:CK_CLI_SIM_COPY="$PWD\target\samples\SimSettlements.esm"
cargo test --offline --locked -j 2 --manifest-path $m --test installed -- --ignored --nocapture
```

Python regenerated the exact table. Offline check and three ordinary tests passed. Separate installed-data checks passed for native vs ESM, FO4Edit vs ESM and the strict refusal at the actual CLI entry point. The earlier FO4Edit test was rerun before removal of its duplicate inputs. Recreate those copies per the prior report to run it again. For the strict CLI check the built test executable was run directly after a process check for active compilers, CK and other loader runs.

The CLI itself exited **1**. At 30606 ms Validate reported 2169344 forms, 929 partial FLST, 2167900 native-only, 513 inactive and two blocked lists. There were 9 MasterIndexOutOfRange and 164 AbsentFromRegistry diagnostics. Return took 32302 ms including teardown. No publication. No comparison with CK load time.

Local raw captures and logs remain under `target/ck-native` (6419438 bytes at cleanup). Both primary HC tables have SHA-256 `66B7D511FFA8E221B72CE4B62A825F384F8C6AFE83BD8019C5B60E35AC86E11B`. The four-file kgSIM table has `ADEEEF408F35746206A2E80DEF46AB0E42ED7855C804B0A3CC44899604185D23`. All own CK processes exited with code 0. Removed 44 verified native test copies (7587716660 bytes) and five duplicate FO4Edit lab inputs (531577679 bytes), totaling 8119294339 bytes. Preserved the previous exports and the reusable CLI samples. Shared Codex remaining at 14:55 +05 was 23% over five hours and 72% over one week.

## Proposed Rust boundary

1. Add a versioned, explicit CK bootstrap provider before linking. Use an exact inventory of 204 typed identities for this build. Keep a typed built-in target separate from a physical VersionHandle. Join the 40 matching physical AVIF by key and type without adding fictitious versions. Reject conflicting types and absent IDs outside that inventory. Exclude built-in-only identities from physical Save.
2. Keep the general master resolver strict. If compatibility with this exact base is required, apply a separately enabled rule scoped to the verified source identity, empty MAST, owner, v131, LNAM field and complete ordered nine-value sequence. Require all nine physical GLOB targets. Preserve raw values for round trips. Treat any changed source, slot, target type or missing target as a validation failure under this rule. No generic prefix stripping.
3. Before enabling publication, replay base and four-file bindings, test an unrelated invalid prefix, an unknown low ID, type mismatch, changed sequence and duplicate bootstrap collisions. Verify a byte-identical no-op isolated save and failure atomicity. The table in tests is observation evidence only. Production loading still requires implementation and independent validation of these contracts.
