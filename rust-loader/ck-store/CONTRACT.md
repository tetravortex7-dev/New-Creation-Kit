# ck-store (Module 09 — Registry) Contract

Controlling architecture specification: `ASTRA-FINAL-PLAN.md` (§3.2 (09), §4.2, §6.1, §8.1, §10).

## Scope, Dependencies, and Ownership

- **Library (`ck-store`)**: safe Rust (`#![forbid(unsafe_code)]`), local workspace crates only (`ck-format`, `ck-masters`, `ck-keys`, `ck-io`, `ck-decode`, `ck-prep`, `ck-fields`).
- **Role**: autonomous, read-only versioned form registry, physical `GRUP` forest, deterministic ordered views, and handle-protected lookup layer for one validated session.
- **Explicit non-goals for Module 09**:
  - Loose/BA2 resource resolution (Module 10) or `.STRINGS`/`.DLSTRINGS`/`.ILSTRINGS` table decoding (Module 11).
  - Cross-form reference graph / forward-ref resolution (Module 12), cell usage lists (Module 13), `InitItemImpl` (Module 14), or validation/repair (Module 15).
  - Multi-snapshot session coordinator / `ck-graph` (Module 16), mutable edit overlays (Module 17), or plugin saving/remapping (Module 18).
  - Native Creation Kit / C++ / CKPE integration, or claiming CK equivalence for unverified record families or winner policies.

## Identity, Handles, and Anti-Substitution Rules

1. **Concrete session & snapshot binding**:
   - `FormRegistryBuilder::new` cross-validates `LoadOrderPlan`, `KeySession`, and `TrustedPlanSnapshot` on `SessionGeneration`, `SessionInstanceId`, `plan_snapshot_id`, `NamePolicyVersion`, `OrderProvenance`, `KeyProfile`, `MastNulPolicy`, per-plugin `plan_index`, `SourceRevision`, `SourceIdentity`, `PluginHeaderFlags`, `HEDR`, and `SessionPluginSlot`.
   - Every ingestion call (`begin_plugin`, `push_begin_group`, `push_end_group`, `push_record_view`, `push_record_owned`, `finish_plugin`) re-verifies the concrete `BoundPluginContext`, `SourceIdentity`, `SpanSpace`, `file_localized`, monotonic `record_seq`, and active physical group stack.
   - `build_registry_from_prep` / `build_registry_from_prep_session` require exact 1:1 `LoadOrderPlan` plugin order and run `ck_io::validate_for_publication` on every source both before streaming (`07 -> 08 -> 09`) and before finalizing `FormRegistry`.
   - Any ingestion error poisons `FormRegistryBuilder` (`RegistryErrorKind::BuilderPoisoned`) so partial/corrupt registries cannot be finalized.
2. **Stale & invalid handle protection (`SlotTable<T>`)**:
   - `FormHandle`, `VersionHandle`, `GroupHandle`, and `UnkeyedRecordHandle` carry `(StoreInstanceId, SessionGeneration, slot_index: u32, SlotGeneration)`.
   - Handles from another `SessionGeneration` fail with `HandleError::SessionGenerationMismatch`.
   - Handles from another `FormRegistry` instance (even with the same `SessionGeneration`) fail with `HandleError::StoreInstanceMismatch`.
   - Zero generation fails with `HandleError::InvalidGeneration`; out-of-range index fails with `HandleError::SlotOutOfRange`.
   - In `SlotTable<T>`, releasing a slot increments its `SlotGeneration` (invalidating old handles as `SlotVacant` / `StaleGeneration` on reuse). When a slot at `SlotGeneration::MAX` (`u32::MAX`) is released, the slot transitions permanently to `HandleSlotState::Retired` and is never reused (`HandleError::SlotRetired`).
   - `FormHandle` is strictly an autonomous registry descriptor and is never conflated with CK's `BSPointerHandle`.

## Evidence-Based Contribution Classification & Unconfirmed Policies

All contributions to a `StableFormKey` are preserved in exact load/encounter order. No contribution is collapsed or silently dropped.

