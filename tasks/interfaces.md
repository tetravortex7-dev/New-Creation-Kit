# interfaces — task cards

[Unified register](../TASKS.md) · [Claim and result policy](../TASKS-BACKLOG.md) · [Verified backend contracts](../API.md) · [Errors](../API_ERRORS.md)

<a id="m01"></a>
### M01 · Expose a read-only MCP command registry

- **Block(s), priority, snapshot:** 06,07,52; P3 / MCP; Blocked · prerequisites.
- **Depends on:** [C06](../tasks/core.md#c06), [R08](../tasks/published-and-census.md#r08), [PARITY](../tasks/gates.md#parity).
- **Deliver:** Map versioned read/list/inspect routes to headless contracts with explicit pagination, fixture identities and schema version. No GUI automation or writes.
- **Outside scope:** No GUI click emulation or broader privileges than the direct command.
- **Cases and expected evidence:** Two owners with same label retain distinct IDs; invalid parameters receive stable errors with no mutation; paging matches direct CLI ordered output.
- **How to check:** Planned protocol scenario **register_m01** in the future MCP integration target (not present yet); run the same inputs through CLI and a fresh MCP client. Existing regression floor if that backend changes: `cargo test --manifest-path rust-loader/ck-bridge/Cargo.toml --locked --offline --test bridge_contract` in Debug and Release.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="m02"></a>
### M02 · Add permissioned MCP transactions

- **Block(s), priority, snapshot:** 02,09,11; P3 / MCP; Blocked · prerequisites.
- **Depends on:** [M01](../tasks/interfaces.md#m01).
- **Deliver:** Scoped mutation, preview, commit/undo and save-as using the exact validated headless path; unsupported operations remain unavailable.
- **Outside scope:** No GUI click emulation or broader privileges than the direct command.
- **Cases and expected evidence:** Read-only capability cannot write; stale handle refuses; authorized one-GLOB create and save matches C06 result, with original hashes unchanged after errors.
- **How to check:** Planned protocol scenario **register_m02** in the future MCP integration target (not present yet); run the same inputs through CLI and a fresh MCP client. Existing regression floor if that backend changes: `cargo test --manifest-path rust-loader/ck-document/Cargo.toml --locked --offline --lib` in Debug and Release.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="m03"></a>
### M03 · Run the June acceptance scenario over MCP

- **Block(s), priority, snapshot:** 06,38,40,44; P3 / MCP; Blocked · prerequisites.
- **Depends on:** [M02](../tasks/interfaces.md#m02).
- **Deliver:** Use a locally authorized disposable June mod; exercise supported inspect/edit/validate/save and a fresh client reopen. Do not edit the user's installed mod or invent native equivalence.
- **Outside scope:** No GUI click emulation or broader privileges than the direct command.
- **Cases and expected evidence:** Compare bytes or declared semantic oracle against direct CLI for the selected forms; client disconnect causes no unapproved commit; missing required dialogue semantics blocks acceptance.
- **How to check:** Planned protocol scenario **register_m03** in the future MCP integration target (not present yet); run the same inputs through CLI and a fresh MCP client. Existing regression floor if that backend changes: `cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test catalog_e2e` in Debug and Release.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.

<a id="g00"></a>
### G00 · Boot the independent GUI shell

- **Block(s), priority, snapshot:** 05,06,10,26; P4 / GUI; Blocked · prerequisites.
- **Depends on:** [M03](../tasks/interfaces.md#m03).
- **Deliver:** Bring up the agreed Rust shell with common command routing, validated session and asynchronous status; no duplicate parser or domain logic.
- **Outside scope:** No new backend semantics or duplication of parser/edit logic.
- **Cases and expected evidence:** Open/cancel a disposable document; compare selected identity and revision with CLI. Close while load pending cannot revive the old view.
- **How to check:** Planned GUI scenario **register_g00** (GUI target does not exist at this checkpoint). Capture visible end states and command/state traces for the scenario above and compare with the corresponding headless operation. Backend regression, if affected: `cargo test --manifest-path rust-loader/ck-bridge/Cargo.toml --locked --offline --test bridge_contract` in Debug and with `--release`.
- **Acceptance:** [ ] scoped deliverable and evidence above; [ ] actual positive and negative/control results with fixture identity; [ ] independent review and [common completion gate](../TASKS-BACKLOG.md#completion). Mandatory failed or unexecuted scenarios prevent acceptance.
- **Actual:** Not run/Pending. No candidate or test result is asserted for this card.
