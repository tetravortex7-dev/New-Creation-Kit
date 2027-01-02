# ck-fields (Module 08) Contract

Controlling architecture specification: `ASTRA-FINAL-PLAN.md` (§3.2, §4.1, §4.2, §5.2, §6.1, §6.2, §6.4).

## Scope, Dependencies, and Ownership

- **Library (`ck-fields`)**: safe Rust (`#![forbid(unsafe_code)]`) with direct workspace dependencies on `ck-format` (01), `ck-masters` (02), `ck-keys` (03), `ck-io` (05), `ck-decode` (06), and `ck-prep` (07). Direct dependencies are local crates only; transitive runtime dependencies come from `ck-decode` (`flate2` / `zlib-rs` pure-Rust RFC 1950 inflate) and `ck-io` (`ck-pal` audited Win32 file-identity FFI).
- **Inputs**:
  - Explicit `SchemaRegistry` keyed by `(record_type: FourCc, VersionSpec)`.
  - `TrustedPlanSnapshot` constructed from `LoadOrderPlan`, `KeySession`, `MastNulPolicy`, and per-source `PluginSourceSnapshot`s (`inspect_plugin_source`), tying each plugin's `SourceIdentity` (`SourceGeneration`, `SourceInstanceId`, `byte_len`, `ObjectIdentity`), explicit `Option<SourceRevision>` (never equated numerically to `SourceGeneration`), exact `TES4` flags (`ESM`, `ESL`, `LOCALIZED`, unknown bits), `HEDR`, and exact ordered raw `MAST`/`DATA` bytes + NUL policy to one `KeySession`.
  - Ordered `ck_prep::Event<'_>` stream via `run_prep_fields` / `run_prep_fields_with_session` (accepting `PluginPrepBinding` validated against `TrustedPlanSnapshot`), or direct synchronous extraction via `extract_record_view` / `extract_record_view_with_limits` accepting a single coherent `BoundPluginContext<'a>` and validated `group_path`.
- **Outputs**:
  - Synchronous zero-copy `RecordFactsView<'a>` / `FieldStreamEvent<'a>` borrowing payload bytes directly from `DecodedRecordView<'a>` and group ancestry from the validated `GroupFrame` slice.
  - Bounded owned materialization (`materialize_record`) enforcing separate copied-bytes and structural-overhead limits (`MaterializeBudget`) with pre-flight checked arithmetic, `try_reserve_exact`, and atomic rollback of both counters on error.
  - Byte-exact **decoded body** reconstruction (`reconstruct_body_from_view` / `reconstruct_body_from_owned`) preserving `XXXX` markers, `raw_short_len`, field order, repetitions, and opaque bytes. Reconstructing the **original compressed on-disk record** remains the contract of Module 06 (`DecodedRecordView::reconstruct_held_original` when `retain_streamed_compressed_original = true`, or `reconstruct_original_from_source` against the live validated source); streamed compressed originals are optional and not retained by default.
- **Explicit non-goals for Module 08**:
  - Autonomous form registry / override stacks / `FormHandle` (Module 09).
  - Loose/BA2 resource catalogs (Module 10) or `.STRINGS`/`.DLSTRINGS`/`.ILSTRINGS` table decoding (Module 11).
  - Cross-form reference graph / forward-ref resolution (Module 12).
  - Edit overlays (Module 17), plugin saving/remapping (Module 18), or native CK/C++ integration.

## Trusted Binding & Anti-Substitution Rules

1. **Plan-to-source binding (`inspect_plugin_source` + `TrustedPlanSnapshot::build`)**:
   - Inspects each `ByteSource` with `validate_for_publication` before and after reading `TES4`, capturing `SourceIdentity` and `PluginMetadata` in `PluginSourceSnapshot` (usable directly to build `PluginCatalog` via `to_catalog_candidate()` without parsing `TES4` twice).
   - `TrustedPlanSnapshot::build` cross-checks `LoadOrderPlan`, `KeySession`, `MastNulPolicy`, and every `PluginSourceSnapshot` on `PluginKey`, `plan_index`, `SourceRevision`, `FormNamespaceClass`, `PluginHeaderFlags` (`ESM`/`ESL`/`LOCALIZED`/unknown bits), `HEDR`, exact raw `MAST` bytes, `MastNulPolicy`, `target_key`, and exact `DATA` presence/`u64` value, and pins the concrete `KeySession::instance_id()`, `SessionGeneration`, `KeyProfile`, and unique snapshot ID.
   - `TrustedPlanSnapshot::bind_source` verifies `validate_for_publication(source)` and exact `SourceIdentity` equality (`generation`, `instance_id`, `byte_len`, `object`). Swapping in another `ByteSource` with identical `HEDR`/`MAST`/`DATA`/`flags` fails closed with `SourceIdentityMismatch` before any FormID resolution.
   - `run_prep_fields` / `run_prep_fields_with_session` verify that every `PluginPrepBinding` belongs to the exact same `TrustedPlanSnapshot` and concrete `KeySession` instance before starting `ck-prep` (07).
