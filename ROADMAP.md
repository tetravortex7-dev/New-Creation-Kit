# NCK contributor roadmap

New Creation Kit is an independent Rust reimplementation of the Fallout 4 Creation Kit workflow. The goal is a responsive editor, parallel processing where measurements justify it, lower memory use, and a shared command/API layer for both a Rust GUI and Model Context Protocol (MCP) clients. The GUI, its visual design, a complete editing workflow and MCP are planned, not implemented. No finalized UI design exists.

The detailed evidence and all 213 observed menu positions are in [the functional map](reverse.md). The original editor's Object Window has 126 observed tree nodes; this is not a count of record signatures. Our 101 numbered engineering stages are individual implementation or evidence slices, not complete functional blocks. The [development task queue](tasks/TASKS.md) provides Ready, In progress and Done statuses for individual contributions.

## Development priorities

**Remaining delivery:** 20 unaccepted alpha slices are grouped into [six execution clusters](tasks/ALPHA-ROADMAP.md#remaining-execution-clusters-approved-2-january-2027); one coherent implementation/review/E2E per cluster, with each original acceptance oracle retained.

**First public alpha (approved):** [40-slice Windows-first alpha plan](tasks/ALPHA-ROADMAP.md), targeting approximately stage 117 after stage 77. Verify a bounded real authoring workflow, June, shared MCP and GUI before release; unsupported behaviors remain unavailable. Full Fallout 4 parity stays a separate roadmap, not an alpha claim.

After stage 65, prioritize a minimal Windows CLI that can create, edit and verify a small Fallout 4 mod.

1. Create an ESP with a TES4 header, manage masters and allocate FormIDs. Support creating, duplicating and overriding records for explicitly supported structures.
2. Serialize variable-length changes safely while preserving opaque data and references. Apply edits through validated transactions with undo and redo.
3. Save, reopen and verify a real small mod on Windows, checking the intended edits and unchanged data.

Then expand backend feature parity incrementally. Expose the shared commands through MCP first and build the GUI after MCP.

## Latest accepted stage

Stage 101 ([Issue #69](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/69), source `429b0cd`): [C34](tasks/core.md#c34). Independent Astra 6.3 Medium Work GO on `429b0cd`: Linux Debug/Release each 47 PASS including four expected strict locality refusals, 0 FAIL, 16 deferred per profile; independent full-image Save As and fresh-process memory reopen matched. Windows Release 54 focused CLI + 3 document + 1 native-source memory + 1 physical native preparation = 59 PASS, 0 FAIL; all 751 extracted source hashes unchanged. Native CK 1.11.246.0 (installed CKPE 0.6 build 783 visible) read the disposable ESP without an active file: EDID NckC33Original, name NCK Control, value 42, weight 1.2500. Fallout 4 1.11.240.0 resolved MISC 07000800, added one item and displayed NCK Control in Pip-Boy Misc with price 42 and rounded weight 1.2. Both applications closed without saving the test ESP or original game saves; 16 profile file hashes and all 12 original save hashes/sizes verified, one save timestamp alone changed during the reported Steam account switch. Test ESP and empty isolated save directory removed. No full regression; next planned checkpoint NCK-105. [Report](reports/C34.md). Alpha 20/40 (50%) on verified publication.

Stage 100 ([Issue #68](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/68), source `5befce6`): [C33](tasks/core.md#c33). Independent Astra 6.3 Medium Work GO on `5befce6`: Linux Debug/Release each 386 PASS, 28 exact expected strict locality refusals, 28 ignored; all changed Rust files at most 785 lines. Windows Release 148 targeted PASS, 0 FAIL, plus separate native preparation 1 PASS; all 748 extracted source hashes unchanged. Independent full-file longer 190-byte and shorter 182-byte oracles matched. Isolated stock CK 1.11.246.0 opened both ESPs read-only and displayed NckC33RenamedLonger and NckC33Short respectively, each FormID 00000800, name NCK Control, value 17, weight 1.25. CK closed without save; both edited artifacts and three existing stand plugin hashes and lengths unchanged. No full regression or game-runtime claim; next planned full checkpoint NCK-105. [Report](reports/C33.md). Alpha 19/40 (47.5%) on verified publication.

Stage 99 ([Issue #67](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/67), source `4b76715`): [C32](tasks/core.md#c32). Independent Astra 6.3 Medium Work GO on `4b76715`: focused Linux Debug/Release each 368 PASS, 12 known strict locality refusals, 47 ignored; six independent probes PASS; 21 changed Rust files at most 785 lines, 1,781 nonblank test lines, 16 tests and 189 assertions preserved across mechanical split. Windows Release 299 targeted PASS, 0 FAIL; native preparation executed separately 1/1 PASS, 743 extracted source hashes unchanged. Original isolated stock CK read NckC32.esp (320 bytes) with parent masters Z32 then A32 and exact unnamed FLST 02000802, index 0 NckC32Z 00000800, index 1 NckC32A 01000800, index 2 NckC32C 02000800. Closed without save; all six preexisting/deployed plugin hashes and lengths unchanged; removed 548 bytes of disposable deployed files. No native game-runtime claim or full regression; next planned NCK-105. [Report](reports/C32.md). Alpha 18/40 (45%) on verified publication; A19 next.

Stage 98 ([Issue #66](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/66), source `80f6820`): [C31](tasks/core.md#c31). Independent Astra 6.3 Medium Work GO on `80f6820`: focused Linux Debug/Release each 42 PASS, 12 known strict locality refusals, 10 ignored; Windows Debug 51 PASS, 0 FAIL, 8 ignored, plus Windows Release CLI build and independently generated 386-byte mixed ESP oracle. Fresh process read six typed values exactly, undo/redo and source preservation verified. Original isolated CK read GLOB -13.25 and KYWD RGB 0/128/255 with Component Tech Level; GMST native dialog stalled and no native GMST recognition is claimed. Actual isolated stock Fallout 4 read-only `GetGlobalValue NckC31Probe` returned -13.25, exact case required; all 7 profile files restored, 9 ESM SHA matched and 10 original save identities unchanged. No full regression; next planned NCK-105. [Report](reports/C31.md). Alpha 17/40 on verified publication; A18 next.

Stage 97 ([Issue #65](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/65), source `bac68ff3`): [C30](tasks/core.md#c30). Independent Astra 6.2 High Sub GO on `bac68ff3`: Linux 127 distinct PASS including two independent byte-oracle probes, 52 exact prior strict locality refusals (25 relevant; 27 broader GMST CLI), 54 ignored in each Debug/Release; all 52 same name, panic site and reason on exact base, 4 fmt/8 check. Windows Release 132 PASS, 0 FAIL, 12 opt-in ignored, including C30 10/10 and all 25 relevant strict Linux cases; 27 broader unrelated GMST CLI cases were not repeated on Windows. Two separate actual CLI processes verified 216-to-223-byte exact independently generated ESP, preserved neighboring forms and raw CNAM/TNAM. Original isolated CK 1.11.246.0 read Before 00000800, NckNewKeyword 00000801, After 00000802, RGB 129/153/170 and Component Tech Level. Closed without save; all six stock/prepared/deployed identities and 727 extracted source hashes unchanged. No full regression; next planned NCK-105. [Report](reports/C30.md). Alpha 16/40 on verified publication; A17 next.

Stage 96 ([Issue #64](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/64), source `65a93c83`): [C29](tasks/core.md#c29). Independent Astra 6.2 High Sub GO on `65a93c83`: Linux 59 PASS (including separate synthetic measurement) plus 2 independent PASS, 6 exact prior strict locality refusals, 30 raw ignored each Debug/Release (measurement opt-in subsequently run); 2 fmt/4 check. Windows Release all 50 targeted Cargo tests, including 21 installed catalog selectors, plus 2 independent actual CLI E2E passed; first GMST attempt NotFound due missing two BA2 cache files, exact repeat using verified installed originals read-only PASS. All six former Linux file cases passed. Real installed exact GLOB/prefix KYWD, FLST name unavailable and one skip, independent physical file oracle. Multi-master same local ID distinct owners and winning ESP, unchanged sources. All 725 source files, 8 cached ESM and 7 original ESM/2 BA2 identities unchanged; no BA2 copied. [Report](reports/C29.md). Alpha 15/40 on verified publication; A16 next.

Stage 95 ([Issue #63](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/63), source `c180a723`): [C28](tasks/core.md#c28). Independent Astra 6.2 High Sub GO on `c180a723`: Linux 25 PASS, 0 FAIL, 3 opt-in ignored each Debug/Release; 2 fmt and 4 check --tests. Windows 21 PASS, 0 FAIL, 2 opt-in ignored each Debug/Release; 2 fmt and 4 check --tests. Two standalone Release CLI E2E: installed Fallout4.esm HC_Rules 00000876, 9/9 ordered LNAM targets matched prior CK oracle, raw bytes and physical GLOB headers/offsets; source SHA-256/size/UTC mtime unchanged. Separate 222-byte synthetic ESP swap/undo/redo, stale and dirty-close refusal, input unchanged. All 721 source identities unchanged on Windows. [Report](reports/C28.md). Alpha 14/40 on verified publication; A15 next.

Stage 94 ([Issue #62](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/62), source `9df93a3`): [C27](tasks/core.md#c27). Independent Astra 6.2 High Sub GO on corrected `9df93a3`: 18 PASS, zero failures per Debug/Release, 3 fmt and 6 check --tests. Full Linux: 1,022 PASS, 81 exact prior strict locality refusals, 112 ignored per profile, all 42 fmt/check; old C05 collision test restored to PASS, six new checks passed, no new failures. Windows full: 1,093 PASS, 0 FAIL, 91 ignored per profile, 42/42 fmt/check, all 1,088 previous PASS and 91 ignored preserved. Installed Release E2E 81/81 PASS, three exact repeat invocations 3/3, all 41 input identities and 715 extracted source hashes unchanged. Actual successful retry from isolated Windows helper 1/1: Draft.esp read in stock CK 1.11.246.0, active masterless ESP, GLOB Probe 00000800 = -7.500000; six stock/prepared/deployed fingerprints unchanged. [Report](reports/C27.md). Alpha 13/40 on verified publication; A14 next.

Stage 93 ([Issue #61](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/61), source `b9ace683`): [C26](tasks/core.md#c26). Independent Astra 6.2 High Sub GO on corrected `099c7eb` (same Rust as `b9ace683`). Focused Linux Debug and Release each 393 PASS, 75 exact prior strict locality refusals, 110 ignored (base 386/75/104); all 565 previous outcomes unchanged. Windows Debug and Release each 476 PASS, 0 failures, 89 ignored across ck-cli, ck-document, ck-save; 6/6 fmt/check. C26 register 10 PASS/2 opt-in ignored; native preparation 1/1 PASS separately. Installed Release E2E 81/81 PASS and three exact repeated checks 3/3; 41 installed input identities and 711 extracted source identities unchanged. Stock CK 1.11.246.0 read-only loaded NckC26.esp with Z26 then A26, resolved three FLST entries NckC26Z 00000800, NckC26A 01000800, NckC26Value 02000800, own GLOB 12.500000; 15 stock/prepared/deployed fingerprints unchanged. [Report](reports/C26.md). Alpha 12/40 on verified publication; A13 next.

Stage 92 ([Issue #60](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/60), source `8a2a2f7`): [C25](tasks/core.md#c25). Independent Astra 6.2 High Sub GO. Full Linux: 1,009 PASS, 81 exact prior strict locality refusals, 106 ignored per Debug/Release; 42/42 fmt/check. Windows full Debug and Release each 1,078 PASS, zero failures, 89 ignored; 42/42 fmt/check. C25 register 10 PASS/1 ignored per profile; native preparation executed separately 1/1 PASS. Installed E2E 81/81 PASS, 41 fixture and 708 extracted source identities unchanged. Stock CK 1.11.246.0 read-only opened unnamed FLST 02000801 with Z25 then A25; ordered members NckC25Z 00000800, NckC25A 01000800, NckC25C 02000800. All eleven source, original, deployed and stock plugin identities unchanged. [Report](reports/C25.md). Alpha 11/40 on verified publication; A12 next.

Stage 91 ([Issue #59](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/59), source `29ca00e`): [C24](tasks/core.md#c24). Independent Astra 6.2 High Sub GO. Full Linux: 999 PASS, 81 exact prior strict locality refusals, 103 ignored per Debug/Release; 42/42 fmt/check. Windows full Debug and Release each 1,067 PASS, zero failures, 88 ignored; 42/42 fmt/check. C24 10 PASS and one ignored per profile; native preparation executed separately 1/1 PASS. Installed E2E 81/81 PASS, 41 fixture identities and 705 source file identities unchanged. Stock CK 1.11.246.0 read-only opened NckC24.esp with Z24 then A24; B24 02000801=11.25, LongerName24 02000800=-0.000000, NckC24A 01000800=22.5, NckC24Z 00000800=11.25. Twelve original/source/deployed/stock plugin identities unchanged. [Report](reports/C24.md). Alpha 10/40 on verified publication; A11 next.

Stage 90 ([Issue #58](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/58), source `b6ed809`): [C23](tasks/core.md#c23). Independent Astra 6.2 High Sub GO. Full Linux #90: 989 PASS, 81 exact prior strict locality refusals, 100 ignored per Debug/Release; 42/42 fmt/check. Windows full Debug and Release each 1,056 PASS, zero failures, 87 ignored; 42/42 fmt/check. Separately C23 Release 9 PASS and native preparation 1 PASS. Installed E2E 81/81 PASS, 41 identities matched. Stock CK 1.11.246.0 read-only opened NckC23.esp with Z23 then A23; Longer23 02000800=-0.000000 retained raw identity/value, Clone23 absent; NckC23Z 00000800=11.25, NckC23A 01000800=22.5, Again23 02000801=11.25. Sources/deployed/stock ESPs unchanged. [Report](reports/C23.md). Alpha 9/40 on verified publication; A10 next.

Stage 89 ([Issue #57](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/57), source `32649ad`): [C22](tasks/core.md#c22). Independent Astra 6.2 High Sub GO. Full Linux checkpoint: 981 PASS, 81 exact previous strict locality refusals, 97 ignored per Debug/Release; 42/42 fmt/check. Windows full Debug and Release 1,047 PASS each, zero failures, 86 normal ignored each; 42/42 fmt/check. Separately C22 Release 9 PASS and native preparation 1 PASS. Installed E2E 81/81 PASS, 41 identities unchanged. Stock CK 1.11.246.0 read-only opened NckC22.esp with Z22 then A22; exact four Globals NckC22Z 00000800=11.25, NckC22A 01000800=22.5, Clone22 02000800=11.25, Again22 02000801=11.25; sources and deployed files unchanged. [Report](reports/C22.md). Alpha 8/40 on verified publication; A09 next.

Stage 88 ([Issue #56](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/56), source `fd29113`): [C21](tasks/core.md#c21). Original author and independent Astra 6.2 High Sub GO on `7b51cba`: 24 PASS Debug and 24 Release, 0 failed/ignored, including Unix permission control. Independent process probes verify exact intentional exit 73 after staging callback, invalid child invocation exit 101 with no write, 110 staged bytes exact, no final and original unchanged. Integrated cloud `4824d95` 24 PASS each profile; Windows Release 23 PASS, zero failed/ignored (Unix-only permission case cfg-excluded), fmt/check PASS. [Report](reports/C21.md). Alpha remains 7/40.

Stage 87 ([Issue #55](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/55), source `bcbc9d3`): [C20](tasks/core.md#c20). Author and independent Astra 6.2 High Sub: 166 PASS Debug and 166 Release on original `444c639`. Independent exact byte oracle all 65,025 old/new length pairs, 65,025 insufficient-budget refusals, and 256 old-name byte controls. Integrated Linux `aa4cf2b` 264 PASS per profile, 0 fail, 6 Windows-only deferred; 8 fmt/check PASS. Windows integrated `4824d95` 267 PASS per profile, 0 fail, 2 native prep ignored per profile; 8 fmt/check PASS. Entire production Rust tree matches the acceptance source. No native direct route in this scope. [Report](reports/C20.md). Alpha remains 7/40.

Stage 86 ([Issue #54](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/54), source `7eb5fc3`): [C19](tasks/core.md#c19). Integrated Linux source `d652cc6`: 960 PASS, 81 exact previous strict locality refusals, 95 ignored per profile; 42/42 fmt/check. All 15 C19 tests PASS per profile. Windows 1,026 PASS Debug + 1,026 PASS Release; 81 installed E2E PASS; C04 native control and C17 preparation one PASS each (2,135 total). 41 installed identities and 10 stock/source/deployed identities unchanged. Stock CK 1.11.246.0 loaded C17 active ESP, declared masters Z then A, globals 00000800=11.25 and 01000800=22.5; closed without saving. Independent Astra 6.2 High Sub GO. [Report](reports/C19.md). Alpha 7/40; A08 next.

Stage 85 ([Issue #53](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/53), source `324853e`): [C10](tasks/core.md#c10). Integrated source `324853e`: Linux Debug and Release each 945 PASS, 81 previously known strict locality refusals (exact failure multiset unchanged), 95 ignored; 42/42 fmt/check. Explicit C10 controls 11/11 in both profiles, including distinct-device ancestor retarget. Windows Debug and Release each 1,011 PASS, 0 failures, 85 ignored; 81 installed E2E PASS, 41 file identities unchanged. Independent Astra 6.2 High Sub GO. No positive strict Linux file-backed admission or publication; C11 remains blocked until affirmative isolation proof. [Report](reports/C10.md). Alpha remains 7/40; A08 next.

Stage 84 ([Issue #52](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/52), source `a9f1d23`): [C18](tasks/core.md#c18), bounded GLOB duplicate and override. Author Astra 6.3 Medium and independent Astra 6.2 High Sub: each Debug and Release 319 PASS, 12 unchanged strict Linux locality failures (NonLocalOrUnknownStorage), 37 ignored; C18 alone 9 PASS and 3 Windows-only deferred per profile. Windows Release 35 PASS, 0 FAIL: C18 10 PASS/1 ignored, C17 8 PASS/1 ignored, C16 10 PASS, C15 6 PASS/1 ignored, and 1 separately selected native preparation PASS. Two stock CK 1.11.246.0 read-only observations with NckC18Child.esp active and Parent Masters Z then A: duplicate adds Clone 02000800 = 22.5 with active contribution; override instead marks inherited A 01000800 = 22.5 as active, with Clone absent. Four stock Data originals, six prepared fixture identities and both separately deployed sets unchanged; no CK save. [Report](reports/C18.md). Alpha A07, 7/40 on publication; A08 next.

Stage 81 ([Issue #49](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/49), source `b89722a`): [C15](tasks/core.md#c15), active ordinary ESP and ordered master list. Two independent stock CK 1.11.246.0 load observations, exact ordinary Active ESP and Parent Masters Z then A. Independent GO, 50 PASS/0 failures/4 ignored per Debug and Release. Author Linux: 283 PASS/12 expected strict locality refusals/30 ignored per profile. Windows Release 254 PASS, 0 failures (C15 6, C14 6, document lib 241, stock comparison 1); 20 original and 3 synthetic file SHA-256/length entries unchanged. No shared critical publication mutation. [Report](reports/C15.md). Alpha 4/40; A05 next.

Stage 80 ([Issue #48](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/48), source `54bd399`): [C14](tasks/core.md#c14), revision-bound document reload and lifecycle. Independent GO. Linux checkpoint: 901 PASS /81 previously known strict refusal failures /84 ignored per Debug and Release, same failure names as NCK-77; 42 fmt/check PASS. Windows: 757 Release +402 Debug synthetic PASS, 80 installed E2E PASS including C14, 1 independent file-backed reorder probe PASS, zero failures, all 16/26 original/cache hashes and sizes unchanged. [Report](reports/C14.md). Alpha A03 accepted.

Stage 79 ([Issue #47](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/47), reviewed report `a449ba9`): [C13](tasks/core.md#c13), bounded Windows alpha platform matrix and measured standalone baseline; independent delta GO. AC readiness 3,736–3,833 ms (median 3,764) for 2,126,076 forms, two controlled missing-base refusals, all selected fixture hashes unchanged. Linux Release strict refusal 1/1 PASS independently repeated. [Report](reports/C13.md). Alpha A02 accepted. No native comparison or production behavior changes.

Stage 78 ([Issue #46](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/46), source `7aedc31`): [C08](tasks/core.md#c08), actual official base+DLC and separately authorized SimSettlements selections; independent GO, Windows Release 7/7 PASS, 16 original/cache SHA-256 and sizes unchanged. Linux 26 PASS / 2 reproduced prior refusals / 3 ignored per profile. 2,126,076 official and 2,169,344 authorized forms; atomic load/reload and isolated ESP edit/save/reopen. [Report](reports/C08.md). Alpha A01 accepted.

Stage 77 ([Issue #45](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/45), source `03e31cb`): [C07](tasks/core.md#c07), incremental load/reload through the shared session pipeline; cancellation/errors preserve the previous publication. Independent GO, full checkpoint 42 formatting/check PASS, Linux 893 PASS / 81 prior refusals / 81 ignored per profile, Windows 1,221 PASS (749 Release + 394 Debug + 77 installed E2E + 1 independent file-origin reorder); 26/26 hashes unchanged. [Report](reports/C07.md). [C08](tasks/core.md#c08) since accepted.

Stage 76 ([Issue #44](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/44), source `354a465`): [C06](tasks/core.md#c06), bounded actual CLI create/edit/validate/save/reopen, independent GO; 26/26 Windows Release PASS and four standalone CLI processes. Actual Fallout 4 1.11.240.0 lookup: C06_Probe absent without the disposable plugin, 42.50 with it (help and GetGlobalValue); exact 116-byte output, profile restored, seven ESM hashes unchanged. [Report](reports/C06.md). [C07](tasks/core.md#c07) since accepted.

Stage 75 ([Issue #43](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/43), source `8b2fa6b`): [C05](tasks/core.md#c05), single exclusive creation history unit, undo/redo, safe Save As and fresh Windows reopen. Independent GO; checkpoint 42 fmt/check PASS, Linux 875 cargo-reported PASS / 81 known strict locality refusals / 81 ignored per profile, Windows 730 Release + 386 Debug + 77 installed E2E PASS and 26 hashes unchanged. [Report](reports/C05.md). No running game acceptance at that stage; [C06](tasks/core.md#c06) now accepted.

Stage 74 ([Issue #42](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/42), source `a5d707c`): [C04](tasks/core.md#c04), bounded revision-bound live GLOB creation with atomic validation. Independent first NO-GO for TES4 EDID, corrected two demonstrated regressions; final delta GO, 34 focused Linux reruns, 40 Windows Release checks PASS (one pre-existing opt-in session test ignored). Stock-CK-created read-only 150-byte control produced exact 208-byte in-memory result; original SHA unchanged. [Report](reports/C04.md). No save/reopen/undo/game claim at that stage; [C05](tasks/core.md#c05) now accepted.

Stage 72 ([Issue #40](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/40), branch `feat/nck-c02-cli-readback`, source `e9ff0e9`): actual standalone CLI read-back and typed inspection of the C01 synthetic GLOB ESP. Linux 8 positive PASS per profile plus four strict-locality file-backed refusals; independent text-only GO, Windows 36 Debug + 36 Release PASS including five corruption scenarios and unchanged bytes. No native CK/game acceptance. See [stage 72 results](tasks/TASKS-COMPLETED.md#nck-72) and [C03](tasks/core.md#c03).

Stage 73 ([Issue #41](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/41), reviewed report `92f02fc`): [stock CK native masterless read evidence](reports/C03.md). Two each known-good native, generated and truncated observations; positives read exactly, malformed warned and showed zero. GO in this bounded read scope only. [C04](tasks/core.md#c04) is accepted; no native save-back or game-runtime compatibility claimed.

Stage 71 ([Issue #39](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/39), branch `feat/nck-c01-verified-export`, source `e6aee81`): C01 verified publication of an ordinary masterless synthetic one-GLOB ESP to a new destination, independent GO and 23 Debug + 23 Release Linux PASS, 23 Debug + 23 Release Windows PASS including strict file-backed reopen. Exact bytes and refusal preserving existing output verified; no native CK/game acceptance, CLI or general Save. See [stage 71 results](tasks/TASKS-COMPLETED.md#nck-71) and [next C02](tasks/core.md#c02).

Stage 70 ([Issue #31](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/31), branch `feat/nck-single-glob-esp`, source `bb63bde`): one deterministic masterless ordinary ESP in memory (108–362 bytes), with one GLOB v131 record at own local ID 0x800, HEDR count 2 and next ID 0x801, trusted binding and read-back. Author 39 Debug + 39 Release focused PASS; independent GO, 13 Debug + 13 Release focused PASS, independent exact maximum and 255 EDID-length/budget probes. No reservation, filesystem publication or native CK/game acceptance. See [API](API.md#single-glob-esp-in-memory-nck-70).

Full checkpoint: all 42 formatting/check gates across 21 crates passed. Linux cargo-reported 845 passed, 81 failed, 78 ignored per Debug and Release; four known real-fixture conditional early exits are included in reported passes. 80 failure names match the previous full Linux run, and the additional, newly covered ck-decode test reproduced identical strict-source refusal on the accepted base in both profiles. Linux strict file-backed support remains unverified. Windows Release targeted 634 PASS, Debug platform-equivalent 373 PASS; installed E2E 77 PASS (25 document, 50 CLI, one session, one strings). No failed Windows tests; 77 ignored per broad profile include opt-in tests and isolated workers executed through parent tests. All 26 original/cache/evidence hashes and the smaller retired ESP hash unchanged. The Windows suites cover all known Linux strict-source refusals. Reported scope is the NCK standalone CLI and libraries, not a live native game test of the generated ESP.

Stage 69 ([Issue #30](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/30), branch `feat/nck-new-glob-group`, source `21be35c`): bounded 66-320 byte synthetic top-level GLOB group with exactly one newly built v131 record and checked proposal. Independent GO; 238 genuinely exercised Debug + 238 Release Linux PASS, with three existing strict-source failures in each profile reproduced at exact base, four ignored and two unavailable fixture early returns per profile. Windows Release: 242 genuinely exercised PASS, one unavailable base-master fixture early return, one isolated worker ignored directly and invoked by passing parent; all three Linux refusals pass under Windows. Existing small retired ESP fixture byte-exact roundtrip and pre/post SHA-256 unchanged. No complete plugin, HEDR mutation, reservation or native CK/game execution. See [API](API.md#synthetic-top-level-glob-group-nck-69).

Stage 68 ([Issue #29](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/29), branch `feat/nck-new-glob-record`, source `6584557`): synthetic GLOB v131 record envelope, EDID/FLTV and checked own persistent FormID proposal in memory. Independent GO and test-delta GO; 205 selected Debug + 205 Release Linux PASS across unchanged older targets and final new tests, including literal byte and typed read-back oracles; 207 Windows Release PASS including both existing file-backed GLOB tests refused on Linux with ImmutabilityUnproven/NonLocalOrUnknownStorage. No reservation, HEDR/GRUP mutation, file publication, authentic fixture run or native CK/game validation. See [API](API.md#synthetic-glob-v131-candidate-nck-68).

Stage 67 ([Issue #28](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/28), branch `feat/nck-fresh-formid-selection`, source `cc7422e`): bounded, non-mutating proposal of a fresh stable local FormID for the active ordinary ESP using an explicitly complete caller-owned occupancy snapshot. Independent GO and test-delta GO; 39 Debug + 39 Release Linux PASS across unchanged existing targets and final new tests; 39 Windows Release PASS. No fixtures, file writes, reservation, native allocator compatibility or game execution. See [API](API.md#fresh-ordinary-esp-formid-proposal-nck-67).

Stage 66 ([Issue #27](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/27), branch `feat/nck-empty-esp-header`, source `1b22344`): bounded in-memory creation of a synthetic empty regular non-localized ESP TES4 header with explicit ordered masters. Independent GO; 74 exercised Debug + 74 Release Linux PASS (four fixture early exits per profile); 78 Windows Release checks PASS, including four real-fixture checks and all six new tests, two fixture hashes unchanged. Native CK/game validation, file publication, FormID allocation and content creation remain open. See [API](API.md#empty-esp-header-in-memory-nck-66).

Stage 65 ([Issue #26](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/26), branch `feat/nck-synthetic-export-boundaries`): test-only synthetic export retry, exact bytes, fresh memory reopen and destination preservation. 15 Debug + 15 Release Linux PASS and 15 standalone Windows Release PASS. Strict Linux file-backed save/reopen remains unverified. See [portability evidence](PORTABILITY.md#r07e-synthetic-export-retry-and-destination-preservation).

Stage 64 ([Issue #25](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/25), branch `feat/nck-linux-source-proof-refusals`): test-only Linux strict-source refusal boundary, five synthetic checks PASS per profile and one standalone Windows Release positive-save gate PASS; original Linux positive-save refusal remains enabled. No runtime change. See [portability evidence](PORTABILITY.md#r07a-linux-source-refusal).

Stage 63 ([Issue #24](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/24), branch `feat/nck-unix-fingerprint-provider`): optional GNU/Linux SHA-256 provider for immutable memory only, 58 Debug + 58 Release Linux PASS and 68 standalone Windows Release PASS. Strict Linux file-backed operation remains unverified. See [portability evidence](PORTABILITY.md#nck-63-gnulinux-fingerprint-candidate).

Stage 62 ([Issue #23](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/23), branch `feat/nck-unix-preview-identity`): bounded weak Unix identity for stale resource previews. Exact tested source `b27b457`; 61 Windows Release PASS and Linux synthetic 60 PASS / 4 existing strict refusals per profile. No verified strict Linux source support. See [portability evidence](PORTABILITY.md#nck-62-unix-preview-identity).

## Accepted contributor evidence

NCK-R05 ([Issue #19](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/19), branch `feat/nck-r05-localization-conflicts`): Done, source `2efea78`. Synthetic localization resource conflicts (blocks 48-50), explicit precedence/order provenance, staleness and no implicit language or family fallback. Independent GO; 43 Windows Release PASS. Real BA2 samples and native CK precedence remain open. This evidence item does not add a numbered stage.

## Where the project is today

- Modular Rust plugin loading, physical record provenance, master resolution, version selection, bounded memory and diagnostics, immutable published snapshots, and an experimental standalone CLI.
- Verified partial readers and comparison operations for selected fields of FLST, KYWD, GLOB, GMST, DOBJ, AVIF, FACT, RACE, CLAS, NPC_, MISC, STAT, DOOR, ACTI, CONT, FURN, FLOR, GRAS, MSTT, SCOL, DEBR, TREE, TXST and SOUN. See the [API reference](API.md) for the exact accepted types, versions and fields. The remaining fields are opaque, and their behavior is not inferred.
- Restricted transactional edits and byte-checked SaveAs/reopen for supported forms, with undo/redo/revert. General editing, creating arbitrary forms, scene editing, and resource round trips remain open.
- Reader support for selected BA2 general archives and string tables. Resource production, complete localization and graphics are open.
- The project is not a fork of Bethesda's proprietary editor code and does not distribute game binaries or ESM/BA2 files. Tests that need the game use a legally installed local copy. The inherited LGPL-3.0 license is preserved; see [LICENSE](LICENSE).

## Accepted implementation inventory (do not reimplement)

The accepted source baseline is [`132610a`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/132610a6cdcaa6334751e62be8068ea6dd1a49b9) (stage 52, implementation `ae67a0d`: 152 focused cloud checks passed, 4 correction checks, 3 exact Windows Release checks; 156 independent focused review checks across original and correction; 16 fixture/original hashes unchanged per Windows test; independent GO). Stage 60 full regression passed 1,379 checks; the subsequent chain through NCK-65 was tested separately. Regression gates remain as described in [TESTING.md](TESTING.md). This inventory describes implemented capabilities, not full completion of the corresponding CK blocks.

| Area | Existing implementation |
|---|---|
| Platform and input | `ck-pal`, `ck-io`, `ck-format`, `ck-masters`, `ck-keys`, `ck-decode`, `ck-prep`: coherent snapshots, record/group framing, master tables, stable IDs, bounded decode and preparation. |
| Index and session | `ck-fields`, `ck-store`, `ck-session`: compact indexed versions, provenance, winning/physical contribution selection, immutable generations and memory limits. |
| Links and validation | `ck-links`, `ck-init`, `ck-usage`, `ck-validate`: verified FLST root links, usage events, partial initialization and diagnostics. |
| Editing and saving | `ck-document`, `ck-edit`, `ck-save`: narrow verified commands, FLST slot copy/move/swap and atomic batches, shared undo/redo/revert, pending-change inspection, isolated verified SaveAs and reopen. |
| Resources | `ck-resources`, `ck-strings`: selected BA2 general archives plus STRINGS/DLSTRINGS/ILSTRINGS validation. |
| Frontend boundary | `ck-bridge`, `ck-cli`: guarded bridge and executable script/document test surface. No production GUI or MCP server yet. |
| Typed data | GLOB and KYWD supported read/compare and explicitly bounded raw scalar edits; FLST projection and reference operations. Other typed families below. |

| Stage | Accepted capability | Accepted commit |
|---|---|---|
| 21 | GMST v131 read/compare selected raw setting fields | `b3846de` |
| 22 | GMST v131 narrow raw-u32 editing, batch, history and SaveAs | `a3b9327` |
| 23 | DOBJ v131 bounded raw DNAM inspection/comparison | `cae34b8` |
| 24 | AVIF v131 bounded physical field inspection/comparison | `d4fb942` |
| 25 | Localized GMST v131 raw string ID inspection | `3202045` |
| 26 | Explicit revision-bound STRINGS resolution for GMST | `6c6de2c` |
| 27 | AVIF v131 verified raw scalar editing and SaveAs | `93bd550` |
| 28 | FACT v131 bounded field inspection/comparison | `4b34ab2` |
| 29 | FACT observed legacy versions, selected field comparisons | `b6dee3d` |
| 30 | FACT v131 raw DATA edit through shared history and verified SaveAs | `71c7fbc` |
| 31 | RACE v131 read-only physical inspection/comparison | `91c85e7` |
| 32 | CLAS v131 read-only physical inspection/comparison | `def9a7d` |
| 33 | NPC_ v131 read-only physical inspection/comparison | `fd025c3` |
| 34 | NPC_ observed legacy v127/v129/v130, preserved v131 diagnostics | `088cedd` |
| 35 | MISC observed physical versions, selected fields | `cb23dd5` |
| 36 | STAT v131 selected read-only fields | `cc3e894` |
| 37 | STAT observed legacy versions; DNAM8/DNAM16 | `9a144aa` |
| 38 | DOOR v115/v126/v131, selected read-only fields | `bb72cf9` |
| 39 | ACTI v131, seven selected fields, shared budget preserved | `8421dfa` |
| 40 | ACTI 27 observed legacy versions, seven fields and cross-version comparison | `37a7fc1` |
| 41 | CONT v131 six selected fields, physical inspection/comparison | `dec692c` |
| 42 | CONT five observed legacy versions, four selected fields and cross-version comparison | `e4c864d` |
| 43 | FURN v131 seven selected fields, read-only physical inspection and comparison | `579cdf9` |
| 44 | FURN 22 observed legacy versions, seven selected raw fields and cross-version comparison | `24e3b68` |
| 45 | FLOR v131 seven selected raw fields, read-only physical inspection and comparison | `8b1ae17` |
| 46 | GRAS v131 four selected raw fields, read-only physical inspection and comparison | `e6874a2` |
| 47 | MSTT v131 four selected raw fields, read-only physical inspection and comparison | `b267684` |
| 48 | MSTT observed legacy: four selected raw fields, read-only physical inspection and cross-version comparison | `edc4d8b` |
| 49 | SCOL v131 EDID/OBND/MODL and ordered raw ONAM/DATA pairs, read-only physical inspection and comparison | `22e85a9` |
| 50 | SCOL observed v71/v126: pairless raw inspection and cross-version comparison, v71 absent MODL | `9adccbc` |
| 51 | DEBR v131 leading EDID and ordered raw DATA/MODT pairs, read-only inspection and comparison | `3b66fab` |
| 52 | TREE v126 six ordered raw fields, read-only inspection and comparison | `132610a` |
| 53 | TXST v131 exact 16 ordered raw layouts, read-only inspection and comparison | `1f7d850` |
| 54 | ADDN v131 five ordered raw layouts, read-only inspection and comparison | `040f996`, test correction `2859696` |
| 55 | ADDN observed legacy 17 versions, 56 exact tuples, read-only inspection and comparison | `465ef5b`, correction `fce7f71` |
| 56 | TXST observed legacy 17 versions, 43 exact tuples, read-only inspection and comparison | `7fa5038`, correction `d03fc08` |

Stages 01–20 established the loaders, command/history foundation and earlier typed operations described above. These paths are already implemented within their documented bounds; read [API.md](API.md), [API_ERRORS.md](API_ERRORS.md) and the applicable crate contract before extending them.

## Benchmarks (standalone loader, not native Creation Kit)

Historical initial observations and the later optimization runs use the Fallout4.esm, DLCCoast.esm, DLCNukaWorld.esm and SimSettlements.esm dataset. The early dev-profile runs and the more recent checked-release runs are **not** one controlled comparison. Do not interpret the historical difference as a verified speedup for the original CK or the future UI.

| Evidence | Measured result |
|---|---|
| [Initial CLI report](rust-loader/ck-cli/README.md) | Early combined run: 34.301 s with sampled peak working set 4,323,753,984 B; another strict four-file run reached failure/teardown in 31.296 s. |
| [OPT-01 compact keys](rust-loader/ck-cli/OPT-01.md) | Controlled local A/B mean: 20.446 → 16.751 s; 18.1% lower wall time. Retained-memory accounting decreased by 280 MB (not an RSS measurement). |
| [OPT-03 parallel batching](rust-loader/ck-cli/OPT-03.md) | Matched A/B: 14.783 → 13.145 s, 11.1% lower wall time, W4/B128. |
| [OPT-09 store memory](rust-loader/ck-cli/OPT-09.md) | Matched A/B: 9.034 → 7.122 s, 21.2% lower wall time; peak working set fell about 272 MiB. |
| [OPT-27 deterministic validation](rust-loader/ck-cli/OPT-27.md) | 32 checked-release runs, mean 4.42619 → 4.35281 s (1.66% faster), peak working set approximately 2,996 MiB; 2,169,344 forms and 2,171,199 physical versions on the compatible fixture. |

Each result is limited to the recorded machine, inputs and configuration. We retain negative experiment results and require correctness and independent verification before merging an optimization.

## Full functional map and open work

**Partial** means a documented foundational or narrow implementation exists; the entire block is still open. **Open** means the editor-level behavior is not implemented or not verified yet. All 54 blocks below require additional work. The codes correspond exactly to the numbered blocks in [reverse.md](reverse.md#функциональная-карта).

| Block | Functional area | Coverage | Next useful contribution |
|---|---|---|---|
| 01 | File set and load lifecycle | Partial | Data dialog, active file selection, dependency and ordering workflows, real editor compatibility. |
| 02 | Save and close | Partial | General save/close transactions, failure recovery, unsaved-change dialogs and reopen tests. |
| 03 | Version control | Open | Check-out/check-in, conflict handling, file ownership and a testable provider interface. |
| 04 | Active plugin conversion | Open | FormID compaction and light-master conversion with complete reference maps and atomic rejection. |
| 05 | Preferences and help | Open | INI precedence, settings validation, cancellation and help/about views. |
| 06 | Workspace and windows | Open | Command context, window ownership, toolbars, layout persistence and status. |
| 07 | Object Window | Partial | Virtualized category tree and searchable, sortable record lists; selection and column state. |
| 08 | Find and replace | Open | Scope-aware search, localized text and safe grouped replacement with undo. |
| 09 | History and scene clipboard | Partial | General undo/redo, cut/copy/paste/duplicate, link integrity and scene placement. |
| 10 | Input and picking | Open | Hotkeys, editing focus and selection/picking behavior. |
| 11 | Form creation and properties | Partial | General new/duplicate/delete/override, defaults, identity allocation and a full inspector. |
| 12 | References and use reports | Partial | Complete reverse references, conditions, aliases, cross-cell owners and coverage-aware reports. |
| 13 | Form lists and built-in values | Partial | Extend FLST, GMST, DOBJ, AVIF, GLOB and KYWD beyond the currently documented operations. |
| 14 | Characters | Partial | Full NPC_, RACE, CLAS and FACT schemas, editable properties, inheritance and relationships. |
| 15 | Perks and combat data | Open | Game-data schema inspection and editor graph/condition operations. |
| 16 | Equipment and inventory definitions | Open | Game-item schemas, model variants, armor slots and safe editing. |
| 17 | Templates and object modifications | Open | Object Mod properties, attachment points, template validation and ordering. |
| 18 | Recipes and workshop | Open | Recipe schemas, component counts, workshop links and safe creation/editing. |
| 19 | Inventory, leveled lists and loot | Partial | CONT v131 and five observed legacy versions: selected raw fields and cross-version comparison implemented; inventory semantics, leveled-list schemas, nesting, duplicate entries, encounter zones and cycle handling open. |
| 20 | Effects and consumables | Open | Effect lists, spells, consumables, conditions and serialization. |
| 21 | Text objects | Open | Books, notes, terminals, messages and localized/conditional content. |
| 22 | Basic objects and destructibles | Partial | Extend STAT, DOOR, ACTI, FURN, FLOR, GRAS and MSTT selected-field support; collections, models and safe editing remain open. |
| 23 | World hierarchy | Open | Worldspace/cell structure, coordinates and load scopes. |
| 24 | Placed references and mass editing | Open | Reference properties, transformations, batch edits, undo and reference integrity. |
| 25 | Layers and assemblies | Open | Layer membership, grouping, selection and prefab-like workflows. |
| 26 | Render Window | Open | Rust rendering canvas, camera, selection and interaction with the document. |
| 27 | Preview and palettes | Open | Object/model preview, object palette and selection state. |
| 28 | Landscape | Open | Terrain data, height/texture operations and dirty-region handling. |
| 29 | Light, water and weather | Open | Game-data schemas, preview, environment parameters and dependent updates. |
| 30 | Geometry, physics and rooms | Open | Geometry and room/portal data, scene visualization and link validation. |
| 31 | LOD and maps | Open | Read/validate LOD inputs, map preview and reproducible generation. |
| 32 | Precombines and visibility | Open | Data contracts, display and generation with stale-input detection. |
| 33 | Generation tools | Open | Cancellable, revision-bound jobs and deterministic results. |
| 34 | Navmesh topology and display | Open | Read-only navmesh representation, topology, editor visualization and metrics. |
| 35 | Cuttable objects | Open | Navigation obstacle data, linking, clear/rebuild and ownership. |
| 36 | Cover and finalization | Open | Navigation cover data and validated neighbor/finalization workflows. |
| 37 | Path checks | Open | Editor path validation, diagnostic overlays and test fixtures. |
| 38 | Quests and Story Manager | Open | Quest stages/objectives and event graph data, edit/undo and reference checks. |
| 39 | Aliases and conditions | Open | Identity and ordering, typed condition lists, validation and safe copy. |
| 40 | Topics and dialogue responses | Open | Topic/INFO relationships, localization, filtering and ordered edits. |
| 41 | Dialogue scenes | Open | Actions, phases, actors, condition graphs and undo. |
| 42 | AI Packages | Open | Package hierarchy, targets, schedules and validated editing. |
| 43 | Papyrus editing and compilation | Open | Text editor, documented compiler integration, diagnostic display and cancellable builds. |
| 44 | Papyrus bindings | Open | Script properties, fragments, arrays, stable identity and serialization. |
| 45 | Voice and Lip Sync | Open | Local asset plumbing, file formats, preview and explicit generation tools. |
| 46 | Animation, face and camera | Open | Game-data structures, previews, camera state and validated edits. |
| 47 | Audio graphs and effects | Open | Audio record schemas, resource resolution and controlled preview. |
| 48 | Models and materials | Partial | Deterministic resource selection, model/material reader integration and rendering. |
| 49 | Archives | Partial | Extend BA2 formats, resource precedence, validation and archive creation. |
| 50 | Text and localization | Partial | Extend string resolution, language tables, editing, encoding and round-trip preservation. |
| 51 | Data import/export | Open | Document formats, deterministic round trips and loss reports. |
| 52 | Document validation | Partial | Schema-aware validation, dangling references, duplicate IDs and complete diagnostic coverage. |
| 53 | World checks and reports | Open | Read-only reports and validation of derived world data against input revisions. |
| 54 | Distribution | Open | Reproducible builds, package manifests and opt-in publishing. |

## Cross-cutting work: Rust GUI and MCP

[R08 local document command design](reports/R08.md) is independently reviewed documentation of existing backend capabilities. No MCP or GUI runtime exists by virtue of this report; the remaining backend and parity gates still apply.

- Separate command handling, editor state, document transactions and rendering. Use a responsive UI (virtualized views and asynchronous loading) with a common validated backend.
- Expose a documented MCP interface for reading, searching, editing and saving through the same command layer; do not emulate clicks. Separate read-only and mutation operations, enforce permissions, preserve transaction and validation semantics.
- Establish cross-platform synthetic tests, Windows installed-fixture tests and reproducible public benchmarks. Never weaken a test to make the code pass.

## Windows/Linux portability

The [portability map](PORTABILITY.md) identifies confirmed Windows-specific file access, source coherence, fingerprint, paths/resources and verified export boundaries. [NCK-62](PORTABILITY.md#nck-62-unix-preview-identity) detects changed Unix device/inode pairs in previews. NCK-64 reproduces strict Linux input refusal at the CLI and document boundaries. [R07A test evidence](PORTABILITY.md#r07a-linux-source-refusal). [NCK-65](PORTABILITY.md#r07e-synthetic-export-retry-and-destination-preservation) covers the bounded synthetic export and memory reopen tests (15 Linux checks passed per profile; 15 Windows Release PASS). Strong identity, locality and writer exclusion remain open under R07B. Linux file-backed E2E remains unverified. The [task queue](tasks/TASKS.md) tracks bounded R07A–R07E work.

## Planned / assigned work

- Stage 41 CONT v131 is Done; [Issue #1](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/1), `dec692c`, 838 checks passed. Stage 42 observed legacy CONT is Done, [Issue #2](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/2), `e4c864d`, 890 checks passed; see [TASKS.md](tasks/TASKS.md#nck-42-independently-observed-legacy-cont-evidence).
- Stage 43 FURN v131 selected read-only inspection is Done (`579cdf9`, docs `947fe36`, 924 checks passed): [Issue #3](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/3), based on the [independently observed evidence](tasks/TASKS.md#nck-43-independently-observed-furn-evidence). Observed legacy support is covered in stage 44; unobserved versions and editing remain open.
- Stage 44 FURN observed legacy selected read-only inspection is Done (`24e3b68`, documentation `7853035`, 936 checks passed): [Issue #4](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/4), based on [independently observed legacy evidence](tasks/TASKS.md#nck-44-independently-observed-legacy-furn-evidence). Unsupported versions and editing remain open.
- Stage 45 FLOR v131 selected raw read-only inspection is Done (`8b1ae17`, review corrections `933d3b5`, 966 checks passed): [Issue #5](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/5), [independently observed evidence](tasks/TASKS.md#nck-45-independently-observed-flor-evidence). All 83 observed physical records covered within seven fields; unsupported versions, opaque fields and editing remain open.
- Stage 46 GRAS v131 selected raw read-only inspection is Done (`e6874a2`, final test correction `7219476`, 996 checks passed); all 107 observed physical records covered within four selected fields, no editing or inferred semantics: [Issue #6](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/6), [independently observed evidence](tasks/TASKS.md#nck-46-independently-observed-gras-evidence).
- Stage 47 MSTT v131 selected raw read-only inspection is Done (`b267684`, final test correction `3c1d6e7`, 1026 checks passed); 1119 current physical records available within four selected fields, 197 legacy unsupported, no editing or inferred semantics: [Issue #7](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/7), [independently observed evidence](tasks/TASKS.md#nck-47-independently-observed-mstt-evidence).
- Stage 48 MSTT observed legacy selected raw read-only inspection is Done (`6d4c6d4`, final corrections `edc4d8b`, 1036 checks passed); all 1316 physical records available (1119 v131, 197 legacy), four fields, no edit or semantic inference: [Issue #8](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/8), [independently observed evidence](tasks/TASKS.md#nck-48-independently-observed-mstt-legacy-evidence).
- Stage 49 SCOL v131 selected raw static collection read-only inspection is Done (`22e85a9`, 1058 checks passed); 5946 physical contributions, 5942 available unique keys, 0 blocked, 70674 ordered raw pairs and four overrides; nine legacy unsupported, no editing or inferred semantics: [Issue #9](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/9), [independently observed evidence](tasks/TASKS.md#nck-49-independently-observed-scol-v131-evidence).
- Stage 50 SCOL observed legacy v71/v126 read-only inspection is Done (`418a490`, final corrections `9adccbc`, 1070 checks passed); all 5955 physical contributions and 5951 unique available keys, four overrides, zero blocked; pairless legacy with v71 MODL absent, no edit or semantic inference: [Issue #10](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/10), [independently observed evidence](tasks/TASKS.md#nck-50-independently-observed-scol-legacy-evidence).
- Stage 51 DEBR v131 read-only inspection is Done (`7f38f46`, final test-only correction `3b66fab`, 1100 full checks plus two focused CLI checks passed); five physical records, five available in each selection, zero overrides or blocked, 31 ordered raw pairs of observed widths 40/68 or 33/80; no edits or inferred semantics: [Issue #11](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/11), [independently observed evidence](tasks/TASKS.md#nck-51-independently-observed-debr-v131-evidence).
- The [task queue](tasks/TASKS.md) and GitHub Issues track individual Ready, In progress and Done work items. Do not treat a block as unassigned if a contributor has already claimed a matching scope.

## How to contribute

Pick a Ready task from [TASKS.md](tasks/TASKS.md), or propose a new bounded item from an open or partial block above. Open or comment on a GitHub issue describing the exact operation, record type/version, evidence and planned tests. Coordinate before working on shared contracts so parallel contributors do not overwrite each other's changes.

Good first contributions include adding synthetic malformed-record fixtures for a new record family, checking observed CK behavior against a legal local install, documenting a missing schema or error, implementing a narrow read-only decoder with a comparison test, or improving a reproducible benchmark. Contributors using AI tools are welcome; review the actual code and verify behavior with tests. Human understanding, reproducible evidence and correctness matter more than which model writes the code.

External PRs are welcome. Core functionality takes priority; external PR review is deferred until the core is established. No PR is merged without maintainer review and verified tests/E2E.

For each PR: create a branch from current main, preserve existing tests and unknown bytes, include negative and edge cases, update [API.md](API.md) and [API_ERRORS.md](API_ERRORS.md) for external contract changes, and document evidence in [reverse.md](reverse.md). See [AGENTS.md](AGENTS.md). Use individual Cargo manifests and targeted tests. Never commit game files, proprietary binaries, credentials, private logs or local build artifacts.

A block is not complete just because a menu item exists or a record can be read. It requires an independently verified workflow, including supported error paths, mutation safety where applicable, and real E2E validation.

- Stage 60 SNDR observed legacy is **Done** ([Issue #21](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/21), source `11d9227`, independent GO, 1,379 regression checks PASS and 26 hashes unchanged). It covers only the [observed selected raw layouts](reverse.md#sndr-legacy): 3,164 legacy plus 4,440 v131 physical records; no audio semantics, playback or editing.
- Stage 59 SNDR v131 raw metadata inspection and comparison is **Done** ([Issue #20](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/20), branch `feat/nck-sndr-v131`, base `a261e52`; [evidence and scope](reverse.md#sndr-v131-raw-metadata-only)): read-only `EDID`/`CNAM` plus optional `GNAM`/`ONAM`/`LNAM` with preserved physical order and opaque subrecords (`ANAM`, `DNAM`, mixed-width `BNAM`, `CTDA`, etc.); no audio decoding/playback, semantics, legacy versions, or editing. Accepted source `da7eb76`, independent GO and five Windows Release gates PASS across the three installed profiles; 4,440 v131 supported and 3,164 legacy explicitly unavailable.
- Stage 58 SOUN observed legacy raw metadata is Done (`5f3ab89`; independent GO, five exact Windows gates passed, 217 legacy + 123 v131 physical records in the supported selections): [Issue #18](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/18).
- Stage 57 SOUN v131 raw metadata is Done (`815a361`, documentation delta `829f781`; individual cloud and Windows gates passed; 123 supported records in two layouts, 217 legacy unavailable): [Issue #17](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/17), [scope](reverse.md#soun-v131-raw-metadata-only).
- Stage 56 TXST observed legacy is Done (`7fa5038`, correction `d03fc08`; independent GO and four exact Windows gates passed; 512 physical records verified across the union of three supported selections, 351 legacy and 161 v131): [Issue #16](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/16), [scope](reverse.md#txst-legacy).
- Stage 55 ADDN observed legacy is Done (`465ef5b`, correction `fce7f71`; independent GO and four exact Windows gates passed; 376 physical records verified across the union of three supported selections, 226 legacy and 150 v131): [Issue #15](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/15), [scope](reverse.md#addn-legacy).
- Stage 54 ADDN v131 read-only is Done (`040f996`, test correction `2859696`; independent GO, focused cloud and Windows gates passed; 150 supported physical records, 226 legacy unsupported): [Issue #14](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/14), [scope and evidence](reverse.md#addn-v131).
- Stage 53 TXST v131 read-only inspection is Done (`1f7d850`, targeted cloud and Windows gates passed; 161 supported physical records and 351 legacy unsupported, no edits): [Issue #13](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/13), [evidence](reverse.md#txst-v131).
- Stage 52 TREE v126 read-only inspection is Done (`132610a`, targeted cloud and Windows gates passed; one available per selection, zero blocked, no edits): [Issue #12](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/12), [independently observed evidence](tasks/TASKS.md#nck-52-independently-observed-tree-v126-evidence).
