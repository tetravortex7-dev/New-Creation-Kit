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

## Optional opaque record summaries

RegistryLimits::compact_opaque_records defaults to false. When enabled, a wholly opaque record uses CompactProvenSummary for both retained cost estimation and storage. Parsed records still follow field_retention, including opaque entries within a parsed body. Physical spans, group relationships, source checks, parse state and form indexing remain active. A missing retained body cannot prove absence of references. PrepRegistrySummary reports cumulative copied and structural budget usage. See ../ck-cli/README.md for the bounded standalone profile.

## Identity, Handles, and Anti-Substitution Rules

1. **Full plan, session, and snapshot cross-validation**:
   - `FormRegistryBuilder::new` cross-validates `LoadOrderPlan`, `KeySession`, and `TrustedPlanSnapshot` on `SessionGeneration`, `SessionInstanceId`, `plan_snapshot_id`, `NamePolicyVersion`, `OrderProvenance`, `KeyProfile`, `MastNulPolicy`, `slot_counts` (`regular_count`, `light_count`, `total_count`), duplicate plugin keys, per-plugin `plan_index`, `SourceRevision`, `SourceIdentity`, `PluginHeaderFlags`, `HEDR`, `role.slot_class`, exact ordered `masters` (`mast_index`, `target_plan_index`, `target_key`), and exact `active_plugin` / `active_plan_index` / `role.is_active` coherence.
   - Every ingestion call (`begin_plugin`, `push_begin_group`, `push_end_group`, `push_record_view`, `push_record_owned`, `finish_plugin`, `finish_plugin_partial`) re-verifies `BoundPluginContext`, `SourceIdentity`, `SpanSpace`, `file_localized`, physical byte contiguity, strictly sequential `record_seq`, `group_id`, and `file_event_index`, re-derives every record `FormIdFact` and parent-group `ParentFormId` through `ctx.resolver()`, checks `StableFormKey`/`SessionFormKey` index consistency without overwriting conflicts, and validates all `EndGroupEvent` metadata and group-end contiguity.
   - `build_registry_from_prep` / `build_registry_from_prep_session` require exact 1:1 `LoadOrderPlan` plugin order and run `ck_io::validate_for_publication` on every source both before streaming (`07 -> 08 -> 09`) and before finalizing `FormRegistry`.
   - Any ingestion error poisons `FormRegistryBuilder` (`RegistryErrorKind::BuilderPoisoned`) so partial/corrupt registries cannot be finalized.
2. **Stale & invalid handle protection (`SlotTable<T>`) and non-`Clone` store identity**:
   - `FormHandle`, `VersionHandle`, `GroupHandle`, and `UnkeyedRecordHandle` carry `(StoreInstanceId, SessionGeneration, slot_index: u32, SlotGeneration)`.
   - Neither `SlotTable<T>` nor `FormRegistry` implements `Clone`, guaranteeing unique `StoreInstanceId` ownership per store instance and preventing silent multi-hundred-MiB memory duplication outside `RegistryLimits` (share read-only instances via `&FormRegistry` or `Arc<FormRegistry>`).
   - Handles from another `SessionGeneration` fail with `HandleError::SessionGenerationMismatch`; handles from another `FormRegistry` instance (even with equal `SessionGeneration`) fail with `HandleError::StoreInstanceMismatch`; zero generation fails with `HandleError::InvalidGeneration`; out-of-range index fails with `HandleError::SlotOutOfRange`.
   - Releasing a slot in `SlotTable<T>` bumps `SlotGeneration` (invalidating old handles as `SlotVacant` / `StaleGeneration` on reuse). Releasing a slot at `SlotGeneration::MAX` (`u32::MAX`) permanently retires the slot (`HandleSlotState::Retired`, `HandleError::SlotRetired`).
   - `FormHandle` is strictly an autonomous registry descriptor and is never conflated with CK's `BSPointerHandle`.

## Evidence-Based Contribution Classification & Completeness Proof

All contributions to a `StableFormKey` are preserved in exact load/encounter order. No contribution is collapsed or silently dropped.