2. **Single coherent context on direct `extract_record_view`**:
   - Accepts ONE `BoundPluginContext<'a>` carrying one `PluginKeyResolver<'a>` (whose owning `&'a KeySession` is exposed via `PluginKeyResolver::session()`) and authoritative `TrustedPluginEntry`. Mixing two `KeySession`s (even with equal `SessionGeneration`) is rejected via `SessionIdentityMismatch`.
   - Verifies `view.binding().verify_source_identity(ctx.source_identity())`, derives `file_localized` exclusively from trusted `TES4` flags (never an unverified caller `bool`), re-validates `TES4` headers/masters when `record_type == TES4`, and validates every `GroupFrame` in `group_path` against `view.binding()` (`depth`, `parent_group_id`, `source_generation`, `source_instance`, `source_slot`, `header_span`/`total_span`/`header.size`, `header.typed_label()`, required/forbidden `parent_form_id` re-verified against `resolver`, parent-child span containment, and record span containment inside the innermost group).

## Schema Model, Proven Coverage, and Opaque Precedence

### Built-In Proven vs. Experimental Schemas

| Profile / Schema | Record Type | Version | Coverage | Fields | Status & Limitation |
|---|---|---|---|---|---|
| `SchemaRegistry::fallout4_proven()` (default) | `TES4` | `VersionSpec::Any` (physical container contract §4.1) | `Partial` | `HEDR[0]` (`Short(12)`, `MustBeFirst`, `ExactlyOne`), `MAST[i]` (`ZeroOrMore`), paired `MAST[i]/DATA[0]` (`u64`, `ZeroOrOne`, `ImmediatelyAfter(MAST)`) | Proven by §4.1 and `ck-format` real fixtures. `CNAM`, `SNAM`, `ONAM`, `INTV`, `INCC`, and other `TES4` subrecords remain opaque. |
| `SchemaRegistry::fallout4_proven()` (default) | `LCTN` & all other types | Any | Unknown | Physical header, `FormIdFact` definition, `GroupFrame` ancestry, exact spans/bytes | No unverified `LCTN` subrecord serialization or `EDID` cardinality is claimed without independent real `LCTN` binary serialization evidence. All `LCTN` bodies stay strictly opaque under `fallout4_proven()`. |
| `SchemaRegistry::fallout4_proven_with_experimental_lctn()` (opt-in experimental) | `LCTN` | `VersionSpec::Exact(131)` | `Partial` | `EDID[0]` (inline non-localized raw byte string, `ZeroOrOne`) | Explicitly marked experimental candidate pending real `Fallout4.esm`/CK `LCTN` binary proof. All other `LCTN` subrecords (`FULL`, `PNAM`, `MNAM`, `RNAM`, `CNAM`, `KWDA`, etc.) and any `internal_version != 131` stay opaque without fabricated references or localized table origins. |

`SchemaRegistryBuilder::with_fallout4_proven` merges proven schemas into the builder without discarding previously added schemas (failing on overlap); `SchemaRegistryBuilder::from_fallout4_proven` initializes a builder from the proven set.

### Opaque Reason & `RemapSafety` Priority Order

