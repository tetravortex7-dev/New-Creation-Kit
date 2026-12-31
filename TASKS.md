# New Creation Kit · complete task register

**At a glance:** 73 accepted numbered stages; 362 roadmap cards (356 open/planned, six accepted) for the known roadmap. Four have public Ready issues. These are different units: a historical numbered stage is an accepted slice; a roadmap card may be evidence, implementation or verification. Counts are **not** a percentage of editor parity.

**First priority:** [C04: transactional creation](tasks/core.md#c04). [C01](tasks/core.md#c01) exports the bounded ESP; [C02](tasks/core.md#c02) verifies its read-back through the actual standalone CLI; [C03](tasks/core.md#c03) verifies native CK reading for that masterless scope. Then implement undo/save/reopen and the CLI workflow. Extend Fallout 4 headless parity next; **MCP → June acceptance → GUI**; other games are later, independent discovery.

[How to claim, dependencies and required result table](TASKS-BACKLOG.md) · [Completed verification records](TASKS-COMPLETED.md) · [Earlier detailed fixture evidence](TASKS-EVIDENCE.md) · [Full observed map](reverse.md) · [Testing policy](TESTING.md).

**Before coding:** eligibility in this snapshot is not ownership. Check the canonical live issue and follow the [claim protocol](TASKS-BACKLOG.md#claim-and-ownership-confirmation). **Already claimed? Stop.** Use an existing issue instead of opening a duplicate; only a maintainer confirms the one owner and sets in progress. Blocked cards are not claimable.

## All accepted numbered stages

| ID | Accepted task | Status |
|---|---|---|
| [NCK-01](TASKS-COMPLETED.md#nck-01) | Document lifecycle | Done in recorded scope |
| [NCK-02](TASKS-COMPLETED.md#nck-02) | Object catalog and selection | Done in recorded scope |
| [NCK-03](TASKS-COMPLETED.md#nck-03) | Incoming FLST links | Done in recorded scope |
| [NCK-04](TASKS-COMPLETED.md#nck-04) | Redo history | Done in recorded scope |
| [NCK-05](TASKS-COMPLETED.md#nck-05) | Pending FLST changes | Done in recorded scope |
| [NCK-06](TASKS-COMPLETED.md#nck-06) | Selective form revert | Done in recorded scope |
| [NCK-07](TASKS-COMPLETED.md#nck-07) | Swap list slots | Done in recorded scope |
| [NCK-08](TASKS-COMPLETED.md#nck-08) | Move list slots | Done in recorded scope |
| [NCK-09](TASKS-COMPLETED.md#nck-09) | Revert all changes | Done in recorded scope |
| [NCK-10](TASKS-COMPLETED.md#nck-10) | Multi-step undo and redo | Done in recorded scope |
| [NCK-11](TASKS-COMPLETED.md#nck-11) | Copy current list slot | Done in recorded scope |
| [NCK-12](TASKS-COMPLETED.md#nck-12) | Outgoing reference queries | Done in recorded scope |
| [NCK-13](TASKS-COMPLETED.md#nck-13) | Compare loaded form contributions | Done in recorded scope |
| [NCK-14](TASKS-COMPLETED.md#nck-14) | Batch FLST slot copy | Done in recorded scope |
| [NCK-15](TASKS-COMPLETED.md#nck-15) | Typed GLOB and KYWD inspection | Done in recorded scope |
| [NCK-16](TASKS-COMPLETED.md#nck-16) | Typed version comparison | Done in recorded scope |
| [NCK-17](TASKS-COMPLETED.md#nck-17) | GLOB raw FLTV edit | Done in recorded scope |
| [NCK-18](TASKS-COMPLETED.md#nck-18) | KYWD raw scalar editing | Done in recorded scope |
| [NCK-19](TASKS-COMPLETED.md#nck-19) | Typed pending scalar changes | Done in recorded scope |
| [NCK-20](TASKS-COMPLETED.md#nck-20) | Atomic scalar batches | Done in recorded scope |
| [NCK-21](TASKS-COMPLETED.md#nck-21) | GMST v131 inspection | Done in recorded scope |
| [NCK-22](TASKS-COMPLETED.md#nck-22) | GMST v131 raw-u32 editing | Done in recorded scope |
| [NCK-23](TASKS-COMPLETED.md#nck-23) | DOBJ v131 inspection | Done in recorded scope |
| [NCK-24](TASKS-COMPLETED.md#nck-24) | AVIF v131 inspection | Done in recorded scope |
| [NCK-25](TASKS-COMPLETED.md#nck-25) | GMST localized raw string ID | Done in recorded scope |
| [NCK-26](TASKS-COMPLETED.md#nck-26) | Explicit GMST string lookup | Done in recorded scope |
| [NCK-27](TASKS-COMPLETED.md#nck-27) | AVIF raw scalar edit | Done in recorded scope |
| [NCK-28](TASKS-COMPLETED.md#nck-28) | FACT v131 inspection | Done in recorded scope |
| [NCK-29](TASKS-COMPLETED.md#nck-29) | FACT observed legacy inspection | Done in recorded scope |
| [NCK-30](TASKS-COMPLETED.md#nck-30) | FACT DATA raw scalar editing | Done in recorded scope |
| [NCK-31](TASKS-COMPLETED.md#nck-31) | RACE v131 inspection | Done in recorded scope |
| [NCK-32](TASKS-COMPLETED.md#nck-32) | CLAS v131 inspection | Done in recorded scope |
| [NCK-33](TASKS-COMPLETED.md#nck-33) | NPC v131 inspection | Done in recorded scope |
| [NCK-34](TASKS-COMPLETED.md#nck-34) | NPC observed legacy inspection | Done in recorded scope |
| [NCK-35](TASKS-COMPLETED.md#nck-35) | MISC observed versions | Done in recorded scope |
| [NCK-36](TASKS-COMPLETED.md#nck-36) | STAT v131 inspection | Done in recorded scope |
| [NCK-37](TASKS-COMPLETED.md#nck-37) | STAT observed legacy versions | Done in recorded scope |
| [NCK-38](TASKS-COMPLETED.md#nck-38) | DOOR observed v115/v126/v131 | Done in recorded scope |
| [NCK-39](TASKS-COMPLETED.md#nck-39) | ACTI v131 inspection | Done in recorded scope |
| [NCK-40](TASKS-COMPLETED.md#nck-40) | ACTI observed legacy versions | Done in recorded scope |
| [NCK-41](TASKS-COMPLETED.md#nck-41) | CONT v131 read-only inspection | Done in recorded scope |
| [NCK-42](TASKS-COMPLETED.md#nck-42) | CONT legacy comparison | Done in recorded scope |
| [NCK-43](TASKS-COMPLETED.md#nck-43) | FURN v131 read-only inspection | Done in recorded scope |
| [NCK-44](TASKS-COMPLETED.md#nck-44) | FURN legacy comparison | Done in recorded scope |
| [NCK-45](TASKS-COMPLETED.md#nck-45) | FLOR v131 read-only inspection | Done in recorded scope |
| [NCK-46](TASKS-COMPLETED.md#nck-46) | GRAS v131 read-only inspection | Done in recorded scope |
| [NCK-47](TASKS-COMPLETED.md#nck-47) | MSTT v131 read-only inspection | Done in recorded scope |
| [NCK-48](TASKS-COMPLETED.md#nck-48) | MSTT legacy comparison | Done in recorded scope |
| [NCK-49](TASKS-COMPLETED.md#nck-49) | SCOL v131 read-only inspection | Done in recorded scope |
| [NCK-50](TASKS-COMPLETED.md#nck-50) | SCOL legacy comparison | Done in recorded scope |
| [NCK-51](TASKS-COMPLETED.md#nck-51) | DEBR v131 read-only inspection | Done in recorded scope |
| [NCK-52](TASKS-COMPLETED.md#nck-52) | TREE v126 read-only inspection | Done in recorded scope |
| [NCK-53](TASKS-COMPLETED.md#nck-53) | TXST v131 read-only inspection | Done in recorded scope |
| [NCK-54](TASKS-COMPLETED.md#nck-54) | ADDN v131 read-only inspection | Done in recorded scope |
| [NCK-55](TASKS-COMPLETED.md#nck-55) | ADDN legacy comparison | Done in recorded scope |
| [NCK-56](TASKS-COMPLETED.md#nck-56) | TXST legacy comparison | Done in recorded scope |
| [NCK-57](TASKS-COMPLETED.md#nck-57) | SOUN v131 read-only inspection | Done in recorded scope |
| [NCK-58](TASKS-COMPLETED.md#nck-58) | SOUN legacy comparison | Done in recorded scope |
| [NCK-59](TASKS-COMPLETED.md#nck-59) | SNDR v131 read-only inspection | Done in recorded scope |
| [NCK-60](TASKS-COMPLETED.md#nck-60) | SNDR legacy comparison | Done in recorded scope |
| [NCK-61](TASKS-COMPLETED.md#nck-61) | Linux synthetic resource path tests | Done in recorded scope |
| [NCK-62](TASKS-COMPLETED.md#nck-62) | Linux weak preview identity | Done in recorded scope |
| [NCK-63](TASKS-COMPLETED.md#nck-63) | Optional Linux immutable-memory fingerprint | Done in recorded scope |
| [NCK-64](TASKS-COMPLETED.md#nck-64) | Linux strict source refusal boundaries | Done in recorded scope |
| [NCK-65](TASKS-COMPLETED.md#nck-65) | Synthetic export retry and preservation | Done in recorded scope |
| [NCK-66](TASKS-COMPLETED.md#nck-66) | Empty ESP header in memory | Done in recorded scope |
| [NCK-67](TASKS-COMPLETED.md#nck-67) | Fresh ordinary ESP local ID proposal | Done in recorded scope |
| [NCK-68](TASKS-COMPLETED.md#nck-68) | New GLOB v131 candidate in memory | Done in recorded scope |
| [NCK-69](TASKS-COMPLETED.md#nck-69) | New top-level GLOB group in memory | Done in recorded scope |
| [NCK-70](TASKS-COMPLETED.md#nck-70) | Single-GLOB masterless ESP in memory | Done in recorded scope |
| [NCK-71](TASKS-COMPLETED.md#nck-71) | Verified export of one synthetic GLOB ESP | Done in recorded scope |
| [NCK-72](TASKS-COMPLETED.md#nck-72) | Actual CLI read-back of synthetic GLOB ESP | Done in recorded scope |
| [NCK-73](TASKS-COMPLETED.md#nck-73) | Stock CK native masterless read observation | Done in recorded scope |

Non-numbered accepted work: [R01, R05, R07A/B/C/D/E, R08 and the 21 crate foundations](TASKS-COMPLETED.md#additional-evidence-and-accepted-work-outside-numbered-stages). These are **not added** to the 73. R07B and R07D are accepted evidence reports; strict Linux source proof remains a separate C10 implementation task.

<a id="all-future-task-cards"></a>
## All roadmap task cards

### P0 / core

| ID | Task | Block(s) | Status at checkpoint |
|---|---|---|---|
| [C01](tasks/core.md#c01) | Export one verified synthetic GLOB plugin | 01,02,11 | Done · accepted |
| [C02](tasks/core.md#c02) | Read back the new plugin through the public CLI | 01,11,13 | Done · accepted |
| [C03](tasks/core.md#c03) | Observe native CK acceptance of the generated plugin | 01,11 | Done · accepted |
| [C04](tasks/core.md#c04) | Create the first new form in a live transaction | 02,11 | Available · not claimed |
| [C05](tasks/core.md#c05) | Carry a created form through undo, redo and save/reopen | 02,09,11 | Blocked · prerequisites |
| [C06](tasks/core.md#c06) | Gate the minimal headless authoring workflow | 01,02,12,52 | Blocked · prerequisites |
| [C07](tasks/core.md#c07) | Separate incremental loading from initial open | 01,49 | Blocked · prerequisites |
| [C08](tasks/core.md#c08) | Exercise installed combinations and preserve original files | 01,02,52 | Blocked · prerequisites |
| [C09](tasks/core.md#c09) | Measure native and standalone loading separately | 01 | Blocked · prerequisites |
| [C10](tasks/core.md#c10) | Prove or explicitly refuse strict Linux source locality | 01,02,49 | Available · not claimed |
| [C11](tasks/core.md#c11) | Verify actual Linux file-backed export/reopen | 02,49 | Blocked · prerequisites |
| [C12](tasks/core.md#c12) | Triage the remaining loader performance hypotheses | 01,49 | Blocked · prerequisites |

### P0 / published evidence

| ID | Task | Block(s) | Status at checkpoint |
|---|---|---|---|
| [R02](tasks/published-and-census.md#r02) | LVLI/LVLN physical evidence | 19 | Ready · published |
| [R03](tasks/published-and-census.md#r03) | BOOK/MESG localization evidence | 21,50 | Ready · published |
| [R04](tasks/published-and-census.md#r04) | Original Object Window observation | 07 | Ready · published |
| [R06](tasks/published-and-census.md#r06) | OPT-27 independent A/B reproduction | 01 | Ready · published |
| [R07B](tasks/published-and-census.md#r07b) | Linux source-proof design | 01,49 | Done · accepted |
| [R07D](tasks/published-and-census.md#r07d) | Fingerprint provider verification | 01,49 | Done · accepted |
| [R08](tasks/published-and-census.md#r08) | Shared GUI/MCP command contract design | 06,07 | Done · accepted |

### P1 / FO4 evidence

| ID | Task | Block(s) | Status at checkpoint |
|---|---|---|---|
| [B01-E](tasks/fo4-01-06.md#b01-e) | Observe master order and active-file plan | 01 | Available · not claimed |
| [B02-E](tasks/fo4-01-06.md#b02-e) | Observe close/save disposition | 02 | Available · not claimed |
| [B03-E](tasks/fo4-01-06.md#b03-e) | Observe form and file ownership ledger | 03 | Available · not claimed |
| [B04-E](tasks/fo4-01-06.md#b04-e) | Observe candidate FormID remap | 04 | Available · not claimed |
| [B05-E](tasks/fo4-01-06.md#b05-e) | Observe settings provenance | 05 | Available · not claimed |
| [B06-E](tasks/fo4-01-06.md#b06-e) | Observe workspace/window ownership model | 06 | Available · not claimed |
| [B07-E](tasks/fo4-07-12.md#b07-e) | Observe category rows and stable selection | 07 | Blocked · prerequisites |
| [B08-E](tasks/fo4-07-12.md#b08-e) | Observe scope-aware match spans | 08 | Available · not claimed |
| [B09-E](tasks/fo4-07-12.md#b09-e) | Observe clipboard payload and history ownership | 09 | Available · not claimed |
| [B10-E](tasks/fo4-07-12.md#b10-e) | Observe focus and picking command routing | 10 | Available · not claimed |
| [B11-E](tasks/fo4-07-12.md#b11-e) | Observe new/duplicate/override identity plan | 11 | Available · not claimed |
| [B12-E](tasks/fo4-07-12.md#b12-e) | Observe provenance-aware reverse-use index | 12 | Available · not claimed |
| [B13-E](tasks/fo4-13-18.md#b13-e) | Observe built-in value coverage matrix | 13 | Available · not claimed |
| [B14-E](tasks/fo4-13-18.md#b14-e) | Observe character property and inheritance inventory | 14 | Available · not claimed |
| [B15-E](tasks/fo4-13-18.md#b15-e) | Observe perk/condition graph | 15 | Available · not claimed |
| [B16-E](tasks/fo4-13-18.md#b16-e) | Observe equipment variant and slot inventory | 16 | Available · not claimed |
| [B17-E](tasks/fo4-13-18.md#b17-e) | Observe modification attachment graph | 17 | Available · not claimed |
| [B18-E](tasks/fo4-13-18.md#b18-e) | Observe recipe components and outputs | 18 | Available · not claimed |
| [B19-E](tasks/fo4-19-24.md#b19-e) | Observe leveled and nested inventory entries | 19 | Blocked · prerequisites |
| [B20-E](tasks/fo4-19-24.md#b20-e) | Observe effect entry and condition order | 20 | Available · not claimed |
| [B21-E](tasks/fo4-19-24.md#b21-e) | Observe localized and conditional text ownership | 21 | Blocked · prerequisites |
| [B22-E](tasks/fo4-19-24.md#b22-e) | Observe base-object and destructible stage inventory | 22 | Available · not claimed |
| [B23-E](tasks/fo4-19-24.md#b23-e) | Observe worldspace/cell hierarchy and scope | 23 | Available · not claimed |
| [B24-E](tasks/fo4-19-24.md#b24-e) | Observe placement identities and preflight | 24 | Available · not claimed |
| [B25-E](tasks/fo4-25-30.md#b25-e) | Observe layer/assembly membership | 25 | Available · not claimed |
| [B26-E](tasks/fo4-25-30.md#b26-e) | Observe headless scene/view state | 26 | Available · not claimed |
| [B27-E](tasks/fo4-25-30.md#b27-e) | Observe palette entry and preview identity | 27 | Available · not claimed |
| [B28-E](tasks/fo4-25-30.md#b28-e) | Observe terrain tile channels and border ownership | 28 | Available · not claimed |
| [B29-E](tasks/fo4-25-30.md#b29-e) | Observe environment property provenance | 29 | Available · not claimed |
| [B30-E](tasks/fo4-25-30.md#b30-e) | Observe room/portal geometry adjacency | 30 | Available · not claimed |
| [B31-E](tasks/fo4-31-36.md#b31-e) | Observe LOD/map input manifest | 31 | Available · not claimed |
| [B32-E](tasks/fo4-31-36.md#b32-e) | Observe precombine and visibility dependencies | 32 | Available · not claimed |
| [B33-E](tasks/fo4-31-36.md#b33-e) | Observe generator job inputs and lifecycle | 33 | Available · not claimed |
| [B34-E](tasks/fo4-31-36.md#b34-e) | Observe navmesh topology and identity | 34 | Available · not claimed |
| [B35-E](tasks/fo4-31-36.md#b35-e) | Observe cuttable-object ownership | 35 | Available · not claimed |
| [B36-E](tasks/fo4-31-36.md#b36-e) | Observe cover and finalization adjacency | 36 | Available · not claimed |
| [B37-E](tasks/fo4-37-42.md#b37-e) | Observe path query result and diagnostics | 37 | Available · not claimed |
| [B38-E](tasks/fo4-37-42.md#b38-e) | Observe quest stages and event graph identities | 38 | Available · not claimed |
| [B39-E](tasks/fo4-37-42.md#b39-e) | Observe alias identities and condition ownership | 39 | Available · not claimed |
| [B40-E](tasks/fo4-37-42.md#b40-e) | Observe topic/INFO ownership and order | 40 | Available · not claimed |
| [B41-E](tasks/fo4-37-42.md#b41-e) | Observe scene phase/action ownership | 41 | Available · not claimed |
| [B42-E](tasks/fo4-37-42.md#b42-e) | Observe package schedules, targets and procedures | 42 | Available · not claimed |
| [B43-E](tasks/fo4-43-48.md#b43-e) | Observe Papyrus tool and compiler boundary | 43 | Available · not claimed |
| [B44-E](tasks/fo4-43-48.md#b44-e) | Observe VM binding/property identity | 44 | Available · not claimed |
| [B45-E](tasks/fo4-43-48.md#b45-e) | Observe voice asset and lip-file association | 45 | Available · not claimed |
| [B46-E](tasks/fo4-43-48.md#b46-e) | Observe animation, morph and camera property ownership | 46 | Available · not claimed |
| [B47-E](tasks/fo4-43-48.md#b47-e) | Observe audio routing and effect references | 47 | Available · not claimed |
| [B48-E](tasks/fo4-43-48.md#b48-e) | Observe model/material candidate precedence | 48 | Available · not claimed |
| [B49-E](tasks/fo4-49-54.md#b49-e) | Observe archive members and precedence | 49 | Available · not claimed |
| [B50-E](tasks/fo4-49-54.md#b50-e) | Observe table/language source precedence | 50 | Available · not claimed |
| [B51-E](tasks/fo4-49-54.md#b51-e) | Observe one exchange format per observed route | 51 | Available · not claimed |
| [B52-E](tasks/fo4-49-54.md#b52-e) | Observe diagnostic coverage and provenance | 52 | Available · not claimed |
| [B53-E](tasks/fo4-49-54.md#b53-e) | Observe world report inputs and stale results | 53 | Available · not claimed |
| [B54-E](tasks/fo4-49-54.md#b54-e) | Observe distribution manifest and publishing boundary | 54 | Available · not claimed |
| [ROUTES](tasks/published-and-census.md#routes) | Census auxiliary menu and dialog routes | 01–54 | Available · not claimed |

### P2 / FO4 backend

| ID | Task | Block(s) | Status at checkpoint |
|---|---|---|---|
| [B01-R](tasks/fo4-01-06.md#b01-r) | Expose master order and active-file plan read-only | 01 | Blocked · prerequisites |
| [B01-I](tasks/fo4-01-06.md#b01-i) | Apply or cancel a validated file set | 01 | Blocked · prerequisites |
| [B01-A1](tasks/fo4-01-06.md#b01-a1) | Metadata and dependency inspection | 01 | Blocked · prerequisites |
| [B01-Q](tasks/fo4-01-06.md#b01-q) | Reconcile every file set and load lifecycle route | 01 | Blocked · prerequisites |
| [B02-R](tasks/fo4-01-06.md#b02-r) | Expose close/save disposition read-only | 02 | Blocked · prerequisites |
| [B02-I](tasks/fo4-01-06.md#b02-i) | Close a dirty document after a verified save | 02 | Blocked · prerequisites |
| [B02-A1](tasks/fo4-01-06.md#b02-a1) | No-change and interrupted saves | 02 | Blocked · prerequisites |
| [B02-Q](tasks/fo4-01-06.md#b02-q) | Reconcile every save and close route | 02 | Blocked · prerequisites |
| [B03-R](tasks/fo4-01-06.md#b03-r) | Expose form and file ownership ledger read-only | 03 | Blocked · prerequisites |
| [B03-I](tasks/fo4-01-06.md#b03-i) | Transactional checkout and check-in | 03 | Blocked · prerequisites |
| [B03-A1](tasks/fo4-01-06.md#b03-a1) | Related-file ownership and release | 03 | Blocked · prerequisites |
| [B03-Q](tasks/fo4-01-06.md#b03-q) | Reconcile every version control route | 03 | Blocked · prerequisites |
| [B04-R](tasks/fo4-01-06.md#b04-r) | Expose candidate FormID remap read-only | 04 | Blocked · prerequisites |
| [B04-I](tasks/fo4-01-06.md#b04-i) | Apply a proven active-plugin conversion | 04 | Blocked · prerequisites |
| [B04-A1](tasks/fo4-01-06.md#b04-a1) | Light-master flag and dependent remap | 04 | Blocked · prerequisites |
| [B04-Q](tasks/fo4-01-06.md#b04-q) | Reconcile every active plugin conversion route | 04 | Blocked · prerequisites |
| [B05-R](tasks/fo4-01-06.md#b05-r) | Expose settings provenance read-only | 05 | Blocked · prerequisites |
| [B05-I](tasks/fo4-01-06.md#b05-i) | Edit or cancel one preferences profile | 05 | Blocked · prerequisites |
| [B05-A1](tasks/fo4-01-06.md#b05-a1) | Help and settings validation | 05 | Blocked · prerequisites |
| [B05-Q](tasks/fo4-01-06.md#b05-q) | Reconcile every preferences and help route | 05 | Blocked · prerequisites |
| [B06-R](tasks/fo4-01-06.md#b06-r) | Expose workspace/window ownership model read-only | 06 | Blocked · prerequisites |
| [B06-I](tasks/fo4-01-06.md#b06-i) | Persist and restore workspace state | 06 | Blocked · prerequisites |
| [B06-A1](tasks/fo4-01-06.md#b06-a1) | Toolbar and status synchronization | 06 | Blocked · prerequisites |
| [B06-Q](tasks/fo4-01-06.md#b06-q) | Reconcile every workspace and windows route | 06 | Blocked · prerequisites |
| [B07-R](tasks/fo4-07-12.md#b07-r) | Expose category rows and stable selection read-only | 07 | Blocked · prerequisites |
| [B07-I](tasks/fo4-07-12.md#b07-i) | Page, sort and restore a selected catalog row | 07 | Blocked · prerequisites |
| [B07-A1](tasks/fo4-07-12.md#b07-a1) | Object categories and column persistence | 07 | Blocked · prerequisites |
| [B07-Q](tasks/fo4-07-12.md#b07-q) | Reconcile every object window route | 07 | Blocked · prerequisites |
| [B08-R](tasks/fo4-07-12.md#b08-r) | Expose scope-aware match spans read-only | 08 | Blocked · prerequisites |
| [B08-I](tasks/fo4-07-12.md#b08-i) | Group replacement as one undo step | 08 | Blocked · prerequisites |
| [B08-A1](tasks/fo4-07-12.md#b08-a1) | Localized scopes and grouped undo | 08 | Blocked · prerequisites |
| [B08-Q](tasks/fo4-07-12.md#b08-q) | Reconcile every find and replace route | 08 | Blocked · prerequisites |
| [B09-R](tasks/fo4-07-12.md#b09-r) | Expose clipboard payload and history ownership read-only | 09 | Blocked · prerequisites |
| [B09-I](tasks/fo4-07-12.md#b09-i) | Replay a scene paste as one transaction | 09 | Blocked · prerequisites |
| [B09-A1](tasks/fo4-07-12.md#b09-a1) | Cut, duplicate and cross-cell copy | 09 | Blocked · prerequisites |
| [B09-Q](tasks/fo4-07-12.md#b09-q) | Reconcile every history and scene clipboard route | 09 | Blocked · prerequisites |
| [B10-R](tasks/fo4-07-12.md#b10-r) | Expose focus and picking command routing read-only | 10 | Blocked · prerequisites |
| [B10-I](tasks/fo4-07-12.md#b10-i) | Dispatch a context-bound input action | 10 | Blocked · prerequisites |
| [B10-A1](tasks/fo4-07-12.md#b10-a1) | Shortcut precedence and edit focus | 10 | Blocked · prerequisites |
| [B10-Q](tasks/fo4-07-12.md#b10-q) | Reconcile every input and picking route | 10 | Blocked · prerequisites |
| [B11-R](tasks/fo4-07-12.md#b11-r) | Expose new/duplicate/override identity plan read-only | 11 | Blocked · prerequisites |
| [B11-I](tasks/fo4-07-12.md#b11-i) | Apply a verified form lifecycle transition | 11 | Blocked · prerequisites |
| [B11-A1](tasks/fo4-07-12.md#b11-a1) | Overrides and tombstones | 11 | Blocked · prerequisites |
| [B11-Q](tasks/fo4-07-12.md#b11-q) | Reconcile every form creation and properties route | 11 | Blocked · prerequisites |
| [B12-R](tasks/fo4-07-12.md#b12-r) | Expose provenance-aware reverse-use index read-only | 12 | Blocked · prerequisites |
| [B12-I](tasks/fo4-07-12.md#b12-i) | Incrementally update use reports | 12 | Blocked · prerequisites |
| [B12-A1](tasks/fo4-07-12.md#b12-a1) | Cell, alias and script use reports | 12 | Blocked · prerequisites |
| [B12-Q](tasks/fo4-07-12.md#b12-q) | Reconcile every references and use reports route | 12 | Blocked · prerequisites |
| [B13-R](tasks/fo4-13-18.md#b13-r) | Expose built-in value coverage matrix read-only | 13 | Blocked · prerequisites |
| [B13-I](tasks/fo4-13-18.md#b13-i) | Extend one proven built-in property operation | 13 | Blocked · prerequisites |
| [B13-A1](tasks/fo4-13-18.md#b13-a1) | FLST, KYWD and GLOB remainder | 13 | Blocked · prerequisites |
| [B13-A2](tasks/fo4-13-18.md#b13-a2) | GMST, DOBJ and AVIF remainder | 13 | Blocked · prerequisites |
| [B13-Q](tasks/fo4-13-18.md#b13-q) | Reconcile every form lists and built-in values route | 13 | Blocked · prerequisites |
| [B14-R](tasks/fo4-13-18.md#b14-r) | Expose character property and inheritance inventory read-only | 14 | Blocked · prerequisites |
| [B14-I](tasks/fo4-13-18.md#b14-i) | Edit one evidenced character-family property | 14 | Blocked · prerequisites |
| [B14-A1](tasks/fo4-13-18.md#b14-a1) | Race and class remainder | 14 | Blocked · prerequisites |
| [B14-A2](tasks/fo4-13-18.md#b14-a2) | Actor and faction relationships | 14 | Blocked · prerequisites |
| [B14-Q](tasks/fo4-13-18.md#b14-q) | Reconcile every characters route | 14 | Blocked · prerequisites |
| [B15-R](tasks/fo4-13-18.md#b15-r) | Expose perk/condition graph read-only | 15 | Blocked · prerequisites |
| [B15-I](tasks/fo4-13-18.md#b15-i) | Edit a perk node or graph edge | 15 | Blocked · prerequisites |
| [B15-A1](tasks/fo4-13-18.md#b15-a1) | Combat style and condition ownership | 15 | Blocked · prerequisites |
| [B15-Q](tasks/fo4-13-18.md#b15-q) | Reconcile every perks and combat data route | 15 | Blocked · prerequisites |
| [B16-R](tasks/fo4-13-18.md#b16-r) | Expose equipment variant and slot inventory read-only | 16 | Blocked · prerequisites |
| [B16-I](tasks/fo4-13-18.md#b16-i) | Edit an evidenced game-item slot or model reference | 16 | Blocked · prerequisites |
| [B16-A1](tasks/fo4-13-18.md#b16-a1) | Armor slots and equip definitions | 16 | Blocked · prerequisites |
| [B16-A2](tasks/fo4-13-18.md#b16-a2) | Ammo and weapon game records | 16 | Blocked · prerequisites |
| [B16-Q](tasks/fo4-13-18.md#b16-q) | Reconcile every equipment and inventory definitions route | 16 | Blocked · prerequisites |
| [B17-R](tasks/fo4-13-18.md#b17-r) | Expose modification attachment graph read-only | 17 | Blocked · prerequisites |
| [B17-I](tasks/fo4-13-18.md#b17-i) | Change one attachment or template order | 17 | Blocked · prerequisites |
| [B17-A1](tasks/fo4-13-18.md#b17-a1) | Template inheritance and modification order | 17 | Blocked · prerequisites |
| [B17-Q](tasks/fo4-13-18.md#b17-q) | Reconcile every templates and object modifications route | 17 | Blocked · prerequisites |
| [B18-R](tasks/fo4-13-18.md#b18-r) | Expose recipe components and outputs read-only | 18 | Blocked · prerequisites |
| [B18-I](tasks/fo4-13-18.md#b18-i) | Edit one recipe with validated component counts | 18 | Blocked · prerequisites |
| [B18-A1](tasks/fo4-13-18.md#b18-a1) | Workshop linkage and recipe duplication | 18 | Blocked · prerequisites |
| [B18-Q](tasks/fo4-13-18.md#b18-q) | Reconcile every recipes and workshop route | 18 | Blocked · prerequisites |
| [B19-R](tasks/fo4-19-24.md#b19-r) | Expose leveled and nested inventory entries read-only | 19 | Blocked · prerequisites |
| [B19-I](tasks/fo4-19-24.md#b19-i) | Update one verified leveled-list entry | 19 | Blocked · prerequisites |
| [B19-A1](tasks/fo4-19-24.md#b19-a1) | Nested inventory and encounter zones | 19 | Blocked · prerequisites |
| [B19-Q](tasks/fo4-19-24.md#b19-q) | Reconcile every inventory, leveled lists and loot route | 19 | Blocked · prerequisites |
| [B20-R](tasks/fo4-19-24.md#b20-r) | Expose effect entry and condition order read-only | 20 | Blocked · prerequisites |
| [B20-I](tasks/fo4-19-24.md#b20-i) | Edit an evidenced effect-list entry | 20 | Blocked · prerequisites |
| [B20-A1](tasks/fo4-19-24.md#b20-a1) | Spell/enchantment and consumable linkage | 20 | Blocked · prerequisites |
| [B20-Q](tasks/fo4-19-24.md#b20-q) | Reconcile every effects and consumables route | 20 | Blocked · prerequisites |
| [B21-R](tasks/fo4-19-24.md#b21-r) | Expose localized and conditional text ownership read-only | 21 | Blocked · prerequisites |
| [B21-I](tasks/fo4-19-24.md#b21-i) | Edit a verified book/message content entry | 21 | Blocked · prerequisites |
| [B21-A1](tasks/fo4-19-24.md#b21-a1) | Terminal, note and conditional branches | 21 | Blocked · prerequisites |
| [B21-Q](tasks/fo4-19-24.md#b21-q) | Reconcile every text objects route | 21 | Blocked · prerequisites |
| [B22-R](tasks/fo4-19-24.md#b22-r) | Expose base-object and destructible stage inventory read-only | 22 | Blocked · prerequisites |
| [B22-I](tasks/fo4-19-24.md#b22-i) | Edit one verified base-object/destruction entry | 22 | Blocked · prerequisites |
| [B22-A1](tasks/fo4-19-24.md#b22-a1) | Static, door and activator variants | 22 | Blocked · prerequisites |
| [B22-A2](tasks/fo4-19-24.md#b22-a2) | Furniture and vegetation variants | 22 | Blocked · prerequisites |
| [B22-A3](tasks/fo4-19-24.md#b22-a3) | Movable statics, collections and debris | 22 | Blocked · prerequisites |
| [B22-Q](tasks/fo4-19-24.md#b22-q) | Reconcile every basic objects and destructibles route | 22 | Blocked · prerequisites |
| [B23-R](tasks/fo4-19-24.md#b23-r) | Expose worldspace/cell hierarchy and scope read-only | 23 | Blocked · prerequisites |
| [B23-I](tasks/fo4-19-24.md#b23-i) | Select and stream a verified cell scope | 23 | Blocked · prerequisites |
| [B23-A1](tasks/fo4-19-24.md#b23-a1) | Interior, exterior and location scopes | 23 | Blocked · prerequisites |
| [B23-Q](tasks/fo4-19-24.md#b23-q) | Reconcile every world hierarchy route | 23 | Blocked · prerequisites |
| [B24-R](tasks/fo4-19-24.md#b24-r) | Expose placement identities and preflight read-only | 24 | Blocked · prerequisites |
| [B24-I](tasks/fo4-19-24.md#b24-i) | Apply a bounded batch transform | 24 | Blocked · prerequisites |
| [B24-A1](tasks/fo4-19-24.md#b24-a1) | Transforms, alignment and bulk selection | 24 | Blocked · prerequisites |
| [B24-Q](tasks/fo4-19-24.md#b24-q) | Reconcile every placed references and mass editing route | 24 | Blocked · prerequisites |
| [B25-R](tasks/fo4-25-30.md#b25-r) | Expose layer/assembly membership read-only | 25 | Blocked · prerequisites |
| [B25-I](tasks/fo4-25-30.md#b25-i) | Change membership or reparent an assembly | 25 | Blocked · prerequisites |
| [B25-A1](tasks/fo4-25-30.md#b25-a1) | Nested assemblies, insertion and unpacking | 25 | Blocked · prerequisites |
| [B25-Q](tasks/fo4-25-30.md#b25-q) | Reconcile every layers and assemblies route | 25 | Blocked · prerequisites |
| [B26-R](tasks/fo4-25-30.md#b26-r) | Expose headless scene/view state read-only | 26 | Blocked · prerequisites |
| [B26-I](tasks/fo4-25-30.md#b26-i) | Project a document revision into scene commands | 26 | Blocked · prerequisites |
| [B26-A1](tasks/fo4-25-30.md#b26-a1) | Camera and display-layer commands | 26 | Blocked · prerequisites |
| [B26-Q](tasks/fo4-25-30.md#b26-q) | Reconcile every render window route | 26 | Blocked · prerequisites |
| [B27-R](tasks/fo4-25-30.md#b27-r) | Expose palette entry and preview identity read-only | 27 | Blocked · prerequisites |
| [B27-I](tasks/fo4-25-30.md#b27-i) | Resolve and cancel one palette preview | 27 | Blocked · prerequisites |
| [B27-A1](tasks/fo4-25-30.md#b27-a1) | Palettes and model-preview state | 27 | Blocked · prerequisites |
| [B27-Q](tasks/fo4-25-30.md#b27-q) | Reconcile every preview and palettes route | 27 | Blocked · prerequisites |
| [B28-R](tasks/fo4-25-30.md#b28-r) | Expose terrain tile channels and border ownership read-only | 28 | Blocked · prerequisites |
| [B28-I](tasks/fo4-25-30.md#b28-i) | Apply a bounded terrain edit | 28 | Blocked · prerequisites |
| [B28-A1](tasks/fo4-25-30.md#b28-a1) | Height, texture and region tools | 28 | Blocked · prerequisites |
| [B28-Q](tasks/fo4-25-30.md#b28-q) | Reconcile every landscape route | 28 | Blocked · prerequisites |
| [B29-R](tasks/fo4-25-30.md#b29-r) | Expose environment property provenance read-only | 29 | Blocked · prerequisites |
| [B29-I](tasks/fo4-25-30.md#b29-i) | Change one verified environment override | 29 | Blocked · prerequisites |
| [B29-A1](tasks/fo4-25-30.md#b29-a1) | Water and lighting inheritance | 29 | Blocked · prerequisites |
| [B29-A2](tasks/fo4-25-30.md#b29-a2) | Weather and climate transitions | 29 | Blocked · prerequisites |
| [B29-Q](tasks/fo4-25-30.md#b29-q) | Reconcile every light, water and weather route | 29 | Blocked · prerequisites |
| [B30-R](tasks/fo4-25-30.md#b30-r) | Expose room/portal geometry adjacency read-only | 30 | Blocked · prerequisites |
| [B30-I](tasks/fo4-25-30.md#b30-i) | Validate and change a room connection | 30 | Blocked · prerequisites |
| [B30-A1](tasks/fo4-25-30.md#b30-a1) | Physical geometry and portal checks | 30 | Blocked · prerequisites |
| [B30-Q](tasks/fo4-25-30.md#b30-q) | Reconcile every geometry, physics and rooms route | 30 | Blocked · prerequisites |
| [B31-R](tasks/fo4-31-36.md#b31-r) | Expose LOD/map input manifest read-only | 31 | Blocked · prerequisites |
| [B31-I](tasks/fo4-31-36.md#b31-i) | Generate a bounded LOD/map output set | 31 | Blocked · prerequisites |
| [B31-A1](tasks/fo4-31-36.md#b31-a1) | Map tile and LOD manifests | 31 | Blocked · prerequisites |
| [B31-Q](tasks/fo4-31-36.md#b31-q) | Reconcile every lod and maps route | 31 | Blocked · prerequisites |
| [B32-R](tasks/fo4-31-36.md#b32-r) | Expose precombine and visibility dependencies read-only | 32 | Blocked · prerequisites |
| [B32-I](tasks/fo4-31-36.md#b32-i) | Rebuild one derived visibility group | 32 | Blocked · prerequisites |
| [B32-A1](tasks/fo4-31-36.md#b32-a1) | Visibility queries and precombine invalidation | 32 | Blocked · prerequisites |
| [B32-Q](tasks/fo4-31-36.md#b32-q) | Reconcile every precombines and visibility route | 32 | Blocked · prerequisites |
| [B33-R](tasks/fo4-31-36.md#b33-r) | Expose generator job inputs and lifecycle read-only | 33 | Blocked · prerequisites |
| [B33-I](tasks/fo4-31-36.md#b33-i) | Publish a revision-bound generation job | 33 | Blocked · prerequisites |
| [B33-A1](tasks/fo4-31-36.md#b33-a1) | Queue, progress and failure reporting | 33 | Blocked · prerequisites |
| [B33-Q](tasks/fo4-31-36.md#b33-q) | Reconcile every generation tools route | 33 | Blocked · prerequisites |
| [B34-R](tasks/fo4-31-36.md#b34-r) | Expose navmesh topology and identity read-only | 34 | Blocked · prerequisites |
| [B34-I](tasks/fo4-31-36.md#b34-i) | Edit one bounded navigation topology element | 34 | Blocked · prerequisites |
| [B34-A1](tasks/fo4-31-36.md#b34-a1) | Navmesh joins and topology validation | 34 | Blocked · prerequisites |
| [B34-Q](tasks/fo4-31-36.md#b34-q) | Reconcile every navmesh topology and display route | 34 | Blocked · prerequisites |
| [B35-R](tasks/fo4-31-36.md#b35-r) | Expose cuttable-object ownership read-only | 35 | Blocked · prerequisites |
| [B35-I](tasks/fo4-31-36.md#b35-i) | Clear or rebuild one cuttable association | 35 | Blocked · prerequisites |
| [B35-A1](tasks/fo4-31-36.md#b35-a1) | Cuttable rebuild and ownership reports | 35 | Blocked · prerequisites |
| [B35-Q](tasks/fo4-31-36.md#b35-q) | Reconcile every cuttable objects route | 35 | Blocked · prerequisites |
| [B36-R](tasks/fo4-31-36.md#b36-r) | Expose cover and finalization adjacency read-only | 36 | Blocked · prerequisites |
| [B36-I](tasks/fo4-31-36.md#b36-i) | Finalize a bounded navigation region | 36 | Blocked · prerequisites |
| [B36-A1](tasks/fo4-31-36.md#b36-a1) | Cover, neighbor boundaries and finalize report | 36 | Blocked · prerequisites |
| [B36-Q](tasks/fo4-31-36.md#b36-q) | Reconcile every cover and finalization route | 36 | Blocked · prerequisites |
| [B37-R](tasks/fo4-37-42.md#b37-r) | Expose path query result and diagnostics read-only | 37 | Blocked · prerequisites |
| [B37-I](tasks/fo4-37-42.md#b37-i) | Report paths on a verified navigation snapshot | 37 | Blocked · prerequisites |
| [B37-A1](tasks/fo4-37-42.md#b37-a1) | Path diagnostics and reachability report | 37 | Blocked · prerequisites |
| [B37-Q](tasks/fo4-37-42.md#b37-q) | Reconcile every path checks route | 37 | Blocked · prerequisites |
| [B38-R](tasks/fo4-37-42.md#b38-r) | Expose quest stages and event graph identities read-only | 38 | Blocked · prerequisites |
| [B38-I](tasks/fo4-37-42.md#b38-i) | Edit a verified stage/objective or event edge | 38 | Blocked · prerequisites |
| [B38-A1](tasks/fo4-37-42.md#b38-a1) | Quest stages and objectives | 38 | Blocked · prerequisites |
| [B38-A2](tasks/fo4-37-42.md#b38-a2) | Story Manager hierarchy and events | 38 | Blocked · prerequisites |
| [B38-Q](tasks/fo4-37-42.md#b38-q) | Reconcile every quests and story manager route | 38 | Blocked · prerequisites |
| [B39-R](tasks/fo4-37-42.md#b39-r) | Expose alias identities and condition ownership read-only | 39 | Blocked · prerequisites |
| [B39-I](tasks/fo4-37-42.md#b39-i) | Copy or reorder one condition list | 39 | Blocked · prerequisites |
| [B39-A1](tasks/fo4-37-42.md#b39-a1) | Condition typing and alias ordering | 39 | Blocked · prerequisites |
| [B39-Q](tasks/fo4-37-42.md#b39-q) | Reconcile every aliases and conditions route | 39 | Blocked · prerequisites |
| [B40-R](tasks/fo4-37-42.md#b40-r) | Expose topic/INFO ownership and order read-only | 40 | Blocked · prerequisites |
| [B40-I](tasks/fo4-37-42.md#b40-i) | Move a verified response between topics | 40 | Blocked · prerequisites |
| [B40-A1](tasks/fo4-37-42.md#b40-a1) | Response groups, speakers and localized text | 40 | Blocked · prerequisites |
| [B40-Q](tasks/fo4-37-42.md#b40-q) | Reconcile every topics and dialogue responses route | 40 | Blocked · prerequisites |
| [B41-R](tasks/fo4-37-42.md#b41-r) | Expose scene phase/action ownership read-only | 41 | Blocked · prerequisites |
| [B41-I](tasks/fo4-37-42.md#b41-i) | Move one supported dialogue action | 41 | Blocked · prerequisites |
| [B41-A1](tasks/fo4-37-42.md#b41-a1) | Phase, actor and track editing | 41 | Blocked · prerequisites |
| [B41-Q](tasks/fo4-37-42.md#b41-q) | Reconcile every dialogue scenes route | 41 | Blocked · prerequisites |
| [B42-R](tasks/fo4-37-42.md#b42-r) | Expose package schedules, targets and procedures read-only | 42 | Blocked · prerequisites |
| [B42-I](tasks/fo4-37-42.md#b42-i) | Edit one verified package procedure/target | 42 | Blocked · prerequisites |
| [B42-A1](tasks/fo4-37-42.md#b42-a1) | Schedules, procedure hierarchy and inheritance | 42 | Blocked · prerequisites |
| [B42-Q](tasks/fo4-37-42.md#b42-q) | Reconcile every ai packages route | 42 | Blocked · prerequisites |
| [B43-R](tasks/fo4-43-48.md#b43-r) | Expose Papyrus tool and compiler boundary read-only | 43 | Blocked · prerequisites |
| [B43-I](tasks/fo4-43-48.md#b43-i) | Run a cancellable compiler adapter | 43 | Blocked · prerequisites |
| [B43-A1](tasks/fo4-43-48.md#b43-a1) | Script source edits and build diagnostics | 43 | Blocked · prerequisites |
| [B43-Q](tasks/fo4-43-48.md#b43-q) | Reconcile every papyrus editing and compilation route | 43 | Blocked · prerequisites |
| [B44-R](tasks/fo4-43-48.md#b44-r) | Expose VM binding/property identity read-only | 44 | Blocked · prerequisites |
| [B44-I](tasks/fo4-43-48.md#b44-i) | Edit one verified script binding | 44 | Blocked · prerequisites |
| [B44-A1](tasks/fo4-43-48.md#b44-a1) | Fragments and property arrays | 44 | Blocked · prerequisites |
| [B44-Q](tasks/fo4-43-48.md#b44-q) | Reconcile every papyrus bindings route | 44 | Blocked · prerequisites |
| [B45-R](tasks/fo4-43-48.md#b45-r) | Expose voice asset and lip-file association read-only | 45 | Blocked · prerequisites |
| [B45-I](tasks/fo4-43-48.md#b45-i) | Resolve and prepare one spoken-dialogue asset | 45 | Blocked · prerequisites |
| [B45-A1](tasks/fo4-43-48.md#b45-a1) | Voice format and lip tooling boundaries | 45 | Blocked · prerequisites |
| [B45-Q](tasks/fo4-43-48.md#b45-q) | Reconcile every voice and lip sync route | 45 | Blocked · prerequisites |
| [B46-R](tasks/fo4-43-48.md#b46-r) | Expose animation, morph and camera property ownership read-only | 46 | Blocked · prerequisites |
| [B46-I](tasks/fo4-43-48.md#b46-i) | Apply one evidenced keyframe/morph property | 46 | Blocked · prerequisites |
| [B46-A1](tasks/fo4-43-48.md#b46-a1) | Animation and facial morph preview | 46 | Blocked · prerequisites |
| [B46-A2](tasks/fo4-43-48.md#b46-a2) | Camera tracks and key editing | 46 | Blocked · prerequisites |
| [B46-Q](tasks/fo4-43-48.md#b46-q) | Reconcile every animation, face and camera route | 46 | Blocked · prerequisites |
| [B47-R](tasks/fo4-43-48.md#b47-r) | Expose audio routing and effect references read-only | 47 | Blocked · prerequisites |
| [B47-I](tasks/fo4-43-48.md#b47-i) | Resolve an evidenced sound graph for preview | 47 | Blocked · prerequisites |
| [B47-A1](tasks/fo4-43-48.md#b47-a1) | Sound categories, descriptors and effects | 47 | Blocked · prerequisites |
| [B47-Q](tasks/fo4-43-48.md#b47-q) | Reconcile every audio graphs and effects route | 47 | Blocked · prerequisites |
| [B48-R](tasks/fo4-43-48.md#b48-r) | Expose model/material candidate precedence read-only | 48 | Blocked · prerequisites |
| [B48-I](tasks/fo4-43-48.md#b48-i) | Read and resolve one verified model/material combination | 48 | Blocked · prerequisites |
| [B48-A1](tasks/fo4-43-48.md#b48-a1) | Material substitution and mesh binding | 48 | Blocked · prerequisites |
| [B48-Q](tasks/fo4-43-48.md#b48-q) | Reconcile every models and materials route | 48 | Blocked · prerequisites |
| [B49-R](tasks/fo4-49-54.md#b49-r) | Expose archive members and precedence read-only | 49 | Blocked · prerequisites |
| [B49-I](tasks/fo4-49-54.md#b49-i) | Write one verified archive profile to a new target | 49 | Blocked · prerequisites |
| [B49-A1](tasks/fo4-49-54.md#b49-a1) | Loose/archive duplicate-source reporting | 49 | Blocked · prerequisites |
| [B49-Q](tasks/fo4-49-54.md#b49-q) | Reconcile every archives route | 49 | Blocked · prerequisites |
| [B50-R](tasks/fo4-49-54.md#b50-r) | Expose table/language source precedence read-only | 50 | Blocked · prerequisites |
| [B50-I](tasks/fo4-49-54.md#b50-i) | Update a verified localized table and entry | 50 | Blocked · prerequisites |
| [B50-A1](tasks/fo4-49-54.md#b50-a1) | Language switching and table presence | 50 | Blocked · prerequisites |
| [B50-Q](tasks/fo4-49-54.md#b50-q) | Reconcile every text and localization route | 50 | Blocked · prerequisites |
| [B51-R](tasks/fo4-49-54.md#b51-r) | Expose one exchange format per observed route read-only | 51 | Blocked · prerequisites |
| [B51-I](tasks/fo4-49-54.md#b51-i) | Run a selected format import/export transaction | 51 | Blocked · prerequisites |
| [B51-A1](tasks/fo4-49-54.md#b51-a1) | Import validation and export loss reporting | 51 | Blocked · prerequisites |
| [B51-Q](tasks/fo4-49-54.md#b51-q) | Reconcile every data import/export route | 51 | Blocked · prerequisites |
| [B52-R](tasks/fo4-49-54.md#b52-r) | Expose diagnostic coverage and provenance read-only | 52 | Blocked · prerequisites |
| [B52-I](tasks/fo4-49-54.md#b52-i) | Validate one additional evidenced failure class | 52 | Blocked · prerequisites |
| [B52-A1](tasks/fo4-49-54.md#b52-a1) | Link and structural diagnostics | 52 | Blocked · prerequisites |
| [B52-Q](tasks/fo4-49-54.md#b52-q) | Reconcile every document validation route | 52 | Blocked · prerequisites |
| [B53-R](tasks/fo4-49-54.md#b53-r) | Expose world report inputs and stale results read-only | 53 | Blocked · prerequisites |
| [B53-I](tasks/fo4-49-54.md#b53-i) | Generate a bounded world-check report | 53 | Blocked · prerequisites |
| [B53-A1](tasks/fo4-49-54.md#b53-a1) | Per-cell and aggregate world reports | 53 | Blocked · prerequisites |
| [B53-Q](tasks/fo4-49-54.md#b53-q) | Reconcile every world checks and reports route | 53 | Blocked · prerequisites |
| [B54-R](tasks/fo4-49-54.md#b54-r) | Expose distribution manifest and publishing boundary read-only | 54 | Blocked · prerequisites |
| [B54-I](tasks/fo4-49-54.md#b54-i) | Build and validate an offline package | 54 | Blocked · prerequisites |
| [B54-A1](tasks/fo4-49-54.md#b54-a1) | External delivery capability boundary | 54 | Blocked · prerequisites |
| [B54-Q](tasks/fo4-49-54.md#b54-q) | Reconcile every distribution route | 54 | Blocked · prerequisites |
| [PARITY](tasks/gates.md#parity) | Accept Fallout 4 backend coverage | 01–54 | Blocked · prerequisites |
| [PORT-GATE](tasks/gates.md#port-gate) | Verify platform support and release boundaries | 01,02,49 | Blocked · prerequisites |

### P3 / MCP

| ID | Task | Block(s) | Status at checkpoint |
|---|---|---|---|
| [M01](tasks/interfaces.md#m01) | Expose a read-only MCP command registry | 06,07,52 | Blocked · prerequisites |
| [M02](tasks/interfaces.md#m02) | Add permissioned MCP transactions | 02,09,11 | Blocked · prerequisites |
| [M03](tasks/interfaces.md#m03) | Run the June acceptance scenario over MCP | 06,38,40,44 | Blocked · prerequisites |

### P4 / GUI

| ID | Task | Block(s) | Status at checkpoint |
|---|---|---|---|
| [G00](tasks/interfaces.md#g00) | Boot the independent GUI shell | 05,06,10,26 | Blocked · prerequisites |
| [B01-U](tasks/fo4-01-06.md#b01-u) | Wire File set and load lifecycle to the GUI | 01 | Blocked · prerequisites |
| [B02-U](tasks/fo4-01-06.md#b02-u) | Wire Save and close to the GUI | 02 | Blocked · prerequisites |
| [B03-U](tasks/fo4-01-06.md#b03-u) | Wire Version control to the GUI | 03 | Blocked · prerequisites |
| [B04-U](tasks/fo4-01-06.md#b04-u) | Wire Active plugin conversion to the GUI | 04 | Blocked · prerequisites |
| [B05-U](tasks/fo4-01-06.md#b05-u) | Wire Preferences and help to the GUI | 05 | Blocked · prerequisites |
| [B06-U](tasks/fo4-01-06.md#b06-u) | Wire Workspace and windows to the GUI | 06 | Blocked · prerequisites |
| [B07-U](tasks/fo4-07-12.md#b07-u) | Wire Object Window to the GUI | 07 | Blocked · prerequisites |
| [B08-U](tasks/fo4-07-12.md#b08-u) | Wire Find and replace to the GUI | 08 | Blocked · prerequisites |
| [B09-U](tasks/fo4-07-12.md#b09-u) | Wire History and scene clipboard to the GUI | 09 | Blocked · prerequisites |
| [B10-U](tasks/fo4-07-12.md#b10-u) | Wire Input and picking to the GUI | 10 | Blocked · prerequisites |
| [B11-U](tasks/fo4-07-12.md#b11-u) | Wire Form creation and properties to the GUI | 11 | Blocked · prerequisites |
| [B12-U](tasks/fo4-07-12.md#b12-u) | Wire References and use reports to the GUI | 12 | Blocked · prerequisites |
| [B13-U](tasks/fo4-13-18.md#b13-u) | Wire Form lists and built-in values to the GUI | 13 | Blocked · prerequisites |
| [B14-U](tasks/fo4-13-18.md#b14-u) | Wire Characters to the GUI | 14 | Blocked · prerequisites |
| [B15-U](tasks/fo4-13-18.md#b15-u) | Wire Perks and combat data to the GUI | 15 | Blocked · prerequisites |
| [B16-U](tasks/fo4-13-18.md#b16-u) | Wire Equipment and inventory definitions to the GUI | 16 | Blocked · prerequisites |
| [B17-U](tasks/fo4-13-18.md#b17-u) | Wire Templates and object modifications to the GUI | 17 | Blocked · prerequisites |
| [B18-U](tasks/fo4-13-18.md#b18-u) | Wire Recipes and workshop to the GUI | 18 | Blocked · prerequisites |
| [B19-U](tasks/fo4-19-24.md#b19-u) | Wire Inventory, leveled lists and loot to the GUI | 19 | Blocked · prerequisites |
| [B20-U](tasks/fo4-19-24.md#b20-u) | Wire Effects and consumables to the GUI | 20 | Blocked · prerequisites |
| [B21-U](tasks/fo4-19-24.md#b21-u) | Wire Text objects to the GUI | 21 | Blocked · prerequisites |
| [B22-U](tasks/fo4-19-24.md#b22-u) | Wire Basic objects and destructibles to the GUI | 22 | Blocked · prerequisites |
| [B23-U](tasks/fo4-19-24.md#b23-u) | Wire World hierarchy to the GUI | 23 | Blocked · prerequisites |
| [B24-U](tasks/fo4-19-24.md#b24-u) | Wire Placed references and mass editing to the GUI | 24 | Blocked · prerequisites |
| [B25-U](tasks/fo4-25-30.md#b25-u) | Wire Layers and assemblies to the GUI | 25 | Blocked · prerequisites |
| [B26-U](tasks/fo4-25-30.md#b26-u) | Wire Render Window to the GUI | 26 | Blocked · prerequisites |
| [B27-U](tasks/fo4-25-30.md#b27-u) | Wire Preview and palettes to the GUI | 27 | Blocked · prerequisites |
| [B28-U](tasks/fo4-25-30.md#b28-u) | Wire Landscape to the GUI | 28 | Blocked · prerequisites |
| [B29-U](tasks/fo4-25-30.md#b29-u) | Wire Light, water and weather to the GUI | 29 | Blocked · prerequisites |
| [B30-U](tasks/fo4-25-30.md#b30-u) | Wire Geometry, physics and rooms to the GUI | 30 | Blocked · prerequisites |
| [B31-U](tasks/fo4-31-36.md#b31-u) | Wire LOD and maps to the GUI | 31 | Blocked · prerequisites |
| [B32-U](tasks/fo4-31-36.md#b32-u) | Wire Precombines and visibility to the GUI | 32 | Blocked · prerequisites |
| [B33-U](tasks/fo4-31-36.md#b33-u) | Wire Generation tools to the GUI | 33 | Blocked · prerequisites |
| [B34-U](tasks/fo4-31-36.md#b34-u) | Wire Navmesh topology and display to the GUI | 34 | Blocked · prerequisites |
| [B35-U](tasks/fo4-31-36.md#b35-u) | Wire Cuttable objects to the GUI | 35 | Blocked · prerequisites |
| [B36-U](tasks/fo4-31-36.md#b36-u) | Wire Cover and finalization to the GUI | 36 | Blocked · prerequisites |
| [B37-U](tasks/fo4-37-42.md#b37-u) | Wire Path checks to the GUI | 37 | Blocked · prerequisites |
| [B38-U](tasks/fo4-37-42.md#b38-u) | Wire Quests and Story Manager to the GUI | 38 | Blocked · prerequisites |
| [B39-U](tasks/fo4-37-42.md#b39-u) | Wire Aliases and conditions to the GUI | 39 | Blocked · prerequisites |
| [B40-U](tasks/fo4-37-42.md#b40-u) | Wire Topics and dialogue responses to the GUI | 40 | Blocked · prerequisites |
| [B41-U](tasks/fo4-37-42.md#b41-u) | Wire Dialogue scenes to the GUI | 41 | Blocked · prerequisites |
| [B42-U](tasks/fo4-37-42.md#b42-u) | Wire AI Packages to the GUI | 42 | Blocked · prerequisites |
| [B43-U](tasks/fo4-43-48.md#b43-u) | Wire Papyrus editing and compilation to the GUI | 43 | Blocked · prerequisites |
| [B44-U](tasks/fo4-43-48.md#b44-u) | Wire Papyrus bindings to the GUI | 44 | Blocked · prerequisites |
| [B45-U](tasks/fo4-43-48.md#b45-u) | Wire Voice and Lip Sync to the GUI | 45 | Blocked · prerequisites |
| [B46-U](tasks/fo4-43-48.md#b46-u) | Wire Animation, face and camera to the GUI | 46 | Blocked · prerequisites |
| [B47-U](tasks/fo4-43-48.md#b47-u) | Wire Audio graphs and effects to the GUI | 47 | Blocked · prerequisites |
| [B48-U](tasks/fo4-43-48.md#b48-u) | Wire Models and materials to the GUI | 48 | Blocked · prerequisites |
| [B49-U](tasks/fo4-49-54.md#b49-u) | Wire Archives to the GUI | 49 | Blocked · prerequisites |
| [B50-U](tasks/fo4-49-54.md#b50-u) | Wire Text and localization to the GUI | 50 | Blocked · prerequisites |
| [B51-U](tasks/fo4-49-54.md#b51-u) | Wire Data import/export to the GUI | 51 | Blocked · prerequisites |
| [B52-U](tasks/fo4-49-54.md#b52-u) | Wire Document validation to the GUI | 52 | Blocked · prerequisites |
| [B53-U](tasks/fo4-49-54.md#b53-u) | Wire World checks and reports to the GUI | 53 | Blocked · prerequisites |
| [B54-U](tasks/fo4-49-54.md#b54-u) | Wire Distribution to the GUI | 54 | Blocked · prerequisites |
| [UI-END](tasks/gates.md#ui-end) | Accept the complete FO4 editor integration | 01–54 | Blocked · prerequisites |

### P5 / later game discovery

| ID | Task | Block(s) | Status at checkpoint |
|---|---|---|---|
| [X01](tasks/future-games.md#x01) | Discover Skyrim SE/AE compatibility boundaries | 01,52 | Blocked · prerequisites |
| [X01-GATE](tasks/future-games.md#x01-gate) | Accept separate Skyrim SE and AE releases before Starfield discovery | independent | Blocked · prerequisites |
| [X02](tasks/future-games.md#x02) | Discover Starfield engine and editor boundaries | 01,52 | Blocked · prerequisites |

## Earlier acceptance notes and verification gates

Legacy links from the old queue are preserved. For the prior working notes use each linked evidence section; for current claims use the live index above.

<a id="development-task-queue"></a>
- [Development task queue](#all-future-task-cards)
<a id="statuses"></a>
- [Statuses](TASKS-BACKLOG.md#taking-a-task)
<a id="recent-accepted-maintainer-stages"></a>
- [Recent accepted maintainer stages](TASKS-COMPLETED.md#detailed-completed-tasks)
<a id="ready-for-contributors"></a>
- [Ready for contributors](#p0--published-evidence)
<a id="nck-41-independently-observed-cont-evidence"></a>
- [NCK-41: independently observed CONT evidence](TASKS-EVIDENCE.md#nck-41-independently-observed-cont-evidence)
<a id="nck-42-independently-observed-legacy-cont-evidence"></a>
- [NCK-42: independently observed legacy CONT evidence](TASKS-EVIDENCE.md#nck-42-independently-observed-legacy-cont-evidence)
<a id="nck-43-independently-observed-furn-evidence"></a>
- [NCK-43: independently observed FURN evidence](TASKS-EVIDENCE.md#nck-43-independently-observed-furn-evidence)
<a id="nck-44-independently-observed-legacy-furn-evidence"></a>
- [NCK-44: independently observed legacy FURN evidence](TASKS-EVIDENCE.md#nck-44-independently-observed-legacy-furn-evidence)
<a id="nck-45-independently-observed-flor-evidence"></a>
- [NCK-45: independently observed FLOR evidence](TASKS-EVIDENCE.md#nck-45-independently-observed-flor-evidence)
<a id="nck-46-independently-observed-gras-evidence"></a>
- [NCK-46: independently observed GRAS evidence](TASKS-EVIDENCE.md#nck-46-independently-observed-gras-evidence)
<a id="nck-47-independently-observed-mstt-evidence"></a>
- [NCK-47: independently observed MSTT evidence](TASKS-EVIDENCE.md#nck-47-independently-observed-mstt-evidence)
<a id="nck-48-independently-observed-mstt-legacy-evidence"></a>
- [NCK-48: independently observed MSTT legacy evidence](TASKS-EVIDENCE.md#nck-48-independently-observed-mstt-legacy-evidence)
<a id="nck-49-independently-observed-scol-v131-evidence"></a>
- [NCK-49: independently observed SCOL v131 evidence](TASKS-EVIDENCE.md#nck-49-independently-observed-scol-v131-evidence)
<a id="nck-50-independently-observed-scol-legacy-evidence"></a>
- [NCK-50: independently observed SCOL legacy evidence](TASKS-EVIDENCE.md#nck-50-independently-observed-scol-legacy-evidence)
<a id="done"></a>
- [Done](TASKS-EVIDENCE.md#done)
<a id="nck-51-independently-observed-debr-v131-evidence"></a>
- [NCK-51 independently observed DEBR v131 evidence](TASKS-EVIDENCE.md#nck-51-independently-observed-debr-v131-evidence)
<a id="nck-52-independently-observed-tree-v126-evidence"></a>
- [NCK-52 independently observed TREE v126 evidence](TASKS-EVIDENCE.md#nck-52-independently-observed-tree-v126-evidence)
<a id="nck-53-verification-plan"></a>
- [NCK-53 verification plan](TASKS-EVIDENCE.md#nck-53-verification-plan)
<a id="txst-v131"></a>
- [TXST v131](TASKS-EVIDENCE.md#txst-v131)
<a id="nck-53-candidate-checks"></a>
- [NCK-53 candidate checks](TASKS-EVIDENCE.md#nck-53-candidate-checks)
<a id="nck-54-verification-gates"></a>
- [NCK-54 verification gates](TASKS-EVIDENCE.md#nck-54-verification-gates)
<a id="nck-55-verification-gates"></a>
- [NCK-55 verification gates](TASKS-EVIDENCE.md#nck-55-verification-gates)
<a id="nck-56-verification-gates"></a>
- [NCK-56 verification gates](TASKS-EVIDENCE.md#nck-56-verification-gates)
<a id="nck-57-verification-gates"></a>
- [NCK-57 verification gates](TASKS-EVIDENCE.md#nck-57-verification-gates)
<a id="nck-58-verification-gates"></a>
- [NCK-58 verification gates](TASKS-EVIDENCE.md#nck-58-verification-gates)
<a id="nck-r05-verification-gates"></a>
- [NCK-R05 verification gates](TASKS-EVIDENCE.md#nck-r05-verification-gates)
<a id="nck-59-verification-gates"></a>
- [NCK-59 verification gates](TASKS-EVIDENCE.md#nck-59-verification-gates)
<a id="nck-60-observed-legacy-sndr-raw-metadata"></a>
- [NCK-60: observed legacy SNDR raw metadata](TASKS-EVIDENCE.md#nck-60-observed-legacy-sndr-raw-metadata)
<a id="nck-61-r07c-synthetic-resource-paths"></a>
- [NCK-61: R07C synthetic resource paths](TASKS-EVIDENCE.md#nck-61-r07c-synthetic-resource-paths)
<a id="nck-62-unix-preview-identity"></a>
- [NCK-62 Unix preview identity](TASKS-EVIDENCE.md#nck-62-unix-preview-identity)
