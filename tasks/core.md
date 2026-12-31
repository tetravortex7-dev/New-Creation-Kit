# core — task cards

[Unified register](TASKS.md) · [Claim and result policy](TASKS-BACKLOG.md) · [Verified backend contracts](../API.md) · [Errors](../API_ERRORS.md)

<a id="c01"></a>
### C01 · Export one verified synthetic GLOB plugin

- **Block(s), priority, snapshot:** 01,02,11; P0 / core; Done · accepted.
- **Depends on:** [NCK-70](TASKS-COMPLETED.md#nck-70).
- **Deliver:** Connect the accepted byte builder to a new-destination export; one masterless ordinary ESP only. No general Save, overwrite, native acceptance or game installation.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** Write to a new temp destination, compare every byte with the in-memory oracle, reopen read-only, then repeat against an existing/unwritable target: no original/prior file changes.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-save/Cargo.toml --locked --offline --test export` (repeat with `--release`). Add planned `rust-loader/ck-save/tests/register_c01.rs` or equivalent named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-71](TASKS-COMPLETED.md#nck-71), source `e6aee81b946bd5fb0839bf5b0477451290f7321e`, [issue #39](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/39). Independent GO; 23 Debug + 23 Release Linux PASS including Unix permission denial. Windows 23 Debug + 23 Release PASS including separate strict file-backed reopen of both fixtures and unchanged bytes. Exact 108/362-byte outputs, prior output/staging preserved. No native CK/game or CLI acceptance.

<a id="c02"></a>
### C02 · Read back the new plugin through the public CLI

- **Block(s), priority, snapshot:** 01,11,13; P0 / core; Done · accepted.
- **Depends on:** [C01](../tasks/core.md#c01).
- **Deliver:** Exercise real CLI input/exit, TES4 header and one GLOB identity/value against an independent expected record, not a call back into the builder. No native claims.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** One generated fixture must yield exactly the expected header/group/GLOB; corrupt size or group bounds must produce a stable failure, never partial success.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test catalog_e2e` (repeat with `--release`). Add planned `rust-loader/ck-cli/tests/register_c02.rs` or equivalent named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-72](TASKS-COMPLETED.md#nck-72), source `e9ff0e940172975fb21707e693500bec56b9dc13`, [issue #40](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/40). Independent text-only GO; Linux 8 positive Debug + 8 Release PASS plus four strict-locality file-backed refusals per profile. Windows 36 Debug + 36 Release PASS, actual CLI generated ESP and five corruption refusal paths, byte preservation. No native CK/game acceptance.

<a id="c03"></a>
### C03 · Observe native CK acceptance of the generated plugin

- **Block(s), priority, snapshot:** 01,11; P0 / core; Done · accepted.
- **Depends on:** [C02](../tasks/core.md#c02).
- **Deliver:** Open a disposable byte-identical copy in the installed supported Fallout 4 CK; log load warnings, active-file selection and GLOB identity/value. No native write-back to original data.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Compare known-good control, generated copy and malformed copy. Record actual acceptance or refusal and hashes; refusal blocks compatibility and requires correction/retest, not a promoted PASS.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Accepted as [NCK-73](TASKS-COMPLETED.md#nck-73), [native observation](../reports/C03.md), exact reviewed report `92f02fc17dfbbdd1fb533ce14e34b1fd0446d928`, independent GO. Two masterless native-created positive and two NCK-generated positive reads matched value/identity; two malformed reads showed explicit warnings and defaulted value, not hard refusal. All three fixture hashes and 20 original plugins unchanged in observed reads. Earlier dependent BOOK control remains unverified. No runtime or general native parity claim.

<a id="c04"></a>
### C04 · Create the first new form in a live transaction

- **Block(s), priority, snapshot:** 02,11; P0 / core; Done · accepted.
- **Depends on:** [C03](../tasks/core.md#c03).
- **Deliver:** Implement verified single-GLOB create against active ordinary ESP with a revision-bound identity reservation; do not add other record families or external masters.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** Cancel, collision, exhausted namespace and stale transaction leave allocator/history/hash unchanged; committed create appears exactly once with the observed group/header updates.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-edit/Cargo.toml --locked --offline --test lifecycle` (repeat with `--release`). Add planned `rust-loader/ck-edit/tests/register_c04.rs` or equivalent named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-74](TASKS-COMPLETED.md#nck-74), source `a5d707cb874d29029d9ef81e435e6da0da7c765d`, [issue #42](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/42). Original 102 Debug + 102 Release focused checks; initial independent NO-GO for TES4 EDID collision/malformed framing, fixed with two failing-before/passing-after regressions and CNAM control. Corrected 15 register + 2 lifecycle PASS per Linux profile, independently repeated with GO. Windows Release 40 executed PASS, one existing installed-only session test ignored. A read-only 150-byte stock-CK-created native control produced an exact 208-byte two-GLOB memory result; original SHA-256 and values unchanged. [Detailed evidence](../reports/C04.md). C05 history, persistence and game runtime remain outside scope.

<a id="c05"></a>
### C05 · Carry a created form through undo, redo and save/reopen

- **Block(s), priority, snapshot:** 02,09,11; P0 / core; Done · accepted.
- **Depends on:** [C04](../tasks/core.md#c04).
- **Deliver:** Integrate the C04 operation with one history unit and safe Save As; no destructive source overwrite.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** Create, undo, redo, save to new file and fresh reopen: same FormID/raw value, exactly one group and consistent next ID; injected publication failure keeps pending state.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-document/Cargo.toml --locked --offline --lib` (repeat with `--release`). Add planned `rust-loader/ck-document/tests/register_c05.rs` or equivalent named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-75](TASKS-COMPLETED.md#nck-75), source `8b2fa6bb186b5bbcbbb19efa1d30861502bfe92e`, [issue #43](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/43). Independent GO, 16/16 Debug and Release. Windows register_c05 8/8 with strict disk reopen and replaced-source refusal; injected collision test passed. Full checkpoint: 42 fmt/check PASS, 875 cargo-reported PASS / 81 existing strict Linux refusals / 81 ignored per Linux profile; Windows 730 Release + 386 Debug + 77 installed E2E PASS, 26 fixture hashes unchanged. [Detailed evidence](../reports/C05.md). Game execution and public workflow remain C06.

<a id="c06"></a>
### C06 · Gate the minimal headless authoring workflow

- **Block(s), priority, snapshot:** 01,02,12,52; P0 / core; Done · accepted.
- **Depends on:** [C05](../tasks/core.md#c05).
- **Deliver:** One documented reproducible public CLI flow from open through create/edit/inspect/validate to save and fresh reopen, with expected positive/negative transcripts and no implicit CK dependence.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** A contributor executes it on clean synthetic data; a failed mutation produces nonzero exit and no output. Separately in an isolated FO4 game profile, load only the disposable exported plugin plus required masters, confirm the exact new GLOB owner/EDID and raw-equivalent value with a documented in-game lookup and a control without the plugin, then restore the profile and verify original hashes. Log game build, active file order, observation and limitations. Native CK load (C03), file parsing and the running game are distinct gates; no game run means C06 is not accepted.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test catalog_e2e` (repeat with `--release`). Add planned `rust-loader/ck-cli/tests/register_c06.rs` or equivalent named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-76](TASKS-COMPLETED.md#nck-76), source `354a465c7e5f7358485216820eb743270b5866d8`, [issue #44](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/44). Independent GO, 35 PASS per Linux profile and two reproduced strict locality refusals; Windows 26/26 Release PASS and four actual CLI scripts passed expected exit codes. Fallout4.exe 1.11.240.0 isolated control without plugin: C06_Probe absent, Timescale 20.00; with verified sole added Probe.esp: C06_Probe 42.50 via help globals and direct GetGlobalValue. Verified file owner/local ID and raw-equivalent value, profile restored and originals unchanged. [Detailed evidence](../reports/C06.md). No general native parity.

<a id="c07"></a>
### C07 · Separate incremental loading from initial open

- **Block(s), priority, snapshot:** 01,49; P0 / core; Done · accepted.
- **Depends on:** [C06](../tasks/core.md#c06).
- **Deliver:** Define a standalone public load/reload contract covering stage/commit/cancel, master dependencies and generation, using existing crates rather than duplicating the loader.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** Reload new file order and cancel mid-request; previous published session remains available until the new generation commits; missing masters do not replace it.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-session/Cargo.toml --locked --offline --test publication` (repeat with `--release`). Run the implemented `rust-loader/ck-session/tests/register_c07.rs` named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-77](TASKS-COMPLETED.md#nck-77), source `03e31cb6fe6abbe937ef553de7f7cfab93c5ab83`, [issue #45](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/45). Independent GO; full checkpoint 42 format/check PASS, Linux 893 PASS / 81 matching prior strict locality refusals / 81 ignored per profile; Windows 749 Release + 394 Debug + 77 installed E2E + 1 independent file-backed reorder PASS, zero failed; 26 hashes unchanged. C07 file-origin replacement rejected on Windows, old generation preserved, fresh retry published; independent file-backed reorder published only on commit. [Detailed report](../reports/C07.md). No C08, public CLI reload endpoint, parsed-record reuse, Linux file-backed success or performance claim.

<a id="c08"></a>
### C08 · Exercise installed combinations and preserve original files

- **Block(s), priority, snapshot:** 01,02,52; P0 / core; Done · accepted.
- **Depends on:** [C07](../tasks/core.md#c07).
- **Deliver:** Run permitted FO4/DLC and separately available authorized mod copies against the declared read/edit subset; report available/missing fixtures. Do not redistribute originals.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** Vary load order, remove a master and reload; compare catalog/reference results and open/save/reopen of the supported form to independently recorded expectations; hash all originals before/after.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test catalog_e2e` (repeat with `--release`). Run the implemented `rust-loader/ck-cli/tests/register_c08.rs` named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-78](TASKS-COMPLETED.md#nck-78), source `7aedc31671a6fd1bf51822335f4c909f7e0aade9`, [issue #46](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/46). Independent GO; Linux 26 PASS / 2 reproduced previous strict locality refusals / 3 ignored per profile; Windows Release 7/7 PASS (2 synthetic, 2 installed combinations, 2 catalog regressions, 1 installed catalog), zero failures. Official base+DLC selection 2,126,076 forms; separately authorized SimSettlements selection 2,169,344 forms. Reorder, missing master/order refusals, canceled reload retaining old generation, actual isolated edit/save/reopen and independent 116-byte oracle verified. All 16 original/cache hashes and sizes unchanged across 11 manifests. [Report](../reports/C08.md). No general mod compatibility, native execution, performance or new production operation claimed.

<a id="c09"></a>
### C09 · Measure native and standalone loading separately

- **Block(s), priority, snapshot:** 01; P0 / core; Blocked · prerequisites.
- **Depends on:** [R06](../tasks/published-and-census.md#r06), [C08](../tasks/core.md#c08).
- **Deliver:** Produce same-fixture report with explicit readiness boundaries, host and warm/cold conditions; never substitute CLI wall time for original editor time. No runtime patching or fallback toggle.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Match hashes/options, recheck equivalent outputs, then report repeated baseline/candidate samples and variance; non-equivalence prevents an improvement claim.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="c10"></a>
### C10 · Prove or explicitly refuse strict Linux source locality

- **Block(s), priority, snapshot:** 01,02,49; P0 / core; Available · not claimed.
- **Depends on:** [R07B](../tasks/published-and-census.md#r07b), [R07D](../tasks/published-and-census.md#r07d).
- **Deliver:** Implement only the source-proof design accepted under R07B, for verified deployment/filesystem classes. No weakening guard or blanket native parity claim.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** Inject replace/truncate/link/mount ambiguity around open and verified copy. Unproven sources refuse, supported paths keep all previously documented integrity guarantees.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-io/Cargo.toml --locked --offline --test source_and_window` (repeat with `--release`). Add planned `rust-loader/ck-io/tests/register_c10.rs` or equivalent named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="c11"></a>
### C11 · Verify actual Linux file-backed export/reopen

- **Block(s), priority, snapshot:** 02,49; P0 / core; Blocked · prerequisites.
- **Depends on:** [C10](../tasks/core.md#c10).
- **Deliver:** Run released-path tests on a verified supported Linux storage context. Distinguish Windows baselines and synthetic in-memory checks from installed strict IO.
- **Outside scope:** Only the stated verified format, owner and operations; no general native parity or neighboring feature by implication.
- **Cases and expected evidence:** A positive test really reads and saves a disposable source under proof, reopens it and compares bytes. A refused source publishes nothing. If platform proof unavailable, record Blocked, not PASS.
- **How to check:** Existing regression floor at repository root: `cargo test --manifest-path rust-loader/ck-save/Cargo.toml --locked --offline --test export` (repeat with `--release`). Add planned `rust-loader/ck-save/tests/register_c11.rs` or equivalent named regression in the contract-owning crate; execute its actual named target in both profiles. The existing suite alone does not test this new case.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="c12"></a>
### C12 · Triage the remaining loader performance hypotheses

- **Block(s), priority, snapshot:** 01,49; P0 / core; Blocked · prerequisites.
- **Depends on:** [C09](../tasks/core.md#c09).
- **Deliver:** Use PLAN's loader profiling scope to record measurable bottlenecks; include OPT-18 as deferred unless a reproducible reason to revisit appears. No unmeasured optimization accepted.
- **Outside scope:** No production edits, runtime or inferred native semantics.
- **Cases and expected evidence:** Rank 5–10 distinct hypotheses with workload and falsifier; test top hypothesis against baseline/independent equivalence and record rejection as a valid experiment outcome.
- **How to check:** Manual evidence procedure: execute the cases above on identified fixtures twice; compare independent observations, measurements or byte/state traces against explicit controls. From the repository root run `git diff --check` on the added report. No production code or Rust green count required for a report-only change.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="c13"></a>
### C13 · Record the bounded Windows alpha platform and standalone baseline

- **Block(s), priority, snapshot:** 01,02,49,52; P0 / core; Done · accepted.
- **Depends on:** [C08](../tasks/core.md#c08).
- **Deliver:** Record an evidence-backed alpha platform/route matrix and a reproducible standalone Windows NCK CLI baseline on the same exact authorized C08 official plugin selection. Specify tested executable build, OS/architecture, Rust profile, input identity/order, options, readiness boundary, warm/cold state, host and resource conditions, elapsed samples and variation. Report CPU and peak working set when available; explicitly label unmeasured metrics. Document the current strict Linux file-backed refusal separately from synthetic checks.
- **Outside scope:** Report-only; no loader behavior change, native performance comparison or speedup claim, positive Linux file-backed support, new mod compatibility, or closure of [C09](core.md#c09), [C10](core.md#c10), [C11](core.md#c11) or [PORT-GATE](gates.md#port-gate).
- **Cases and expected evidence:** Measure at least three sequential successful invocations of the exact same standalone Release CLI command, with a stated readiness boundary and cache conditions, using independent original/cache identity and ordered input verification. Confirm the expected C08 selection/count and diagnostics from actual output, not an inferred elapsed time. Verify originals and cache hashes/sizes before and after each run, including failures. On the actual supported Windows path, verify a representative unsupported/missing or invalid selection is refused without publishing an output; on Linux execute a representative strict file-backed refusal and identify the precise guard. Separate previously accepted evidence, newly measured results, unavailable cases and future support. Do not claim performance improvement without C09's separate native comparison.
- **How to check:** Manual report-only procedure: from the accepted source SHA use the documented [CLI profiles and installed checks](../rust-loader/ck-cli/README.md) and [fixture policy](../TESTING.md). Format the report with exact repeatable commands, raw sample values, summary range, output/count checks and fixture manifests (do not distribute game files or private logs). Run `git diff --check` and the [register verifier](VERIFY.md) from the repository root; independently review the evidence, negative control, and unchanged source tree. No invented Rust green count or full regression for a report-only change.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Record disagreement or unavailable behavior as a limit, not as support.
- **Actual:** Accepted as [NCK-79](TASKS-COMPLETED.md#nck-79), reviewed report `a449ba9a26d0cb424359732c91bf40cef8855b2b`, [issue #47](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/47). Independent delta GO; six actual Windows successful loads (three AC, three user-reported battery), two missing-master refusals with exit 1 and no Publish. AC readiness 3,736–3,833 ms (median 3,764), 2,126,076 forms, zero diagnostics within partial FLST projection; 16 pre/post manifests of six original/cache entries unchanged, nine AC power checks. Linux Release strict refusal test 1 PASS /0 failed /4 filtered; independently repeated, actual CLI exit 1 before framing. [Report](../reports/C13.md). No source/test changes, native comparison, code speedup or Linux file-backed success.

<a id="c14"></a>
### C14 · Expose revision-bound document reload and lifecycle through the CLI

- **Block(s), priority, snapshot:** 01,02; P0 / core; Done · accepted.
- **Depends on:** [C07](../tasks/core.md#c07), [C08](../tasks/core.md#c08), [C13](../tasks/core.md#c13).
- **Deliver:** Implement the bounded alpha A03 document-level open/reload/close flow, reusing the accepted C07 session stage/commit/cancel pipeline and the existing document/CLI facade. Define an explicit reload request bound to the current document revision; check it before any source staging or publication. Route actual document-script CLI through the same contract; preserve accepted existing open/close and dirty-change safeguards. Update API.md, API_ERRORS.md and CLI documentation with the exact new command, validation order and results.
- **Outside scope:** No general native file dialogs or parity, new record families, active-plugin authoring (A04), save/recovery expansion, GUI, MCP, parsed-record reuse or performance optimization. Do not close broader [B01-I](fo4-01-06.md#b01-i) or [B02-I](fo4-01-06.md#b02-i).
- **Cases and expected evidence:** Start with a closed document, open an exact synthetic two- or three-plugin set, inspect current ordered identities and revision. Successful explicit reload of a valid reordered/changed file set commits exactly one new generation, makes old selections/cursors/revisions stale, and does not reuse an unproven source. Stale reload after a successful reload or close/reopen must fail without staging or mutation; missing master, bad order, cancellation at publication, and dirty reload without explicit discard keep prior generation/history/selection/bytes. Clean close works; normal dirty close refuses and explicit discard obeys the existing contract. Demonstrate fresh reopen, actual CLI control/result traces and original bytes unchanged. Independently verify the direct document API and actual CLI including named negative controls. Exercise the authorized C08 Windows installed selection through the new applicable read/reload/cancel/close route on verified immutable cache, using minimal copies and independent before/after SHA-256 and exact ordered identity; Linux unproven file sources remain strict refusals.
- **How to check:** Existing regression floors at repository root: `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test document_profiles_and_close` and `cargo test --manifest-path rust-loader/ck-session/Cargo.toml --locked --offline --test publication` (repeat with `--release`). Include affected ck-document unit tests and relevant existing register_c07/register_c08 gates. Add planned `register_c14` or equivalent named direct API/CLI regression in the contract-owning crate, with nonzero actual cases in both profiles; run required Windows installed E2E and verify original/cache manifest. If shared publication behavior changes, run the required critical-mechanism regression. Do not modify/disable old assertions. Report distinct counts, strict Linux refusals and unavailable coverage.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-80](TASKS-COMPLETED.md#nck-80), reviewed source 54bd399080c9969657262c54c5be4a3dece117ce, [issue #48](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/48). Independent GO. Linux checkpoint: 901 PASS /81 previously known strict refusal failures /84 ignored per Debug and Release, same failure names as NCK-77; 42 fmt/check PASS. Windows: 757 Release +402 Debug synthetic PASS, 80 installed E2E PASS including C14, 1 independent file-backed reorder probe PASS, zero failures, all 16/26 original/cache hashes and sizes unchanged. [Report](../reports/C14.md). No broader B01/B02 parity or positive Linux file-backed support.

<a id="c15"></a>
### C15 · Verify and expose an ordinary ESP active role and ordered master list

- **Block(s), priority, snapshot:** 01; P0 / core; Done · accepted.
- **Depends on:** [C14](../tasks/core.md#c14), [C03](../tasks/core.md#c03).
- **Deliver:** Cover alpha A04 only. Independently observe the native CK 1.11.246.0 Data route on disposable authorized ordinary ESP/ESM fixtures, including active role and declared ordered masters; record exact observations and unsupported cases. Audit existing shared session/document/CLI active-file and master-order behavior and implement only missing bounded query/validation behavior. Expose exact ordered selected identities, active ordinary ESP and its ordered declared masters through shared document API and CLI using the existing lifecycle and validation, no duplicated parser. Read-only inspect must not dirty state. Document command, results and errors in API.md, API_ERRORS.md and CLI README.
- **Outside scope:** No general native parity, full B01-E/R/I closure, creating new ESPs or changing master declarations (A06), compact/light or other unobserved layouts, GUI, MCP, save expansion or performance claim.
- **Cases and expected evidence:** Native positive disposable ordinary ESP with declared parent masters (observe active role and list; repeat independently), negative/limited behavior documented without forcing native unsupported cases. Independent synthetic oracle for two ordered masters and one active ordinary ESP, read-only base, no active file, incorrect order, missing/cyclic/invalid master declaration and unsupported role; named direct API and actual CLI checks. Verify refusal before publication and unchanged prior revision/history after an invalid reload. Positive and negative exact fixture bytes preserved. Actual Windows installed selection or disposable authorized representative ESP/masters with original/cache hashes and lengths unchanged, no native write to originals. Strict Linux file-backed refusal remains.
- **How to check:** Existing floor: `cargo test --manifest-path rust-loader/ck-session/Cargo.toml --locked --offline --test publication` and `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c14` in Debug and Release; add a focused named `register_c15` or equivalent test in the contract-owning crate. Test relevant ck-masters/ck-document/CLI dependencies and actual Windows installed E2E. If a shared critical mechanism changes, full checkpoint required. Independent evidence/review GO, nonzero test runs, intact prior assertions.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-81](TASKS-COMPLETED.md#nck-81), reviewed source b89722ace78e3a69e8acc640ecbe049af9d45f76, [issue #49](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/49). Two independent stock CK 1.11.246.0 load observations, exact ordinary Active ESP and Parent Masters Z then A. Independent GO, 50 PASS/0 failures/4 ignored per Debug and Release. Author Linux: 283 PASS/12 expected strict locality refusals/30 ignored per profile. Windows Release 254 PASS, 0 failures (C15 6, C14 6, document lib 241, stock comparison 1); 20 original and 3 synthetic file SHA-256/length entries unchanged. No shared critical publication mutation. [Report](../reports/C15.md). No broader B01 parity or native negative behavior claimed.

<a id="c16"></a>
### C16 · Generalize revision-bound own FormID reservation for ordinary ESP

- **Block(s), priority, snapshot:** 02,11; P0 / core; Done · accepted.
- **Depends on:** [C05](../tasks/core.md#c05), [C15](../tasks/core.md#c15).
- **Deliver:** Alpha A05: implement the narrow general own-identity reservation/planning contract for an active supported ordinary ESP, including a declared-master selection, using the existing trusted registry, ck-keys fresh-key/occupancy logic and revision-bound editor lease rather than duplicating allocation. Bind to exact current revision and owner; account for active/deleted/reserved own IDs, reject unproven occupancy, foreign owner, unsupported flags/range, invalid cursor and exhausted namespace. Reservation/cancel/refusal must not change published bytes or history. Where existing C04 masterless GLOB creation consumes reservation, share the policy without expanding its currently proven creation scope or silently changing cursor-collision behavior. Expose the narrow backend API and any needed read-only CLI evidence; document exact contract, limits and errors in API.md/API_ERRORS.md and applicable contracts.
- **Outside scope:** No master declaration writes, arbitrary record creation, new record types, compact/light slots, broader B11 parity, native allocator equivalence, GUI or MCP. A06/A07 implement their own validated serialization/consumption; no pretend creation from planning alone.
- **Cases and expected evidence:** Independently encoded ordinary ESP with two masters, same local ID in different namespaces and own used/deleted IDs; prove owner-qualified reservation and correct raw/global distinction vs published order. Independently test clean masterless GLOB creation parity, exact HEDR cursor and unchanged original, occupied/delete collision, invalid and maximum cursor/exhaustion, second live reservation refusal, stale generation/revision, owner/source substitution, cancel/drop/retry, no active/unsupported flag and incomplete occupancy, and old undo/redo retry semantics. No cancellation/refusal may consume an ID, mutate history or change any source bytes. Test real Windows file-backed representative disposable inputs and unchanged pre/post SHA-256/lengths; strict Linux file-backed refusal remains.
- **How to check:** Existing floors `cargo test --manifest-path rust-loader/ck-edit/Cargo.toml --locked --offline --test lifecycle` and `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c15` in Debug/Release; affected ck-keys, ck-edit, ck-document and CLI tests; add named `register_c16` or equivalent direct API/CLI regression with independent oracle and real Windows E2E. Run full checkpoint if shared critical allocation or publication semantics change. Keep all existing checks and confirm nonzero counts; independently review before merge.
- **Acceptance:** [x] scoped deliverable and evidence above; [x] actual positive and negative/control results with fixture identity; [x] independent review and [common completion gate](TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Accepted as [NCK-82](TASKS-COMPLETED.md#nck-82), reviewed source 38e060813b9f09b521d7e9362498366f3ee6438c, [issue #50](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/50). Independent static GO (Neon High), independent cloud GO (Astra 6.2 High Sub): all 21 fmt/check passed; 918 PASS, 81 identical known strict Linux locality failures, 88 ignored in each Debug and Release. Windows corrected focused Release 44 PASS, 0 FAIL; full Windows checkpoint 1194 synthetic PASS and 81 installed PASS (1275 total, one initial invocation missing CK_NATIVE_DATA, exact rerun PASS); 41 installed SHA-256/length manifest entries unchanged. C04/C05/C15 and C16 negative and positive gates pass. [Report](../reports/C16.md). No native allocator equivalence, master declaration writes, arbitrary record creation, compact/light active authoring, GUI, MCP or positive strict Linux file-backed support.

<a id="c17"></a>
### C17 · Create a supported ordinary ESP with an ordered declared-master list

- **Block(s), priority, snapshot:** 01,11; P0 / core; Available · not claimed.
- **Depends on:** [C03](core.md#c03), [C15](core.md#c15), [C16](core.md#c16).
- **Deliver:** Alpha A06: implement bounded ordinary ESP initialization with an explicit supported ordered list of declared masters using existing trusted master selection and verified registry metadata. Produce a new isolated plugin only, exact TES4 header/HEDR/MAST/DATA layout using an independent byte oracle; bind to validated published order and supported ordinary role, reject invalid/missing/duplicate/cyclic/incompatible or reordered master requests before publishing or writing. Preserve existing masterless initialization behavior and API compatibility, original master files, prior publication and revision/history on refusal. Expose a narrow document/CLI entry, precise errors, and record reproducible stock CK 1.11.246.0 native positive open on a disposable generated plugin. No inference of native writer equivalence.
- **Outside scope:** No editing master declarations of existing files, arbitrary record creation, overrides, compact/light active authoring, additional group/record serialization, general B01/B11 parity, GUI or MCP. Do not write or modify original masters.
- **Cases and expected evidence:** Independently encode a supported ordinary new ESP with two nonalphabetically ordered valid masters; verify exact TES4 size/count, HEDR and cursor, ordered MAST/DATA, role and raw/published identity distinction against independent bytes; full validation/reopen and positive stock CK open of disposable output, exact pre/post SHA-256/lengths of authorized masters and existing destination. Negative tests missing/duplicate/self/cyclic masters, invalid order and unsupported role/flags, stale source/revision, occupied destination, cancel/refusal atomicity; masterless baseline unchanged. Verify exact API/CLI and error results; distinguish unsupported cases and native observations.
- **How to check:** Existing floors `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c15` and `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test register_c16`, affected ck-masters, ck-keys, ck-edit, ck-document and CLI Debug/Release. Add named register_c17 or equivalent independent byte/API/CLI regression, actual Windows file-backed E2E, native positive stock CK observation and before/after hashes. Run full checkpoint if shared parser/source/publication safety semantics change. Never weaken existing checks; report actual nonzero scenarios.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](TASKS-BACKLOG.md#completion).
- **Actual:** Not run/Pending. No candidate or runtime result is asserted.