| ContributionKind | Evidence Condition | `FormProvenance` |
|---|---|---|
| `InitialOwnDefinition` | First occurrence in plugin `P == namespace(key)` (`NamespaceRelation::SelfPlugin`). | `OwnDefinition`, `defining_plugin = Some(P)` |
| `OverrideOfOwnDefinition` | First occurrence in plugin `P != N`, where `N` already contributed `InitialOwnDefinition`. | `ConfirmedOverride`, `defining_plugin = Some(N)` |
| `InjectedDefinition` | First occurrence in plugin `P != N`, where `N` reached `PluginIngestState::Completed` in this registry without defining `key`. | `ConfirmedInjection`, `defining_plugin = Some(P)` |
| `OverrideOfInjected { injector }` | First occurrence in plugin `P != N`, where earlier plugin `injector != N` already established `InjectedDefinition`. | `ConfirmedInjection`, `defining_plugin = Some(injector)` |
| `UnverifiedForeignContribution` | `P != N` and `N` was NOT completely ingested in this registry (e.g. partial ingestion). Never guesses override vs injection (§4.2). | `TargetPresenceUnverified`, `defining_plugin = None` |
| `DuplicateInSamePlugin` | Second or subsequent record for `key` inside the same plugin `P`. Both versions are retained in order. | Preserves `first_in_plugin` provenance & `base_relation` |

### Explicitly Unconfirmed Policies (Do NOT Claim CK Equivalence)

1. **Winner selection (`WinnerPolicy`)**:
   - Default `WinnerPolicy::RequireConfirmedTypeRule(ConfirmedRuleTable::empty())` refuses to guess last-wins and returns `WinnerOutcome::UnconfirmedPolicy { reason: NoConfirmedTypeRule { record_type }, .. }`.
   - Callers opting into `WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy)` must explicitly configure `LayerOrderRule`, `IgnoredVersionPolicy`, `DeletedVersionPolicy`, `DuplicateInPluginPolicy`, `InjectionPolicy`, and `TypeConflictPolicy`. Every result carries `WinnerPolicyAuthority::StandaloneExplicitNonCk` (never labeled CK-equivalent).
   - Under `ExplicitStandalone`, `Ignored` (`0x1000`) filtering runs per plugin before `DuplicateInPluginPolicy` checks remaining eligible versions in that plugin; if all layers are ignored, `WinnerOutcome::AllVersionsIgnored` is returned; if the selected layer carries raw `Deleted` (`0x20`), `TombstoneIfWinning` returns `WinnerOutcome::Deleted { tombstone }` instead of an active form.
   - Cross-layer record type conflicts (`FormTypeState::Conflicting`) are never silently resolved or overwritten; both types are indexed and winner resolution rejects conflicts.
2. **Record flags vs. file policy vs. live form state**:
   - `RawRecordFlags` preserves all 32 raw header flag bits (`0x20` Deleted, `0x400` QuestItem/Persistent — type-dependent, `0x800` InitiallyDisabled, `0x1000` Ignored, `0x40000` file-level Compressed bit, plus unknown bits) strictly separately from `PluginHeaderFlags` / `PluginRole` and without synthesizing live CK form state (`Temporary`, `Modified`, `Linked`, `m_ownedIds`, `m_transientFormIDs[0x9F]`).
3. **Opaque record coverage**:
   - Under default `SchemaRegistry::fallout4_proven()`, `LCTN` and all non-`TES4` record types remain strictly opaque (`VersionParseState::OpaqueRecord`, `editor_id = None`, `RemapSafety::OpaqueBlocked`), exactly matching Module 08. `ck-store` never scans opaque bytes to guess EDIDs.
4. **EDID indexing**:
   - Indexes only proven EDIDs delivered by Module 08 (`EditorIdView` / `EditorIdOwned`).
   - EDID never replaces `StableFormKey`. Duplicate EDIDs (across layers, forms, or distinct `FourCc` types) and empty EDIDs (`text_bytes == b""`) are preserved losslessly with explicit ambiguity flags (`is_ambiguous`, `has_multiple_forms`, `has_multiple_types`).
   - Both `lookup_edid_exact` (exact raw text bytes) and `lookup_edid_ascii_ci` (explicitly labeled ASCII case-insensitive folding) are provided because CK's non-ASCII/locale EDID collation rule is not yet proven.