When a record cannot be safely remapped, `RemapSafety::OpaqueBlocked(reason)` follows this exact precedence:
1. `OpaqueBlockReason::OpaqueNonSubrecordBody`: decoded payload failed subrecord framing under `AllowOpaque`.
2. `OpaqueBlockReason::UnknownRecordType`: record `FourCc` has no registered schema.
3. `OpaqueBlockReason::UnknownRecordVersion { internal_version }`: record `FourCc` is registered, but not for this `internal_version`.
4. `OpaqueBlockReason::OpaqueFieldPresent`: known schema, at least one unknown subrecord present.
5. `OpaqueBlockReason::PartialRecordSchema`: known schema declared `SchemaCoverage::Partial`.
6. `OpaqueBlockReason::UnresolvedFormIdPresent`: known `SchemaCoverage::Complete` schema with no opaque fields, but header `form_id` or a `FormIdRef`/`FormIdArray` element resolved to `RawResolution::Unresolved { .. }`. (`RawResolution::Null` is a known `0x0000_0000` reference and does not block remap.)

Only a `SchemaCoverage::Complete` record with zero opaque fields and zero `Unresolved` FormIDs yields `RemapSafety::SchemaCovered`.

## Bounds, Budgets, Coordinate Spaces, and Error Context

1. **Extraction bounds (`ExtractLimits`) & cooperative cancellation**:
   - `max_fields_per_record` (default `65_536`), `max_form_refs_per_record` (default `262_144`), `max_form_refs_per_array` (default `262_144`), `max_group_depth` (default `32`).
   - Checks Module 06's verified `DecodedSubrecordLayout::Subrecords { count }` before allocating `entries` or scanning subrecords, and validates `FormIdArray` lengths before `try_reserve_exact` or resolving elements.
   - Polls read-only `ck_prep::CancelObserver` (from `ck_prep::Session::cancel_observer()` in `07 -> 08`, so `Session::cancel()` remains the sole mutating cancellation path waking condvars) or `Option<&CancelToken>` in direct `extract_record_view_with_limits`, across subrecords and every 256 elements of `FormIdArray`.
2. **Materialization budgets (`MaterializeBudget`)**:
   - Separate `max_copied_bytes` (raw byte copies: `EDID`, `MasterName`, `FixedBytes`, inline localized strings, and opaque bytes under `CopyWithinBudget`) and `max_structural_bytes` (default `16 MiB`: `RecordFactsOwned`, `GroupFrame`s, `FieldEntryOwned`s, `FormIdFact` arrays/nested `PluginKey` shared name backing charged conservatively once per logical reference (actual String capacities + pair size + four pointer-sized words for control/alignment allowance), and `Vec` excess capacity; shared `Arc<[PluginKey]>` `MastTableVersion` allocation remains external to this budget).
   - Pre-flights both budgets with checked `u64` arithmetic before allocating, uses `try_reserve_exact`, and rolls back both counters atomically on failure.
3. **Error coordinates and callback positions (`FieldError`)**:
   - Carries `span_space: Option<SpanSpace>`: record-level errors carrying file-absolute `header_span`/`payload_span` offsets (including compressed-record materialization budget failures) report `SpanSpace::SourceFile`; field/subrecord errors report `framing.space` (`DecodedBody { record_seq, .. }` for compressed records, `SourceFile` for uncompressed).
   - `run_prep_fields_with_session` attaches the exact `ck_prep::Position` to downstream callback errors when `err.position.is_none()`.

## Minimal Additive Extensions to Prior Modules

- **`ck-keys` (`KeySession`, `PluginKeyResolver`)**: added monotonic `SessionInstanceId` (`KeySession::instance_id()`) plus `PluginKeyResolver::session(&self)` and `stable_to_session(&self, &StableFormKey)` (with unit test) so Module 08 pins concrete `KeySession` identity (even across equal `SessionGeneration`) and eliminates cross-session mixing.
- **`ck-prep` (`Session`, `CancelObserver`)**: added read-only `CancelObserver` (`Session::cancel_observer()` / `Session::is_cancelled()`) (with W=1/2/4 test) so Module 08 observes session cancellation without exposing mutating `CancelToken::cancel()` bypassing condvar wakeups.

## Local Optimizations Applied and Deferred Hypotheses

### Applied Locally (Module 08)

