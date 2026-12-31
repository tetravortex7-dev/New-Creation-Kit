# future games — task cards

[Unified register](../TASKS.md) · [Claim and result policy](../TASKS-BACKLOG.md) · [Verified backend contracts](../API.md) · [Errors](../API_ERRORS.md)

<a id="x01"></a>
### X01 · Discover Skyrim SE/AE compatibility boundaries

- **Block(s), priority, snapshot:** 01,52; P5 / later game discovery; Blocked · prerequisites.
- **Depends on:** [UI-END](../tasks/gates.md#ui-end).
- **Deliver:** Inventory legally installed SE/AE versions and map differences in files, commands, resources and supported tooling; separate the editions, without claiming FO4 compatibility.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Record independent identifiers, fixture provenance and repeatable observation cases for each edition; any missing install is unknown. Output is a scoped map and split candidates, not an engine implementation.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="x01-gate"></a>
### X01-GATE · Accept separate Skyrim SE and AE releases before Starfield discovery

- **Block(s), priority, snapshot:** independent SE/AE product; P5 / later game discovery; Blocked · prerequisites.
- **Depends on:** [X01](../tasks/future-games.md#x01) **and all new mandatory implementation/verification IDs to be enumerated from the independently reviewed SE/AE maps**. The gate does not become available on X01 completion alone.
- **Deliver:** Release acceptance reports for both Skyrim SE and AE and an explicit index of evidence-backed release scope, including new game-specific implementation cards, verified source SHAs and per-edition fixtures and native evidence. Fill the actual prerequisite IDs into this card after discovery; today those tasks cannot be specified honestly.
- **Outside scope:** No FO4 compatibility assumption, speculative engine feature list, runtime borrowing, or early Starfield work.
- **Cases and expected evidence:** Trace every required item from each edition's independent acceptance map to implemented/tested work. For each release repeat an independently scoped create/edit/save/reopen scenario in its real editor and game, preserving original data. Failure, missing release criterion or an unenumerated implementation dependency keeps this gate closed.
- **How to check:** Use separately versioned SE and AE fixture manifests and commands established by X01; publish measured per-edition results and review verdicts. No SE/AE harness or honest runtime result exists at this checkpoint.
- **Acceptance:** [ ] both discovery maps signed off; [ ] every mandatory implementation/verification ID explicitly linked and accepted, not just planned; [ ] both releases independently accepted on their own games/versions.
- **Actual:** Not run/Pending. Discovery only is insufficient; no implementation task count asserted.

<a id="x02"></a>
### X02 · Discover Starfield engine and editor boundaries

- **Block(s), priority, snapshot:** 01,52; P5 / later game discovery; Blocked · prerequisites.
- **Depends on:** [X01-GATE](../tasks/future-games.md#x01-gate).
- **Deliver:** Build an independent inventory and fixture plan only only after Skyrim SE/AE delivery is independently accepted; no copied FO4/Skyrim layouts or product support promise.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** For each claimed family provide a separate Starfield source/build and observation; missing data is labeled unknown. Produce a distinct roadmap before proposing implementation.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.