- **Physical completeness proof**: `finish_plugin(ctx)` requires `TES4` at offset `0` (`record_seq == 0`), contiguous zero-gap `[0 .. source_identity.byte_len())` record/group coverage, strictly sequential `record_seq`, `group_id`, and `file_event_index`, and zero unclosed groups. Calling `finish_plugin` before `byte_len` fails closed with `IncompletePluginStream`. Callers performing intentional partial ingestion must call `finish_plugin_partial(ctx)`, which sets `PluginIngestState::Partial` (never `Completed`).

| ContributionKind | Evidence Condition | `FormProvenance` |
|---|---|---|
| `InitialOwnDefinition` | First occurrence in plugin `P == namespace(key)` (`NamespaceRelation::SelfPlugin`). | `OwnDefinition`, `defining_plugin = Some(P)` |
| `OverrideOfOwnDefinition` | First occurrence in plugin `P != N`, where `N` already contributed `InitialOwnDefinition`. | `ConfirmedOverride`, `defining_plugin = Some(N)` |
| `InjectedDefinition` | First occurrence in plugin `P != N`, where `N` reached `PluginIngestState::Completed` (proven full `[0..byte_len)` ingestion) without defining `key`. | `ConfirmedInjection`, `defining_plugin = Some(P)` |
| `OverrideOfInjected { injector }` | First occurrence in plugin `P != N`, where earlier plugin `injector != N` already established `InjectedDefinition`. | `ConfirmedInjection`, `defining_plugin = Some(injector)` |
| `UnverifiedForeignContribution` | `P != N` and `N` is `NotIngested`, `InProgress`, or `Partial`. Never guesses override vs injection (§4.2). | `TargetPresenceUnverified`, `defining_plugin = None` |
| `DuplicateInSamePlugin` | Second or subsequent record for `key` inside the same plugin `P`. Both versions are retained in order. | Preserves `first_in_plugin` provenance & `base_relation` |

### Explicitly Unconfirmed Policies (Do NOT Claim CK Equivalence)

1. **Winner selection (`WinnerPolicy`) & exact standalone precedence**:
   - Default `WinnerPolicy::RequireConfirmedTypeRule(ConfirmedRuleTable::empty())` refuses to guess last-wins and returns `WinnerOutcome::UnconfirmedPolicy { reason: NoConfirmedTypeRule { record_type }, .. }`.
   - Callers opting into `WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy)` get results tagged `WinnerPolicyAuthority::StandaloneExplicitNonCk` evaluated in this exact precedence order:
     1. `TypeConflictPolicy`: cross-layer `FourCc` mismatch fails with `AmbiguityReason::ConflictingRecordTypes`.
     2. `InjectionPolicy`: checks evidential injection/unverified-foreign status (`AllowConfirmedRejectUnverified` / `AllowConfirmedAndUnverified` / `RejectAllInjections`).
     3. `IgnoredVersionPolicy`: per-plugin evaluation of raw `0x1000` (`FailOnIgnored` rejects any ignored layer; `ExcludeIgnored` filters ignored layers; `IncludeIgnored` retains them).
     4. `DuplicateInPluginPolicy`: applied to remaining eligible versions within each plugin (`RejectAsAmbiguous` / `PreferFirstInPlugin` / `PreferLastInPlugin`).
     5. `LayerOrderRule`: selects `LastEligibleInLoadOrder` across plugins; if zero eligible layers remain, returns `WinnerOutcome::AllVersionsIgnored`.
     6. `DeletedVersionPolicy`: applied to the winning version's raw `0x20` flag (`TombstoneIfWinning` yields `WinnerOutcome::Deleted { tombstone }`, `FailOnDeleted` yields `AmbiguityReason::DeletedVersionPresent`). An earlier deleted layer overridden by a later non-deleted eligible layer yields `ActiveWinner` for the later layer.
2. **Record flags vs. file policy vs. live form state**:
   - `RawRecordFlags` preserves all 32 raw header bits (`0x20` Deleted, `0x400` QuestItem/Persistent — type-dependent, `0x800` InitiallyDisabled, `0x1000` Ignored, `0x40000` file-level Compressed, plus unknown bits) strictly separately from `PluginHeaderFlags` / `PluginRole` and without synthesizing live CK state (`Temporary`, `Modified`, `Linked`, `m_ownedIds`, `m_transientFormIDs[0x9F]`).
