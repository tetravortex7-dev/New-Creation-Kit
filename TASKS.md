# Development task queue

This queue complements the [full functional roadmap](ROADMAP.md). It tracks work items, not whole functional blocks. Please check both this file and [open GitHub Issues](https://github.com/tetravortex7-dev/New-Creation-Kit/issues) before starting. A high-level block can have partial coverage even when an individual work item is done.

## Statuses

| Status | Meaning |
|---|---|
| 🟢 **Ready** (not started) | Available to claim. Check open issues, comments and PRs first. |
| 🟡 **In progress** | Claimed by a contributor or maintainer. Do not duplicate the same scope. |
| ✅ **Done** | The implementation is in main after independent review, relevant tests, real E2E where applicable, and verified publication. |

An issue is the live coordination record. To claim a task, open or comment on an existing issue with the task ID, precise scope, branch/fork and test plan. A maintainer can assign it. The status changes to In progress before implementation begins. If work is abandoned, tell the maintainer and return it to Ready. Close the issue as Done only after acceptance; an unmerged or failing PR is still In progress. External PRs are welcome, with review deferred until core functionality is established; unreviewed contributions are not merged. Use `status: ready`, `status: in progress`, and `status: done` labels when available.

## In progress

| ID | Status | Scope | Claim |
|---|---|---|---|

## Ready for contributors

| ID | Status | Scope | What a good PR or evidence report should deliver |
|---|---|---|---|
| NCK-R01 | 🟢 Ready | FURN schema evidence (block 22) | Independently count actual FURN versions, prove selected raw field widths/order/optional cases, establish negative cases and physical oracles. Do not infer undocumented semantics. |
| NCK-R02 | 🟢 Ready | LVLI/LVLN schema evidence (block 19) | Document observed version/field patterns and bounded raw item/actor lists, repeated entries and malformed boundaries. Do not redistribute ESMs or implement unresolved semantics. |
| NCK-R03 | 🟢 Ready | BOOK/MESG evidence (block 21) | Identify observed versions and string-reference layouts, distinguish localized IDs from inline text, document widths and test fixtures without copying game text. |
| NCK-R04 | 🟢 Ready | Object Window behavior (block 07) | Record original CK behavior for filtering, sort, duplicate names, absent EDID and selection; provide reusable synthetic tests/specification. |
| NCK-R05 | 🟢 Ready | Resource precedence (blocks 48–50) | Build independent synthetic archive/loose-file and localization conflict fixtures with exact expected provenance; document unsupported cases. |
| NCK-R06 | 🟢 Ready | Benchmark reproduction | Re-run a documented benchmark on another machine with hashes, settings, complete timings, output counters and no omitted runs. Report differences; do not claim the original CK was timed. |
| NCK-R07A | 🟢 Ready | Linux port: reproduce file-backed failure | Record OS/filesystem, exact first failure and refusal regression; preserve Windows success assertions. |
| NCK-R07B | 🟢 Ready | Linux port: source proofs | After R07A, design verified source coherence, identity and writer exclusion; no unproven fallback. |
| NCK-R07C | 🟢 Ready | Linux port: resource paths | Synthetic paths, case, ambiguity and strict/preview behavior on both OSes. |
| NCK-R07D | 🟢 Ready | Linux port: fingerprint provider | Known SHA-256 vectors, snapshot binding, refusal and exact profile detection. |
| NCK-R07E | 🟢 Ready | Linux port: verified export and reopen | Synthetic export first, then verified file-backed save/reopen after source proof. |
| NCK-R08 | 🟢 Ready | Shared GUI/MCP command design | Propose a bounded command and response contract over the existing document API, including revisions, error handling and allowed mutation operations. No production GUI or MCP endpoint until the contract is reviewed. |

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

## Done

✅ Stages 01–42 are accepted within their documented scope, not necessarily entire CK blocks. See [accepted implementation inventory](ROADMAP.md#accepted-implementation-inventory-do-not-reimplement), [API reference](API.md), [errors](API_ERRORS.md), and the current source. Stage 42: [Issue #2](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/2); verified [implementation `e4c864d`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/e4c864dca04a545aa279e4364581036013d619cf) and [API documentation correction `aa13df1`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/aa13df1c6e5afaf935fd37cf1ceeaf9cd315cbb6), 419 Debug + 419 Release + 52 installed E2E = 890 PASS, 29 source/copy/evidence hashes unchanged; independent GO. 725 physical CONT records (701 v131 and 24 observed legacy), four raw selected fields on legacy, verified cross-version comparison, no inventory semantics or edit. Stage 41: [Issue #1](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/1); verified [commit `dec692c`](https://github.com/tetravortex7-dev/New-Creation-Kit/commit/dec692cf25a46a7eafe6632f2cabf35f543da55e), 393 Debug + 393 Release + 52 installed E2E = 838 PASS, 19 hashes unchanged. 701 v131 CONT inspected and 24 unsupported legacy counted; no inventory semantics or edit. Stage 40: `37a7fc1`, 818 checks PASS.

For every accepted task, update this queue and the roadmap, include the verified commit and test results, and keep the remaining limitations visible. Never claim the full block is done merely because selected fields are readable.
