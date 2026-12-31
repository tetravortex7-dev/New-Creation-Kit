# published and census — task cards

[Unified register](../TASKS.md) · [Claim and result policy](../TASKS-BACKLOG.md) · [Verified backend contracts](../API.md) · [Errors](../API_ERRORS.md)

<a id="r02"></a>
### R02 · LVLI/LVLN physical evidence

- **Block(s), priority, snapshot:** 19; P0 / published evidence; Ready · published. [Published issue #32](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/32) (canonical claim/specification).
- **Depends on:** None (independent evidence only).
- **Deliver:** Build an independent physical-layout inventory keyed by file/version, flags, ordered subrecords and observed sizes. Include duplicates and unknowns; do not implement a decoder or infer loot probabilities.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Scan every eligible record in the declared hashed corpus. Reconcile per-version totals with the raw scan; independently decode a minimal, truncated and out-of-order synthetic sample, recording which cases remain unsupported.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="r03"></a>
### R03 · BOOK/MESG localization evidence

- **Block(s), priority, snapshot:** 21,50; P0 / published evidence; Ready · published. [Published issue #33](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/33) (canonical claim/specification).
- **Depends on:** None (independent evidence only).
- **Deliver:** Separate physical BOOK/MESG text references from actual string-table resolution across localized and inline fixtures. Do not edit records or generalize across unobserved versions.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Collect every observed version tuple, raw bytes/offset evidence, an unresolved key and inline-vs-ID cases; independent checks reproduce the reported counts without choosing a fallback.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="r04"></a>
### R04 · Original Object Window observation

- **Block(s), priority, snapshot:** 07; P0 / published evidence; Ready · published. [Published issue #34](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/34) (canonical claim/specification).
- **Depends on:** None (independent evidence only).
- **Deliver:** On Windows capture native category/sort/filter/selection runs, before and after load. This is observation, not an egui implementation.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Repeat the same category/filter twice, reverse sort, and change selection. Record row identity, filter scope, ordering, empty-state and any differences, with original hashes unchanged.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="r06"></a>
### R06 · OPT-27 independent A/B reproduction

- **Block(s), priority, snapshot:** 01; P0 / published evidence; Ready · published. [Published issue #35](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/35) (canonical claim/specification).
- **Depends on:** None (independent evidence only).
- **Deliver:** Reproduce the standalone loader validation change on the same fixture and readiness boundary. No new production timing hooks or native CK speed claim.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Run 32 timed matched trials under the issue protocol; compare output equality, wall time, CPU and memory, variance and outliers. A slower result is still reportable; inequivalent outputs invalidate comparison.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="r07b"></a>
### R07B · Linux source-proof design

- **Block(s), priority, snapshot:** 01,49; P0 / published evidence; Done · accepted. [Published issue #36](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/36) (canonical claim/specification).
- **Depends on:** None (independent evidence only).
- **Deliver:** Produce a decision matrix for locality/identity and refusal states. Accepted weak identity metadata does not prove immutable source content.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Use fixtures for replacement at identical length/time, link-count ambiguity and unavailable proof. Every unproven case must be identified as refused; record the specific proof still missing.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Accepted as a report only: [decision matrix](../PORTABILITY.md#r07b-linux-source-proof-decision-matrix), unchanged source `9a5def30c5f9ac3ec880e4a74227b6540f426dd0`, report candidate `ea8c790531a28e5a6ee13e8f26dc7431eee0d514`. Author and independent GO each ran 47 Debug and 47 Release tests twice (188 per reviewer, zero failed/ignored/filtered), plus 16 separate CLI refusal controls with stable bytes and no output. The report establishes no positive strict Linux source-integrity guarantee; Windows, installed files and native compatibility not run. C10 is separate implementation work.

<a id="r07d"></a>
### R07D · Fingerprint provider verification

- **Block(s), priority, snapshot:** 01,49; P0 / published evidence; Done · accepted. [Published issue #37](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/37) (canonical claim/specification).
- **Depends on:** None (independent evidence only).
- **Deliver:** Independently verify existing provider vectors and byte/source binding on supported platforms. Do not claim installed strict Linux reads without verified source integrity under C10.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Check known vectors, missing provider and changed binding. Report memory/provider results independently of installed gates; mark any unavailable installed route Blocked, never PASS.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Accepted in the documented memory/provider scope: [provider matrix](../PORTABILITY.md#r07d-provider-verification), source `c93a7d43955735a5ef1aa69bcabb6cf10fbbc59b`, report candidate `e7a3368f7bab5608369f57529314be9bb2c583b5`; independent Linux GO, 58 Debug + 58 Release PASS, reproduced independently; Windows 53 Debug + 53 Release PASS, one installed-only test ignored per profile. 40 Linux and 12 Windows independent digest comparisons matched; no mandatory Linux libcrypto dependency and Windows BCrypt verified. Naturally absent provider and second Linux distribution not run; strict installed Linux remains blocked pending C10 implementation and verification. No production edits.

<a id="r08"></a>
### R08 · Shared GUI/MCP command contract design

- **Block(s), priority, snapshot:** 06,07; P0 / published evidence; Done · accepted. [Published issue #38](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/38) (canonical claim/specification).
- **Depends on:** None (independent evidence only).
- **Deliver:** Map existing API reads, mutations, revisions and errors to a transport-neutral command specification. Design only; no GUI or MCP runtime.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Trace a read, stale selection, rejected edit, undo, valid save and failed save to one API contract each; list unmapped cases as gaps, with no invented implementation.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Accepted report-only: [local document command contract](../R08.md), source `2452714b1b4d185faf11e84fb528871bc743a06d`, corrected candidate `89a497ae46da52b5b0b36e903836b15acad92249` with independent delta GO. 33 proposed JSON scenarios, 11 commands; author and independent reviewer each reproduced 49 targeted Linux synthetic passes per profile, plus a separate overlapping file-backed filter with 13 passed/3 refused failures/2 ignored per profile. Three exact Windows Release equivalents each passed. No implementation or runtime JSON/MCP/GUI verification, no installed/native tests.

<a id="routes"></a>
### ROUTES · Census auxiliary menu and dialog routes

- **Block(s), priority, snapshot:** 01–54; P1 / FO4 evidence; Available · not claimed.
- **Depends on:** [NCK-70](../TASKS-COMPLETED.md#nck-70).
- **Deliver:** Map all 70 auxiliary resources (377 items) by owner/context and the 513 dialog templates by resource ID/status; record whether route is public, internal, unknown, disabled or external. Reuse the 213 main-command map and the 126 Object Window nodes. No new implementation.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Recount all resource IDs against the matching installed CK build; duplicate labels remain distinct. For ambiguous routes capture a bounded native probe and owning window or record unresolved; any uncovered required route blocks PARITY.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.
