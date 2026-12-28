# External API reference

Scope: current Rust document interface and its command-line adapter in the current checkout. The GUI and MCP transport are not implemented. This is the contract to use when designing them, not a list of internal crate APIs. All edits apply to a draft in memory; installed plugins are not modified.

## Session and identity

Use one `ck_document::Document` per editing session. Calls that change the document require exclusive mutable access; do not race edits. Use `Document::new(DocumentConfig)`; the default is strict. Select `DocumentConfig::from_profile(LoadProfile)` for FullStandalone or FullCompatibleCk111246 when required. Stage overrides accept optional compatibility, worker count (1, 2, 4, 6) and batch size (1, 8, 32, 64, 128, 256). Invalid stage overrides return an error before opening. with_session_budget accepts 1–7168 MiB (in bytes); with_max_generations accepts 1–4 (default 2). Strict default source and retained-session budgets are each 512 MiB; the full profiles default to 5120 MiB retained session. The compatible profile defaults to 4 workers / 128 batch.

A `DocumentRevision` belongs to one document, and contains generation and edit sequence. Obtain it from `revision()` or an operation's response. Opening/reopening a snapshot creates a new generation with edit sequence 0. Changing an edit advances the sequence and invalidates selections and pagination cursors. A no-op retains the previous revision and history. Never guess a revision. `revision_for_coordinates(generation, edit_sequence)` binds coordinates to this document; `check_revision(&revision)` validates them.

Use canonical namespace and local ID for stable form identity (CLI: `namespace:local_hex`). A regular local ID is 24-bit; a light local ID is 12-bit. The full runtime FormID is not a stable key. A `FormHandle` is session/generation-scoped. Resolve again after opening a new generation.

## Lifecycle

| Operation | Input | Returns / behavior |
|---|---|---|
| `Document::open` | `OpenRequest`, `CancelControl` | `OpenReport`: revision, generation, plugins, active plugin, form count, retained bytes, diagnostics. Atomically replaces the session only after successful validation. |
| `Document::close` | `discard_unsaved: bool` | `DocumentRevision`. Refuses dirty documents unless explicitly allowed to discard. Does not save. |
| `Document::status` | None | `DocumentStatus`: is_open, generation, edit_sequence, is_dirty, change_count, undo_depth, redo_depth, active_plugin, plugin_count, form_count. |
| `Document::load_order` | None | Ordered slice of PluginSummary. |
| `Document::active_plugin` | None | Optional active plugin name. |
| `Document::revision` | None | Current DocumentRevision. |

`PluginInput::from_file(path: PathBuf, active: bool)` creates an input from disk; on `Open`, file-backed inputs pin their canonical absolute path and `ck-io` physical file object identity (`DescriptorSnapshot` with strong file ID, length, and modification time) inside the coherent snapshot. `from_memory(name, bytes, active)` supplies memory-backed data with no backing disk file identity. `OpenRequest::new(inputs)` preserves order; at most one active plugin. `OpenRequest::from_paths(paths, active_name, discard_unsaved)` is the path-based constructor. Set discard only on explicit authorization. `CancelControl::none()`, `from_flag`, or `at_phase` control cancellation. Failure or cancellation preserves the previous published session, including dirty edits, revision and history.

## Read operations

All bounded reads use the current revision; cursors are opaque and must be reused with the same revision and filters.

| Operation | Input | Returns / behavior |
|---|---|---|
| `catalog_page` | revision, CatalogQuery, optional CatalogCursor | CatalogPage containing identity/type/scope/winner, EDID evidence, slot counts, pagination and scanned counts. |
| `resolve_selection_by_key` | revision, namespace, local ID | FormSelection (no selection change). |
| `resolve_selection_by_handle` | revision, FormHandle | FormSelection (no selection change). |
| `select_form` / `select_handle` | revision and stable key / handle | FormSelection; sets current selection. |
| `current_selection` | None | Optional current FormSelection, or error. |
| `clear_selection` | revision | Unit; clears current selection. |
| `inspect_form` | revision, FormHandle, SlotRange | FormInspector: capabilities, provenance, versions, type, scope, EDID, slot values, ranges, coverage. |
| `inspect_selection` / `inspect_selected` | revision, selection (first only), SlotRange | FormInspector for that selection. |
| `inspect_typed_form` / `inspect_typed_selection` / `inspect_typed_selected` / `inspect_typed_by_key` | revision, form handle / selection / current selection / stable key | TypedFormInspector: bounded on-demand read-only typed framing inspection for active Fallout 4 `GLOB`/`KYWD` v131 winners; see below. |
| `inspect_typed_version` | revision, FormSelection, VersionSelector | TypedVersionInspector: bounded on-demand read-only typed framing inspection for one explicitly selected immutable `GLOB`/`KYWD` v131 contribution (including non-winning versions); see below. |
| `compare_typed_versions` | revision, FormSelection, `[VersionSelector; 2]` | TypedVersionComparison: bounded read-only raw known-field comparison of two explicitly selected immutable `GLOB`/`KYWD` v131 contributions with provenance; see below. |
| `incoming_references` | revision, target handle, IncomingQuery, optional IncomingCursor | IncomingReferencesPage; physical FLST LNAM references, scan/coverage evidence and pagination. |
| `incoming_references_for_selection` / `incoming_references_for_selected` / `incoming_references_by_key` | revision, target selector, query, optional cursor | Same bounded incoming reference page. |
| `outgoing_references` | revision, OutgoingSource, OutgoingQuery, optional OutgoingCursor | Current root LNAM targets of one projected physical FLST; see below. |
| `compare_form_versions` | revision, FormSelection, ordered version selector pair, CompareLimits, optional VersionCompareCursor | Bounded immutable version metadata and root LNAM comparison; see below. |
| `all_pending_changes` | revision, AllPendingChangesQuery, optional AllPendingChangesCursor | AllPendingChangesPage of net FLST, GLOB and KYWD edits. |
| `pending_changes` | revision, PendingChangesQuery, optional PendingChangesCursor | PendingChangesPage; dirty status, active plugin, changed form/slot counts and before/after values. |

### Query limits and results

- CatalogQuery: optional namespace, record type (FourCc), scope (CatalogScopeFilter), local ID, editor ID; use with_namespace, with_record_type, with_scope, with_local_id, with_editor_id. with_page_size: 1–256, default 100. with_max_candidates: bounded at 8192; filters up to 256 bytes. Result cap 1 MiB. Use next_cursor and exhausted; an incomplete empty page is not proof of absence.
- SlotRange: offset and limit (1–256; default 256). Offset may equal slot count. Inspector provides original/effective raw slot values, target identity/origin, modified flag, and next range. Version list is bounded at 256; inspect coverage/truncation. Opaque, inactive and blocked records are not editable.
- IncomingQuery: optional source_namespace, page size 1–256 (default 100), maximum candidates and slots scanned 1–8192 (default 8192 each). Result cap 1 MiB. Coverage is PartialPhysicalFlst; builtin-only evidence is not a physical reference. Do not present this as complete usage of arbitrary records.
- PendingChangesQuery: optional namespace, page size 1–256 (default 100), result cap 1 MiB. Each change contains form identity, slot index, before/after raw values and source location. Coverage is active-owned FLST only.
- Use the returned cursor, never construct one. If a revision or filter changes, restart the query. Do not use unbounded diagnostic forms/slots enumeration or raw Reader handles in the future MCP interface.