5. **Physical `GRUP` trees & parent-child relationships**:
   - Every plugin retains its exact physical `GRUP` forest (nested `WRLD`/`CELL`/`DIAL` blocks, subblocks, persistent/temporary/visible-distant children, empty sibling groups, and unknown group types).
   - Child groups whose `ParentFormId` target is absent in the current plugin or absent in the entire registry (`orphan_parent_groups()`) are preserved verbatim without fabricating a parent form.
   - Overriding a parent record in a later plugin never deletes or auto-merges inherited physical child groups; `child_groups_for_parent` returns all physical occurrences in load order tagged `ChildGroupMergeStatus::UnmergedPhysicalTrees`.
   - Records with `Null` or `Unresolved` header FormIDs are retained losslessly in `unkeyed_records` (and in their physical `GroupNode::children`) without fabricating a `StableFormKey`.

## Bounds, Determinism, and Memory Budget

- `RegistryLimits` enforces explicit fail-closed bounds on plugins, forms, versions, unkeyed records, groups, group depth, versions per form, total EDID bytes, and total accounted memory bytes (`MemoryAccounting`, checked `u64` arithmetic), plus optional `FieldRetentionPolicy::RetainOwnedFields` bounded by Module 08's `MaterializeBudget`.
- No `HashMap` iteration order leaks into any public query: all list queries (`versions_in_load_order`, `forms_in_encounter_order`, `forms_in_canonical_key_order`, `record_types`, `versions_by_type`, `forms_by_type`, `forms_by_type_canonical`, `edid_exact_keys_sorted`, `parent_keys_with_child_groups`, `groups_in_load_order`, `orphan_parent_groups`, `unresolved_parent_groups`) use deterministic load-order or canonically sorted sequences.

## Local Optimizations Applied and Deferred Hypotheses

### Applied Locally (Module 09)

1. **Single authoritative `PluginRecord` table indexed by `PluginIdx(u16)`**: Eliminates cloning `PluginKey`, `SourceIdentity`, `HedrFields`, and `MastTableVersion` per version record (2-byte index instead of per-record heap strings).
2. **Parent-pointer physical `GRUP` paths (`parent_group: Option<GroupHandle>`)**: Avoids duplicating `Vec<GroupFrame>` for every record; ancestor paths are reconstructed on demand in O(depth).
3. **Zero-copy `RecordFactsView<'_>` streaming ingestion (`CompactProvenSummary` default)**: Extracts compact metadata and proven `Box<[u8]>` EDID directly from `07 -> 08` views without materializing `RecordFactsOwned` or copying opaque payloads.
4. **Drop build-time `HashSet<FormHandle>` deduplicators on `build()`**: `BuilderTypeBucket::into_final` discards temporary deduplication sets once `FormRegistry` is finalized.
5. **Pre-sorted canonical views finalized once in `build()`**: `forms_in_canonical_key_order`, `record_types`, `edid_exact_keys_sorted`, and `parent_keys_with_child_groups` provide O(1) borrowed slice access with deterministic ordering.

### Deferred Optimization Hypotheses (For §10 Integrated Review — Unmeasured)

1. **Interned EDID byte arena (`Vec<u8>` slab + `(offset, len)` slices)**: Replace per-version `Box<[u8]>` and duplicate exact/folded index keys with one contiguous arena + compact offset handles to cut allocator overhead across ~1.55M records (trade-off: indirection and arena lifecycle when Module 17 edits/removes EDIDs).
2. **Compact inline 1-version storage (`SmallVec`-style single `VersionHandle` + spill table) for `FormEntry::versions`**: Most forms in base masters have exactly 1 version; storing the first `VersionHandle` inline avoids a heap `Vec` per uncontested form (trade-off: slightly larger `FormEntry` struct and spill indexing complexity).
3. **CSR (Compressed Sparse Row) flattened index for `TypeBucket` and `EdidIndex` in immutable snapshots**: Replace per-bucket `Vec<VersionHandle>` allocations with a single contiguous index buffer built in a counting-sort pass once Module 16 snapshot publication is in place (trade-off: requires rebuild or overlay delta layer for Module 17 edits).
4. **Compact `(PluginIdx, LocalFormNumber)` map key instead of `StableFormKey` (`PluginKey` strings) in internal hash maps**: Once all lookups resolve `PluginKey -> PluginIdx` at the API boundary, internal form/group hash maps can key on `(u16, u32)` (Copy, 8 bytes, no string hashing or heap cloning per key) — high-value candidate for the §10 review alongside `ck-keys`.
