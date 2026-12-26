# ck-fields (Module 08) Contract

Controlling architecture specification: `ASTRA-FINAL-PLAN.md` (§3.2, §4.1, §4.2, §5.2, §6.1, §6.2, §6.4).

## Scope and Ownership

- **Library (`ck-fields`)**: pure safe Rust (`#![forbid(unsafe_code)]`), zero third-party runtime dependencies, built directly on `ck-format` (01), `ck-masters` (02), `ck-keys` (03), `ck-io` (05), `ck-decode` (06), and `ck-prep` (07).
- **Inputs**:
  - Explicit `SchemaRegistry` keyed by `(record_type: FourCc, VersionSpec)`.
  - Validated `ck_keys::KeySession` and per-plugin `PluginKeyResolver` context.
  - Ordered `ck_prep::Event<'_>` stream (via `run_prep_fields` / `run_prep_fields_with_session`) or synchronous `DecodedRecordView<'_>` (via `extract_record_view`).
- **Outputs**:
  - Synchronous zero-copy `RecordFactsView<'a>` / `FieldStreamEvent<'a>` borrowing payload bytes directly from `DecodedRecordView<'a>` and group ancestry from the active `GroupStack`.
  - Optional bounded materialization (`materialize_record` with `MaterializeBudget` and `OpaqueRetention::SpanOnly | CopyWithinBudget`) into `RecordFactsOwned`.
  - Exact byte-for-byte body reconstruction (`reconstruct_body_from_view` / `reconstruct_body_from_owned`) preserving `XXXX` markers, `raw_short_len`, field order, repetitions, and opaque bytes.
- **Explicit non-goals for Module 08**:
  - Autonomous form registry / override stacks / `FormHandle` (Module 09).
  - Loose/BA2 resource catalogs (Module 10) or `.STRINGS`/`.DLSTRINGS`/`.ILSTRINGS` table decoding (Module 11).
  - Cross-form reference graph / forward-ref resolution (Module 12).
  - Edit overlays (Module 17), plugin saving/remapping (Module 18), or native CK/C++ integration.

## Schema Model and Proven Built-In Coverage

Every schema rule is explicitly keyed by `(record_type: FourCc, VersionSpec)` and tracks:
- `FieldPath`: inline stack-allocated path of `FieldPathSegment { tag, occurrence }` (depth up to `MAX_FIELD_PATH_DEPTH = 4`), supporting root fields (`EDID[0]`, `MAST[1]`) and parent-scoped child fields (`MAST[0]/DATA[0]`).
- `Cardinality` (`ZeroOrOne`, `ExactlyOne`, `ZeroOrMore`, `OneOrMore`) and `OrderConstraint` (`Any`, `MustBeFirst`, `ImmediatelyAfter(FourCc)`).
- `SchemaCoverage` (`Partial` vs `Complete`) and `RemapSafety` (`SchemaCovered` vs `OpaqueBlocked(OpaqueBlockReason)`). Any unknown record type, unknown record version, partial schema, opaque field, or opaque non-subrecord body sets `RemapSafety::OpaqueBlocked`, blocking unsafe FormID remapping downstream (§6.4).

### `SchemaRegistry::fallout4_proven()` — Confirmed Set & Explicit Limitations

Only schemas and fields directly proven by the workspace contracts and architecture plans are registered in `SchemaRegistry::fallout4_proven()`:

| Record Type | Version | Coverage | Confirmed Fields | Opaque / Unproven Limitation |
|---|---|---|---|---|
| `TES4` | `VersionSpec::Any` (physical container contract §4.1) | `Partial` | `HEDR[0]` (`Short(12)`, `MustBeFirst`, `ExactlyOne`), `MAST[i]` (`ZeroOrMore`), paired `MAST[i]/DATA[0]` (8-byte `u64`, `ZeroOrOne`, `ImmediatelyAfter(MAST)`) | `CNAM`, `SNAM`, `ONAM`, `INTV`, `INCC`, and any other `TES4` subrecords remain opaque with exact spans and bytes; `RemapSafety::OpaqueBlocked`. |
| `LCTN` | `VersionSpec::Exact(131)` (`FALLOUT4_INTERNAL_VERSION`) | `Partial` | Physical record header + `FormIdFact` definition + enclosing `GroupFrame` ancestry + `EDID[0]` (inline non-localized raw byte string, `ZeroOrOne`) | Per `ASTRA-FINAL-PLAN.md` §6.1, `BGSLocation.h` class layout does not prove on-disk subrecord serialization. Unverified `LCTN` fields (`FULL`, `PNAM`, `MNAM`, `RNAM`, `CNAM`, `KWDA`, `KSIZ`, `LCPR`, `LCEC`, `ACPR`, `ACEC`, `ACUN`, `LCSR`, `LCUN`, `NAM1`, etc.) remain strictly opaque without fabricated FormID references or localized table origins. Any `LCTN` with `internal_version != 131` yields `UnknownRecordVersion` and stays completely opaque. |
| All other record types | Any | Unknown | Physical header, `FormIdFact` definition, `GroupFrame` ancestry, exact body spans/bytes | `OpaqueRecord(UnknownRecordType)`; zero subrecord schema extraction, zero fabricated references. |

Additional confirmed schemas and field kinds (`FormIdRef`, `FormIdArray`, `LocalizedString { table }`, `U32`, `FixedBytes`, grouped parent/child paths) are supported by the general `SchemaRegistry::builder()` engine for future per-family evidence branches (e.g. `feat/rust-loader-fields-lctn`) without fabricating unverified fields in `fallout4_proven()`.

