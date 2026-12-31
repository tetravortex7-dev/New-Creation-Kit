# ck-keys (Module 03) Contract

Controlling architecture specification: `ASTRA-FINAL-PLAN.md` (§3.2, §4.2, §8.1, §9).

## Scope and Ownership

- **Library (`ck_keys`)**: pure, `#![forbid(unsafe_code)]`, no filesystem/network/process I/O, depends only on `ck-format` and `ck-masters` (`std`-only, zero external third-party crates).
- **Inputs**:
  - Validated `ck_masters::LoadOrderPlan` (preserving `OrderProvenance`, `PluginKey`, `SourceRevision`, per-plugin ordered `MAST` tables, `HEDR`, and `PluginSlotClass`).
  - Explicit `SessionGeneration` and versioned `KeyProfile`.
  - Context-bearing `RawFormId` values (or bound `PluginKeyResolver` calls for a validated plugin in a `KeySession`).
- **Outputs**:
  - Strictly separated identity types: `RawFormId`, `StableFormKey`, `SessionFormKey`, `SessionPluginSlot`, `RuntimeFormId`, and `FormProvenance`.
  - `RawResolution` preserving raw input and explicit status for `Null`, special/ambiguous/dynamic/reserved-prefix/out-of-range-master/zero-local/flagged-injection/unconfirmed-rule cases without silent self-mapping or truncation.
  - Bidirectional injective mappings within validated sessions and confirmed profiles.
  - `NamespaceAllocationReport` for own-namespace free local ID availability without using `HEDR.num_records`.
- **Explicit non-goals for Module 03**:
  - Native CK integration, C ABI, or launching CK (deferred to Module 04+).
  - Record field schema extraction or scanning subrecords for FormIDs (deferred to Module 08).
  - Autonomous form registry, override stacks, or `FormHandle` (deferred to Module 09).
  - Claiming native CK runtime slot order or unconfirmed `HEDR` lower-bound rules without explicit profile confirmation.

## Identity Separation Rules

| Type | Contains | Never Conflated With |
|---|---|---|
| `RawFormId` | Raw `u32`, source `PluginKey`, `Option<SourceRevision>`, `MastTableVersion` (exact ordered `Arc<[PluginKey]>`), `RawFormContext` | `StableFormKey`, `SessionFormKey`, `RuntimeFormId`, or raw `u32` from another plugin/revision/MAST order |
| `StableFormKey` | Target `PluginKey` + validated `LocalFormNumber` | `SourceRevision`, load-order position, session generation, slot index, or runtime ID |
| `SessionFormKey` | `SessionGeneration`, `FormNamespaceClass`, dense `slot_index: u16`, `LocalFormNumber` | Persistent cross-session identity or raw on-disk FormID |
| `RuntimeFormId` | `SessionGeneration`, encoded `u32` (confirmed external order boundary only) | Standalone order, static cache keys, or raw on-disk FormID |

## Resolution, Validation, and Unconfirmed Rules

1. **Context and Null first**: `SpecialValue`, `AmbiguousOrUnknown`, and `FlaggedAtypicalInjection` contexts preserve raw input with explicit `UnresolvedStatus` without guessing a target plugin. Raw `0x0000_0000` resolves to `RawResolution::Null`.
2. **Master index `i = raw >> 24` vs `M = plugin.masters.len()`**:
   - `i == 0xFF` -> `UnresolvedStatus::DynamicOrTemporaryRange`.
   - `i == 0xFE` (when `i > M`) -> `UnresolvedStatus::ReservedLightRuntimePrefix`.
   - `i > M` -> `UnresolvedStatus::MasterIndexOutOfRange` (never silently mapped to `self`).
   - `i < M` -> targets `plugin.masters[i]` with `FormProvenance::unverified_target` (`defining_plugin: None`, `ProvenanceKind::TargetPresenceUnverified`; never infers injection merely because target records were not scanned).
   - `i == M` -> targets `self` (`NamespaceRelation::SelfPlugin`). `RawFormRole::RecordDefinition` yields `FormProvenance::own_definition` (`defining_plugin: Some(self)`, `ProvenanceKind::OwnDefinition`); `RawFormRole::FieldReference` yields `FormProvenance::unverified_target` (`defining_plugin: None`, `ProvenanceKind::TargetPresenceUnverified`) because a field reference does not establish target record existence.
3. **Target-namespace width validation before masking**:
   - Regular target: 24-bit local ID (`0x0000_0000..=0x00FF_FFFF` default).
   - Candidate light target: 12-bit local ID (`0x000..=0xFFF` default); upper bits `0x00FF_F000` must be zero before masking, otherwise rejected with `KeyError::LocalIdExceedsNamespaceWidth`.
   - Light lower-bound rule for `HEDR 0.95` vs newer headers is kept explicit in `KeyProfile::light_lower_bound` (`UnconfirmedBelow { threshold }` vs `ConfirmedMin { min_local }`).
   - Non-null zero local (`local == 0`) is controlled explicitly by `ZeroLocalPolicy` (default `PreserveAsSpecial`).
4. **Runtime ID authority**:
   - `OrderProvenance::StandaloneInputOrderTies` yields `RuntimeOrderAuthority::StandaloneNotRuntimeAuthoritative`; runtime ID conversion fails with `KeyError::StandaloneOrderNotRuntimeConfirmed`.
   - Only `OrderProvenance::ValidatedSuppliedCkOrder` combined with an explicitly confirmed `RuntimeEncodingPolicy` permits `SessionFormKey <-> RuntimeFormId` conversion (`00..=FD` regular, `FE` + 12-bit slot + 12-bit local for light; `0x0000_0000` and `0xFFxxxxxx` rejected).
5. **Namespace allocation capacity**:
   - `evaluate_namespace_capacity` counts free IDs strictly from the confirmed allocatable range minus own active, reserved, and (unless reuse is allowed) deleted own local IDs. Foreign overrides and groups never consume own slots, and `HEDR.num_records` is never subtracted from `0xFFF`.
6. **Plan structural validation before allocation**:
   - `KeySession::build` validates `KeyProfile`, checked sum of `plan.slot_counts`, exact match with actual regular/light plugin counts, profile slot limits, sequential `plan_index`, policy match, and per-plugin master count limits before allocating session containers.
   - Per-plugin `MAST` tables are validated for sequential `mast_index`, topological precedence, matching `target_key`, and strict target uniqueness (`KeyError::DuplicateMasterInPlan`) so raw encode/decode mappings remain reversible.
7. **Session generation uniqueness contract**:
   - `KeySession::build` is pure and stateless and does not maintain a global generation counter.
   - Callers MUST supply a strictly unique, monotonically increasing `SessionGeneration` (e.g., via `SessionGeneration::checked_next()`, failing closed on `KeyError::SessionGenerationExhausted`) for each distinct load session. Reusing the same `SessionGeneration` across two distinct `KeySession` instances violates this contract and prevents generation-mismatch rejection between those sessions.

## Fresh ordinary ESP proposal

`propose_fresh_form_key` uses the active ESP eligibility retained from the validated load plan and a caller-attested `CompleteFormOccupancy`. It returns one stable identity without changing the session or reserving the result. All own active, deleted and reserved keys block selection. Repeated identities fail validation, including across categories. This is independent of the capacity report and its optional deleted-ID reuse policy. See the [snapshot and cursor contract](../../API.md#fresh-ordinary-esp-formid-proposal-nck-67) and [errors](../../API_ERRORS.md#fresh-ordinary-esp-formid-errors).