1. **Inline `Copy` `FieldPath` (`[FieldPathSegment; 4]`)**: Zero heap allocation per field path.
2. **Inline stack counters (`RuleCounts` / `TagCounts`, cap 16) with O(1) `HashMap` tag spill**: Zero heap allocation for typical schemas/records (≤ 16 rules / distinct tags), O(1) expected SipHash-resistant spill with `try_reserve` when a record exceeds 16 distinct tags while preserving exact subrecord `entries` order.
3. **Pre-reserved `entries` from Module 06's verified `count`**: Eliminates repeated `Vec` growth reallocations and rejects over-limit records before scanning.
4. **Zero-allocation `form_references()` iterator** via `std::slice::from_ref` and exact capacity pre-reservation in `reconstruct_body_from_*`.
5. **Single-pass `PluginSourceSnapshot::to_catalog_candidate()`**: Reuses `TES4` metadata inspected from `ByteSource` directly for `PluginCatalog` without double parsing.

### Deferred Optimization Hypotheses (For Integrated Review — Unmeasured)

1. **Callback-driven zero-`Vec` field visitor (`visit_record_fields`)**: Avoid collecting `Vec<FieldEntryView<'a>>` when Modules 09/12 only project `EDID` and FormID references (trade-off: `MissingRequiredField` is only known at end of record).
2. **Pre-indexed `FourCc` dispatch table inside `RecordSchema`**: Replace linear rule scan with sorted binary search or compact tag index once schemas with 30–80 rules (`NPC_`, `CELL`) are proven.
3. **Reusable `Vec<FieldEntryView>` scratch across `StreamProcessor` callbacks**: Amortize entry-vector allocation across ~1.55M records in the §10 integrated review with `ck-store` (09).

### CONT v131 and observed legacy versions

Accept only ordinary, uncompressed physical versions in `CONT_SUPPORTED_INTERNAL_VERSIONS = [121, 127, 128, 129, 130, 131]`; all other versions fail closed before decoding. EDID must be first. Require singleton EDID, OBND (12), MODL and DATA (5) in that relative order. On v131, optional SNAM and QNAM (4 each) may follow in that order and must occur together; on legacy versions (121, 127, 128, 129, 130), SNAM and QNAM are rejected (`legacy_snam_qnam_not_supported`). EDID/MODL have exactly one terminal NUL with no embedded NUL; other intervening or trailing tags remain opaque. No selected extended-size fields. The observed lengths in the fixture ledger are not acceptance limits. `ContFields` (`ContV131Fields` alias) keeps charged ownership and raw physical framing (`ContV131` for v131, `ContLegacy` for listed legacy versions); no edit or inventory semantics.

### FURN v131 and observed legacy versions

Accept only ordinary, uncompressed physical versions in `FURN_SUPPORTED_INTERNAL_VERSIONS = [74, 99, 101, 103, 105, 106, 109, 111, 112, 116, 118, 119, 120, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131]` (`furn_wbdt_width(internal_version) -> Option<usize>`); all other versions fail closed before decoding (`furn_internal_version_not_observed`) and compressed supported FURN records fail closed (`compressed_furn_not_supported`) before decompression. Preserve observed non-compressed raw record header flags without requiring zero. Require all seven selected singleton fields with normal (non-`XXXX`) framing in strict relative order `EDID < OBND < MODL < PNAM < FNAM < MNAM < WBDT`, with `EDID` at subrecord index 0. `EDID` and `MODL` require exactly one terminal NUL and no interior NUL (observed fixture string lengths are not decoder caps; UTF-8 is not required). Fixed widths: `OBND` 12 bytes, `PNAM` 4 bytes, `FNAM` 2 bytes, `MNAM` 4 bytes; `WBDT` is 2 raw bytes (`FURN_WBDT2_BYTES`) for v74 only (`FURN_WBDT2_INTERNAL_VERSIONS = [74]`) and 1 raw byte (`FURN_WBDT_BYTES`) for all other 21 observed legacy versions (`FURN_WBDT1_LEGACY_INTERNAL_VERSIONS`) and v131. Other valid intervening or trailing tags (including variable `SNAM` marker arrays, `VMAD`, `FULL`, keywords/properties, inventory, destruction, repeated fields and opaque `XXXX` subrecords) remain bounded opaque metadata. `FurnV131Fields` (`TypedRecordKind::FurnV131`) and `FurnLegacyFields` with `FurnLegacyWbdt::{Bytes1, Bytes2}` (`TypedRecordKind::FurnLegacy`) box fixed storage and keep charged ownership and raw physical framing; no furniture flag/marker/SNAM/inventory semantics or edit path.

### FLOR v131

