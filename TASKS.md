# Development task queue

This queue complements the [full functional roadmap](ROADMAP.md). It tracks work items, not whole functional blocks. Start with the [Ready issues](https://github.com/tetravortex7-dev/New-Creation-Kit/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22status%3A%20ready%22). Each issue is a complete bounded assignment: goal, dependencies, scope exclusions, deliverables, acceptance checklist, test commands and expected/actual results. This file is the index; GitHub Issues are authoritative for live status. Check open issues and pull requests before starting. A high-level block can have partial coverage even when an individual work item is done.

## Statuses

| Status | Meaning |
|---|---|
| 🟢 **Ready** (not started) | Available to claim. Check open issues, comments and PRs first. |
| 🟡 **In progress** | Claimed by a contributor or maintainer. Do not duplicate the same scope. |
| ✅ **Done** | The implementation is in main after independent review, relevant tests, real E2E where applicable, and verified publication. |

An issue is the live coordination record. To claim a listed task, comment on its existing issue with the task ID, precise scope, branch/fork, fixture availability and test plan. Do not create a duplicate issue. New proposals can use the development contribution form. A maintainer can assign it. The status changes to In progress before implementation begins. If work is abandoned, tell the maintainer and return it to Ready. Close the issue as Done only after acceptance; an unmerged or failing PR is still In progress. External PRs are welcome, with review deferred until core functionality is established; unreviewed contributions are not merged. Use `status: ready`, `status: in progress`, and `status: done` labels when available.

## Recent accepted maintainer stages

| ID | Status | Scope | Branch / base |
|---|---|---|---|
| NCK-70 ([Issue #31](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/31)) | ✅ Done | Bounded synthetic masterless ESP with one GLOB record/group in memory; no file publication or native acceptance. | `feat/nck-single-glob-esp`, source `bb63bde`; independent GO; full 21-crate checkpoint, Windows platform gates and 77 installed E2E PASS; see [regression results](ROADMAP.md#latest-accepted-stage). |
| NCK-69 ([Issue #30](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/30)) | ✅ Done | Build one bounded synthetic top-level GLOB group containing one new v131 record, without reservation, HEDR update or file publication. | `feat/nck-new-glob-group`, source `21be35c`; independent GO; 238 Debug + 238 Release Linux exercised PASS, 3 known platform failures per profile; 242 exercised Windows Release PASS. |
| NCK-68 ([Issue #29](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/29)) | ✅ Done | Construct one synthetic GLOB v131 record envelope in memory from a fresh ESP key proposal and explicit EDID/FLTV; no reservation or file publication. | `feat/nck-new-glob-record`, source `6584557`; independent GO and delta GO; 205 selected Debug + 205 Release Linux PASS; 207 Windows Release PASS. |
| NCK-67 ([Issue #28](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/28)) | ✅ Done | Propose one fresh ordinary ESP stable key from complete caller occupancy, without reservation or mutation. | `feat/nck-fresh-formid-selection`, source `cc7422e`, independent GO and delta GO; 39 Debug + 39 Release Linux and 39 Windows Release checks PASS (no fixtures) |
| NCK-66 ([Issue #27](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/27)) | ✅ Done | Bounded synthetic empty ESP header and explicit ordered masters in memory; native CK/game validation and file publication remain open | `feat/nck-empty-esp-header`, source `1b22344`, independent GO; 148 exercised Linux checks and 78 Windows Release checks PASS, two fixture hashes unchanged |
| NCK-65 ([Issue #26](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/26)) | ✅ Done | R07E synthetic export retry, byte equality, memory reopen and destination preservation | `feat/nck-synthetic-export-boundaries` at `60f4f45` from `cf4a2ce`, integrated onto `ede3588`; 30 Linux and 15 Windows focused PASS. [Verification](PORTABILITY.md#r07e-synthetic-export-retry-and-destination-preservation) |
| NCK-64 ([Issue #25](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/25)) | ✅ Done | R07A synthetic Linux strict-source refusal at CLI and document publication boundaries | Original `cf4a2ce` from `5c3101e`, integrated onto accepted `4e3867c`. 10 Linux refusal checks and one Windows Release positive gate PASS. [Verification](PORTABILITY.md#r07a-linux-source-refusal) |
| NCK-63 ([Issue #24](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/24)) | ✅ Done | R07D optional GNU/Linux SHA-256 for immutable memory | `feat/nck-unix-fingerprint-provider` at `5c3101e` from `b27b457`, reconciled onto `2a36907`; 116 Linux and 68 Windows focused PASS. [Verification](PORTABILITY.md#nck-63-gnulinux-fingerprint-candidate) |
| NCK-62 ([Issue #23](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/23)) | ✅ Done | R07B subset for stale Unix resource previews | `feat/nck-unix-preview-identity` at `b27b457` from `d5fe19e`, reconciled onto `1c09292`. [Verification](PORTABILITY.md#nck-62-unix-preview-identity) |
| NCK-61 ([Issue #22](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/22)) | ✅ Done | R07C bounded synthetic resource fixture portability and path policy checks, no runtime changes | `feat/nck-resource-path-portability` from `bc8722b`; exact tested candidate `d5fe19e`, independent review, 32 Windows Release PASS |
| NCK-60 ([Issue #21](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/21)) | ✅ Done | Observed legacy SNDR selected raw metadata inspection and comparison; 3,164 legacy and 4,440 v131 physical records; no audio semantics or edits | `feat/nck-sndr-legacy` from `153289e`; accepted source `11d9227`, independent GO, 1,379 regression checks PASS |
| NCK-59 ([Issue #20](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/20)) | ✅ Done | SNDR v131 read-only raw metadata inspection and comparison (`EDID`, `CNAM`, optional `GNAM`/`ONAM`/`LNAM`, preserved physical order and opaque subrecords; no audio decoding/playback, semantics, legacy versions, or edits) | `feat/nck-sndr-v131` from `a261e52`; accepted source `da7eb76`, independent GO, 5/5 Windows Release gates |

## Ready for contributors

Open the issue to read the full specification and claim it. The results table must start as **Not run/Pending**, then be updated with measured results from the exact candidate. Existing historical baselines are explicitly labeled; they are not evidence that a new contribution passed.

**Completion report required for each issue/PR:**

| Field | Required evidence |
|---|---|
| Source | Base and candidate SHA, branch, scope and changed components |
| Tests | Exact command/profile/environment; expected result; actual PASS/FAIL/ignored/filtered counts and exit status |
| Installed E2E | Scenario, actual result, verified pre/post hashes; or explicit reason not applicable |
| Review | Independent verdict, fixes and remaining limitations |
| Publication | Merged SHA, verified remote, changed issue status, cleanup |


| ID | Status | Scope | What a good PR or evidence report should deliver |
|---|---|---|---|
| [NCK-R02 / #32](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/32) | 🟢 Ready | LVLI/LVLN physical schema evidence | Independent raw inventory and synthetic boundary fixtures; no production decoder. |
| [NCK-R03 / #33](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/33) | 🟢 Ready | BOOK/MESG localization evidence | Physical string-reference layouts, full scan and synthetic valid/invalid cases. |
| [NCK-R04 / #34](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/34) | 🟢 Ready | Object Window behavior | Native Windows observation matrix and repeatable filtering/sort/selection scenarios. |
| [NCK-R06 / #35](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/35) | 🟢 Ready | OPT-27 independent benchmark | Matched inputs, output equivalence, 32 timed runs and raw metrics. |
| NCK-R07A | ✅ Done (NCK-64 bounded refusal scope) | Linux port: reproduce file-backed failure | Five synthetic checks per profile PASS; the original Linux positive-save test still refuses at Input. Windows Release positive-save gate PASS; strict file-backed support remains separate. |
| [NCK-R07B / #36](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/36) | 🟢 Ready | Linux source-proof design | Decision matrix and conservative synthetic refusal evidence; no strict support claim. |
| NCK-R07C | ✅ Done (NCK-61 bounded fixture scope) | Linux port: synthetic resource paths | Test fixture path construction and path/case policy checked; Linux source proofs and strict reads remain separate work. |
| [NCK-R07D / #37](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/37) | 🟢 Ready | Fingerprint provider verification | Independent platform/provider vector and binding results; installed Linux remains blocked by R07B. |
| NCK-R07E | ✅ Done (NCK-65 synthetic subset) | Linux port: verified export and reopen | Synthetic export retry, memory reopen and preservation verified. File-backed save and reopen still require source proof. |
| [NCK-R08 / #38](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/38) | 🟢 Ready | GUI/MCP shared command contract design | Evidence-backed mapping to existing API and scenario oracles; no runtime GUI/MCP. |

NCK-R07 is the portability umbrella; claim one bounded subtask R07A–R07E, not the whole port. See [PORTABILITY.md](PORTABILITY.md) for verified boundaries, dependencies and acceptance gates.

Evidence-only tasks can be completed independently and are useful even if their author is not yet comfortable making a Rust PR. Do not modify common production code for a schema without coordinating its integration. More work items can be proposed from any open block in [ROADMAP.md](ROADMAP.md).

### NCK-41: independently observed CONT evidence

On eight local read-only ESM files: 725 physical CONT records, 701 v131 and 24 older versions (base only). v131 counts in order Fallout4, DLCRobot, DLCworkshop01, DLCCoast, DLCworkshop02, DLCworkshop03, DLCNukaWorld, SimSettlements: 447, 15, 2, 37, 33, 20, 57, 90. Older versions: 121:2, 127:14, 128:3, 129:1, 130:4. Legacy is outside the first task.

All v131 observed records are uncompressed. Selected fields, all normal non-XXXX and singleton: EDID mandatory first (one terminal NUL, no embedded NUL), OBND mandatory 12 bytes, MODL mandatory NUL-terminated (one terminal NUL, no embedded NUL), DATA mandatory raw 5 bytes, SNAM and QNAM optional paired raw 4 bytes each (373 both present, 328 both absent). Relative order EDID, OBND, MODL, DATA, optional SNAM then QNAM. Other fields remain opaque, including inventory contents. Body observed 130–8187 bytes; 5–579 subrecords. These are observed sizes, not arbitrary limits.

Sample v131 physical oracles (raw FormID and data offsets within record body):
- Fallout4 0024A336, body 677, 10 subrecords: EDID offset 6 size 37, OBND offset 497 bytes `a3ffd7ff00005a001d007e00`, MODL offset 525 size 41, DATA offset 598 bytes `0000000000`, SNAM/QNAM absent.
- Fallout4 001E7DC9, body 8187, 579 subrecords: EDID 6/21, OBND 33 `e5fff4ff00001b000a001700`, MODL 61/23, DATA 8182 `0000000000`, SNAM/QNAM absent.
- DLCRobot raw 0100A5F4, body 130, six subrecords: EDID 6/17, OBND 29 `efffecff0000110010009400`, MODL 57/36, DATA 125 `0200000000`, SNAM/QNAM absent.
- Fallout4 00247E89, body 311, 10 subrecords: EDID 6/42, OBND 54 `e9fff3ffe6ff180000001a00`, MODL 72/60, DATA 286 `0300000000`, SNAM 297 `3e1d0b00`, QNAM 307 `3d1d0b00`.
- SimSettlements raw 01007278, body 423, 16 subrecords: EDID 6/49, OBND 61 `e4ffe4ff00001c001c004e00`, MODL 141/55, DATA 376 `0300000000`, SNAM 409 `f2580700`, QNAM 419 `f0580700`.

Acceptance: preserve the prior supported types and exact budgets, compare the six selected fields independently (raw values and availability, not whole-record equality), reject unobserved versions, malformed widths/order/repeats/NUL/XXXX and incomplete optional pair, ensure no edit path, and validate all physical records on a local installed fixture using independent raw framing and MAST namespace mappings. Introduce a new outcome without increasing existing enum/budget sizes (see stage 39).

### NCK-42: independently observed legacy CONT evidence

On the same installed Fallout4.esm copy, independent physical traversal confirmed 24 legacy records, all uncompressed and flags zero: v121:2, v127:14, v128:3, v129:1, v130:4. Exactly the same four required selected fields as v131, with no SNAM/QNAM in any of the 24: EDID (8–33 bytes), OBND12, MODL (19–42 bytes), DATA5. EDID first, both strings have one terminal NUL and no embedded NUL; selected fields singleton, normal non-XXXX, in order. Body 110–307 bytes; 5–18 subrecords. No inferential support for other versions or legacy sound pairs. Other fields and inventory remain opaque; no edit path.

One physical oracle per version (body-relative data offsets, raw FormID):
- v121 0000000E body110/7: EDID 6/8, OBND 20/12 all zero, MODL 38/19, DATA 85 `0200000000`.
- v127 00181DE6 body185/9: EDID 6/24, OBND 36/12 all zero, MODL 54/42, DATA 180 `0200000000`.
- v128 0022B4A3 body174/8: EDID 6/27, OBND 39/12 all zero, MODL 57/42, DATA 169 `0200000000`.
- v129 001338A5 body276/16: EDID 6/17, OBND 29/12 all zero, MODL 47/42, DATA 271 `0200000000`.
- v130 001A45A9 body195/10: EDID 6/20, OBND 32/12 all zero, MODL 50/42, DATA 190 `0200000000`.

Acceptance: physical version checked before decoding; exact whitelist only, forbid legacy SNAM/QNAM for this observed scope; compare known field presence/raw bytes across v131 and legacy without whole-record equality. Preserve v131 diagnostics, existing tests, shared result and input bounds; extend 725-record installed provenance and CLI checks, add independent negatives and cross-version tests.

### NCK-43: independently observed FURN evidence

Eight installed ESM files were read locally, without changes or redistribution: 1271 physical FURN records, 1083 v131 and 188 legacy (base only). v131 counts in order Fallout4, DLCRobot, DLCworkshop01, DLCCoast, DLCworkshop02, DLCworkshop03, DLCNukaWorld, SimSettlements: 410, 11, 29, 32, 3, 54, 56, 488. Legacy counts by version: 74:1, 99:1, 101:1, 103:1, 105:1, 106:7, 109:6, 111:5, 112:6, 116:1, 118:28, 119:2, 120:3, 122:1, 123:1, 124:4, 125:7, 126:32, 127:7, 128:8, 129:59, 130:6. No legacy support in this slice. All v131 records uncompressed, with varied flags (64 zero); preserve observed raw flags rather than require zero.

Every v131 record had all seven selected normal non-XXXX, singleton fields in relative order EDID (first), OBND12, MODL, PNAM4, FNAM2, MNAM4, WBDT1. EDID and MODL terminate with exactly one NUL, no embedded NUL. Observed sizes EDID 7–59, MODL 20–89; body 201–2499 bytes, 10–27 subrecords. Sizes of strings are observations, not arbitrary decoder limits. Other records/subrecords remain opaque, including variable SNAM, markers, property/keyword lists, inventory, localized FULL and repeated FNPR/CNTO/destruction fields. No inferred semantics or edit path. No observed extended-layout records in v131; enforce selected normal framing, exact raw widths/order/cardinality, reject unsupported versions/compression and malformed framing, retain unrelated opaque valid subrecords.

Six physical oracles, raw FormID, flags, body size/subrecord count; data offsets within body, EDID/MODL lengths and fixed selected bytes:
- DLCNukaWorld 01037B80 flags 0x2000 body201/11: EDID6/21 OBND33 `000000000000000000000000` MODL51/31 PNAM142 `00000000` FNAM152 `0000` MNAM160 `01000040` WBDT170 `00`.
- Fallout4 0018863A flags 0x2000 body2499/19: EDID6/18 OBND826 `9affe4fedcff6600ce004202` MODL864/59 PNAM1287 `00000000` FNAM1307 `0000` MNAM1315 `01000040` WBDT1325 `00`.
- Fallout4 0024A33A flags 0x2010 body1664/21: EDID6/32 OBND1340 `cfff93ff0000320059005300` MODL1378/73 PNAM1555 `00000000` FNAM1565 `0200` MNAM1573 `01000040` WBDT1583 `00`.
- DLCRobot 0100C579 flags 0x2002000 body661/22: EDID6/31 OBND236 `d8ffe1ff000028000e008a00` MODL264/61 PNAM389 `00000000` FNAM409 `0200` MNAM455 `03000040` WBDT465 `08`.
- DLCNukaWorld 01055A2E flags 0x2010 body426/12: EDID6/29 OBND41 `cbffb7ffd2ff320024000400` MODL59/50 PNAM321 `00000000` FNAM331 `0000` MNAM339 `01000080` WBDT349 `00`.
- SimSettlements 010032AB flags 0x12010 body668/18: EDID6/36 OBND48 `29ffd6fe1effd900db002201` MODL106/48 PNAM296 `00000000` FNAM327 `0000` MNAM335 `01000040` WBDT345 `00`.

Independently parsed MAST: Fallout4 none; all other seven files have only Fallout4.esm. Require local installed E2E physical count, histogram, raw selected offsets/bytes, flags and namespace provenance, supported winner/physical inspection and known-field raw comparison (not whole-record equality). Keep older 188 unavailable, no mutation. Preserve existing public budgets, enum sizes and old tests. Synthetic negatives cover missing/duplicate/out-of-order/extended selected fields, width/NUL/framing/unsupported version/compression and one-byte-short budgets.

### NCK-44: independently observed legacy FURN evidence

Read-only independent GRUP/record traversal of the same installed Fallout4.esm (SHA-256 matched the verified stage 43 original). Exactly 188 uncompressed legacy physical FURN records, all with seven required selected normal singleton fields in the same relative order as v131: EDID first, OBND12, MODL, PNAM4, FNAM2, MNAM4, WBDT. Both strings have exactly one terminal NUL and no embedded NUL. WBDT is exactly 2 bytes for the single v74 record, exactly 1 byte for all 187 others. Preserve raw width, no inferred semantics. Raw flags vary; preserve existing active/inactive/blocked selection and physical tombstone rules rather than treating all physical records as active. No edit path, compressed or unobserved versions, speculative legacy layouts, or changes to unrelated records. Preserve v131 diagnostics and exact shared limits.

Observed legacy version histogram and one form ID per version: 74:1 (0004944E), 99:1 (000FFC0D), 101:1 (000B6F05), 103:1 (001159C8), 105:1 (0011AF4C), 106:7 (00127595), 109:6 (0017986C), 111:5 (00185257), 112:6 (0001968A), 116:1 (000299C2), 118:28 (00134DB4), 119:2 (0019CBB6), 120:3 (001B40BD), 122:1 (0010222F), 123:1 (001CC203), 124:4 (001D2AF8), 125:7 (001D33E2), 126:32 (001F056F), 127:7 (0020CE95), 128:8 (00225B6D), 129:59 (001E88C2), 130:6 (00225B70).

Four independent raw oracles (body size/subrecord count, flags, selected data offsets/widths):
- v74 0004944E body229/12 flags0: EDID6/24 OBND36 `000000000000000000000000` MODL54/31 PNAM129 `00000000` FNAM139 `0000` MNAM147 `01000040` WBDT157 `00ff`.
- v99 000FFC0D body204/12 flags0x20000000: EDID6/11 OBND23 `000000000000000000000000` MODL41/31 PNAM120 `00000000` FNAM130 `0000` MNAM138 `01000040` WBDT148 `00`.
- v125 001D33E2 body241/12 flags0x2010: EDID6/32 OBND44 `000000000000000000000000` MODL62/31 PNAM149 `00000000` FNAM159 `0200` MNAM167 `01000040` WBDT177 `00`.
- v130 00225B70 body287/12 flags0x10002010: EDID6/19 OBND31 `ecfff7ff00000f0009002400` MODL49/25 PNAM190 `00000000` FNAM200 `0000` MNAM208 `01000048` WBDT218 `00`.

Acceptance: compare all seven known raw fields across supported physical versions, respect version-gated WBDT width (including cross-width differences), never widen allowed legacy versions; preserve historical v131 behavior, typed budgets and enum sizes. Real installed E2E compares all 1271 physical FURN records via independent raw framing/namespace and verifies applicable selected fields, legacy histogram, unavailable statuses and all four oracles. Add synthetic negatives for width, malformed layout, unsupported versions, compression, NUL/order/cardinality/XXXX, availability, one-byte-short shared budgets and cross-version compare. No file mutation or game data distribution.

### NCK-45: independently observed FLOR evidence

All eight installed ESM SHA-256 hashes matched the preceding verified stage. 83 physical FLOR records, all v131, flags zero, uncompressed; counts Fallout4 53, DLCRobot 0, DLCworkshop01 0, DLCCoast 8, DLCworkshop02 0, DLCworkshop03 1, DLCNukaWorld 2, SimSettlements 19. All 83 have seven selected normal singleton fields in exact relative order EDID first, OBND12, MODL, PNAM4, FNAM2, PFIG4, SNAM4. Both EDID and MODL have exactly one terminal NUL and no embedded NUL. Body sizes 230–672 bytes, 11–23 subrecords. FULL is mixed raw 4-byte localized/inline layouts; leave it opaque along with MODT and all unselected fields. No EXE patch, source mutation, edit path, guessed semantics or game asset redistribution.

Physical oracles (raw FormID, body size/subrecord count; selected data offsets and widths; unambiguous raw fixed-width values):
- Fallout4 `001F24B5`, 427/18: EDID 6/23, OBND 35/12 `90ffa6fffcff610067001700`, MODL 73/37, PNAM 375/4 `cc4c3300`, FNAM 395/2 `0000`, PFIG 403/4 `b6241f00`, SNAM 413/4 `0c3d2200`.
- DLCCoast `0104DCB5`, 255/11: EDID 6/22, OBND 34/12 `e5fff2ffdbff09000e000200`, MODL 62/49, PNAM 203/4 `cc4c3300`, FNAM 223/2 `0000`, PFIG 231/4 `73e70401`, SNAM 241/4 `23a52300`.
- DLCworkshop03 `01004BD2`, 316/13: EDID 6/17, OBND 95/12 `e8fff1ff000018000f002300`, MODL 123/47, PNAM 264/4 `cc4c3300`, FNAM 284/2 `0000`, PFIG 292/4 `d34b0001`, SNAM 302/4 `c8240001`.
- DLCNukaWorld `0101CD25`, 251/11: EDID 6/20, OBND 32/12 `c6ffb9fff2ff3b003d005700`, MODL 60/47, PNAM 199/4 `cc4c3300`, FNAM 219/2 `0000`, PFIG 227/4 `24cd0101`, SNAM 237/4 `093d2200`.
- SimSettlements `0100A707`, 462/18: EDID 6/32, OBND 44/12 `a3ff6ffff8ff6b007c007200`, MODL 92/41, PNAM 406/4 `cc4c3300`, FNAM 430/2 `0000`, PFIG 438/4 `0e401c00`, SNAM 448/4 `4c2c2200`.

Acceptance: independent raw framing plus MAST namespace mapping across all 83 installed physical records, selected field equality and exact signed/byte widths, winner/physical raw comparison with no resolved semantics, preserve inactive/blocked/deleted/ignored/tombstone states, strict unsupported version/compression/malformed selected fields/cardinality/order/NUL/XXXX rejection, exact and one-byte-short budgets and unchanged shared type sizes/previous tests, explicit edit prohibition. Use public API and CLI test entry points. No changes outside the bounded FLOR selected field scope.

### NCK-46: independently observed GRAS evidence

All eight installed ESM SHA-256 hashes matched the preceding verified stage. 107 physical GRAS records, all v131, zero flags and uncompressed; counts in order Fallout4, DLCRobot, DLCworkshop01, DLCCoast, DLCworkshop02, DLCworkshop03, DLCNukaWorld, SimSettlements: 82, 0, 0, 10, 0, 0, 15, 0. All observed bodies have EDID, OBND, MODL, MODT, DATA in that exact order. Select four normal singleton fields EDID first, OBND12, MODL, DATA32. EDID and MODL end with exactly one NUL, no embedded NUL. Body 189-226 bytes, EDID15-32, MODL31-52; observed lengths are not arbitrary limits. MODT (68 or 80 bytes) and all unselected fields remain opaque; preserve valid unknown framing. No editing or inferred semantics.

Physical oracles (raw FormID, body size, data offsets/widths):
- Fallout4 `0023AD22`, body193: EDID6/17, OBND29/12 `eeffe7fffdff200012000800`, MODL47/34, DATA161/32 `0200373f4000803e07000000000000429a99993e8fc2753c0000204107000000`.
- DLCCoast `0100D821`, body226: EDID6/32, OBND44/12 `f0fff1ffffff10000f000900`, MODL62/52, DATA194/32 `0a003c3f0000803e00000000000000420000803ecdcc4c3d0000204105000000`.
- DLCNukaWorld `0100B8FE`, body196: EDID6/23, OBND35/12 `ddfff5fffdff340021001e00`, MODL53/31, DATA164/32 `03001e0000000000000000000000a0419a99993e9a99193e0000c84207000000`.

Acceptance: independent installed raw physical traversal and MAST mapping of all 107 records, selected-field and provenance equality, winner and physical raw comparison without inferred semantics, preserve availability states and strict budget/type sizes, reject unsupported versions, compression, nonzero flags, malformed selected widths/order/cardinality/NUL/XXXX, one-byte-short budgets and mutation. Preserve prior tests and exact API diagnostics for existing types. No original asset mutation or redistribution.

### NCK-47: independently observed MSTT evidence

Eight installed ESMs SHA-256 matched the preceding verified stage. 1316 physical MSTT: 1119 v131, uncompressed, counts Fallout4 764, DLCRobot 22, DLCworkshop01 0, DLCCoast 53, DLCworkshop02 0, DLCworkshop03 1, DLCNukaWorld 69, SimSettlements 210; all 197 legacy Fallout4 (126:86, 99:36, 122:32, 127:17, 130:12, 128:8, 129:2, 119:2, 120:1, 109:1). Four normal singleton selected fields in exact relative order EDID first, OBND12, MODL, DATA1. EDID 7-56 and MODL 14-94 bytes, single terminal NUL/no embedded NUL. Body 99-2108 bytes; observed sizes are evidence, not arbitrary bounds. All other fields remain opaque. No edit or inferred semantics.

Observed v131 raw flags/counts (hex): 0:773, 300:2, 10000:144, 200:8, 6000000:29, a000000:63, 8000000:30, 2000000:10, 90000:1, 800:1, 4000000:30, 100:3, 4010000:10, 8002100:2, 10200:9, 6010000:4. Only exact observed combinations; preserve existing physical availability and blocked/deleted/ignored/tombstone semantics, no bypass of these states or global header rules. Legacy unsupported; unobserved flags, malformed selected fields/layouts and compression reject.

Independent physical oracles (seq/header offset/raw FormID/flags/body/OBND bytes/DATA):
- Fallout4: 40081/0x100b7c9/0x249fe1/0x300/125/008000800080ff7fff7fff7f/00.
- DLCRobot: 1796/0xb0a9c/0x1010a69/0x10000/127/f0fef1fe18000e010e011800/01.
- DLCCoast: 3106/0x172fb5/0x104dc91/0x10000/334/9effddff000062003200b400/01.
- DLCworkshop03: 1022/0x8a30f/0x10053dc/0/274/d5fff5ffa4ff2b0011008300/01.
- DLCNukaWorld: 3974/0x1c4858/0x1055a4d/0/162/efffdfff97000d00e8ffa900/01.
- SimSettlements: 20333/0x146fea0/0x100723e/0x6000000/341/edffedff0000130013006100/01.

Acceptance: independently frame all physical MSTT records, sequence from TES4=0 excluding GRUP, MAST mapping, raw field and flag equality, preserve blocked states; independently count unsupported legacy, winner/physical raw comparison, malformed widths/order/cardinality/NUL/XXXX, compressed and unobserved-flag rejection, exact/one-byte-short budgets and unchanged common type sizes, no editing. Preserve existing APIs and regressions; use public API/CLI, update contracts and API/errors documentation. Installed Windows proof required, do not distribute ESMs or game assets.

### NCK-48: independently observed MSTT legacy evidence

Hash-matched Fallout4.esm contains 197 physical MSTT legacy records, all uncompressed and four normal singleton fields as v131: EDID first (8-41 bytes), OBND12, MODL (17-69 bytes), DATA1 in exact relative order; both strings have exactly one terminal NUL, none embedded. Body 95-484 bytes, observed counts and lengths are evidence not arbitrary bounds. Exact version whitelist 99,109,119,120,122,126,127,128,129,130, plus previously supported 131. Preserve exact v131 semantics and flag policy. Legacy flags must be exact observed version-specific combinations (hex flags: count):

| Version | Count | Flags and counts |
|---|---:|---|
| 99 | 36 | 10000:20, 0:15, 6000000:1 |
| 109 | 1 | 2000000:1 |
| 119 | 2 | 0:2 |
| 120 | 1 | 0:1 |
| 122 | 32 | 0:24, 10000:8 |
| 126 | 86 | 10000:41, 0:33, 10200:7, 4000000:2, 4010000:2, 200:1 |
| 127 | 17 | 0:8, 10000:4, 10200:4, 90000:1 |
| 128 | 8 | 10000:6, 10200:1, 0:1 |
| 129 | 2 | 10000:2 |
| 130 | 12 | 0:8, 10000:3, 4010000:1 |

Independent physical oracles in Fallout4 (version/seq/header offset/raw FormID/flags/body/OBND bytes/DATA):
- 130/40098/0x100c777/0x23d900/0/236/000000000000000000000000/01.
- 128/40121/0x100e3c3/0x21113d/0x10200/149/c3ffc3fffcff3d003d008d00/00.
- 127/40147/0x10102a3/0x1e32c3/0/233/aaff53ff0600aa0059004001/01.
- 126/40148/0x10103a4/0x1e2f2b/0/117/dafee3feedff13011d01ed00/01.
- 122/40178/0x1011cfe/0x1c989f/0/213/ceffcfff0000320031000100/00.
- 129/40360/0x102434e/0x1ad3f2/0x10000/155/29fc69fe0300eb03b5010300/01.
- 119/40411/0x102aeaa/0x19401e/0/125/000000000000000000000000/00.
- 120/40764/0x104277e/0xf9451/0/184/d6ffd1ff0000240020008500/01.
- 99/40819/0x1045e98/0xd51b2/0x10000/268/71ff71ffefff8f008f009101/01.
- 109/40990/0x10528e9/0x24855/0x2000000/146/d9ffedff0000280015004400/01.

Acceptance: all 1316 physical MSTT records independently framed, sequence TES4=0 excluding GRUP, MAST mapping, 1119 v131 and 197 legacy exact version/flag counts and selected bytes, 16 v131 combos unchanged, expected 1316 unique available and zero blocked based on unchanged non-FLST validation and no deleted/ignored flags, session counts 961,1106,1171 (including repeated base); legacy versus v131 cross-version raw compare including equal/different selected fields, no opaque equality or edits. Distinguish unsupported versions/flags, malformed widths/order/cardinality/NUL/XXXX, compressed, exact and one-byte-short budgets, unchanged common type sizes and all previous tests. Preserve blocked/deleted/ignored/tombstone rules for synthetic negative cases. Update API.md/API_ERRORS.md, reverse map and crate contracts, Windows E2E required; no game assets redistributed.

### NCK-49: independently observed SCOL v131 evidence

Independent raw traversal of eight SHA-256-matched installed ESMs counts 5955 physical SCOL records. 5946 v131: Fallout4 2608, DLCRobot 152, DLCworkshop01 3, DLCCoast 235, DLCworkshop02 0, DLCworkshop03 219, DLCNukaWorld 287, SimSettlements 2442. 9 unsupported legacy all Fallout4: v126 eight and v71 one. Source records are not redistributed.

All v131 uncompressed, body 127–43022 bytes. Ordinary singleton EDID first (4–62 bytes, exactly one terminal NUL), OBND12, MODL33–42 (exactly one terminal NUL) in that relative order. 70674 strictly alternating ONAM/DATA pairs total; ONAM4, DATA positive exact multiple of 28 (28–15848 bytes), 0–370 pairs per record; no XXXX anywhere. These observed lengths/counts are evidence, not arbitrary memory limits. Keep pair data raw and ordered; no guessed transform, reference semantics, editing or semantic inference. Other fields opaque. Require exact v131 flags, hex values and physical counts: 0:5769, 400:71, 10:61, 4000000:20, 8000000:18, 8000010:5, 2000000:2. Preserve existing deleted/ignored/tombstone/blocked behavior and storage locality safeguards.

Canonical MAST mapping across all signatures finds 5942 unique v131 keys and four duplicate v131 physical contributions; no cross-signature conflicts, none ignored/deleted. Expected typed availability 5942 available / zero blocked under the existing non-FLST contract; independent session available counts 2608 (Fallout4), 3500 (Fallout4 + DLCs), 5050 (Fallout4 + SimSettlements). Do not relax current shared budgets or grow existing public types; synthetic malformed pairs and budget exact/one-byte-short checks required.

Seven fixed v131 oracles (plugin; physical sequence / header offset / raw FormID / flags / body bytes / OBND hex / pair count / total DATA bytes):

- Fallout4: 37464/0xdb38e9/0x249df2/0/924/00fe00fef4ff080108020002/4/560.
- DLCRobot: 1644/0x75bf6/0x1011290/0/1818/3cff80fee0ff9e004f02f404/9/1568.
- DLCworkshop01: 591/0x47d33/0x2239cf/0/1069/cffff1ff5dff2d0038006602/8/224.
- DLCCoast: 2871/0x131b0b/0x1057127/0/473/50fe45fe3d00af01fb00a900/1/140.
- DLCworkshop03: 803/0x539cb/0x100207e/0/356/e0ffebff0000220025007d00/2/84.
- DLCNukaWorld: 3687/0x18985d/0x1056dbd/0/498/f4fe00ffe8ff0c0100037701/1/56.
- SimSettlements: 17891/0x103e56b/0x1002674/0/197/85ff6bffe6ff9400b800d100/2/56.

### NCK-50: independently observed SCOL legacy evidence

Independent raw traversal of SHA-matched installed Fallout4.esm found 2617 base SCOL records: 2608 v131 and nine legacy, eight v126 and one v71. All nine legacy records have flags zero, no compression or XXXX, ordinary fixed singleton EDID first (single terminal NUL), OBND12 all zero. v126 requires MODL33 (single terminal NUL), has no ONAM/DATA pair, body100-143; MODT16 and optional FLTR remain opaque. v71 has only EDID33 and OBND12, body57, no MODL or pairs. Preserve actual missing MODL, never synthesize empty bytes. Other versions remain unsupported. All nine physical raw oracles: form ID / version / record sequence / header offset / body size / EDID offset and length / OBND offset / MODL offset (if present):
- 000537C1 /126/37992/0xe7aebd/143/6,13/25/43
- 00115795 /126/38334/0xf05864/100/6,15/27/45
- 000854A0 /71/38687/0xf46568/57/6,33/45/absent
- 0006B7C9 /126/39242/0xf93a66/107/6,11/23/41
- 0006B7C7 /126/39243/0xf93ae9/107/6,11/23/41
- 0006B1C1 /126/39244/0xf93b6c/111/6,15/27/45
- 0006B19B /126/39245/0xf93bf3/111/6,15/27/45
- 0006AB16 /126/39247/0xf93f64/107/6,11/23/41
- 0006953F /126/39249/0xf942fe/111/6,15/27/45

Acceptance: exact v71/v126 allowlist with legacy flags zero; v131 contract and diagnostics unchanged; absent MODL in v71 must differ from present MODL in raw comparison, no pairs in either legacy version. Reject compression, unknown versions, malformed selected fields, wrong cardinality, width, order, NUL or XXXX; preserve opaque fields. Harden SCOL initial allocation estimate with checked arithmetic, including custom limits, without budget or public type growth. Independent installed E2E must validate all 5955 physical contributions, expected 5951 canonical keys, four overrides, zero blocked if confirmed by independent namespace scan, and exact prior pairs; sessions expected 2617/3509/5059, verify actual. No editing or inferred semantics, preserve old tests and real source hashes.

## Done

NCK-R05 ([Issue #19](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/19)): Done, verified source `2efea78`. Synthetic localization conflicts and invalidation only; 30 Debug + 30 Release focused passes, independent GO with 16 + 16 PASS, 43 Windows Release PASS. Eight known Linux-only locality/path failures per author profile excluded and corresponding Windows tests passed. No production or external API changes; no real BA2/native CK order claim.

✅ Stages 01–58 are accepted within their documented scope, not necessarily entire CK blocks. See [accepted implementation inventory](ROADMAP.md#accepted-implementation-inventory-do-not-reimplement), [API reference](API.md), [errors](API_ERRORS.md), and the current source. Stage 58: [Issue #18](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/18); verified source `5f3ab89`. 142 Debug + 142 Release focused passes including exact reruns, independent source GO (20 additional Debug checks), five exact Windows Release gates PASS, 16 original/cache hashes unchanged before and after each. 217 legacy and 123 v131 physical SOUN records; 34 observed legacy tuples; raw metadata only. Linux locality refusals excluded. Stage 57: [Issue #17](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/17); candidate `815a361`, API documentation correction `829f781`. 138 focused Debug + 138 Release PASS; independent runtime GO (19 + 19 PASS), documentation delta GO. Four required exact Windows Release gates plus additional sparse catalog gate PASS (91.17 s including original/cache SHA-256 checks); all 16 hashes unchanged before and after each. 123 SOUN v131 records in two exact layouts; 217 legacy explicitly unsupported, no audio or editing. Linux locality refusals excluded. Stage 56: [Issue #16](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/16); implementation `7fa5038`, corrected `d03fc08`. Initial candidate 120 Debug + 120 Release PASS, independent GO; Windows installed gate identified v127 DODT omission. Corrected candidate 121 Debug + 121 Release PASS, independent delta GO 13 + 13 PASS, four exact Windows Release checks PASS in 51.29 s; 16 original/cache hashes unchanged before/after each. All 512 physical TXST records verified across three supported selections, 351 legacy in 43 exact version/layout pairs and 161 v131. Linux locality refusals excluded. Stage 55: [Issue #15](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/15); implementation `465ef5b`, final correction `fce7f71`. 115 focused Debug + 115 Release PASS, independent GO with 115 + 115 PASS and 224 directional comparisons/profile, delta 7 + 7 PASS and independent 14 + 14 PASS. Four exact Windows Release checks PASS on final SHA, 16 original/cache hashes unchanged before/after each. Initial all-eight-plugin opening exceeded the existing form limit; final gate uses the three supported selections and checks their exact union of all 376 unique records (226 legacy + 150 v131), 56 attested legacy tuples, no edits. Stage 54: [Issue #14](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/14); verified implementation `040f996` and test-only correction `2859696`. 111 targeted Debug + 111 Release PASS, independent GO with 111 + 111 PASS, four exact Windows Release tests PASS, one strengthened installed CLI verification PASS; 16 original/cache hashes unchanged before and after each. 150 ADDN v131 physical records supported, 226 legacy unsupported, five exact raw layouts. Two Linux locality refusals per profile are not counted as passes. Stage 53: [Issue #13](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/13); source [`1f7d850`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/1f7d850085562b9bc1920ddb779f43638c20edb4), 98 targeted Debug + 98 targeted Release synthetic PASS; independent GO with 98+98 targeted checks, four exact Windows Release checks PASS, 16 source/cache hashes unchanged before/after each. Two Linux file-backed locality refusals per profile are not counted as passes; Windows checks cover the required locality cases. 161 TXST v131 physical records supported, 351 legacy unsupported, 16 exact layouts, no edits or inferred semantics. Stage 52: [Issue #12](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/12); verified implementation `ae67a0d` and [test/documentation correction `132610a`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/132610a6cdcaa6334751e62be8068ea6dd1a49b9). Focused cloud 76 Debug + 76 Release passed, correction 2 Debug + 2 Release passed; independent review 76 + 76 and final targeted 2 + 2 passed. Initial installed catalog test failed due to missing pagination and was corrected without production changes; two Linux file-backed refusals resolved by Windows verification. Final three exact Windows Release tests passed, 16 hashes stable before and after each. One available TREE v126 per selection, zero blocked/overrides, six ordered raw fields, read-only and no inferred semantics. Full regression deferred to checkpoint. Stage 51: [Issue #11](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/11); independently reviewed implementation `7f38f46`, final test-only strengthening [`3b66fab`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/3b66fab84332e91b442ab5fc033bf9b22af82699). Full regression 518 Debug + 518 Release + 64 installed E2E = 1100 PASS on unchanged production source; two exact focused Release CLI tests passed after strengthening ordered raw assertions, 29 hashes unchanged on both runs; independent GO. Five physical DEBR v131 keys, five available in each selection, zero blocked or overrides, 31 ordered DATA/MODT pairs, observed 40/68 and 33/80 widths; no edits or inferred semantics. Stage 50: [Issue #10](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/10); implementation `418a490`, final oracle and API corrections [`9adccbc`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/9adccbcfbc2cb7e605823735aca74dcffb0039d8); 504 Debug + 504 Release + 62 installed E2E = 1070 PASS, 29 source/copy/evidence hashes unchanged; independent GO. All 5955 physical SCOL records (5946 v131, 8 v126, 1 v71) and 5951 unique available keys, four overrides, zero blocked, 70674 ordered raw pairs. Legacy versions pairless; v71 MODL absent; no edits or inferred semantics. Stage 49: [Issue #9](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/9); verified source [`22e85a9`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/22e85a9f814dc719cdd1d2add75df499ba642454), 498 Debug + 498 Release + 62 installed E2E = 1058 PASS, 29 source/copy/evidence hashes unchanged; independent GO. 5946 physical SCOL v131 contributions, 5942 available unique keys, 0 blocked, four overrides and 70674 ordered raw ONAM/DATA pairs, EDID/OBND/MODL selected, nine legacy unsupported; no editing or inferred semantics. Stage 48: [Issue #8](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/8); implementation `6d4c6d4`, final corrections [`edc4d8b`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/edc4d8ba6df3a00f75f7423b3e3f69cf4785456c), 488 Debug + 488 Release + 60 installed E2E = 1036 PASS, 29 source/copy/evidence hashes unchanged; independent GO. All 1316 physical MSTT records (1119 v131 and 197 legacy across 10 observed versions) available, 0 blocked, four selected raw fields, cross-version read-only comparison; no edit or inferred semantics. Stage 47: [Issue #7](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/7); verified implementation `b267684` and final test correction [`3c1d6e7`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/3c1d6e72949e95820dbb996750946bc532b878ae), 483 Debug + 483 Release + 60 installed E2E = 1026 PASS, 29 source/copy/evidence hashes unchanged; independent GO. All 1119 physical MSTT v131 decoded within four selected raw fields, 197 legacy explicitly unsupported; no editing or inferred semantics. Stage 46: [Issue #6](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/6); verified implementation `e6874a2` and final test correction [`7219476`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/721947694d75cd4d46bf68559ffcb29d823350be), 469 Debug + 469 Release + 58 installed E2E = 996 PASS, 29 source/copy/evidence hashes unchanged; independent GO. All 107 physical GRAS v131 records inspected within four selected raw fields; no editing or inferred semantics. Stage 45: [Issue #5](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/5); verified [implementation `8b1ae17`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/8b1ae1702905a4af1f6321590cb1980d44129150) and final [review corrections `933d3b5`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/933d3b5df3069721054c86e463fa6db007aa066f), 455 Debug + 455 Release + 56 installed E2E = 966 PASS, 29 source/copy/evidence hashes unchanged; independent GO, both P3 corrections verified. All 83 physical FLOR v131 records inspected within seven selected fields; no editing or semantic interpretation. Stage 44: [Issue #4](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/4); verified [implementation `24e3b68`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/24e3b68402fe6ff9adb508f00732e86830725491) and final [documentation `7853035`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/78530357fd2630143d74cfd41db0e54a097802aa), 441 Debug + 441 Release + 54 installed E2E = 936 PASS, 29 source/copy/evidence hashes unchanged; independent source GO, documentation findings resolved. 1271 physical FURN records (1083 v131 plus 188 legacy), exact 22 observed legacy versions, seven selected raw fields with v74 WBDT width 2 bytes and 1 byte in all other supported versions; no editing or inferred field semantics. Stage 43: [Issue #3](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/3); verified [implementation `579cdf9`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/579cdf91be753792e511df0595dded8e57187be2) and [API documentation correction `947fe36`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/947fe36f9035d694b34bb923a93ae48b38024dc2), 435 Debug + 435 Release + 54 installed E2E = 924 PASS, 29 source/copy/evidence hashes unchanged; independent source GO and documentation findings resolved. 1083 FURN v131 records inspected, 188 legacy unsupported; read-only selected fields, no edit path. Stage 42: [Issue #2](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/2); verified [implementation `e4c864d`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/e4c864dca04a545aa279e4364581036013d619cf) and [API documentation correction `aa13df1`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/aa13df1c6e5afaf935fd37cf1ceeaf9cd315cbb6), 419 Debug + 419 Release + 52 installed E2E = 890 PASS, 29 source/copy/evidence hashes unchanged; independent GO. 725 physical CONT records (701 v131 and 24 observed legacy), four raw selected fields on legacy, verified cross-version comparison, no inventory semantics or edit. Stage 41: [Issue #1](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/1); verified [commit `dec692c`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/dec692cf25a46a7eafe6632f2cabf35f543da55e), 393 Debug + 393 Release + 52 installed E2E = 838 PASS, 19 hashes unchanged. 701 v131 CONT inspected and 24 unsupported legacy counted; no inventory semantics or edit. Stage 40: `37a7fc1`, 818 checks PASS.

For every accepted task, update this queue and the roadmap, include the verified commit and test results, and keep the remaining limitations visible. Never claim the full block is done merely because selected fields are readable.

## NCK-51 independently observed DEBR v131 evidence

Read-only scan of eight SHA-256-matched installed ESMs (Fallout4.esm, six DLC ESMs, SimSettlements.esm). Five physical DEBR records, all Fallout4.esm v131, flags 0, uncompressed. One leading EDID (12–20 bytes, single final NUL) followed by contiguous ordered DATA/MODT pairs (31 pairs total). Exact observed width pairs: DATA40/MODT68 and DATA33/MODT80; no other widths or versions observed. Keep payloads raw and ordered, do not infer semantics or permit editing. No XXXX observed. Canonical MAST-based keys were independently checked across all record signatures in all eight ESMs: five unique Fallout4.esm DEBR keys, no overrides or type conflicts. Expected availability under existing contract: five available, zero blocked in each Fallout4-only, Fallout4+DLC, and Fallout4+SimSettlements selection. Zero-based record sequence includes TES4 at index 0.

| Raw FormID | Record sequence | Header offset | Body bytes | EDID bytes | Pairs | DATA/MODT widths | SHA-256 of record body |
|---|---:|---:|---:|---:|---:|---|---|
| 000C1C14 | 1514238 | 0x1352B20F | 861 | 15 | 7 | 40/68 | `25dc66dedc80b23fce4e1338fbbe56a4b3dac5a9354b4a4d545832d87423b8c0` |
| 000C1C13 | 1514239 | 0x1352B584 | 623 | 17 | 5 | 40/68 | `f4ef8bb646e06b3bcb3af33f4599d99bfe40f4674555565b6f65de9b6b1a6366` |
| 000C1C12 | 1514240 | 0x1352B80B | 1338 | 12 | 11 | 40/68 | `aff4350dca8a008c9174bee750763dc878b62f3964478166513fa2d30ed19401` |
| 0003E252 | 1514241 | 0x1352BD5D | 526 | 20 | 4 | 33/80 | `2ff6888ff16f3162ef7108f1996a35bd97a24d88841fe88f3b9d4180bffa504c` |
| 0003E24C | 1514242 | 0x1352BF83 | 522 | 16 | 4 | 33/80 | `09bc912d29c7bbe304343b33fa9f2e498bed16625dc8ac2bdb6086ec21cbb6f1` |

Baseline Fallout4.esm SHA-256: `A3FA1E66D75F80F33F864BF471D25B27F48C1CDBB97ACB55C4DF83B64CCEE1D9`. All direct fixtures are legally installed and are not redistributed. Require independent review, preservation of existing tests and contracts, negative and exact/one-byte-over budget tests, and installed E2E across verified read-only/copy fixtures before accepting.

## NCK-52 independently observed TREE v126 evidence

Independent read-only scan of eight SHA-256-matched installed ESMs: one physical TREE, canonical Fallout4.esm:004D13, no overrides or type conflicts. Version 126, flags 0, uncompressed, zero-based sequence 46446, header offset 0x13732D7, body 174 bytes, SHA-256 `dc1831828059ed893b8644c7779c2ac15558fab957e6dd787b19a893b69209a3`. Exact ordered singleton normal fields: EDID12 (one terminal NUL), OBND12 (all zero), MODL46 (one terminal NUL), MODT16, PFPC4, CNAM48; no XXXX. EDID and MODL use the existing bounded terminal-NUL contract; observed string lengths are evidence, not new fixed-width rules. Keep all selected fields raw; no semantics, unsupported versions, editing or width inference.

| Field | Observed bytes | SHA-256 |
|---|---:|---|
| EDID | 12 | `818c4980715692e399e58bfe16ac4822dc0d32af63efbed716ed8b4d46cf12d7` |
| OBND | 12 | `15ec7bf0b50732b49f8228e07d24365338f9e3ab994b00af08e5a3bffe55fd8b` |
| MODL | 46 | `d57381676550833be57fd58ac487be4648ddf14c027dbeaa0c0a8b51ac406c40` |
| MODT | 16 | `59d5966c96af7ecad5c9d2918d6582d102b2c67f6b765ea28ac24371ab4f93be` |
| PFPC | 4 | `df3f619804a92fdb4057192dc43dd748ea778adc52bc498ce80524c014b81119` |
| CNAM | 48 | `1d580f6cc080dcf710522f246c71dd4c7c99b6757acbc6a5b65df5d2ec1a421e` |

Require one available and zero blocked in each of three fixture selections, verified independent provenance and raw bytes, strict unsupported version/flags/framing/order/width/NUL/budget negatives, preserved prior diagnostic and test contracts. Follow TESTING.md: focused cloud Debug/Release synthetic checks and affected Windows Release catalog/CLI E2E using the verified immutable ESM cache. No game assets distributed.

### NCK-53 verification plan

Base `063badc2548ac11957fb1fb8a932bffa63f3f6da`. Issue #13 assigned to the maintainer with no overlapping issue or PR at claim. Test ck-fields dispatch, ck-document winner/physical inspection and comparison, and dependent ck-cli rendering and scripts. Run locked offline checks and focused Debug and Release txst, tree, debr, scol, stat, typed inspection/version and GMST raw budget regressions. Preserve shared outcome sizes, exact errors and read-only state. Require Windows Release file-backed script, installed CLI and exhaustive paged catalog on verified single-link ESM copies, with originals and cache hashes checked before and after. Expected physical/available/unsupported totals are 382/31/351 base, 511/160/351 with DLC and 383/32/351 with SimSettlements.

## TXST v131

The independent read-only scan of eight SHA-256-matched installed ESMs found 512 physical TXST records. All 351 legacy records are in Fallout4.esm and remain unsupported. The 161 v131 records have zero flags, no compression, ordinary singleton fields and bodies of 62–378 bytes. Canonical MAST mapping across all signatures showed no TXST overrides, duplicate keys or cross-signature conflicts.

| Source in load order | v131 |
|---|---:|
| Fallout4 | 31 |
| DLCRobot | 1 |
| DLCworkshop01 | 0 |
| DLCCoast | 37 |
| DLCworkshop02 | 17 |
| DLCworkshop03 | 1 |
| DLCNukaWorld | 73 |
| SimSettlements | 1 |

Physical / available / unsupported totals are 382 / 31 / 351 for base, 511 / 160 / 351 for base with DLC and 383 / 32 / 351 for base with SimSettlements. These are scan expectations for Windows verification.

EDID and OBND (12 bytes) lead every layout. DNAM (2 bytes) is mandatory. DODT (36 bytes) occurs 141 times and MNAM occurs 52 times. The counts for TX00, TX01, TX02, TX03, TX04, TX05 and TX07 are 106, 98, 1, 6, 4, 1 and 79 respectively. EDID, MNAM and TX strings have one terminal NUL and no embedded NUL. No fixed string widths or body range are inferred. Preserve physical order and raw bytes without path interpretation. Exclude TX06, XXXX, edits, semantic decoding, other versions and all other layouts.

| Suffix after EDID OBND | Observations |
|---|---:|
| `TX00 TX01 TX07 DODT DNAM` | 52 |
| `DODT DNAM MNAM` | 49 |
| `TX00 TX01 DODT DNAM` | 22 |
| `TX00 TX01 TX07 DNAM` | 13 |
| `TX00 TX07 DODT DNAM` | 7 |
| `TX00 TX01 TX03 TX07 DODT DNAM` | 3 |
| `DNAM MNAM` | 3 |
| `TX00 TX01 TX03 DODT DNAM` | 2 |
| `TX00 TX01 TX04 DODT DNAM` | 2 |
| `DNAM` | 2 |
| `TX00 TX01 TX04 TX07 DODT DNAM` | 1 |
| `TX00 TX01 TX04 TX02 TX07 DNAM` | 1 |
| `TX00 DODT DNAM` | 1 |
| `DODT DNAM` | 1 |
| `TX00 TX01 TX05 TX07 DODT DNAM` | 1 |
| `TX00 TX01 TX03 TX07 DNAM` | 1 |

Sequence numbers include TES4 at index zero. Hashes cover body bytes only.

| File | Raw ID | Sequence | Header | Bytes | SHA-256 |
|---|---|---:|---|---:|---|
| Fallout4 | `00247ABE` | 7436 | `0x926de` | 117 | `51e81ffd340620f8899deae228af8a6ff8322746754ff508d802002e4673f835` |
| Fallout4 | `002402D0` | 7437 | `0x9276b` | 181 | `3b1a3f548e4a644a386c0c191d410d8e38c8a89a08aebd19a0eb1bb9c9323b79` |
| Fallout4 | `0010742F` | 7663 | `0x9caf7` | 279 | `c3ab4429865c211db62b3287f7fe48167aa587cbd019151062da7d936c6442be` |
| DLCNukaWorld | `010383B0` | 449 | `0xc168` | 62 | `93ac3c7826cfe5d9d3584fbba6e229405c28ab597aff908e8bbeee604a4e3453` |
| SimSettlements | `0101170F` | 630 | `0x1049d` | 222 | `a5fa6fddc502cf182e8e653e0861453be9f4f1289bce676dbe84d0166840c14e` |

Fallout4 sequences 7436 and 7437 use suffixes DODT DNAM MNAM and TX00 TX01 DODT DNAM respectively. DLCNukaWorld sequence 449 has only DNAM after OBND. Fallout4 sequence 7663 preserves EDID14 OBND12 TX00/35 TX01/35 TX04/48 TX02/50 TX07/35 DNAM2. TX04 precedes TX02. Their payload SHA-256 values are `fef47bf3602a81911eff66c9ae9268a560d1ef3d56f81f2b8cc973a5c9d57e37` and `e957ee2cb78aec1311bd34afadfd2f171f2bbebdd0a15a3e6b2e618db040cf9d` respectively.

### NCK-53 candidate checks

Focused cloud runs from `rust-loader` on this branch. Formatting (`cargo fmt --manifest-path <crate>/Cargo.toml -- --check`) and `cargo check --manifest-path <crate>/Cargo.toml --locked --offline --tests` passed for all three crates. Commands below show Debug. Repeat with `--release` immediately after `cargo test` for Release.

```sh
cargo test --manifest-path ck-fields/Cargo.toml --locked --offline --lib -- txst tree_tests debr scol stat_tests typed_inspect
cargo test --manifest-path ck-document/Cargo.toml --locked --offline --lib -- txst tree_tests debr_tests scol_tests stat_tests typed_inspector typed_version raw_data_public_budget_boundary
cargo test --manifest-path ck-cli/Cargo.toml --locked --offline --bin ck-cli -- typed_version_cli typed_inspect_cli
cargo test --manifest-path ck-cli/Cargo.toml --locked --offline --test gmst_cli -- --exact txst::txst_script_read_only
```

Per profile, passed/failed/ignored counts were 38/0/0, 40/0/7, 20/1/0 and 0/1/0 respectively. Both file-backed failures stopped at open with `ImmutabilityUnproven` and `NonLocalOrUnknownStorage` (Unknown). The three existing tests `gmst_string_tests::raw_data_public_budget_boundary`, `stat_tests::stat_preserves_gmst_raw_limits` and `typed_version_regression_tests::gmst_raw_data_shared_budget_and_presence` also passed separately with `--exact` in each profile. No full regression or installed ESM run in cloud.

Pending Windows Release commands from repository root, one pass required per command. Use the verified eight-file `CK_CLI_DATA` cache sequentially per [TESTING.md](TESTING.md). Check cache and original SHA-256 manifests before and after each installed run.

```powershell
cargo test --manifest-path rust-loader/ck-document/Cargo.toml --release --locked --offline --lib -- --ignored --exact txst_tests::installed::installed_txst_catalog_read_only --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test gmst_cli -- --ignored --exact txst::installed_txst_read_only --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test gmst_cli -- --exact txst::txst_script_read_only --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --bin ck-cli -- --exact typed_version_cli::tests::cli_document_script_scenario_runs_typed_version_commands --test-threads=1
```

Independent review and successful Windows checks remain required before acceptance.

### NCK-54 verification gates

Candidate base `07b8f136ecfddbaf9226bf297397645dc192fe0d`. For the new [ADDN field scope](reverse.md#addn-v131), run locked offline crate-specific format/check and Debug/Release filters: ck-fields (ADDN, TXST, TREE, DEBR, SCOL, STAT, typed inspection), ck-document (same typed families, typed inspection/versions, GMST public budget), ck-cli (typed winner/version dispatch and ADDN script). Preserve all prior assertions. Keep the active-claim status until the exact candidate passes independent review and all required Windows Release checks. Do not run the deferred full regression just for this stage.

Windows, from repo root; use the verified `CK_CLI_DATA` cache and check original and cache manifests before and after the file-backed checks. Expect exactly one test per command:

```powershell
cargo test --manifest-path rust-loader/ck-document/Cargo.toml --release --locked --offline --lib -- --ignored --exact addn_tests::installed::installed_addn_catalog_read_only --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test gmst_cli -- --ignored --exact addn::installed_addn_read_only --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --test gmst_cli -- --exact addn::addn_script_read_only --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --release --locked --offline --bin ck-cli -- --exact typed_version_cli::tests::cli_document_script_scenario_runs_typed_version_commands --test-threads=1
```

Acceptance: independent Astra 6.3 High GO; four exact Windows Release gates passed in 50.79 s on `040f996`. P3 installed CLI sequence checked independently at physical offset 0x13603425 (sequence 1515947); test-only correction `2859696` passed formatting and the exact installed CLI Release test. All 16 original/cache hashes remained unchanged; full regression deferred to stage 60.

### NCK-55 verification gates

From base `d4ecff82553377e420241504b97a63931b30b30b`: exercise every attested legacy tuple, disallowed intersections, shared storage limits and v131 compatibility in ck-fields, ck-document and ck-cli. Use the stage 54 focused selections and all four exact Windows Release commands above. The installed document gate checks 376 unique identities across eight plugins through the union of three supported selections (base, base + six DLCs, base + SimSettlements); the combined eight-plugin session exceeds the existing 2,200,000-form profile limit. It checks exact raw sequences, offsets, independent payload hashes, ordered bytes, per-version layout counts and winner/side comparisons. The installed CLI gate covers its historical v131 anchor plus v72, v122 and v128. Check original and cache manifests before/after. Full regression remains due at stage 60 unless a critical shared change intervenes. Acceptance requires independent review and actual Windows checks.

Acceptance: original candidate `465ef5b` received independent GO; Windows opening all eight plugins simultaneously exceeded the existing 2,200,000-form profile limit. Final correction `fce7f71` preserves the limit, tests the three supported selections and verifies their exact union, corrects both P3 findings. Independent delta GO, four exact Windows Release tests PASS in 57.04 s; all 16 original/cache hashes unchanged. Full regression due at stage 60.

### NCK-56 verification gates

Base `3f08b1eb6f4b3ef113678529b33f728f89be2afa`; tested surface: ck-fields version/header/layout dispatch, ck-document winner/physical inspection and cross-version comparison, ck-cli script and rendering. Preserve v131 layout/error behavior and established raw GMST/STAT budgets. Expect 382/511/383 available in the three supported Windows selections, exact union 512; compare every physical field with independent source framing, check per-version/per-order counts and seven legacy digest anchors. Run the same four exact Windows Release commands as stage 53, with all original/cache hashes checked before and after each. Independent review, Windows and publication are separate gates. Full regression remains due at stage 60.

Acceptance: candidate `7fa5038` failed the Windows catalog test on v127 DODT before DNAM; corrected `d03fc08` preserves all other layouts, adds a regression and seventh raw digest anchor. Independent delta GO and four exact Windows Release gates PASS in 51.29 s; all 16 original/cache hashes unchanged. No edits or inferred semantics. Next full regression at stage 60.

### NCK-57 verification gates

Candidate base: `3813455`. Cloud: run focused ck-fields / ck-document / ck-cli tests in Debug and Release, including SOUN and existing typed-inspection, comparison and GMST/STAT budget cases. Do not treat a Linux filesystem trust refusal as a passing file-backed test.

Windows Release: verify original and reusable cache SHA-256 manifests before and after the following exact gates (one executed test apiece). Use `--locked --offline` and `--test-threads=1`.

| Crate / target | Exact test | Mode |
|---|---|---|
| ck-document / lib | `soun_tests::installed::installed_soun_catalog_read_only` | installed, `--ignored` |
| ck-document / lib | `soun_tests::installed::sparse_soun_between_empty_catalog_pages` | additional synthetic pagination |
| ck-cli / gmst_cli | `soun::installed_soun_read_only` | installed, `--ignored` |
| ck-cli / gmst_cli | `soun::soun_script_read_only` | synthetic file |
| ck-cli / bin ck-cli | `typed_version_cli::tests::cli_document_script_scenario_runs_typed_version_commands` | document script |

Acceptance also requires independent review. Keep the installed profile limit: use base only, base + six DLCs and base + SimSettlements separately.

Acceptance: runtime candidate `815a361` GO, documentation `829f781` delta GO; all four required Windows Release gates plus sparse catalog passed (five total). 16 source/cache SHA-256 values unchanged before and after each. Full regression due at stage 60.

### NCK-58 verification gates

Candidate base: `7778d4180c3b8317f3420a4d3f720e9c87bbe16a`, branch `feat/nck-soun-legacy`, [Issue #18](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/18) (**Done**). Cloud: formatting, check, and focused Debug + Release locked tests for `ck-fields`, `ck-document`, and `ck-cli`, covering all 34 observed legacy SOUN tuples + 2 v131 layouts, negative malformed/order/width/XXXX/flags/repeats/unsupported-pair checks, legacy/legacy and legacy/v131 comparisons in both directions, and preserved GMST/STAT budget regressions. Linux file-backed storage trust refusals are expected and not counted as functional passes.

Passed Windows Release gates (supervisor run; verified all 16 original and reusable `CK_CLI_DATA` cache SHA-256 manifests before and after each check, `--locked --offline --test-threads=1`, one executed test apiece):

| Crate / target | Exact test | Mode |
|---|---|---|
| ck-document / lib | `soun_tests::installed::installed_soun_catalog_read_only` | installed, `--ignored` (verifies all 340 physical SOUN records across base 221, base+DLC 339, base+Sim 222; 123 v131 + 217 legacy across 34 tuples; 6 v131 + 7 legacy anchors) |
| ck-document / lib | `soun_tests::installed::sparse_soun_between_empty_catalog_pages` | synthetic pagination |
| ck-cli / gmst_cli | `soun::installed_soun_read_only` | installed, `--ignored` (v131 anchor + 7 legacy anchors) |
| ck-cli / gmst_cli | `soun::soun_script_read_only` | synthetic file (v131, v112 REPT8, v113 REPT9, v57 bare) |
| ck-cli / bin ck-cli | `typed_version_cli::tests::cli_document_script_scenario_runs_typed_version_commands` | document script |

Independent source review GO, 5/5 Windows Release E2E PASS, and verified publication in main/feature at `5f3ab89`. Full regression remains due at stage 60.

### NCK-R05 verification gates

Candidate base: `25f503a2cf39672c1955a812babeaee1622c9d3c`, branch `feat/nck-r05-localization-conflicts`, [Issue #19](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/19) (**Done**, source `2efea78`). Scope: bounded synthetic localization resource conflict integration tests in `ck-strings` (`tests/localization_conflicts/`) covering loose source plus two synthetic general BA2 archives (`GNRL` v1 uncompressed and v8 zlib-compressed) at the same localized table path (`STRINGS`/`DLSTRINGS`; `ILSTRINGS` scoped/missing-family checks), ambiguity without explicit precedence, distinct winning bytes/source identity/provenance across standalone precedence policies and attachment orderings (including filename vs attachment-order distinction), stale table/bind/lookup invalidation after selection and language changes, and no implicit alternate language or family fallback. No production source or external API changes (`API.md`, `API_ERRORS.md`, `ck-resources/CONTRACT.md`, and `ck-strings/CONTRACT.md` verified unchanged).

Cloud: passed formatting, check, and focused locked offline Debug + Release tests on `ck-strings`, `ck-resources` (non-Windows-storage synthetic suites; report known Linux storage/path refusals separately per `PORTABILITY.md`), and directly affected localization dependents (`ck-session` `tables`, `ck-document` `gmst_string_tests`).

Applicable Windows Release gates (supervisor run; `--locked --offline --test-threads=1`):

| Crate / target | Exact test / target | Mode |
|---|---|---|
| ck-strings / localization_conflicts | `--test localization_conflicts` | synthetic (3 tests, Windows parity) |
| ck-strings / strings_contract | `--test strings_contract` | synthetic (13 tests, Windows parity) |
| ck-resources / full synthetic suite | `cargo test --release --locked --offline --manifest-path rust-loader/ck-resources/Cargo.toml` | synthetic file-backed + locality/case checks not runnable on Linux |
| ck-strings / installed_tables (optional parity if real BA2 corpus mounted) | `installed_base_and_far_harbor_tables` | installed, `--ignored` (`CK_STRINGS_FO4_DATA`; verify archive hashes before/after; no production change) |

Independent source review GO (16 Debug + 16 Release PASS); author 30 Debug + 30 Release PASS with one optional ignored installed test/profile and eight known Linux locality/path failures/profile reported separately. Windows Release passed all 43 synthetic checks (3 localization conflicts, 13 string contract, 27 resource tests); optional installed parity was not run and no real game assets were used. Full regression remains due at stage 60.

### NCK-59 verification gates

Candidate base: `a261e52dfdac6a12066541cb690b4bf05249327b`, branch `feat/nck-sndr-v131`, [Issue #20](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/20) (**Done**; accepted source `da7eb76e8851fea83c42ca5f2eec467a84dde315`). Scope: Fallout 4 `SNDR` form version 131 read-only raw metadata inspection and comparison across `ck-fields`, `ck-document`, and `ck-cli` (`EDID`, `CNAM`, individually optional `GNAM`/`ONAM`/`LNAM`, preserved physical order and bounded opaque subrecords including `ANAM`, `DNAM`, mixed-width `BNAM`, `CTDA`; no audio decoding/playback, semantics, legacy versions, or editing). See [aggregate evidence and limitations](reverse.md#sndr-v131-raw-metadata-only).

Cloud: run formatting (`cargo fmt -- --check`), compilation check (`cargo check --locked --offline --tests`), and focused locked offline Debug + Release tests for `ck-fields`, `ck-document`, and `ck-cli`, covering `SNDR`, adjacent typed families, earlier typed API regressions, and exact GMST/STAT shared-budget gates. Linux file-backed storage trust refusals are reported separately and never counted as functional passes.

Passed Windows Release gates (supervisor run; verify all 16 original and reusable `CK_CLI_DATA` cache SHA-256 manifests before and after each check, `--locked --offline --test-threads=1`, one executed test apiece):

| Crate / target | Exact test | Mode |
|---|---|---|
| ck-document / lib | `sndr_tests::installed::installed_sndr_catalog_read_only` | installed, `--ignored` (verifies all 4,440 physical v131 SNDR records across base 2,311, base+6 DLCs 4,263, base+SimSettlements 2,488; independent framing, cardinality, aggregate counts, explicit outlier check, and 3,164 legacy physical versions unavailable) |
| ck-document / lib | `sndr_tests::installed::sparse_sndr_between_empty_catalog_pages` | synthetic pagination |
| ck-cli / gmst_cli | `sndr::installed_sndr_read_only` | installed, `--ignored` (independently selected Fallout4.esm, DLCRobot.esm, and SimSettlements.esm SNDR v131 records via CLI) |
| ck-cli / gmst_cli | `sndr::sndr_script_read_only` | synthetic file |
| ck-cli / bin ck-cli | `typed_version_cli::tests::cli_document_script_scenario_runs_typed_version_commands` | document script |

Author (Neon High): 154 Debug + 154 Release PASS, two Linux file-backed trust refusals per profile excluded. Independent source review: 38 + 38 PASS, NO-GO for test-oracle defects only; test-only correction `9f8b281` got delta GO (8 + 8 PASS), then Windows found a v131-versus-legacy oracle count mismatch. Test-only correction `da7eb76` got delta GO (6 + 6 PASS), four root regression runs per correction also passed. Final Windows: all five gates PASS, 16 original/cache hashes unchanged before and after each. 7,604 unique physical SNDR records: 4,440 v131 supported within declared fields, 3,164 legacy explicitly unavailable (all in base). Full regression remains due at stage 60.

### NCK-60: observed legacy SNDR raw metadata

Base `153289e`, isolated branch `feat/nck-sndr-legacy`. Coordination: [Issue #21](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/21) was registered after private implementation and verified regression, before integration. See the [independent structural evidence](reverse.md#sndr-legacy). Changed surfaces: ck-fields header/version, selected layout and raw payload; ck-document winner, historical inspection, directional compare and budgets; ck-cli read-only rendering. Preserve v131 and the absence of an editor ID for the single CNAM-only legacy tuple. No mutation or audio behavior.

Run focused Debug/Release SNDR, adjacent SOUN, raw GMST/STAT boundary and shared CLI checks; the full seven-crate regression plus complete installed E2E in TESTING.md is mandatory at stage 60. Retain the five exact stage-59 Windows Release commands above: the installed document gate now checks the 3,164 legacy records, exact 109 structural counts, 4,440 v131 records and their unchanged preexisting oracles. The installed CLI gate additionally samples all five legacy shapes. Hash all originals/cache before and after; retain no proprietary assets in Git. Independent review, Windows validation, full regression and publication are separate gates.

Acceptance: exact source `11d9227` received independent Astra 6.2 High Sub GO. Full regression: 651 Debug + 651 Release + 77 installed E2E = 1,379 PASS; 18 fmt/check gates; 26 original/cache/evidence hashes unchanged. Linux locality/path refusals were covered by corresponding successful Windows tests, not counted as Linux passes. 3,164 legacy physical records in 70 observed versions and 109 exact tuples, with 4,440 v131 records (7,604 total); no audio semantics, playback or editing.

### NCK-61: R07C synthetic resource paths

Coordination: [Issue #22](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/22), registered after private implementation and independent review, before integration. Branch `feat/nck-resource-path-portability` is reconciled onto published stage 60 `bc8722b`. Exact tested candidate `d5fe19e` changes only synthetic fixture paths and tests. Production resource lookup, strict source proofs, APIs and assertions are unchanged. [Reproduction and outstanding Linux boundaries](PORTABILITY.md#nck-61--r07c-synthetic-resource-paths).

Verification: independent Astra 6.2 High Sub review confirmed the five new checks in both profiles and the four outstanding Linux failures; Windows Release `ck-resources` on exact `d5fe19e` passed 32 tests (zero failed or ignored). This scope uses generated test fixtures only and requires no installed game files. The subsequent integrated chain through NCK-65 also passed the full installed Windows regression. The Linux stale preview defect is separate R07B work; strict Linux file-backed guarantees remain unsupported. No production portability claim follows from this fixture-only task.

### NCK-62 Unix preview identity

[Issue #23](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/23) covers detection of a different device/inode pair even when size and modification time match. The private integration preserves the Rust tree from `b27b457`. Linux synthetic Debug and Release each passed 60 checks with four existing strict failures. [Failure details and reproduction](PORTABILITY.md#nck-62-unix-preview-identity). R07B remains open beyond this bounded change. Standalone Windows Release on `b27b457`: 61 PASS (3 PAL, 26 IO, 32 resources), zero failed or ignored. The complete later-chain installed Windows E2E evidence is recorded separately, not counted as stage-62 standalone tests.