### Key response fields

- CatalogPage: revision, rows, total_forms_in_document, start_position, next_position, candidates_scanned, cumulative_returned, edid_availability, edid_unavailable_skipped, exhausted, next_cursor, result_bytes. CatalogRow includes namespace, namespace_class, local_id, handle, form_type, scope, winner, winner_plugin, editor_id, version_count, slot_count and is_active_own.
- IncomingReferencesPage: revision, coverage, scan_status, target, references, total_forms_in_document, start_row/start_slot_index, next_row/next_slot_index, forms_scanned, slots_scanned, cumulative_returned, cumulative_forms_scanned, cumulative_slots_scanned, exhausted, next_cursor, result_bytes. Each reference has source identity/handle, source scope/winner/EDID, slot_index, original_raw, effective_raw, is_modified and target_version.
- PendingChangesPage: revision, coverage, is_dirty, active_plugin, total_changed_forms, total_changed_slots, start_index, next_index, cumulative_returned, changes, exhausted, next_cursor, result_bytes. Each change has source identity/handle/version, slot_index, file_offset and before/after target references.

### All net pending changes

`Document::all_pending_changes(&revision, &query, cursor: Option<&AllPendingChangesCursor>) -> Result<AllPendingChangesPage, Error>` reads the open draft without changing selection, history or revision. A clean or read-only document returns an empty page. Repeated edits coalesce by slot or field. Restoring the loaded value removes that row. Undo, redo and revert show the resulting draft. Ordinary SaveAs preserves it. Successful reopen starts clean.

`AllPendingChangesQuery` has optional source `namespace: Option<String>` (1–256 printable ASCII bytes, exact under plugin name policy, no trimming), `scope: PendingScope` (All, Flst, Glob, Kywd), and `page_size: usize` (1–256). Defaults are None, All and 100. Both filters apply. A valid absent namespace matches nothing.

`AllPendingChangesPage` returns `revision`, document-wide `total_changes` (dirty iff nonzero), filtered `matching_changes`, zero-based filtered range `start_index..next_index`, `changes: Vec<PendingChange>`, `next_cursor` (None at end), and `result_bytes` (1 MiB cap). Order is fixed by variant below, then canonical source row, then slot or field (CNAM before TNAM).

- `Flst(Box<PendingSlotChange>)` retains the legacy source, zero-based LNAM slot, file offset and full original/current PendingTargetRef values including physical or builtin identity.
- `GlobFltv { source: FormSelection, change: GlobChange }` carries exact FLTV bits including NaN payloads and signed zero.
- `Kywd { source: FormSelection, change: KywdChange }` carries the KywdField and raw u32 values. Both scalar variants include canonical namespace, class, local ID, row and handle via source, plus form, version, file_offset, loaded before and effective after via change.

Use the same document, revision and normalized filters on continuation. Page size may change. A changing edit or generation change invalidates the cursor. No-ops, failed edits and non-reopening saves preserve it. Legacy `pending_changes` and `changes` retain FLST-only counts and rows with document-wide dirty status.

### Compare two loaded contributions to one form

`Document::compare_form_versions(&revision, &source, [left, right], limits, cursor) -> Result<VersionComparison, Error>` compares immutable **loaded versions**; it never selects, edits, saves or incorporates draft slot changes. Resolve a revision-bound `FormSelection` with the stable namespace/local ID. Each `VersionSelector` is either `Index(usize)`, a zero-based index in that form's contribution sequence (not the plugin index or global handle slot), or `Handle(VersionHandle)` for that same form and registry. Repeated selectors are allowed. Index lookup also works beyond the inspector's 256-version display cap.

The page returns the source, total contribution count, ordered left/right `ComparedVersion` values, metadata differences, bounded LNAM rows, field progress on each side, optional next cursor and accounted result size (1 MiB cap). Each side contains `VersionInspection`: contributing plugin/load order, role, winner/tombstone, raw header FormID, type/version/flags, compression, parse state and field counts where known, record sequence/offset/payload length and first EDID status. It separately reports field retention, number of proven EDIDs and comparison coverage. Differences distinguish proven equal/different first EDID bytes, including NUL layout, from unknown EDID evidence. Display text is lossy UTF-8, not a raw-byte identity. At most 65,536 raw bytes of the first EDID per side are accepted.

Only parsed and retained **FLST v131 root LNAM** occurrences are aligned, by their zero-based occurrence number, not by arbitrary field position or matching value. A present cell has its retained field index, original raw u32, optional stable (namespace, local ID) mapped in **that contribution's own** master context, and optional validated binding (physical version handle or builtin plus its canonical namespace/local ID, independently of raw-key mapping). Only the corresponding loaded winner's validated list has bindings; a historical mapped key is not proof that a target existed or was bound. Compression alone does not preclude known decoded evidence. Missing known occurrences are `Absent` only on a supported parsed side. Unsupported type/version, nonretained fields and opaque bodies report coverage instead of an invented empty list, with `Unavailable` cells opposite known evidence. Equal raw IDs need not map to the same target. A missing mapping makes mapped-key comparison unknown for two present cells. Addition/removal of a known occurrence is different. No page establishes equality of entire records or arbitrary fields.

`CompareLimits { rows, fields_per_side }`: respectively 1–256 (default 100) and 1–8192 (default 8192 distinct candidate fields per side). Each side's scan starts directly at its continuation position and visits only its bounded window, including opaque fields. `start_fields..next_fields` reports consumed indices separately per side; a pending LNAM may be peeked at but not consumed until its counterpart is known. An empty page can still advance. Continue until `next_cursor` is absent, then interpret each side's coverage. Reuse only with the same revision, source and ordered pair; limits may change between pages.

Document-script CLI: `compare-versions [generation:edit_sequence] namespace:local_hex left_index right_index [limit=N] [fields=N]`; `compare-versions-next [generation:edit_sequence] [limit=N] [fields=N]`. Version indices and limits are decimal. Repeated limit or fields options use the last supplied value. A successful initial query replaces the previous comparison; an error leaves its cursor untouched. Output includes a summary, metadata differences, two labeled version observations and per-occurrence comparisons. No MCP/native interface.

### Outgoing references from one form

`Document::outgoing_references(&revision, source, &query, cursor: Option<&OutgoingCursor>) -> Result<OutgoingReferencesPage, Error>` does not select or edit anything. `OutgoingSource` is `Handle(FormHandle)`, `Selection(&FormSelection)`, `Selected`, or `Key { namespace: &str, local_id: u32 }`. The source is a physical form, not a builtin-only ID. Key lookup uses the document's plugin-name policy, a nonzero regular local ID (at most 0xFFFFFF) and the namespace's class width (light: at most 0xFFF).

