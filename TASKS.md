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

No implementation tasks are currently claimed. Check the live issue and PR lists before taking a Ready task.

## Ready for contributors

| ID | Status | Scope | What a good PR or evidence report should deliver |
|---|---|---|---|
| NCK-41 | 🟢 Ready | CONT v131 read-only inspection/comparison (block 19) | Implement the bounded selected-field reader using the evidence below; verify physical provenance, malformed input and raw comparisons. |
| NCK-R01 | 🟢 Ready | FURN schema evidence (block 22) | Independently count actual FURN versions, prove selected raw field widths/order/optional cases, establish negative cases and physical oracles. Do not infer undocumented semantics. |
| NCK-R02 | 🟢 Ready | LVLI/LVLN schema evidence (block 19) | Document observed version/field patterns and bounded raw item/actor lists, repeated entries and malformed boundaries. Do not redistribute ESMs or implement unresolved semantics. |
| NCK-R03 | 🟢 Ready | BOOK/MESG evidence (block 21) | Identify observed versions and string-reference layouts, distinguish localized IDs from inline text, document widths and test fixtures without copying game text. |
| NCK-R04 | 🟢 Ready | Object Window behavior (block 07) | Record original CK behavior for filtering, sort, duplicate names, absent EDID and selection; provide reusable synthetic tests/specification. |
| NCK-R05 | 🟢 Ready | Resource precedence (blocks 48–50) | Build independent synthetic archive/loose-file and localization conflict fixtures with exact expected provenance; document unsupported cases. |
| NCK-R06 | 🟢 Ready | Benchmark reproduction | Re-run a documented benchmark on another machine with hashes, settings, complete timings, output counters and no omitted runs. Report differences; do not claim the original CK was timed. |
| NCK-R07 | 🟢 Ready | Linux testability | Reproduce platform-specific source-proof failures in isolated synthetic fixtures and propose a correctly validated portable design without weakening immutability or storage checks. Windows real-data E2E remains required. |
| NCK-R08 | 🟢 Ready | Shared GUI/MCP command design | Propose a bounded command and response contract over the existing document API, including revisions, error handling and allowed mutation operations. No production GUI or MCP endpoint until the contract is reviewed. |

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

## Done

✅ Stages 01–40 are accepted within their documented scope, not necessarily entire CK blocks. See [accepted implementation inventory](ROADMAP.md#accepted-implementation-inventory-do-not-reimplement), [API reference](API.md), [errors](API_ERRORS.md), and the current source. For stage 40, verified Git commit `37a7fc1` with 818 checks passed.

For every accepted task, update this queue and the roadmap, include the verified commit and test results, and keep the remaining limitations visible. Never claim the full block is done merely because selected fields are readable.