3. **Opaque record coverage**:
   - Under default `SchemaRegistry::fallout4_proven()`, `LCTN` and all non-`TES4` types stay strictly opaque (`VersionParseState::OpaqueRecord`, `editor_ids = []`, `RemapSafety::OpaqueBlocked`), matching Module 08. `ck-store` never scans opaque bytes for EDIDs.
4. **EDID indexing & validation**:
   - Indexes all proven EDIDs delivered by Module 08 (preserving multiple EDIDs in custom schemas via `VersionRecord::editor_ids()` and `FormRegistry::form_all_editor_ids()` without silently dropping extra occurrences).
   - Validates `EditorIdView` / `EditorIdOwned` against Module 08's exact NUL layout (`ck-fields/src/decode_field.rs`: strips only a single trailing NUL byte when `raw_bytes.last() == Some(&0)`, preserves interior NUL bytes inside `text_bytes`, and checks `has_interior_nul == text_bytes.contains(&0)` and `text_len <= raw_bytes.len()`) before allocating; malformed owned inputs return `RegistryErrorKind::InvalidEditorId` and poison the builder instead of panicking.
   - EDID never replaces `StableFormKey`. Empty EDIDs (`text_bytes == b""`), interior-NUL EDIDs, intra-record duplicates (`match_count > 1`), cross-form duplicates, and cross-type duplicates are preserved with explicit ambiguity flags (`match_count`, `is_ambiguous`, `has_multiple_forms`, `has_multiple_types`).
   - Both `lookup_edid_exact` and `lookup_edid_ascii_ci` are provided because CK's non-ASCII/locale EDID rule is not yet proven.
5. **Physical `GRUP` trees & parent-child relationships**:
   - Every plugin retains its exact physical `GRUP` forest (nested `WRLD`/`CELL`/`DIAL` blocks, subblocks, persistent/temporary/visible-distant children, empty sibling groups, and unknown group types).
   - Child groups whose `ParentFormId` target is absent in the plugin or absent in the entire registry (`orphan_parent_groups()`) are preserved verbatim without fabricating a parent form.
   - Overriding a parent record never deletes or auto-merges inherited physical child groups (`ChildGroupMergeStatus::UnmergedPhysicalTrees`).
   - Records with `Null` or `Unresolved` header FormIDs are retained in `unkeyed_records` (and physical `GroupNode::children`) without fabricating a `StableFormKey`.

## Bounds, Determinism, and Honest Memory Budget

- `RegistryLimits` enforces explicit fail-closed bounds on plugins, forms, versions, unkeyed records, groups, group depth, versions per form (including `max_versions_per_form = 0` forbidding even the first version of any new form), total EDID bytes, and total accounted memory bytes (`MemoryAccounting`, checked `u64` arithmetic) with atomic pre-flight budget verification before allocating EDIDs, materializing views, or reserving containers, plus deduplicated new-key accounting for duplicate EDIDs within one record and fallible `try_reserve` / `try_reserve_exact` across ingestion and `build()` finalization.
- Under `FieldRetentionPolicy::RetainOwnedFields`, both `RecordFactsView` and `RecordFactsOwned` inputs enforce the same unified `MaterializeBudget` (copied + structural bytes including nested `Vec`/`String` lengths and excess capacities, and full shared `PluginKey` backing per logical retained reference) and `OpaqueRetention` (`SpanOnly` strips retained opaque bytes on both input paths).
- **Logical structural accounting (not exact process RSS)**: `MemoryAccounting` tracks a structural allocation estimate covering `SlotEntry` sizes, key copies (`StableFormKey`/`PluginKey`), hash map bucket overhead (`HASH_BUCKET_OVERHEAD_BYTES`), index vectors, finalization arrays/key clones, EDID bytes, and retained owned payloads/capacities. Shared name backing is charged in full for every logical `PluginKey` reference, including separately parsed equal aliases; this deliberately overestimates common sharing so a unique detached name's backing is not omitted. It does **not** claim exact OS RSS, allocator page fragmentation, or general transient stack/Vec growth slack. The private paged session index separately accounts actual vector capacities, including sparse directory nodes and leaf data, checks the transient old-plus-new allocation peak on growth or promotion, and replaces the old allocation charge only after successful validation. Directory and leaf nodes allocate lazily; a single entry is inline. Ordinals resolve through the existing form-order handles, and class/slot/generation/local-width bounds remain distinct.
- **Realistic sizing for ~1.55M records (e.g. `Fallout4.esm`)**: `Fallout4.esm` contains 1,549,277 records and 112,381 groups. Even in `CompactProvenSummary` mode, storing `SlotEntry<VersionRecord>`, `SlotEntry<FormEntry>`, paged session-form index and group-key maps, canonical/encounter order vectors, `GroupNode`s, and EDID indices requires roughly **~700 MiB – 1.2 GiB** of accounted autonomous store memory. `DEFAULT_MAX_TOTAL_MEMORY_BYTES` (`256 MiB`) is a conservative default safety cap for typical mod subsets and tests; autonomous full-ESM loading must configure an explicit larger host budget (e.g., `1_536 MiB` – `2 GiB`). Per §5.2, a full autonomous `ck-store` is never materialized inside native CK's 32 MiB hybrid budget.
- No `HashMap` iteration order leaks into any public query.