Eligible FLOR v131 records require zero header flags and no compression. Require ordinary (non-`XXXX`) singletons in relative order `EDID` (index 0), `OBND` (12 bytes), `MODL`, `PNAM` (4), `FNAM` (2), `PFIG` (4), `SNAM` (4). Both `EDID` and `MODL` end in exactly one NUL with no interior NUL. UTF-8 is optional. `FULL`, `MODT` and all other unselected fields remain opaque, including repeated and extended subrecords with valid framing. `TypedRecordKind::FlorV131` owns boxed storage and charges both string capacities. [Error contract](../../API_ERRORS.md#flor-v131).

### GRAS v131

Accept only uncompressed GRAS v131 with zero flags. Require one ordinary EDID at index zero followed in relative order by one ordinary OBND (12 bytes), MODL and DATA (32 bytes). EDID and MODL each require a single final NUL and no internal NUL. Preserve valid opaque framing including MODT and unknown extended fields. Return `TypedRecordKind::GrasV131(GrasV131Fields)` with source framing and exact bytes. Charge the box, retained string capacities and opaque summaries within the existing limits. See [layout errors and recovery](../../API_ERRORS.md#gras-v131).

### MSTT v131 and observed legacy versions

Accept only uncompressed physical versions in `MSTT_SUPPORTED_INTERNAL_VERSIONS = [99, 109, 119, 120, 122, 126, 127, 128, 129, 130, 131]`; unlisted versions fail closed before decoding (`mstt_internal_version_not_observed`). Each supported version requires one of its exact [observed complete flag values](../../reverse.md#mstt-legacy) (v131 preserves its 16 observed flag values unchanged; legacy versions enforce exact version-specific flag sets); compressed records fail closed before decompression (`compressed_mstt_not_supported`) and unobserved flag combinations fail closed (`unobserved_mstt_flags`). Require one ordinary EDID at index zero followed in relative order by one ordinary OBND (12 bytes), MODL and DATA (1 byte). EDID and MODL each require a single final NUL and no internal NUL; observed string and body lengths are not decoder caps. Preserve valid opaque framing including MODT and unknown extended fields. Return `TypedRecordKind::MsttV131(MsttV131Fields)` for v131 and `TypedRecordKind::MsttLegacy(MsttFields)` (`MsttFields` = `ModelFields<1>`, `MsttV131Fields` alias) for listed legacy versions with source framing and exact bytes. Charge the box, retained string capacities and opaque summaries within the existing limits. See [layout errors and recovery](../../API_ERRORS.md#mstt-v131).

### SCOL v71 and v126

`SCOL_SUPPORTED_INTERNAL_VERSIONS = [71, 126, 131]` is exhaustive. Legacy requires flags zero and ordinary uncompressed singleton EDID first, OBND12, then singleton MODL33 on v126 only. Strings require exactly one terminal NUL without interior NULs. Reject MODL on v71, ONAM or DATA on either legacy version, and XXXX anywhere. Preserve other fields as opaque. `TypedRecordKind::ScolLegacy(ScolFields)` exposes raw EDID, OBND, optional MODL (None on v71) and zero pairs. All versions check precharge sums and products before result allocation and charge excess capacities. Overflow fails even for maximum custom limits. See [diagnostics](../../API_ERRORS.md#scol-v131).

### SCOL v131

Return `TypedRecordKind::ScolV131(ScolV131Fields)` only for ordinary uncompressed v131 framing with [observed complete flags](../../reverse.md#scol-v131). Require singleton EDID first, OBND12, MODL in relative order and a single terminal NUL on each string. After MODL allow zero or more ordered ONAM4 and immediately adjacent DATA pairs. Each DATA has positive length divisible by 28. Reject XXXX throughout. All other fields stay opaque. Preserve raw bytes and framing. Validate and precharge boxed storage, strings, pairs, DATA and opaque summaries before allocation, checking actual capacities against the same limit. See [errors](../../API_ERRORS.md#scol-v131).

### DEBR v131

Return `TypedRecordKind::DebrV131(DebrV131Fields)` only for ordinary uncompressed `DEBR` v131 framing with zero header flags (`FOURCC_DEBR`, `FOURCC_MODT`). Non-131 versions fail closed before decoding (`typed_inspection_verified_only_for_internal_version_131`); compressed (`compressed_debr_not_supported`) and nonzero-flag (`unobserved_debr_flags`) v131 records fail closed before decompression. Require singleton `EDID` at subrecord index 0 (single terminal NUL, no interior NUL, bounded by `MAX_TYPED_EDID_BYTES` = 65,536, no arbitrary 12–20 byte cap) followed by one or more contiguous ordered `DATA`/`MODT` raw pairs where each `DATA` is immediately followed by `MODT` with one of the two observed matching width pairs (`DEBR_DATA_LEN_40 = 40` paired with `DEBR_MODT_LEN_68 = 68`, or `DEBR_DATA_LEN_33 = 33` paired with `DEBR_MODT_LEN_80 = 80`). Reject missing `EDID` or zero pairs (`missing_required_field`), duplicate `EDID` (`DuplicateField`), out-of-order `EDID`/`DATA` (`unexpected_subrecord_order`), stray or duplicate `MODT` (`expected_data`), interrupted or trailing `DATA` (`expected_modt`), mismatched or unobserved `DATA`/`MODT` widths (`WrongFieldWidth`), and `XXXX` extended sizing anywhere (`extended_size_not_supported`). Unselected ordinary subrecords outside an open `DATA`/`MODT` pair remain bounded opaque metadata (up to `MAX_TYPED_OPAQUE_FIELDS` = 256 summaries, scan capped at `MAX_TYPED_SUBRECORDS` = 8,192). Validate and precharge boxed storage, `EDID`, `pairs`, `DATA`/`MODT` capacities, and opaque summaries with checked arithmetic before allocation against `MAX_RESULT_ALLOCATION_BYTES` (1 MiB; arithmetic overflow fails with `requested_bytes = usize::MAX`). No debris semantics or edits. See [diagnostics](../../API_ERRORS.md#debr-v131).

### TREE v126

`FOURCC_TREE` accepts only physical version 126 with zero flags and no compression. Validate exactly EDID, OBND12, MODL, MODT16, PFPC4, CNAM48 in that order, once each, with ordinary u16 lengths. Both variable fields require a single terminal NUL and no inner NUL. Apply the existing EDID cap and body and count limits. Reject extras, `XXXX` and all unobserved versions including 131 before interpreting bytes as fields. `TypedRecordKind::TreeV126` holds a boxed field set with exact raw bytes and file framing. Precharge the box and both string capacities against the result limit. No inferred semantics or edits. See [diagnostics](../../API_ERRORS.md#tree-v126) and [physical evidence](../../tasks/TASKS.md#nck-52-independently-observed-tree-v126-evidence).

### TXST v131

`FOURCC_TXST` accepts only uncompressed records with zero flags matching either the [16 exact v131 singleton orders](../../reverse.md#txst-v131) or a [verified legacy version/order pair](../../reverse.md#txst-legacy). The result variant is `TxstV131` or `TxstLegacy`, respectively. Require EDID, OBND12 and DNAM2. Validate DODT36 and the sole terminal NUL on EDID, MNAM and TX strings. Keep variable lengths under ordinary u16 framing and existing EDID, body and count caps. `TxstV131Fields::raw_fields()` preserves all source framing and payload bytes. `raw(tag)` returns optional exact bytes. Charge the boxed slice and retained capacities against the result cap. Reject unknown, repeated, extended or reordered fields using [TXST diagnostics](../../API_ERRORS.md#txst-v131).

### ADDN v131

Only `FOURCC_ADDN`, version 131, zero flags and [five observed uncompressed layouts](../../reverse.md#addn-v131). Preserve physical order, framing, optional absence and uninterpreted bytes in `AddnV131Fields::raw_fields()`; `raw(tag)` looks up an optional exact payload. No XXXX or opaque extras. Existing EDID, body, count and result budgets apply; charge the boxed array and payload capacities. See [errors](../../API_ERRORS.md#addn-v131).

### SOUN v131 and observed legacy

`FOURCC_SOUN` admits only zero flags, uncompressed records, and the exact 27 observed versions (`57, 59, 63, 64, 76, 83, 84, 90, 95, 97, 98, 105, 106, 109, 111, 112, 113, 116, 118, 119, 120, 126, 127, 128, 129, 130, 131`) matching either the [two v131 layouts](../../reverse.md#soun-v131-raw-metadata-only) (`SounV131`) or one of the [34 observed legacy version/layout pairs](../../reverse.md#soun-legacy) (`SounLegacy`): ordinary singleton `EDID` (single terminating NUL, no inner NUL), `OBND` (12 bytes), `SDSC` (4 bytes), plus `REPT` only where observed (`REPT8` on v112 only; `REPT9` required on v113 with no bare layout and optional on v116/118/126/127/128/129/130/131; bare only on the remaining 17 legacy versions). Every field is selected and retained as original bytes with source framing. `SounV131Fields` uses a boxed field slice with bounded allocations. Reject unknown, repeated, extended, reordered, wrong-width, or unobserved version/layout combinations using [SOUN diagnostics](../../API_ERRORS.md#soun-v131). No audio interpretation or writes.

### SNDR v131

`FOURCC_SNDR` v131 requires zero flags and uncompressed records (`FOURCC_EDID`, `FOURCC_CNAM`, `FOURCC_GNAM`, `FOURCC_ONAM`, `FOURCC_LNAM`). Unobserved versions fail closed before decoding (`sndr_internal_version_not_observed`); compressed (`compressed_sndr_not_supported`) and other nonzero-flag (`unobserved_sndr_flags`) v131 records fail closed before decompression. Require singleton ordinary (non-`XXXX`) `EDID` (strict bounded format with exactly one terminating NUL and no interior NUL; UTF-8 optional) and singleton ordinary 4-byte `CNAM`. Accept individually optional singleton ordinary 4-byte `GNAM`, `ONAM`, and `LNAM` without synthesizing absent fields or assuming unproven pairing/order restrictions; selected fields are retained in exact physical appearance order with source framing in boxed-slice-backed `SndrV131Fields` (`raw_fields()`, `raw(tag)`, `field(tag)`, `allocated_bytes()`). All other valid subrecords—including repeated `ANAM`, `CTDA`, `DNAM`, mixed-width `BNAM`, and opaque `XXXX` subrecords—remain bounded opaque metadata (`MAX_TYPED_OPAQUE_FIELDS` = 256 summaries, scan capped at `MAX_TYPED_SUBRECORDS` = 8,192). Precharge boxed storage, selected payload capacities, and opaque summary capacity with checked arithmetic against `MAX_RESULT_ALLOCATION_BYTES` (1 MiB) and `MAX_TYPED_EDID_BYTES` (65,536). Reject duplicates, wrong fixed widths, selected `XXXX`, invalid `EDID` termination, missing `EDID`/`CNAM`, and malformed framing using [SNDR diagnostics](../../API_ERRORS.md#sndr-v131). No audio decoding, playback, semantic inference or writes.

**Legacy:** `TypedRecordKind::SndrLegacy(SndrV131Fields)` uses the same bounds and raw framing. Legacy inspection is limited to the [109 measured version/layout pairs](../../reverse.md#sndr-legacy) across 70 versions. Order means the physical sequence of selected fields, ignoring intervening opaque fields. A v130 `CNAM`-only sequence preserves absent `EDID`; it is not an empty string or a default.

## Synthetic GLOB v131 candidate

[build_glob_v131_candidate](../../API.md#synthetic-glob-v131-candidate-nck-68) accepts one bound context with zero TES4 flags. Its resolver supplies both the session for NCK-67 selection and the persistent record-definition encoding. The caller attests complete occupancy and provides an inclusive local cursor. No reservation or state change occurs on success or [failure](../../API_ERRORS.md#synthetic-glob-v131-candidate-errors).

The output follows the narrow [ck-edit GLOB proof](../ck-edit/src/glob.rs) layout. For n ASCII identifier bytes (1–255 letters, digits or underscores), the zero-flags v131 record has a 24-byte header and n + 17 payload bytes. Short EDID data starts at offset 30 with one trailing NUL. Short FLTV data starts at n + 37 and ends at the record boundary, preserving the finite f32 bits in little-endian order. Zero timestamp, version control info and unknown word are synthetic choices. This standalone envelope provides no group placement, plugin bookkeeping, native acceptance evidence or extension of decoder coverage.

## Synthetic top-level GLOB group

[build_glob_v131_group_candidate](../../API.md#synthetic-top-level-glob-group-nck-69) builds its only child through the bound record API above and preserves its stable key and [errors](../../API_ERRORS.md#synthetic-top-level-glob-group-errors). The checked inclusive group size is n + 65, capped at 320 bytes before reserving the group buffer. The temporary record occupies at most 296 bytes of payload and framing.

[GroupHeader::write_to](../ck-format/src/types.rs) emits the 24-byte GRUP header. The GLOB label, type zero and eight zero tail bytes follow the [synthetic catalog examples](../ck-cli/tests/catalog_e2e.rs). The tail is opaque and this convention applies only to new synthetic output. Never overwrite an existing tail. The tests prepend a memory-only TES4 record for strict traversal and typed child inspection. They establish no HEDR bookkeeping rules, file placement policy or native plugin compatibility.

## Single GLOB ESP in memory

[build_single_glob_esp](../../API.md#single-glob-esp-in-memory-nck-70) serializes a new masterless EmptyEsp, inspects its complete 42-byte memory source and binds it through the single active standalone catalog plan, conservative key session and trusted snapshot. The header-only source has no occupied definitions and this operation owns no deletions or reservations. The group builder receives that empty occupancy and the fixed 0x800 cursor. Its resolver encodes the persistent ID.

Only a fresh output vector receives the typed TES4 and HEDR serialization, with count one group plus one record and checked successor of the proposed local. The unchanged 66–320 byte group follows at 42, with its child at 66 and payload at 90. Check the inclusive total against 108–362 and the caller limit before final reservation. [Failure](../../API_ERRORS.md#single-glob-esp-errors) exposes no partial result. No existing source is edited or published.

## GLOB EDID candidate (C20)

The [record-only operation](../../API.md#glob-edid-candidate-c20) parses the 24-byte physical header and exact payload through ck-format. It shares the [creation](src/new_glob.rs) identifier predicate. The first field is short EDID with text at offset 30 and one final NUL. The second is short FLTV with exactly four raw bytes through EOF. Extended fields, extra fields and opaque neighbors are outside this proof. No decoding or normalization of FLTV occurs, including signed zero and NaN payloads.

For `n` replacement bytes, write `n + 17` as a little-endian u32 at offset 4 and `n + 1` as a little-endian u16 at offset 28. Preserve bytes 0–3 and 8–27 including flags, FormID, timestamp, version control, version, unknown word and EDID tag. Copy the final ten bytes verbatim after the terminated name. Check the full 42–296 byte result and budget before output allocation, then check reserved capacity and final length. See [refusals](../../API_ERRORS.md#glob-edid-candidate-errors-c20) and [literal controls](tests/register_c20.rs).

The isolated candidate has no source binding. Integration must establish ownership, namespace, uniqueness, revision, transaction and enclosing sizes before any save or publication. No document or CLI mutation path is provided.

### C30 bounded EDID edit

Follow the [C30 API](../../API.md#c30-bounded-edid-edit) and [errors](../../API_ERRORS.md#c30-bounded-edid-edit). The single-record KYWD validator and candidate preserve the complete ordinary CNAM/TNAM suffix. The edit layer requires complete coverage of the sole active masterless KYWD image before excluding collisions. Document publishes one revision-bound change, reports it under KYWD and retains the original for verification and undo. GLOB continues through C23. No mixed draft or new scalar interpretation is supported.

### C33 bounded MISC v131 EDID candidate

`misc_v131_edid(record)` and `build_misc_v131_edid_candidate(record, replacement, max_output_bytes)` validate one uncompressed zero-flags `MISC` v131 record up to 1024 bytes whose exact ordinary (non-`XXXX`) subrecord sequence is `EDID`, `OBND(12)`, non-empty single-NUL `FULL` (no interior NUL; raw bytes otherwise opaque), and `DATA(8)`. Both source and replacement EDIDs follow the 1–255 ASCII `[A-Za-z0-9_]` policy. Preserve record header metadata (`timestamp`, `version_control_info`, `unknown`), `FormID`, `OBND`, opaque `FULL`, and opaque `DATA` verbatim without numeric interpretation; update only `data_size`, `EDID` short length, and `EDID` payload within `max_output_bytes.min(1024)`. See [C33 API](../../API.md#c33-bounded-misc-v131-edid-edit) and [errors](../../API_ERRORS.md#c33-bounded-misc-v131-edid-edit).