`OutgoingQuery` sets `page_size` (1–256, default 100) and `max_fields_scanned` (1–8192, default 8192). The latter counts **all retained source subrecords visited**, even unrelated/opaque fields. Its `filter: OutgoingFilter` accepts optional `target_namespace` (1–256 printable ASCII bytes, exact after name-policy normalization, no trimming), `target_origin` (Physical or Builtin), and `target_type` (four printable ASCII bytes, case-sensitive). All filters apply to the **effective** target and combine with AND. A valid absent namespace yields no matches, not an error.

The page gives the revision-bound source selection (handle, canonical row, namespace, class, local ID), winner and active winner plugin if any, source coverage (Scope), optional total projected slots **before filtering**, cumulative returned count, result_bytes (1 MiB result limit), and half-open field and LNAM-slot ranges (`start_field..next_field`, `start_slot..next_slot`). Both indices start at zero. Rows are in source order; multiple occurrences of the same target are separate rows.

| Scan status | Meaning |
|---|---|
| Incomplete | A limit stopped the scan. Follow next_cursor, even when zero matches were returned. |
| CompleteProjectedLnam | Exhausted the projected root LNAM fields in this FLST v131 winner. Only `cumulative_returned == 0` on the completed scan means no matching projected slots. An empty final page alone says nothing about earlier pages or arbitrary fields. |
| Unavailable | NativeOnly, Inactive, or Blocked scope. No cursor and no known slot total; zero result rows do not establish absence. |

Each row has field_index, slot_index, original_raw, is_modified, offset and target. `offset` is the start of the original LNAM payload in the winner plugin (`SourceFile`) or in the decompressed record body (`DecodedBody`); never use the latter as a file offset. `target.raw` is the current draft value and is not necessarily equal to the target's local ID. The shared target descriptor includes origin, canonical namespace, namespace class, local ID, record type and EDID evidence. Physical targets have exact form/version handles, canonical row, scope and usage evidence. Profile builtins have none of those physical fields and must not be joined to physical forms by numeric ID alone.

Continue with the same document, revision, resolved source and normalized filters. Page and field limits may change. A new read with no cursor restarts. The CLI saves only the latest successful continuation; failures do not consume it. Without an explicit source, `outgoing` uses the script's last selected form and `outgoing-next` resumes the original source. Supply `source=<namespace>:<hex>` in the first source position for an unambiguous key, especially when the filename begins with a CLI option name. Output consists of a page header and zero or more `cmd=outgoing_ref` lines. CLI physical version slots are scoped to this session, not stable identifiers.

### Typed read-only record inspection (GLOB/KYWD v131)

`Document::inspect_typed_form(&revision, handle)`, `inspect_typed_selection(&revision, selection)`, `inspect_typed_selected(&revision)`, and `inspect_typed_by_key(&revision, namespace, local_id)` return `Result<TypedFormInspector, Error>`. All four are strictly read-only (`&self`): they never mutate draft state, revision, selection, cursors, or history, and they do not expand hot-loader retained memory. When the form has a supported active winner, the operation decodes that single winning record body on demand from the pinned immutable source via the verified record envelope and bounded decoder.

Existing `inspect_form*` semantics (`NativeOnlyOpaque`, `UnavailableOpaqueRecord`, and non-editable capabilities) remain unchanged. `TypedFormInspector` always sets `read_only: true` and reports `coverage` as `PartialObservedFraming` or `Unavailable`; it never advertises complete native coverage or edit eligibility.

- **Scope and version policy**: `Scope::Inactive` (deleted, ignored, ambiguous, or unconfirmed) and `Scope::Blocked` return `TypedInspectionPayload::Unavailable` (`Inactive` / `Blocked`) without decoding. Active winners whose record type is not `GLOB` or `KYWD` return `Unavailable(UnsupportedRecordType)`, and active `GLOB`/`KYWD` winners with `internal_version != 131` return `Unavailable(UnsupportedInternalVersion)`.
- **Verified framing only**: Missing fields are returned as `None` (never defaulted).
  - `GLOB` v131 (`GlobV131Fields`): `edid: Option<TypedEditorId>` (bounded non-localized raw bytes with `nul_terminated`, `has_interior_nul`, `is_utf8_valid`, `text_utf8()`, and `text_lossy()`) and `fltv: Option<TypedFloatBits>` (exact 4-byte LE `raw_bits() -> u32`, `raw_bytes() -> [u8; 4]`, and lossless IEEE-754 `as_f32() -> f32` view).
  - `KYWD` v131 (`KywdV131Fields`): `edid: Option<TypedEditorId>`, `cnam: Option<TypedRawU32>` (exact 4-byte LE `raw_u32()` / `raw_bytes()`; no color semantics claimed), and `tnam: Option<TypedRawU32>` (exact 4-byte LE `raw_u32()` / `raw_bytes()`; no keyword type enum semantics claimed).
  - All other subrecords—including localized or inline `FULL`, `FNAM`, `DNAM`, `DATA`, and unknown tags—remain opaque in `opaque_fields` (`TypedOpaqueField` carrying `subrecord_index`, `tag`, `TypedFieldOffset::SourceFile` or `DecodedBody`, `data_len`, and `extended_size`). String-table resolution, unproven form references, `GLOB` writes beyond FLTV, and `KYWD` writes beyond `CNAM`/`TNAM` are unsupported.
- **Bounds**: `MAX_TYPED_BODY_BYTES` (1 MiB) each for uncompressed/decompressed record body and compressed stream (excluding its four-byte size prefix), `MAX_TYPED_EDID_BYTES` (65,536 bytes) for `EDID`, `MAX_TYPED_SUBRECORDS` (8,192) subrecords scanned, `MAX_TYPED_OPAQUE_FIELDS` (256) opaque summaries returned (with `total_opaque_fields` and `opaque_fields_truncated`), and `MAX_RESULT_ALLOCATION_BYTES` (1 MiB) total result allocation (remaining budget checked before allocating EDID and opaque summaries; retained vector capacity charged).
- **Provenance**: `TypedFormInspector` includes revision, canonical row/handle/namespace/class/local ID, defining plugin, form type, scope, usage, winner outcome/version handle/plugin/plan index/localized flag/raw FormID/record type/internal version/flags/parse state/compression/record sequence/header offset/payload length, total versions, `read_only`, `coverage`, `payload`, and `result_bytes`.
- **CLI**: `inspect-typed [<gen>:<seq>] [<ns>:<hex>]` inspects the keyed form or current selection without changing selection or cursors. It prints `cmd=inspect-typed` followed by `cmd=typed_meta`, `cmd=typed_glob`/`cmd=typed_kywd`, `cmd=typed_field`, and `cmd=typed_opaque` lines, or `cmd=typed_unavailable`. No MCP or GUI transport is implemented.

### Typed version inspection and comparison (GLOB/KYWD v131)