## Local Optimizations Applied and Deferred Hypotheses

### Applied Locally (Module 09 — Unmeasured, Correctness-Preserving)

1. **Single authoritative `PluginRecord` table indexed by `PluginIdx(u16)`**: Eliminates cloning `PluginKey`/`SourceIdentity`/`HEDR`/`MAST` per version record.
2. **Parent-pointer physical `GRUP` paths (`parent_group: Option<GroupHandle>`)**: Avoids duplicating `Vec<GroupFrame>` per record; reconstructs paths on demand in O(depth).
3. **Zero-copy `RecordFactsView<'_>` streaming ingestion (`CompactProvenSummary`)**: Avoids materializing `RecordFactsOwned` or copying opaque payloads by default.
4. **O(1) per-form same-plugin duplicate classification (`FormBuildMeta`)**: Eliminates O(n²) scans over `form.versions` during ingestion and drops build-only metadata on `build()`.
5. **Zero `FormIdFact` cloning for keyed records**: Borrows `&FormIdFact` during resolver verification and clones only for rare unkeyed (`Null`/`Unresolved`) records.
6. **Zero-allocation `resolve_winner`**: Evaluates per-plugin and cross-plugin eligibility with scalar state instead of temporary `Vec<VersionHandle>` allocations.
7. **Zero intermediate EDID `Vec<u8>` copy + stack ASCII-fold buffer (<= 128 bytes)** during EDID indexing; drops build-only sparse secondary-type `HashSet<FormHandle>` deduplicators on `build()`; primary membership is determined from the form's first type and is not inserted into a set. First membership in each additional conflicting type is tracked in that type's sparse set, so revisits require no version-chain scan. Logical accounting charges the form vector entry per distinct type, secondary set entry and bucket overhead only when retained, and the logical distinct-type state entries as they are added.

### Deferred Optimization Hypotheses (For §10 Integrated Review — Unmeasured)

1. **Compact `(PluginIdx, LocalFormNumber)` internal map key**: Replace `StableFormKey` (`PluginKey` heap strings) in internal form/group hash maps with a `Copy` `(u16, u32)` key, translating `PluginKey -> PluginIdx` at the API boundary.
2. **Precomputed canonical form rank**: Store a dense canonical rank on `FormEntry` (or sort once via `(PluginIdx, LocalFormNumber)`) to eliminate repeated `StableFormKey` string comparisons in `forms_by_type_canonical` and `build()`.
3. **Linear-merge / sorted parent-presence check in `child_groups_for_parent`**: Both `form.versions` and `child_groups_by_parent_key[k]` are ordered by ascending `plugin_idx`; a two-pointer linear merge replaces the per-occurrence scan over `form.versions` when forms have many layers.
4. **Interned EDID byte arena (`Vec<u8>` slab + `(offset, len)` slices)**: Replace per-version `Box<[u8]>` and duplicate exact/folded keys with a contiguous arena (trade-off: arena lifecycle under Module 17 edits).
5. **Inline 1-version storage for `FormEntry::versions` & CSR immutable buckets**: Avoid per-form `Vec` headers on uncontested forms and flatten `TypeBucket`/`EdidIndex` into CSR buffers for published Module 16 snapshots (trade-off: overlay complexity for Module 17 edits).