## Identity, Spans, Localization, and 07 → 08 Integration

1. **FormID separation (`ck-keys`)**:
   - `FormIdFact` keeps `raw: RawFormId` (bound to source `PluginKey`, `SourceRevision`, `MastTableVersion`, `RawFormContext`), `source_slot: SessionPluginSlot`, `resolution: RawResolution` (carrying `StableFormKey` and `FormProvenance` when resolved, or explicit `Null` / `UnresolvedStatus`), and `session_key: Option<SessionFormKey>` strictly separate. `RuntimeFormId` is never produced here.
   - Light namespace width violations (`KeyError::LocalIdExceedsNamespaceWidth`, etc.) fail closed as `FieldErrorKind::Key`; unresolved statuses (`Null`, `0xFF`, `0xFE`, `i > M`, zero local, unconfirmed light lower bound) are preserved explicitly without false `self` mapping.
   - `GRUP` headers with `GroupLabelKind::ParentFormId(raw)` bind their parent FormID through `ck-keys`; `GroupType::Unknown(_)` keeps `GroupLabelKind::Opaque` with `parent_form_id = None`.
2. **Coordinate spaces (`SpanSpace`)**:
   - Uncompressed records report `SpanSpace::SourceFile` (file-absolute spans bound to `(SourceGeneration, SourceInstanceId)`).
   - Compressed records report `SpanSpace::DecodedBody { record_seq, .. }` (0-based offsets within the decoded body), while `DecodedRecordView` retains original compressed spans/bytes for lossless reconstruction.
3. **Localization discipline (§6.2)**:
   - `EDID` is always inline raw bytes regardless of `FILE_FLAG_LOCALIZED`.
   - `FieldKind::LocalizedString { table }` requires the schema to declare an explicit `LocalizedTableKind` (`Strings`, `DlStrings`, `IlStrings`); `FILE_FLAG_LOCALIZED` switches between inline raw bytes and 4-byte `u32` `StringId` carrying `(id, table, source_plugin, source_revision, raw_bytes)`. No table kind is guessed from a subrecord tag alone.
4. **07 → 08 ordered pipeline (`run_prep_fields` / `run_prep_fields_with_session`)**:
   - Consumes `ck_prep::Session::run` across W=1/2/4 without duplicating parsing, decompression, or key logic.
   - Verifies each file's `TES4` (`HEDR` and exact ordered `MAST` keys) against `KeySession` before extracting subsequent records, failing closed on mismatch.
   - Preserves `ck-prep` cancellation, consumer early-stop, and zero lingering budget reservations (`reserved_bytes() == 0`).

## Local Optimizations Applied and Deferred Hypotheses

### Applied Locally (Module 08)

1. **Inline `Copy` `FieldPath` (`[FieldPathSegment; 4]`)**: Eliminates per-field heap allocations for path representation during synchronous extraction.
2. **Inline stack counters (`RuleCounts` / `TagCounts`, capacity 16 with heap spill)**: Eliminates four temporary `Vec` heap allocations per parsed record for typical schemas (`TES4`, `LCTN`, and schemas with ≤16 rules/distinct tags).
3. **Zero-allocation `form_references()` iterator**: Uses `std::slice::from_ref` instead of `Box<dyn Iterator>` per field entry.
4. **Exact capacity pre-reservation in `reconstruct_body_from_view` / `reconstruct_body_from_owned`**: Sums exact subrecord `total_span()` lengths once to avoid `Vec` growth reallocations.
5. **Atomic `MaterializeBudget` rollback**: Restores `used_bytes` if mid-record materialization exceeds budget.

### Deferred Optimization Hypotheses (For Integrated Review — Unmeasured)

1. **Callback-driven zero-`Vec` field visitor (`visit_record_fields`)**:
   - *Hypothesis*: Streaming `FieldEntryView<'a>` directly to a closure instead of collecting `Vec<FieldEntryView<'a>>` inside `RecordFactsView` would remove the last per-record heap allocation when Module 09 (`registry`) / Module 12 (`links`) only project specific fields (e.g. `EDID` + FormID refs).
   - *Trade-off*: Required-field checks (`MissingRequiredField`) happen at end of record, so a streaming visitor must either buffer or allow callers to discard staged facts on error.
2. **Pre-indexed `FourCc` dispatch table inside `RecordSchema`**:
   - *Hypothesis*: For future large schemas with 30–80 field rules (e.g., `NPC_`, `WEAP`, `CELL`), replacing linear rule scan (`find_root_rule` / `find_child_rule`) with a sorted slice binary search or tiny open-addressed `u32` tag table could reduce per-subrecord rule lookup cost.
   - *Trade-off*: Unnecessary for 1–8 rule schemas (`TES4`, `LCTN`); benchmark against real `Fallout4.esm` once larger schemas are proven.
3. **Reusable extraction scratch buffer across records in `StreamProcessor`**:
   - *Hypothesis*: Reusing a single `Vec<FieldEntryView>` (via lifetime-safe scratch or index arena) across synchronous `FieldStreamEvent::Record` callbacks in `run_prep_fields` could amortize entry-vector capacity across 1.5M records without retaining slabs.
   - *Trade-off*: Adds lifetime complexity around borrowed slices; evaluate in the §10 cross-module review together with `ck-store` (09).