`Document::inspect_typed_version(&revision, &source, selector) -> Result<TypedVersionInspector, Error>` and `Document::compare_typed_versions(&revision, &source, [left, right]) -> Result<TypedVersionComparison, Error>` inspect and compare explicitly selected **immutable loaded contributions** to one form. Both are strictly read-only (`&self`): they never mutate draft state, revision, selection, cursors, or history, never incorporate draft edits, and do not alter `inspect_typed_*`, `inspect_form*`, `compare_form_versions`, or hot-loader memory.

Resolve a current revision-bound `FormSelection` first. Each `VersionSelector` is `Index(usize)` (zero-based index in that form's contribution chain) or `Handle(VersionHandle)` verified to belong to that same form and generation. Repeated selectors (`[v, v]`) are permitted.

- **Availability policy** (evaluated in order per selected contribution before decoding):
  1. Form `Scope::Blocked` -> `TypedVersionPayload::Unavailable(TypedVersionUnavailable::Blocked)` without decoding.
  2. Ignored contribution (`flags.ignored`) -> `Unavailable(IgnoredVersion)` without decoding (takes precedence over deleted, matching winner resolution).
  3. Deleted/tombstone contribution (`flags.deleted` or `is_tombstone`) -> `Unavailable(DeletedVersion { is_tombstone, .. })` without decoding.
  4. Record type other than `GLOB`/`KYWD` -> `Unavailable(UnsupportedRecordType)`.
  5. `internal_version != 131` -> `Unavailable(UnsupportedInternalVersion)`.
  6. Otherwise (including known non-winning historical contributions, compressed or uncompressed, and contributions on forms with deleted/conflicting later overrides) -> decoded on demand from the pinned immutable plugin source via verified record envelope framing and bounded subrecord inspection (`TypedInspectionCoverage::PartialObservedFraming`).
- **Provenance and return values**:
  - `TypedVersionInspector` returns form identity/provenance (`revision`, `canonical_row`, `handle`, `namespace`, `namespace_class`, `local_id`, `defining_plugin`, `form_type`, `scope`, `usage`, `winner`, `total_versions`, `read_only: true`), `version: TypedVersionSide` (`provenance: TypedVersionProvenance` with `version_index`, `handle`, `plugin_name`, `plugin_index`, `load_order_index`, `is_active_plugin`, `plugin_localized`, `is_winner`, `is_tombstone`, `contribution_kind`, `raw_form_id`, `record_type`, `internal_version`, `flags`, `parse_state`, `is_compressed`, `record_seq`, `header_offset`, `payload_len`; `coverage`; `payload`), and `result_bytes`.
  - `TypedVersionComparison` returns `revision`, `source`, form provenance, `read_only: true`, `full_record_equality_claimed: false`, `metadata_differences: TypedVersionMetadataDiffs` (`same_version_handle`, `contributing_plugin`, `record_type`, `internal_version`, `flags`, `compression`, `parse_state`), `coverage: TypedVersionCompareCoverage` (`KnownFieldsOnly` or `Unavailable`), `outcome: TypedVersionCompareOutcome`, both complete `sides: [TypedVersionSide; 2]`, and shared `result_bytes`.
- **Known-field comparison semantics**:
  - Differences are bounded strictly to verified known fields using `TypedFieldDifference` (`BothAbsent`, `Same`, `DifferentValue`, `AddedOnRight`, `RemovedOnRight`):
    - `GLOB` v131 (`GlobV131FieldDiffs`): `edid` (exact raw bytes including NUL layout, never lossy UTF-8 text) and `fltv` (exact 4-byte LE `raw_bits() -> u32`, distinguishing `+0.0` vs `-0.0` and comparing NaN bit patterns literally).
    - `KYWD` v131 (`KywdV131FieldDiffs`): `edid` (exact raw bytes), `cnam` (exact `raw_u32()`), and `tnam` (exact `raw_u32()`).
  - Successful `GlobV131` and `KywdV131` comparison outcomes also return `any_known_field_different`: true when at least one known field has a different value or is present on only one side; false when every known field is identical or absent on both sides. This is not full-record equality.
  - Opaque fields (`FULL`, `FNAM`, `DNAM`, unknown tags) are reported per side as bounded metadata (`left_opaque_fields`, `right_opaque_fields`, `opaque_fields_compared: false`); opaque metadata is not proof of byte or semantic equality, and `full_record_equality_claimed` is always `false`.
  - Comparison unavailability returns concrete `TypedVersionCompareOutcome::Unavailable`: `Blocked` (blocked form), `IncompatibleRecordTypes { left_type, right_type, .. }` (e.g., `KYWD` vs `GLOB` after both decode), or `SideUnavailable { left_available, right_available, .. }` (inspect each side's `TypedVersionPayload::Unavailable` for the exact reason).
- **Shared budget and bounds**: Per-side body, compressed stream, EDID, subrecord count, and opaque summary caps reuse `MAX_TYPED_BODY_BYTES` (1 MiB), `MAX_TYPED_EDID_BYTES` (65,536 bytes), `MAX_TYPED_SUBRECORDS` (8,192), and `MAX_TYPED_OPAQUE_FIELDS` (256). `MAX_RESULT_ALLOCATION_BYTES` (1 MiB) bounds the entire `TypedVersionInspector` or `TypedVersionComparison` result, including comparison metadata, `form_type`, and both complete sides' retained dynamic allocations; remaining budget is checked before allocating EDID or opaque vectors on each side.
- **CLI**: `inspect-typed-version [<gen>:<seq>] <ns>:<hex> <version_index>` and `compare-typed-versions [<gen>:<seq>] <ns>:<hex> <left_index> <right_index>` use decimal form-local version indices without changing selection or cursors. On success:
  The CLI emits these labeled lines with the following exact keys (decimal except hex IDs/flags/raw bits as formatted, boolean values `true`/`false`). `side=left|right` appears on both comparison-side payloads, not the standalone inspection.
  | Line (`cmd=`) | Keys and meaning |
  |---|---|
  | `inspect-typed-version` | `status=ok`, `generation`, `edit_sequence`, `row`, `form`, `class`, `type`, `scope`, `winner`, `versions`, `version_index`, `plugin`, `load_order`, `active_plugin`, `localized`, `winner_version`, `tombstone`, `kind`, `raw_id`, `record_type`, `internal_version`, `flags`, `compressed`, `record_seq`, `header_offset`, `payload_len`, `read_only`, `coverage`: form and selected version provenance. |
  | `typed_meta` | `decoded_bytes`, `total_subrecords`, `opaque_fields`, `opaque_truncated`: bounded body and opaque summary counts. |
  | `typed_glob` | `edid_present`, `fltv_present`: known-field presence. |
  | `typed_kywd` | `edid_present`, `cnam_present`, `tnam_present`: known-field presence. |
  | `typed_field` (EDID) | `tag=EDID`, `index`, `space` (file/decoded), `offset`, `len`, `extended`, `nul_terminated`, `interior_nul`, `utf8_valid`, `text`: raw framing and escaped lossy display. Display is not raw-byte equality; comparison uses the exact original EDID bytes. |
  | `typed_field` (FLTV) | `tag=FLTV`, `index`, `space`, `offset`, `len`, `extended`, `raw_bits` (hex u32), `f32_view`: exact bits and illustrative float display. |
  | `typed_field` (CNAM/TNAM) | `tag=CNAM|TNAM`, `index`, `space`, `offset`, `len`, `extended`, `raw_u32` (hex): exact observed bytes as LE u32. |
  | `typed_opaque` | `tag`, `index`, `space`, `offset`, `len`, `extended`: framing metadata only. |
  | `typed_version_unavailable` | `kind=blocked|ignored_version|deleted_version|unsupported_record_type|unsupported_version`, `reason`; `tombstone` for deleted, `type` and `version` for unsupported types/versions, plus `supported_version` for unsupported versions. |
  | `compare-typed-versions` | `status=ok`, `generation`, `edit_sequence`, `row`, `form`, `class`, `type`, `scope`, `winner`, `versions`, `read_only`, `full_record_equality_claimed=false`, `coverage`: comparison and form provenance. |
  | `typed_version_meta_diff` | `same_version`, `plugin_changed`, `type_changed`, `internal_version_changed`, `flags_changed`, `compression_changed`, `parse_changed`: metadata equality/change booleans. |
  | `typed_version_diff` | `kind=glob_v131|kywd_v131`, `any_known_field_different`, `edid`, `fltv` (GLOB) or `cnam` and `tnam` (KYWD), `left_opaque_fields`, `right_opaque_fields`, `opaque_fields_compared=false`. Per-field tokens: `both_absent`, `same`, `different_value`, `added_on_right`, `removed_on_right`. |
  | `typed_version_compare_unavailable` | `kind=blocked|incompatible_record_types|side_unavailable`, `reason`; `left_type`/`right_type` for incompatible types or `left_available`/`right_available` when a side is unavailable. |
  | `typed_version_side` | `side=left|right`, `version_index`, `plugin`, `load_order`, `active_plugin`, `localized`, `winner_version`, `tombstone`, `kind`, `raw_id`, `record_type`, `internal_version`, `flags`, `compressed`, `record_seq`, `header_offset`, `payload_len`, `coverage`: selected contribution provenance. |

  Inspection emits its header then available payload lines or `typed_version_unavailable`. Comparison emits its header, metadata diff, field diff or comparison-unavailable line, then left and right side lines, each followed by corresponding labeled payload lines. Coverage tokens: `partial_observed_framing` or `unavailable` for inspection and each side; `known_fields_only` or `unavailable` for comparison.
- Unsupported/planned: `GLOB` writes beyond FLTV, `KYWD` writes beyond `CNAM`/`TNAM`, string-table/reference resolution, opaque-byte diffing, full-record equality claims, and MCP/GUI transport.

## Draft mutations

Call `Document::execute(Command) -> Result<CommandOutput, Error>`. All commands below accept the latest DocumentRevision. Form-related commands take a current FormHandle. `BatchSetScalars` also accepts exact keys. Each successful changing edit, single-step Undo/Redo, or atomic multi-step UndoSteps/RedoSteps advances `DocumentRevision::edit_sequence` by `1` (checked without wrapping; `Error::RevisionExhausted` on `u64::MAX`). Except for `BatchCopyListSlots` and `BatchSetScalars`, single-step edit/Undo/Redo commands return `CommandOutput::Edited { revision, is_dirty, change_count }`. Multi-step `UndoSteps` and `RedoSteps` (also callable directly via `Document::undo_steps(&mut self, revision, steps)` and `Document::redo_steps(&mut self, revision, steps)`) return `CommandOutput::HistoryStepped(HistoryStepReport)` (direct methods return `Result<HistoryStepReport, Error>`). Slot indices are zero-based.

| Command | Additional inputs | Behavior |
|---|---|---|
| SetGlobFltv | form, bits: u32 | Set the exact FLTV bit pattern. See eligibility and projection below. |
| SetKywdScalar | form, field: KywdField (Cnam \| Tnam), value: u32 | Set the exact raw little-endian u32 value of CNAM or TNAM. See eligibility and projection below. |
| ReplaceListSlot | form, index, original_value_from | Replace a LNAM slot with the source slot's **original/base** raw value and target. Not its projected current value. |
| SwapListSlots | form, index_a, index_b | Swap two current projected slot values. |
| BatchSetScalars | entries | Atomically set existing GLOB FLTV and KYWD CNAM/TNAM fields. Returns `BatchEdited`. |
| BatchCopyListSlots | form, copies | Simultaneous current-value copies; each pair is destination first. One undo step. |
| CopyCurrentListSlot | form, from_index, to_index | Copy the current projected slot, including earlier edits. Source comes first. |
| MoveListSlot | form, from_index, to_index | Move a current value and shift intervening slots; count unchanged. |
| RevertFormChanges | form | Remove all pending changes for one form. One undoable operation. |
| RevertAllChanges | None | Remove all pending changes in the document. One undoable operation; no save or close. |
| Undo | None | Undo one logical history step, including a grouped edit. Returns `CommandOutput::Edited`. |
| Redo | None | Redo one logical history step. Returns `CommandOutput::Edited`. |
| UndoSteps | `steps: usize` (`1..=undo_depth`) | Atomically undo exactly `steps` logical history steps (including mixed grouped edits) in one transition. Returns `CommandOutput::HistoryStepped(HistoryStepReport)`. |
| RedoSteps | `steps: usize` (`1..=redo_depth`) | Atomically redo exactly `steps` logical history steps in exact LIFO redo order in one transition. Returns `CommandOutput::HistoryStepped(HistoryStepReport)`. |

`Command::CopyCurrentListSlot { revision, form, from_index, to_index }` and `Document::copy_current_list_slot(&revision, form, from_index, to_index)` accept a current handle and two `usize` indices. The methods `copy_current_list_slot_by_key` and `copy_current_list_slot_for_selection` take `namespace: &str, local_id: u32` or `&FormSelection` in place of the handle. All return `Result<CommandOutput, Error>` with `Edited { revision, is_dirty, change_count }` on success. `change_count` counts net pending changes across the document (FLST slots plus GLOB FLTV plus KYWD CNAM/TNAM).

Copy the current projected raw ID and exact physical or builtin target from one existing zero-based LNAM index to another in the same writable, uniquely active-owned, uncompressed, zero-flag FLST v131. Only the destination can change. Count and offsets stay fixed. Matching the destination base removes its overlay. Equal projected slots (including the same valid index) preserve all state, including redo. A change costs one logical step and zero grouped-history bytes. SaveAs verifies the complete copied value against an original slot of the same list.

`Command::BatchCopyListSlots { revision, form, copies }` or `Document::batch_copy_list_slots(&revision, form, copies)` takes a current `FormHandle` and `SlotCopies::new(&[(destination, source), ...])?` (two zero-based `usize` indices per pair). Provide 1..=256 pairs with distinct destinations; repeated sources and self-copies are valid. Only existing LNAMs of one writable list are accepted. All values (raw ID plus exact physical/builtin identity) come from the **same pre-batch draft**. For example `0:1 1:0` swaps; pair order is immaterial. Count and offsets stay fixed, and writing an original value clears that destination's overlay. No arbitrary targets, cross-form copies, insertions or deletions.

Success is `CommandOutput::BatchEdited { revision, changed_destinations, change_count, is_dirty }`. `changed_destinations` counts effective writes in this call; `change_count` counts net pending slots plus GLOB and KYWD scalar changes. A no-op preserves revision, redo, selection and cursors. A change advances once, clears selection/redo, invalidates old cursors and occupies one Undo/Redo step. SaveAs/reopen use the same original-slot and byte verification as single copies.

History bounds are independent. Changed destinations consume `changed_destinations * BATCH_HISTORY_SLOT_BYTES` from the existing cumulative grouped-undo budget (including index, prior optional change and padding); undo releases that charge. For replay, changing batches retain the exact boxed pair payload, `copies.replay_bytes()` = pair count times `size_of::<(usize, usize)>()`, including pairs with no effect in a partially changing batch. Separate ceiling: `BATCH_REPLAY_BUDGET_BYTES` (1 MiB) across both applied and redo stacks. Undo/redo transfer the same allocation; a changing branch drops discarded redo payload, and close/reopen drops both stacks. No per-pair data is stored for old operations.

`Command::BatchSetScalars { revision, entries: Vec<ScalarEdit> }` or `Document::batch_set_scalars(&revision, entries: &[ScalarEdit]) -> Result<CommandOutput, Error>` accepts 1 to `MAX_SCALAR_EDITS` (256) entries. `ScalarEdit::check_count(requested: usize) -> Result<(), Error>` checks only this bound.

Each `ScalarEdit { target, field, bits: u32 }` uses `ScalarTarget::Handle(FormHandle)` or `ScalarTarget::Key { namespace: String, local_id: u32 }` with normal exact key resolution. Use `ScalarField::GlobFltv` or `ScalarField::Kywd(KywdField::Cnam)` / `ScalarField::Kywd(KywdField::Tnam)`. The respective single-field eligibility rules below apply unchanged. Mix forms and fields freely. A resolved form and field may occur only once, even across aliases or identical values. Both KYWD fields on one form are distinct. No FLST entries, new fields, numeric conversion or flag interpretation.

All entries are validated before publication. Compare raw bits with the pre-batch draft. Restoring loaded bits clears that overlay. `CommandOutput::BatchEdited { revision, changed_destinations, change_count, is_dirty }` counts effective fields in this call and net pending changes across the whole document, respectively. A changing batch advances once and takes one Undo/Redo step even if it leaves a clean draft. Errors and all-equal batches preserve the complete draft, revision, selection, cursors and both stacks. SaveAs and SaveAsAndReopen use the same patch verification as single edits.

Only effective scalar writes are retained. Each consumes `SCALAR_HISTORY_BYTES` in the cumulative grouped undo budget and `SCALAR_REPLAY_BYTES` in the separate `BATCH_REPLAY_BUDGET_BYTES` ceiling shared with list copies. Both charges include element padding and are checked before allocating the new history payloads. Undo releases grouped bytes and moves replay data to redo. Branching replaces discarded redo data.

Supported list edit scope is unique active-owned, validated, uncompressed FLST v131 LNAM with supported schema and flags. Respect inspector capabilities. Unknown/opaque fields, create/duplicate/delete, override removal and arbitrary remapping are not implemented, even though CreateForm, DuplicateForm, DeleteForm and RemoveOverride command variants exist and refuse unsupported operations.

A successful changing edit clears redo history and invalidates existing selection/cursors; no-op and failed operations preserve state. Undo/Redo and UndoSteps/RedoSteps restore the prior/next logical draft state, clear `current_selection()`, and invalidate prior revisions, selections, and cursors (`CatalogCursor`, `IncomingCursor`, `PendingChangesCursor`, `AllPendingChangesCursor`), while keeping same-generation raw `FormHandle`s valid with the returned revision. `status().undo_depth` and `status().redo_depth` give the number of available steps. History default: 64 steps (`undo_depth + redo_depth <= history_limit`); grouped history byte budget defaults to 1 MiB. Dirty means net pending changes, not history length.

**Bounded multi-step Undo/Redo:** `UndoSteps` / `Document::undo_steps` and `RedoSteps` / `Document::redo_steps` accept `steps: usize` with strict bounds (`1 <= steps <= available` and `undo_depth + redo_depth <= history_limit`). Validation order is: open document (`NoDocument`), current revision (`StaleRevision`), active plugin (`Edit(NoActiveFile)`), non-zero steps (`Edit(InvalidStepCount { requested: 0 })`), sufficient depth (`Edit(InsufficientHistory { requested, available })`), history limit (`Edit(HistoryLimit)`), and checked `edit_sequence` increment (`RevisionExhausted`), followed by single-`Editor` atomic replay/undo enforcing cumulative group history budgets (`Edit(HistoryBudgetExceeded { requested_bytes, budget_bytes })`). Either all requested logical steps apply atomically—advancing `edit_sequence` by `1` and returning `HistoryStepReport { revision, applied_steps, is_dirty, change_count, undo_depth, redo_depth }`—or no draft, history, selection, cursor, or revision state changes. Single-step `Undo`/`Redo` remain backward compatible (`Edit(NoHistory)` when empty).

### GLOB v131 FLTV

Use `Document::execute(Command::SetGlobFltv { revision, form, bits })` with a current DocumentRevision, same-generation FormHandle and any u32, including signed zero and NaN payloads. The result is `CommandOutput::Edited { revision, is_dirty, change_count }`. The active plugin must be an ordinary unflagged, nonlocalized ESP. Require a unique physical initial own definition, regular active namespace, active winner, native-only GLOB v131, zero record flags, no compression or supplied usage. The pinned source, revision, header and spans must verify. The complete body must be one ordinary nonempty NUL-terminated EDID without interior NUL followed by one ordinary four-byte little-endian FLTV. No overrides, light forms, extended lengths or extra fields.

- `Document::projected_glob_fltv(&revision, form) -> Result<u32, Error>` checks the same eligibility and returns effective draft bits. Typed form and version inspection and comparison continue to read immutable loaded bytes. Generic list capabilities do not indicate scalar eligibility.
- `Document::glob_changes() -> &[GlobChange]` returns net changes in canonical row order, empty when closed. Each has `form: FormHandle`, `version: VersionHandle`, absolute data `file_offset: u64`, original `before: u32` and effective `after: u32`. The history limit bounds this slice. `changes()`, pending slot pages, their form and slot totals, and reference queries retain FLST scope. Dirty status, `change_count` and CLI `changes` `dirty` include FLST, GLOB, and KYWD changes. One changed FLTV counts once.
- Matching effective bits preserves all state. Setting loaded bits removes the overlay. A real write or scalar RevertFormChanges uses one inline history entry. FLST, GLOB, and KYWD share Undo/Redo and multi-step history. RevertAllChanges covers all three atomically and additionally charges one `size_of::<(usize, GlobChange)>()` per GLOB scalar and one `size_of::<((usize, KywdField), KywdChange)>()` per KYWD scalar to the group budget. CLI `reverted_slots` only counts slots.
- For modified `SaveAs` (pending FLST slots, GLOB FLTV, and/or KYWD CNAM/TNAM), every file-backed input is independently re-opened autonomously (`FILE_SHARE_READ`) at its pinned canonical absolute path, verified for publication coherence and pinned physical `ck-io` file object identity (rejecting replacement even by a byte-for-byte identical copy, length/mtime changes, `cwd`-based substitution, or sources lacking reliable identity verification), verified byte-for-byte against pinned bytes, and post-read validated before staging; pure in-memory inputs verify only their pinned immutable `MemorySource` coherence/identity. `ck-save` validates all patch types together (including expected bytes, offsets, and non-overlap), verifies every output byte, and reloads typed FLTV, typed CNAM/TNAM, and projected LNAM values. Modified `SaveAsAndReopen` reopens non-active file-backed inputs from their pinned absolute paths and checks candidate bytes and non-active file identity against the draft before publication. Modified output with localized masters remains unsupported. CLI `save_as` and `save_as_reopen` append `changed_globs=<n>` and/or `changed_kywds=<n>` only when nonzero.

### KYWD v131 CNAM and TNAM

Use `Document::execute(Command::SetKywdScalar { revision, form, field, value })` with a current DocumentRevision, same-generation FormHandle, `field: KywdField` (`KywdField::Cnam` or `KywdField::Tnam`), and any raw `u32` (no color or keyword-type enum semantics are inferred or claimed). The result is `CommandOutput::Edited { revision, is_dirty, change_count }`. The active plugin must be an ordinary unflagged (`header_flags.raw == 0`), nonlocalized ESP. Require a unique physical initial own definition, regular active namespace, active winner, `Scope::NativeOnly { kind: KYWD, version: 131 }`, zero record flags, no compression, and no supplied usage evidence. The pinned source, revision, header, and spans must verify. The complete body must be one ordinary nonempty NUL-terminated `EDID` without interior NUL at index 0 followed only by `[CNAM]`, `[TNAM]`, or `[CNAM, TNAM]` (in canonical order), where each present scalar field is a unique ordinary four-byte little-endian subrecord without `XXXX` extended size and zero opaque/extra fields (`FULL`, `DNAM`, `DATA`, etc.). Requesting a field absent from the record, or reverting a `KYWD` lacking both fields, is refused. No overrides, light forms, extended lengths, or extra fields.

- `Document::projected_kywd_scalar(&revision, form, field) -> Result<u32, Error>` checks the same eligibility and returns the effective draft raw u32 for that field. Typed form and version inspection and comparison continue to read immutable loaded bytes. Generic list capabilities do not indicate scalar eligibility.
- `Document::kywd_changes() -> &[KywdChange]` returns net changes in canonical `(row, field)` order (`Cnam` before `Tnam`), empty when closed. Each has `form: FormHandle`, `version: VersionHandle`, `field: KywdField`, absolute data `file_offset: u64`, original `before: u32`, and effective `after: u32`. The history limit bounds this slice. Editing `CNAM` and `TNAM` on the same form tracks two independent changes; each pending field counts once toward `change_count`.
- Matching the current effective value is a no-op preserving revision, redo stack, selection, and cursors. Setting the loaded original value removes that field's overlay as one undoable step. A real `SetKywdScalar` or a `RevertFormChanges` on an eligible `KYWD` (atomically reverting pending `CNAM` and/or `TNAM` on that form, or a clean no-op if neither is modified) uses one inline history entry and zero grouped-history bytes. `KYWD`, `GLOB`, and `FLST` share `Undo`/`Redo`, `UndoSteps`/`RedoSteps`, and `RevertAllChanges`, plus the same anchored physical source identity and byte-exact `SaveAs` / `SaveAsAndReopen` verification.

## Save

| Operation | Input | Result |
|---|---|---|
| `save_as` / SaveAs | revision, SaveAsRequest | SaveAsReport: output, bytes, changed_slots (FLST), changed_globs (FLTV), changed_kywds (CNAM/TNAM), edit_sequence. Verified new copy; document and history unchanged. |
| `save_as_and_reopen` / SaveAsAndReopen | revision, SaveAsRequest, CancelControl | SaveReopenReport (save and open reports); success publishes a new clean generation. |

Construct `SaveAsRequest::new(workspace: PathBuf, directory)`, optional `with_byte_limit`; default 512 MiB. Use a trusted existing workspace and a new plain directory name. No overwrite, no same-file save, no installed original modification. Modified `SaveAs` independently verifies each file-backed source's pinned canonical absolute path, physical `ck-io` object identity, publication coherence, and byte equality before staging (failing closed with `Save(Binding)` when identity verification fails or is unavailable; residual OS TOCTOU after verification and ancestor-directory/pre-existing-mapping limits remain as documented in [ck-io contract](rust-loader/ck-io/CONTRACT.md)). Modified output is limited to supported ordinary non-localized active ESP and non-localized masters. Unmodified output has a narrow compatible-profile exception for localized non-active masters without external tables; no localized active plugin or active ESM. No claim of unrestricted localized export. Consult supported scope in [save contract](rust-loader/ck-save/CONTRACT.md). Save verifies bytes and reload result before publishing. If the subsequent reopen fails, the saved copy exists and the current document remains intact; see ReopenFailedAfterSave in [API errors](API_ERRORS.md).

## CLI adapter

Run from rust-loader after building the existing ck-cli Cargo manifest:

    ck-cli --document-script <script>
    ck-cli --profile full-ck-1.11.246 --document-script <script>

A script uses one document, one command per line; quote paths and keys containing spaces. For a safe smoke check without any plugins, use two lines: status and expect_err undo 0:0. The adapter prints text, not JSON. Use the current generation:edit_sequence from status or edit output. This is a diagnostic/automation harness, not an MCP server.

| Command syntax | Purpose |
|---|---|
| status | Current document state and history depths. |
| open [active=<name>] [discard] [cancel=<Phase>] <paths...> | Open ordered inputs. |
| close [discard] | Close the session. |
| catalog [<gen>:<seq>] [ns=<name>] [type=<FourCC>] [scope=<scope>] [local=<hex>] [edid=<text>] [limit=<n>] [candidates=<n>] / next [<gen>:<seq>] | Bounded catalog query/continuation; scope: partial_flst, native_only, inactive, blocked. |
| select [<gen>:<seq>] <ns>:<hex> | Resolve and select a form. |
| inspect [<gen>:<seq>] [<ns>:<hex>] [offset=<n>] [limit=<n>] | Inspect selected/keyed form. |
| inspect-typed [<gen>:<seq>] [<ns>:<hex>] | Bounded on-demand read-only typed inspection for active `GLOB`/`KYWD` v131 winners. |
| inspect-typed-version [<gen>:<seq>] <ns>:<hex> <version_index> | Bounded on-demand read-only typed inspection for one immutable `GLOB`/`KYWD` v131 contribution by form-local decimal index. |
| compare-typed-versions [<gen>:<seq>] <ns>:<hex> <left_index> <right_index> | Bounded read-only known-field comparison of two immutable `GLOB`/`KYWD` v131 contributions by form-local decimal indices. |
| incoming [<gen>:<seq>] [<ns>:<hex>] [ns=<source>] [limit=<n>] [forms=<n>] [slots=<n>] / incoming-next [<gen>:<seq>] | Bounded incoming FLST references. |
| outgoing / outgoing-next [<gen>:<seq>] [[source=]<ns>:<hex>] [ns=<target>] [origin=<physical or builtin>] [type=<FourCC>] [limit=<n>] [fields=<n>] | Bounded current outgoing FLST links; limits may change on continuation. |
| compare-versions [<gen>:<seq>] <ns>:<hex> <left_index> <right_index> [limit=<n>] [fields=<n>] | Bounded comparison of immutable loaded contributions. |
| compare-versions-next [<gen>:<seq>] [limit=<n>] [fields=<n>] | Continue the comparison; same ordered version pair, limits may change. |
| changes [<gen>:<seq>] [ns=<name>] [limit=<n>] / changes-next [<gen>:<seq>] [ns=<name>] [limit=<n>] | FLST preview only. |
| changes-all / changes-all-next | Both accept `[generation:edit_sequence] [ns=<name>] [scope=<scope>] [limit=<n>]`. Scope is lowercase all, flst, glob or kywd. |
| replace <gen>:<seq> <ns>:<hex> <index> <from_index> | Replace using original slot value. |
| swap-slots <gen>:<seq> <ns>:<hex> <index_a> <index_b> | Swap current slots. |
| set-glob-fltv <gen>:<seq> <ns>:<hex> <8hex> / glob-fltv <gen>:<seq> <ns>:<hex> | Write / read eligible FLTV. Input bits require exactly eight ASCII hex digits, either case, no prefix or sign. Both print `line=<line> cmd=<action> status=ok generation=<g> edit_sequence=<s> form=<ns>:<local_hex> original_bits=<8hex> effective_bits=<8hex> pending=<bool> dirty=<bool> changes=<n> changed_slots=<n> changed_globs=<n> undo_depth=<u> redo_depth=<r>`. Hex output is uppercase, local ID padded to six digits. `pending` refers to this form. Counts are document-wide. |
| set-kywd-cnam\|set-kywd-tnam <gen>:<seq> <ns>:<hex> <8hex> / kywd-cnam\|kywd-tnam <gen>:<seq> <ns>:<hex> | Write / read eligible raw u32 `CNAM` or `TNAM` on `KYWD` v131 (no color or enum semantics inferred). Input requires exactly eight ASCII hex digits, either case, no prefix or sign. Prints `line=<line> cmd=<action> status=ok generation=<g> edit_sequence=<s> form=<ns>:<local_hex> field=<CNAM\|TNAM> original_u32=<8hex> effective_u32=<8hex> pending=<bool> dirty=<bool> changes=<n> changed_slots=<n> changed_globs=<n> changed_kywds=<n> undo_depth=<u> redo_depth=<r>`. Hex output is uppercase, local ID padded to six digits. `pending` refers to this `(form, field)`. Counts are document-wide. |
| copy-current-slot <gen>:<seq> <namespace>:<local_hex> <from> <to> | Copy current value. Success prints `line=<line> cmd=copy-current-slot status=ok generation=<g> edit_sequence=<s> form=<ns>:<local_hex> from=<from> to=<to> dirty=<bool> changes=<n> undo_depth=<u> redo_depth=<r>`. |
| `batch-set-scalars <gen>:<seq> <ns>:<hex>:<field>=<8hex> ...` | Uppercase FLTV, CNAM or TNAM. Exactly eight hexadecimal digits per value. Returns generation, edit_sequence, changed_destinations, dirty, changes, undo_depth, redo_depth. Example `batch-set-scalars 1:0 Mod.esp:803:FLTV=80000000 Mod.esp:801:CNAM=deadbeef`. |
| batch-copy-slots <gen>:<seq> <ns>:<hex> <dest>:<source> ... | Returns generation, edit_sequence, changed_destinations, dirty, changes, undo_depth, redo_depth. |
| move-slot <gen>:<seq> <ns>:<hex> <from_index> <to_index> | Move current slot. |
| revert-form <gen>:<seq> <ns>:<hex> | Revert one form. |
| revert-all <gen>:<seq> | Revert all draft changes. |
| undo <gen>:<seq> [<steps>] / redo <gen>:<seq> [<steps>] | One history step (legacy syntax/output), or atomic multi-step undo/redo when `<steps>` (`1..=available`) is given. |
| save_as <gen>:<seq> <workspace> <directory> | Export verified copy. |
| save_as_reopen <gen>:<seq> <workspace> <directory> [cancel=<Phase>] | Export and reopen. |

`changes-all` starts a separate query. `changes-all-next` inherits options from the last successful page. Each command accepts each of `ns`, `scope` and `limit` at most once. A continuation may change its page size. The legacy `changes` cursor remains independent. Failures preserve the continuation. The header reports generation, edit_sequence, dirty, total, matching, start, next, returned and has_more. Each `cmd=change_all_row` includes kind (FLST.LNAM, GLOB.FLTV, KYWD.CNAM or KYWD.TNAM), source_row, source (canonical namespace and six-digit hex local ID), source_class, decimal offset and eight-digit hex before_raw/after_raw. FLST includes all legacy change_row fields including slot and both targets.

Query continuations reuse prior filters; explicit filters must match. Outgoing page size and field-scan limits may change on continuation. For implementation details, use [catalog adapter](rust-loader/ck-cli/src/catalog_cli.rs), [typed inspector adapter](rust-loader/ck-cli/src/typed_inspect_cli.rs), [typed version adapter](rust-loader/ck-cli/src/typed_version_cli.rs), [incoming adapter](rust-loader/ck-cli/src/incoming_cli.rs), [changes adapter](rust-loader/ck-cli/src/pending_changes_cli.rs), [history adapter](rust-loader/ck-cli/src/history_cli.rs), [glob adapter](rust-loader/ck-cli/src/glob_cli.rs), [kywd adapter](rust-loader/ck-cli/src/kywd_cli.rs), and [document adapter](rust-loader/ck-cli/src/document_cli.rs). Diagnostic `expect_err <command>` asserts failure and prints retained state; unanticipated failure stops execution. `reader_status`, `forms` and `slots` are diagnostic helpers, not proposed MCP operations.

See [error reference](API_ERRORS.md) for the result/error contract. The future MCP interface should wrap these operations rather than duplicate the editor logic.
