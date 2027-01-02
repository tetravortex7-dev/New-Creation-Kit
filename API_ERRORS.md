# External API errors

This reference describes the existing `ck_document::Error` envelope and the edit/save causes that a caller can receive. No MCP error-code transport is implemented yet. Every operation returning Result must be checked. Treat unknown or unsupported semantics as unavailable, not as an empty or successful result.

For `FullCompatibleCk111246`, a links-stage `IncompatibleNative("base fingerprint mismatch")` does not distinguish a different base from an unavailable digest. Check the exact base and immutable source binding; on GNU/Linux verify that the system OpenSSL 3 library and its SHA256 provider are available. Do not substitute a prior digest or retry by relaxing file-coherence checks. An earlier cancellation or file-source refusal remains authoritative.

## Document errors

| Error variant | Cause / detail | Caller action |
|---|---|---|
| NoDocument | No published document is open. | Open valid inputs, then read status. |
| StaleRevision | Revision belongs to another document, generation or edit sequence. | Read current revision; inspect/resolve again before retry. Do not blindly replay edits. |
| StaleCursor | Page cursor belongs to a different generation/revision. | Restart the query without a cursor. |
| CursorFilterMismatch | Cursor was created with different query filters. | Restore the exact query or restart without a cursor. |
| StaleHandle | Form handle is not valid for the current document generation. | Resolve canonical namespace/local ID again. |
| FormNotFound | Form cannot be resolved in the current snapshot. | Check namespace, local ID, and load order. |
| NoSelection | No current selection for a selection-based operation. | Select a form or use the explicit keyed operation. |
| InvalidQuery(String) | Filter, range, limit or query arguments invalid. | Read detail; correct the arguments using the documented bounds. |
| BatchReplayBudgetExceeded { requested_bytes, budget_bytes } | Applied list and scalar replay payloads plus a new changing `BatchCopyListSlots` or `BatchSetScalars` would exceed `BATCH_REPLAY_BUDGET_BYTES` (1 MiB). | Reduce batch size or save/reopen a verified copy before continuing. |
| ResultBudgetExceeded { requested_bytes, budget_bytes } | A page, typed input or returned result exceeds its bound. | Reduce page size for paginated reads. For typed reads, inspect sides separately only for combined result overflow. Report oversized inputs or single results. |
| MalformedRecord(TypedRecordError) | On-demand typed inspection or comparison of a supported `GLOB`/`KYWD`/`GMST`/`DOBJ`/`AVIF`/`FACT`/`RACE`/`CLAS`/`NPC_`/`MISC`/`STAT`/`DOOR`/`ACTI`/`CONT`/`FURN`/`FLOR`/`GRAS`/`MSTT`/`SCOL`/`DEBR`/`TXST`/`ADDN`/`SOUN`/`SNDR` v131, `TREE` v126 or verified legacy `SNDR`/`FACT`/`NPC_`/`MISC`/`STAT`/`DOOR`/`ACTI`/`CONT`/`FURN`/`MSTT`/`SCOL`/`TXST`/`ADDN`/`SOUN` winner or immutable contribution failed source/envelope binding, decompression, subrecord framing, field width/cardinality, `TREE` layout (`UnsupportedTreeLayout`), `SNDR` layout (`UnsupportedSndrLayout`), `SOUN` layout (`UnsupportedSounLayout`), `DEBR` layout (`UnsupportedDebrLayout`), `SCOL` layout (`UnsupportedScolLayout`), `MSTT` layout (`UnsupportedMsttLayout`), `GRAS` layout (`UnsupportedGrasLayout`), `FLOR` layout (`UnsupportedFlorLayout`), `FURN` layout (`UnsupportedFurnLayout`), `CONT` layout (`UnsupportedContLayout`), `ACTI` layout (`UnsupportedActiLayout`), `DOOR` layout (`UnsupportedDoorLayout`), `STAT` layout (`UnsupportedStatLayout`), `MISC` layout (`UnsupportedMiscLayout`), `NPC_` selected-field order/extended/required-field layout, `CLAS` order/extended/required-field/tag layout, legacy `FACT` layout, or subrecord count bounds. | Inspect `record_type`, `internal_version`, `plugin`, `record_seq`, `header_offset`, `kind`, and `detail`; do not fabricate field values or bypass validation. |
| UnsavedChanges | Open, reload or close would discard a dirty draft without permission. | Save a verified copy or obtain explicit discard authorization. |
| InvalidSelection(String) | Invalid input/selection, or malformed CLI arguments. | Read detail; correct the selection, paths, indices or syntax. |
| SourceBudgetExceeded { plugin, size, remaining } | Input snapshot exceeds source capacity. | Reduce selection or choose an explicitly suitable profile/budget. Do not omit required masters. |
| SourceLoad { plugin, detail } | Source could not be canonicalized to an absolute path, opened autonomously, validated for strong `ck-io` physical identity/coherence, or snapshotted within budget. | Check plugin path, permissions, local fixed storage, hard-link/reparse status, and concurrent writers; use a verified separate copy if appropriate. |
| Cancelled { phase, diagnostics } | Open or reload interrupted before publication. | Previous document remains available; report phase, then retry only if needed. |
| OpenFailed { phase, detail, diagnostics } | Candidate failed during a load stage. | Use phase and diagnostics to identify the failing input/stage. No partial candidate is published. |
| Edit(ck_edit::Error) | Draft operation refused. | Use the nested edit reason below. |
| Save(ck_save::Error) | Verified export failed. | Use the nested save reason below; do not assume output was published. |
| ReopenFailedAfterSave { saved, source } | Export succeeded; subsequent reopening failed. | Preserve saved output; report saved location and nested source. Current document remains intact. Do not retry the same output directory blindly. |
| RevisionExhausted | Document revision counter cannot advance. | Stop mutations; preserve the draft and use a safe export/reopen workflow if possible. |
| Unsupported(UnsupportedFeature) | Operation has no supported implementation. | Do not simulate success. Report unsupported feature and available alternatives. |

UnsupportedFeature variants: SaveInPlace, VersionControl, CompactFormIds, ConvertToLightMaster, NativePreferences.

## Comparing loaded form versions

- `NoDocument` / `StaleRevision`: open the intended inputs; obtain the current revision from that same document. A dirty draft still changes revision even though the comparison excludes its edits.
- `FormNotFound` / `InvalidSelection`: resolve the exact namespace/local ID; check CLI key/arity, the form's contribution count, and that both version handles belong to this form. An index is local to the form, not global. With no pending CLI comparison, start with `compare-versions` rather than `compare-versions-next`.
- `StaleHandle`: reacquire the selection and both handles in the current snapshot, or use stable key plus fresh form-local indices. If it persists, report inconsistent registry or projected slot evidence; don't present zero rows as absence.
- `InvalidQuery`: correct malformed decimal indices, options or limits (rows 1–256, fields per side 1–8192).
- `StaleCursor` / `CursorFilterMismatch`: restart without a cursor after a document, generation or edit-sequence change; use the original ordered pair to continue rather than swapping/replacing sides.
- `ResultBudgetExceeded`: reduce the row limit for a page-budget refusal. A first EDID exceeding 65,536 raw bytes cannot be compared by this API even with one row; report the limitation. Unsupported coverage and unknown bindings are normal read results, not errors.

## Outgoing references

No read changes document state. Errors do not consume the CLI's previous outgoing cursor.

| Result | Cause and recovery |
|---|---|
| NoDocument / StaleRevision | Open the intended plugins and use the current revision from this document. A revision from another document is not interchangeable. |
| NoSelection / InvalidSelection | Select a source or pass its key. Correct a malformed key/hex or a local ID outside 1..0xFFFFFF. For CLI `outgoing-next` with no live cursor, start with `outgoing`. |
| FormNotFound / StaleHandle | Missing physical source, local ID outside the loaded namespace's class width, or invalid/foreign handle or old selection. Re-resolve the correct stable key. Builtin-only target IDs cannot be queried as physical sources. If a fresh valid source still returns StaleHandle, report inconsistent snapshot data rather than treating it as a zero count. |
| InvalidQuery | Correct page/field bounds, namespace bytes/length, FourCC, CLI origin, option or number. See the outgoing query limits in API.md. |
| StaleCursor | Cursor owner, generation or edit sequence differs. Start with no cursor on the current revision. A changing edit, undo/redo or reopen invalidates it. |
| CursorFilterMismatch | The resolved source or a normalized target filter changed. Restore those values to continue or restart with no cursor. Page/scan sizes alone do not cause mismatch. |
| ResultBudgetExceeded | Shrink page size or narrow filters; if a single matching row cannot fit, report the limitation. Do not request an unbounded scan. |

`Unavailable` and an empty `Incomplete` page are successful coverage/progress results, not errors and not negative evidence. Only `CompleteProjectedLnam` ends a supported scan, and only for the documented root LNAM projection.

## Typed read-only record inspection (GLOB/KYWD/GMST/DOBJ/AVIF/FACT/RACE/CLAS/NPC_/MISC/STAT/DOOR/ACTI/CONT/FURN/FLOR/GRAS/MSTT/SCOL/DEBR/TXST/ADDN/SOUN/SNDR v131, TREE v126 and observed legacy FACT/NPC_/MISC/STAT/DOOR/ACTI/CONT/FURN/MSTT/SCOL/TXST/ADDN/SOUN/SNDR)

Typed inspection is strictly read-only and never mutates document state, revision, selection, cursors, or history on success or failure.

| Error / outcome | Cause and recovery |
|---|---|
| `NoDocument` / `StaleRevision` | Open the intended plugins and pass the current revision from this same document. |
| `NoSelection` / `InvalidSelection` | Select a form first or pass an explicit `<namespace>:<local_hex>` key with a valid local ID in `0x000001..=0xFFFFFF`. For CLI `inspect-typed`, supply zero or one form key after an optional `<gen>:<seq>`. |
| `FormNotFound` / `StaleHandle` | Form does not exist in the current snapshot, local ID exceeds a light master's 12-bit range, or handle belongs to another generation/document, or selection belongs to a stale edit sequence. Same-generation handles remain valid with the current revision. Re-resolve the canonical key on the current revision. |
| `ResultBudgetExceeded { requested_bytes, budget_bytes }` | Winner uncompressed/decompressed body or compressed stream (excluding its four-byte size prefix) exceeded `MAX_TYPED_BODY_BYTES` (1 MiB) for non-RACE records (including `CLAS`, `NPC_`, `MISC`, `STAT`, `DOOR`, `ACTI`, and uncompressed `CONT`, `FURN`, `FLOR`, `GRAS`, `MSTT`, `SCOL`, `DEBR`, `TXST`, `ADDN`, `SOUN`, and `TREE`) or `MAX_TYPED_RACE_BODY_BYTES` (2 MiB = 2,097,152 bytes) for `RACE`, typed `EDID` exceeded `MAX_TYPED_EDID_BYTES` (65,536 bytes), or total inspector result exceeded `MAX_RESULT_ALLOCATION_BYTES` (1 MiB). Report the oversized record; do not request unbounded allocation. |
| `MalformedRecord(TypedRecordError)` — `SourceBindingMismatch` | Pinned immutable source for the winner plugin is missing or its header/envelope no longer matches the indexed version metadata. Treat as snapshot/source inconsistency and reopen cleanly. |
| `MalformedRecord(TypedRecordError)` — `DecodeFailed { offset }` | Compressed winner payload has truncated/mismatched prefix, corrupt zlib stream, checksum mismatch, or trailing bytes. Report the failing plugin, record sequence, and offset. |
| `MalformedRecord(TypedRecordError)` — `MalformedSubrecordFraming { offset }` | Winner body contains a truncated subrecord header/payload or invalid/dangling/nested `XXXX` marker. Report the malformed framing; do not accept partial trailing bytes. |
| `MalformedRecord(TypedRecordError)` — `DuplicateField { tag, subrecord_index, offset }` | Single-valued verified field (`EDID`, `FLTV`, `CNAM`, `TNAM`, AVIF `NAM0`/`AVFL`/`NAM1`, FACT `DATA`/`CRGR`/`VEND`/`VENC`, RACE `DATA`/`BOD2`/`PNAM`/`UNAM`, CLAS `FULL`/`DESC`/`PRPS`/`DATA`, MISC `OBND`/`DATA`, STAT `OBND`/`MODL`/`DNAM`, SCOL `OBND`/`MODL`, GRAS and MSTT `OBND`/`MODL`/`DATA`, FLOR `OBND`/`MODL`/`PNAM`/`FNAM`/`PFIG`/`SNAM`, FURN `OBND`/`MODL`/`PNAM`/`FNAM`/`MNAM`/`WBDT`, CONT `OBND`/`MODL`/`DATA` and v131 CONT `SNAM`/`QNAM`, DOOR `OBND`/`MODL`/`SNAM`/`ANAM`/`FNAM`, ACTI `OBND`/`MODL`/`PNAM`/`SNAM`/`VNAM`/`FNAM`, NPC_ `OBND`/`ACBS`/`AIDT`/`DATA`/`DNAM`, SNDR `CNAM`/`GNAM`/`ONAM`/`LNAM`, DOBJ `DNAM`, or GMST `DATA`) appeared more than once in the winner body. Report the duplicate subrecord index and offset; do not silently pick first or last. |
| `MalformedRecord(TypedRecordError)` — `WrongFieldWidth { tag, subrecord_index, expected, actual, offset }` | Verified fixed-width field did not match its proven byte width: 33 bytes for SCOL v126 `MODL`; 33 or 40 bytes for DEBR `DATA` (`expected=33` reports the minimum verified width) and paired 68 bytes (after 40-byte `DATA`) or 80 bytes (after 33-byte `DATA`) for DEBR `MODT`; 1 byte for MSTT `DATA`, DOOR `FNAM` and FURN `WBDT` (observed versions in `FURN_WBDT1_LEGACY_INTERNAL_VERSIONS` and v131); 32 bytes for GRAS `DATA`, 2 bytes for FLOR `FNAM`, ACTI `FNAM`, FURN `FNAM`, and FURN v74 `WBDT`; 5 bytes for CONT `DATA`; 4 bytes for SNDR `CNAM`/`GNAM`/`ONAM`/`LNAM`, FLOR `PNAM`/`PFIG`/`SNAM`, FURN `PNAM`/`MNAM`, v131 CONT `SNAM`/`QNAM`, DOOR `SNAM`/`ANAM`, ACTI `PNAM`/`SNAM`/`VNAM`, `FLTV` in `GLOB`, `CNAM`/`TNAM` in `KYWD`, numeric `DATA` in `GMST`, `NAM0`/`AVFL`/`NAM1` in `AVIF`, `DATA`/`CRGR`/`VEND`/`VENC` in `FACT`, `BOD2`/`PNAM`/`UNAM` in `RACE`, and `FULL`/`DESC` in `CLAS`; 8-byte entry alignment for `DNAM` in `DOBJ`; 8 bytes for `DATA` in `CLAS` and `MISC`, `DNAM` in `NPC_`, and `DNAM` in legacy `STAT` versions `25, 34, 35, 41, 57, 59, 60, 63, 71, 76, 84, 87, 90, 98, 99, 100, 105, 106`; 0 bytes for `DATA` marker in `NPC_`; 12 bytes for `OBND` in `MISC`, `NPC_`, `STAT`, `DOOR`, `ACTI`, `CONT`, `FURN`, `FLOR`, `GRAS`, `MSTT` and `SCOL`; 16 bytes for `DNAM` in `STAT` v131 and legacy `STAT` versions `108, 109, 111, 118, 119, 120, 122, 124, 125, 126, 127, 128, 129, 130`; 20 bytes for `ACBS` and 24 bytes for `AIDT` in `NPC_`; 56 or 64 bytes for `PRPS` in `CLAS` (`expected=56` reports the minimum verified width); or 200 bytes for `DATA` in `RACE`. Report the observed width mismatch; do not pad or truncate. |
| `MalformedRecord(TypedRecordError)` — `UnsupportedNpcLayout { tag, subrecord_index, offset, reason }` | `NPC_` v127/v129/v130/v131 body violated its verified selected-field framing contract: `reason="extended_size_not_supported"` (`XXXX` extended size on any of `EDID`/`OBND`/`ACBS`/`AIDT`/`DATA`/`DNAM`), `reason="missing_required_field"` (missing any of the six selected fields), or `reason="unexpected_subrecord_order"` (`EDID` not at subrecord index 0 or selected fields not in strict relative order `EDID < OBND < ACBS < AIDT < DATA < DNAM`). Report the offending/missing `tag`, `subrecord_index`, `offset`, and `reason`; skip the failing contribution without synthesizing fields or accepting unverified selected-field layouts. |
| `MalformedRecord(TypedRecordError)` — `UnsupportedClasLayout { tag, subrecord_index, offset, reason }` | `CLAS` v131 body violated its verified strict framing contract: `reason="extended_size_not_supported"` (`XXXX` extended size on any subrecord), `reason="unexpected_subrecord_tag"` (unverified/unknown subrecord tag), `reason="missing_required_field"` (missing `EDID`, `DESC`, `PRPS`, or `DATA`), or `reason="unexpected_subrecord_order"` (known fields not in exact `EDID, [FULL], DESC, PRPS, DATA` order). Report the offending/missing `tag`, `subrecord_index`, `offset`, and `reason`; skip the failing contribution without synthesizing fields or accepting unverified order/tags. |
| `MalformedRecord(TypedRecordError)` — `SubrecordCountLimitExceeded { limit }` | Bytes remain after `MAX_TYPED_SUBRECORDS` (8,192) complete subrecords (or `MAX_TYPED_RACE_SUBRECORDS`, 65,536, for `RACE`); the unread suffix may be malformed. Report the bounded scan limit rather than scanning unboundedly. |

<a id="flor-v131"></a>
**FLOR v131**. Existing inactive/blocked winner and blocked/ignored/deleted physical availability checks take precedence, including tombstone status. Other versions yield `Unavailable(UnsupportedInternalVersion)` before decoding with `supported_versions=&[131]` and CLI `supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131`. Select an eligible v131 side or leave the record opaque. A comparison with an unavailable side cannot establish equality.

For eligible v131 winners and physical sides, `MalformedRecord(TypedRecordError)` includes `UnsupportedFlorLayout { tag, subrecord_index, offset, reason }` for the following failures.

- `compressed_flor_not_supported` rejects compression before decompression. `unobserved_flor_flags` rejects other nonzero flags. Both report `FLOR` without a subrecord index or offset.
- `extended_size_not_supported`, `unexpected_subrecord_order`, `invalid_edid_termination` and `invalid_modl_termination` identify the selected field index and header offset. EDID must be first. Each string requires exactly one final NUL and no interior NUL.
- `missing_required_field` identifies the first missing tag in EDID, OBND, MODL, PNAM, FNAM, PFIG, SNAM order without an index or offset.

`DuplicateField` reports the repeated header. `WrongFieldWidth` reports the data offset and expected and actual sizes. Preserve the plugin, record and field location when reporting errors. Skip a malformed record or inspect the other side separately. Do not infer links, repair bytes, change flags or issue edits. Body and result limit failures use `ResultBudgetExceeded`. The scan cap remains 8,192 subrecords even when opaque summaries truncate at 256.

<a id="scol-v131"></a>

**SCOL v71, v126 and v131**. Inactive or blocked winners and blocked, ignored or deleted contributions retain the normal unavailable outcomes, including tombstone status. Other physical versions return `UnsupportedInternalVersion` with `supported_versions=[71,126,131]`, baseline `supported_version=131` and `scol_internal_version_not_observed` before payload decoding. Select an eligible side or use opaque inspection.

For eligible SCOL, `MalformedRecord(TypedRecordError)` retains source and physical provenance. `UnsupportedScolLayout { tag, subrecord_index, offset, reason }` reports the offending header when present.

- v71 and v126 require zero flags. `legacy_pairs_not_supported` rejects either ONAM or DATA. `unexpected_modl` rejects any MODL on v71. On v126 a missing MODL yields `missing_required_field` and a correctly terminated MODL of any width other than 33 yields `WrongFieldWidth`. Leave absent fields absent.
- `compressed_scol_not_supported` and `unobserved_scol_flags` reject the record before decoding. See [exact flag values](reverse.md#scol-v131).
- `missing_required_field`, `unexpected_subrecord_order`, `invalid_edid_termination`, `invalid_modl_termination` and `extended_size_not_supported` reject missing or misordered singletons, invalid terminal NULs or any XXXX. Duplicate singletons produce `DuplicateField`. `WrongFieldWidth` reports OBND other than 12 bytes or ONAM other than 4 at the data offset.
- `expected_onam` indicates stray DATA. `expected_data` identifies an interrupted pair or its trailing ONAM. `invalid_data_length` requires nonempty DATA divisible by 28. Truncation retains the existing framing/decode errors.

Check the source and inspect opaque metadata on failure. Never repair or interpret unknown bytes. Checked size overflow returns `ResultBudgetExceeded` with `requested_bytes=usize::MAX` even at the maximum custom limit. `ResultBudgetExceeded` includes SCOL pair storage, raw DATA capacities and the boxed comparison in the existing shared limit. Try a single physical inspection if comparison exceeds the limit. No partial pairs or truncated selected values are returned.

<a id="sndr-v131"></a>

### SNDR v131 and observed legacy

Availability precedes decoding. Inactive/blocked winners and deleted/ignored physical versions (including tombstones) retain their existing unavailable reasons. Any version outside the [70 measured legacy versions](reverse.md#sndr-legacy) and v131 returns `Unavailable(UnsupportedInternalVersion)` before decoding with baseline `supported_version=131`, the sorted 71-entry `supported_versions` list and reason `sndr_internal_version_not_observed`. An unavailable side yields `SideUnavailable` in comparison; comparing `SNDR` with another supported record type yields `IncompatibleRecordTypes`.

For eligible SNDR versions, `MalformedRecord(TypedRecordError)` preserves source and physical provenance:
- `UnsupportedSndrLayout { tag, subrecord_index, offset, reason }` reports `compressed_sndr_not_supported` before decompression or `unobserved_sndr_flags` for any other nonzero flags (tag `SNDR`, no index or offset), `extended_size_not_supported` when a selected field (`EDID`, `CNAM`, `GNAM`, `ONAM`, `LNAM`) uses `XXXX` (at the field header after `XXXX`), `invalid_edid_termination` when `EDID` lacks a sole terminal NUL or contains an interior NUL (at the `EDID` header), and `missing_required_field` when a required `EDID` or `CNAM` is absent (no index or offset; the attested v130 CNAM-only tuple requires no EDID). A legacy order/combination outside the matrix returns `unobserved_legacy_selected_layout` (tag `SNDR`, no index/offset). Inspect as opaque instead; never reorder or fill fields to force a match.
- `DuplicateField` identifies a repeated `EDID`, `CNAM`, `GNAM`, `ONAM`, or `LNAM` at the duplicate header. `WrongFieldWidth` locates the payload start when `CNAM`, `GNAM`, `ONAM`, or `LNAM` is not exactly 4 bytes.
- Broken/truncated subrecord framing retains `MalformedSubrecordFraming`; exceeding 8,192 subrecords returns `SubrecordCountLimitExceeded`. Absent optional `GNAM`/`ONAM`/`LNAM`, unselected subrecords (`ANAM`, `DNAM`, mixed-width `BNAM`, `CTDA`, opaque `XXXX` subrecords), and opaque summary truncation past 256 (`opaque_fields_truncated=true`) are valid read results.
- Checked size overflow returns `ResultBudgetExceeded` with `requested_bytes=usize::MAX`; body (> 1 MiB), `EDID` (> 65,536 bytes), or total result allocation (> 1 MiB, charging `SndrV131Fields` boxed array, selected byte capacities, opaque summary capacities, and boxed `SndrVersionDiff` for a supported pair) returns `ResultBudgetExceeded`. Inspect sides separately only for combined result overflow; otherwise skip the malformed or oversized contribution without guessing fields, decoding audio, or issuing edits.

<a id="soun-v131"></a>

### SOUN v131 and observed legacy

Availability precedes decoding. Inactive/blocked winners and deleted/ignored physical versions retain their existing unavailable reasons. Versions outside `[57, 59, 63, 64, 76, 83, 84, 90, 95, 97, 98, 105, 106, 109, 111, 112, 113, 116, 118, 119, 120, 126, 127, 128, 129, 130, 131]` return `Unavailable(UnsupportedInternalVersion)` before decode with the full 27-version `supported_versions` list, baseline `supported_version=131`, and reason `soun_internal_version_not_observed` (never a guessed layout). An unavailable side yields `SideUnavailable` in comparison.

For eligible records, `UnsupportedSounLayout` identifies compressed (`compressed_soun_not_supported`) or other nonzero flags (`unobserved_soun_flags`) without a field offset, extended framing (`extended_size_not_supported` at the field header after `XXXX`), an unexpected order, extra/unknown tag, or `REPT` on any of the 17 bare-only legacy versions (`unexpected_subrecord_order`), a missing required field (`missing_required_field` without offset, including missing `REPT` on v113 bare records), or invalid `EDID` termination (`invalid_edid_termination`). `WrongFieldWidth` reports the expected/actual byte length and the data offset (`OBND` 12, `SDSC` 4, `REPT` 8 on v112 only, `REPT` 9 on v113/116/118/126/127/128/129/130/131); `DuplicateField` identifies the second header, and malformed/truncated framing remains a framing error. Document errors retain source provenance; missing fields have no source offset. Use the raw inspection path for unsupported records rather than reinterpreting their bytes. For budget refusals, narrow the request or use a sufficient allowed byte budget; unchanged GMST/STAT limits are not bypassed.

<a id="addn-v131"></a>

**ADDN v131 and observed legacy**. Inactive/blocked winners and deleted/ignored or unavailable physical sides keep their existing availability precedence. Unobserved versions report `UnsupportedInternalVersion` with `addn_internal_version_not_observed` and the full supported list (72, 96, 99, 109, 111, 112, 116, 118, 119, 120, 122, 124, 126–131); an unavailable side blocks a typed comparison. Retain raw bytes or choose an eligible contribution.

For eligible records, `MalformedRecord` preserves source provenance. `UnsupportedAddnLayout` reports `compressed_addn_not_supported` before decompression or `unobserved_addn_flags` for other nonzero flags. A truncated but otherwise valid field sequence reports `missing_required_field` with one expected continuation and no position. For a framed field: `extended_size_not_supported` points at its header after XXXX; `DuplicateField` identifies a repeated singleton; `unexpected_subrecord_order` rejects extras, unknown tags and combinations outside the [observed layouts](reverse.md#addn-v131). `WrongFieldWidth` reports the data offset and expected/actual widths for fixed-size fields. `unobserved_modt_width` identifies a MODT header outside the seven v131 widths or outside all MODT widths observed for that legacy version. `unobserved_version_layout_width` identifies an otherwise well-framed legacy record whose prefix has no observed continuation, or whose full layout or layout-specific width is absent from the [observed matrix](reverse.md#addn-legacy); there is no single offending offset. Keep it opaque rather than replacing its fields. `invalid_edid_termination` and `invalid_modl_termination` identify the field header when the sole final NUL is missing or an interior NUL appears. Check the file at the reported offset rather than inferring a repair. Malformed framing, subrecord count, body, EDID and result limits retain existing diagnostics. On a result-budget error inspect one side or leave the record opaque. No partial result or mutation.

<a id="txst-v131"></a>

**TXST v131 and observed legacy**. After normal winner and physical availability checks, versions outside `[60,64,98,105,109,111,112,117,118,119,122,124,126,127,128,129,130,131]` return `Unavailable(UnsupportedInternalVersion)` before decode, with the full supported list, baseline `supported_version=131` and `txst_internal_version_not_observed`. Select an eligible version or retain the raw record. An unavailable side prevents comparison.

For eligible winners and either comparison side, `MalformedRecord` preserves plugin and physical provenance. `UnsupportedTxstLayout` reports `compressed_txst_not_supported` before decompression or `unobserved_txst_flags` for other nonzero flags with no field position. An incomplete prefix reports `missing_required_field` without a position: EDID, OBND or DNAM on v131; one valid next tag for that specific prefix and version on legacy. At a framed field the following checks apply in order.

1. `extended_size_not_supported` points at the actual field header after XXXX. A repeat returns `DuplicateField` at its header.
2. `unexpected_subrecord_order` identifies the first header outside every accepted prefix for that [version](reverse.md#txst-legacy), including TX06 and surplus fields.
3. `WrongFieldWidth` gives the data offset and expected/actual sizes for OBND12, DODT36 or DNAM2. `invalid_edid_termination`, `invalid_mnam_termination` and `invalid_tx_termination` identify the header of a string missing its sole final NUL or containing an interior NUL.

Use the index and absolute offset to inspect source framing. Retain unsupported data unchanged and do not reorder tags. Existing malformed framing, count and budget diagnostics apply. For `ResultBudgetExceeded`, inspect a single side within the limits or skip typed decoding. No partial comparison or mutation.

<a id="tree-v126"></a>

**TREE v126**. Inactive or blocked winners and blocked, ignored or deleted physical versions retain their original availability outcomes. Otherwise any version except 126, including 131, returns `Unavailable(UnsupportedInternalVersion)` before decode with `supported_version=126`, `supported_versions=&[126]` and `tree_internal_version_not_observed`. An unavailable side prevents a known-field diff.

For eligible winners and either physical side, `MalformedRecord` retains plugin, sequence and header provenance. `UnsupportedTreeLayout` reports `compressed_tree_not_supported` before decompression or `unobserved_tree_flags` for other nonzero flags, without a field index or offset. A missing suffix reports `missing_required_field` for the first missing tag. Field errors include the offending tag, index and header offset for `unexpected_subrecord_order` (including extras), `extended_size_not_supported`, `invalid_edid_termination`, `invalid_modl_termination` and `DuplicateField`. `WrongFieldWidth` reports the data offset and expected versus actual bytes for OBND12, MODT16, PFPC4 or CNAM48. Broken framing retains `MalformedSubrecordFraming`. Verify the source or inspect another contribution independently. Never infer a layout from widths or repair the source. For `ResultBudgetExceeded`, use a single side or skip the record. Body, EDID, subrecord and shared result limits remain unchanged.

<a id="debr-v131"></a>

**DEBR v131**. Existing inactive or blocked winners and blocked, ignored or deleted physical availability checks take precedence, including tombstone status. Any other internal version returns `Unavailable(UnsupportedInternalVersion)` before decoding with `supported_versions=&[131]` and CLI `supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131`. Select an eligible v131 side or leave the record opaque. A comparison with an unavailable side yields `SideUnavailable` and cannot establish equality; comparing `DEBR` with another supported record type yields `IncompatibleRecordTypes`.

For eligible DEBR v131 winners and physical sides, `MalformedRecord(TypedRecordError)` retains source and physical provenance. `UnsupportedDebrLayout { tag, subrecord_index, offset, reason }` reports the offending header when present.

- `compressed_debr_not_supported` rejects compression before decompression and `unobserved_debr_flags` rejects any other nonzero flags, both with tag `DEBR` and no subrecord index or offset. See [physical evidence](reverse.md#debr-v131).
- `extended_size_not_supported` rejects any `XXXX` subrecord in the record.
- `unexpected_subrecord_order` rejects `EDID` after subrecord index 0 or `DATA` before `EDID`. `invalid_edid_termination` rejects an `EDID` missing a single terminal NUL or containing an interior NUL. Duplicate `EDID` returns `DuplicateField` at the duplicate header.
- `expected_modt` identifies an interrupted `DATA`/`MODT` pair (any subrecord other than `MODT` immediately following `DATA`, located at the offending subrecord header) or a trailing `DATA` at end of record (located at the trailing `DATA` header). `expected_data` identifies a stray `MODT` without a preceding `DATA`.
- `missing_required_field` identifies absent `EDID` or absent `DATA` (zero pairs) without an index or offset.
- `WrongFieldWidth` locates the payload start when `DATA` is neither 33 nor 40 bytes (`expected=33` reports the minimum verified width) or when `MODT` does not match the exact paired width (`expected=68` after 40-byte `DATA`, `expected=80` after 33-byte `DATA`), rejecting mismatched width pairs `(40, 80)` and `(33, 68)` and any unobserved width without padding or truncation.

Check the source and inspect opaque metadata on failure; skip a malformed contribution or inspect the other side separately without guessing semantics, repairing bytes, or authorizing edits. Checked size overflow returns `ResultBudgetExceeded` with `requested_bytes=usize::MAX` even at the maximum custom limit. `ResultBudgetExceeded` includes `DebrV131Fields` boxed storage, `EDID`, pair storage, raw `DATA`/`MODT` capacities, opaque summary capacities, and the boxed `DebrVersionDiff` within the shared 1 MiB result budget; inspect sides separately only for combined result overflow. No partial pairs or truncated selected values are returned. The scan cap remains 8,192 subrecords even when opaque summaries truncate at 256.

<a id="mstt-v131"></a><a id="mstt-legacy"></a>
**MSTT v131 and observed legacy**. Existing inactive/blocked winner and blocked/ignored/deleted physical availability checks take precedence, including tombstone status. Versions outside `MSTT_SUPPORTED_INTERNAL_VERSIONS = [99, 109, 119, 120, 122, 126, 127, 128, 129, 130, 131]` yield `Unavailable(UnsupportedInternalVersion)` before decoding with `supported_versions=&MSTT_SUPPORTED_INTERNAL_VERSIONS` and CLI `supported_versions=99,109,119,120,122,126,127,128,129,130,131 reason=mstt_internal_version_not_observed`. Select an eligible supported side or leave the record opaque. A comparison with an unavailable side cannot establish equality (`SideUnavailable`); comparing `MSTT` with another supported record type returns `Unavailable(IncompatibleRecordTypes)`.

For eligible supported MSTT winners and physical sides (v131 and the 10 listed legacy versions), `MalformedRecord(TypedRecordError)` includes `UnsupportedMsttLayout { tag, subrecord_index, offset, reason }` for the following failures.

- `compressed_mstt_not_supported` rejects compression before decompression. `unobserved_mstt_flags` rejects any combination outside the exact observed flag set for that physical version (v131's 16 observed values in [v131 evidence](reverse.md#mstt-v131) unchanged; per-version legacy flag sets in [legacy evidence](reverse.md#mstt-legacy)). Both report `MSTT` without a subrecord index or offset.
- `extended_size_not_supported`, `unexpected_subrecord_order`, `invalid_edid_termination` and `invalid_modl_termination` identify the selected field index and header offset. EDID must be first. Each string requires exactly one final NUL and no interior NUL.
- `missing_required_field` identifies the first missing tag in EDID, OBND, MODL, DATA order without an index or offset.

`DuplicateField` reports the repeated header. `WrongFieldWidth` reports the data offset and expected and actual sizes (12 bytes for OBND and 1 for DATA). Preserve the plugin, record and field location when reporting errors. Skip a malformed record or inspect the other side separately. Do not infer links, repair bytes, change flags or issue edits. Body and result limit failures use `ResultBudgetExceeded` (charging `MsttFields` boxed storage, retained EDID/MODL and opaque capacities, and the boxed `MsttVersionDiff` for a successful pair). The scan cap remains 8,192 subrecords even when opaque summaries truncate at 256.

<a id="gras-v131"></a>
**GRAS v131**. Existing inactive/blocked winner and blocked/ignored/deleted physical availability checks take precedence, including tombstone status. Other versions yield `Unavailable(UnsupportedInternalVersion)` before decoding with `supported_versions=&[131]` and CLI `supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131`. Select an eligible v131 side or leave the record opaque. A comparison with an unavailable side cannot establish equality.

For eligible v131 winners and physical sides, `MalformedRecord(TypedRecordError)` includes `UnsupportedGrasLayout { tag, subrecord_index, offset, reason }` for the following failures.

- `compressed_gras_not_supported` rejects compression before decompression. `unobserved_gras_flags` rejects other nonzero flags. Both report `GRAS` without a subrecord index or offset.
- `extended_size_not_supported`, `unexpected_subrecord_order`, `invalid_edid_termination` and `invalid_modl_termination` identify the selected field index and header offset. EDID must be first. Each string requires exactly one final NUL and no interior NUL.
- `missing_required_field` identifies the first missing tag in EDID, OBND, MODL, DATA order without an index or offset.

`DuplicateField` reports the repeated header. `WrongFieldWidth` reports the data offset and expected and actual sizes (12 bytes for OBND and 32 for DATA). Preserve the plugin, record and field location when reporting errors. Skip a malformed record or inspect the other side separately. Do not infer links, repair bytes, change flags or issue edits. Body and result limit failures use `ResultBudgetExceeded`. The scan cap remains 8,192 subrecords even when opaque summaries truncate at 256.

For an eligible FURN winner or physical side, any version outside `FURN_SUPPORTED_INTERNAL_VERSIONS` (`[74, 99, 101, 103, 105, 106, 109, 111, 112, 116, 118, 119, 120, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131]`) yields `Unavailable(UnsupportedInternalVersion)` before decoding. CLI prints `supported_versions=74,99,101,103,105,106,109,111,112,116,118,119,120,122,123,124,125,126,127,128,129,130,131 reason=furn_internal_version_not_observed`. Existing active/inactive/blocked/deleted/ignored/tombstone availability rules are preserved without promoting tombstones. An unavailable side makes the comparison unavailable (`SideUnavailable`); comparing `FURN` with another supported record type returns `Unavailable(IncompatibleRecordTypes)`. Inspect each side's provenance.

For supported FURN versions (`74, 99, 101, 103, 105, 106, 109, 111, 112, 116, 118, 119, 120, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131`), `MalformedRecord(TypedRecordError)` carries `UnsupportedFurnLayout { tag, subrecord_index, offset, reason }` in these cases.

- `compressed_furn_not_supported` rejects a compressed supported FURN record before decompression, with tag `FURN` and no index or offset (detail `FURN v<ver> compressed record not supported`). Non-compressed header flags (zero or nonzero) are preserved and are not errors.
- `missing_required_field` identifies absent `EDID`, `OBND`, `MODL`, `PNAM`, `FNAM`, `MNAM`, or `WBDT` without index or offset.
- `extended_size_not_supported` (selected `XXXX`), `unexpected_subrecord_order` (`EDID` not at index 0 or selected relative order `EDID < OBND < MODL < PNAM < FNAM < MNAM < WBDT` violated), `invalid_edid_termination` and `invalid_modl_termination` (missing final NUL or interior NUL) identify the selected tag, subrecord index and absolute header offset.

`DuplicateField` locates the repeated selected header. `WrongFieldWidth` locates the payload for `OBND` (12), `PNAM` (4), `FNAM` (2), `MNAM` (4), or `WBDT` (2 on v74, 1 on all other observed legacy versions and v131). Report the physical plugin, record header and offending field; skip malformed input without guessing missing bytes, padding cross-width `WBDT`, or interpreting opaque `SNAM`/furniture flags/markers. The scan fails if bytes remain after 8,192 subrecords, even after the 256 opaque summaries fill; summary truncation alone is valid. For FURN, `ResultBudgetExceeded` reflects an oversized body (over 1 MiB), oversized EDID (over 65,536 bytes), or oversized result (including boxed `FurnV131Fields` or `FurnLegacyFields` storage, retained EDID/MODL and opaque capacities, and the boxed `FurnVersionDiff` for a successful pair); inspect sides separately only for combined result overflow.

For an eligible CONT winner or physical side, any version outside `CONT_SUPPORTED_INTERNAL_VERSIONS` (`[121, 127, 128, 129, 130, 131]`) yields `Unavailable(UnsupportedInternalVersion)` before decoding. CLI prints `supported_versions=121,127,128,129,130,131 reason=cont_internal_version_not_observed`. An unsupported version makes the comparison unavailable (`SideUnavailable`); comparing `CONT` with another supported record type returns `Unavailable(IncompatibleRecordTypes)`. Inspect each side's provenance.

For supported CONT versions (`121, 127, 128, 129, 130, 131`), `MalformedRecord(TypedRecordError)` carries `UnsupportedContLayout { tag, subrecord_index, offset, reason }` in these cases.

- `compressed_cont_not_supported` rejects a compressed record before decompression, with tag CONT and no index or offset (detail `CONT v<ver> compressed record not supported`).
- `legacy_snam_qnam_not_supported` rejects any `SNAM` or `QNAM` subrecord on a legacy CONT version (`121, 127, 128, 129, 130`), identifying the offending tag, subrecord index and absolute header offset.
- `missing_required_field` identifies absent EDID, OBND, MODL or DATA without index or offset. On v131, `unpaired_snam_qnam` reports the present member's tag and index without an offset.
- `extended_size_not_supported` (selected XXXX), `unexpected_subrecord_order` (EDID not first or selected order violated), `invalid_edid_termination` and `invalid_modl_termination` (missing final or interior NUL) identify the selected tag, index and absolute header offset.

`DuplicateField` locates the repeated selected header. `WrongFieldWidth` locates the payload for OBND (12), DATA (5), or v131 SNAM/QNAM (4 each). Report the physical plugin, record header and offending field. Skip malformed input without guessing missing bytes or retrying another schema. The scan fails if bytes remain after 8,192 subrecords, even after the 256 opaque summaries fill. Summary truncation alone is valid.

For CONT, `ResultBudgetExceeded` can reflect an oversized body (over 1 MiB) or result (including boxed `ContFields` storage, retained EDID/MODL and opaque capacities, and the boxed `ContVersionDiff` for a successful pair). Inspect sides separately only if the combined result exceeds the budget. For oversized input or an oversized individual result, report the limit and use metadata or skip that contribution.

For an eligible ACTI winner or physical side, any header outside `ACTI_SUPPORTED_INTERNAL_VERSIONS` yields `Unavailable(UnsupportedInternalVersion)` before decoding: CLI `supported_versions=54,55,63,76,77,78,81,86,99,100,105,106,109,110,111,112,116,118,119,120,122,124,126,127,128,129,130,131 reason=acti_internal_version_not_observed`. Inspect provenance or select a supported side. An unavailable side prevents a known-field comparison (`SideUnavailable`); two different supported record types do not compare.

For a supported ACTI version, `MalformedRecord(TypedRecordError)` includes the physical record identity. `UnsupportedActiLayout { tag, subrecord_index, offset, reason }` reports `missing_required_field` for absent OBND, PNAM or FNAM, or absent legacy EDID (no location), or locates the header for `unexpected_subrecord_order`, `extended_size_not_supported` on a selected tag, `invalid_edid_termination`, `invalid_modl_termination`, `legacy_snam_vnam_without_modl` (a legacy SNAM or VNAM without prior MODL), or `unobserved_snam_vnam_combination`. An unobserved combination marks an unverified layout, not a semantic prohibition in Fallout. `DuplicateField` locates the repeated selected header. `WrongFieldWidth` locates the payload and reports expected vs actual: OBND=12, PNAM/SNAM/VNAM=4, FNAM=2. Do not pad, assume absent values, or bypass validation: inspect the physical bytes or skip the contribution. Opaque unknown tags alone are not errors. Body/stream, EDID, subrecord and result limits and recovery are the same as other non-RACE inspections; compare sides separately if only the combined result exceeds the budget.

For eligible DOOR winners or physical contributions, an unlisted version is unavailable **before decoding**. Read its provenance, `reason=door_internal_version_not_observed`, `supported_versions=115,126,131`. Choose a listed contribution or inspect metadata only. An unavailable side gives `SideUnavailable`; other supported types cannot be compared as DOOR.

For a listed DOOR version, `MalformedRecord(TypedRecordError)` identifies the physical plugin, record sequence, internal version and header offset. `UnsupportedDoorLayout { tag, subrecord_index, offset, reason }` reports `missing_required_field` (EDID, OBND or FNAM; no index/offset), `unexpected_subrecord_order` (EDID must be first; selected tags strictly ordered), `extended_size_not_supported` (selected XXXX), or `invalid_edid_termination` / `invalid_modl_termination` (no final NUL or an interior NUL). Present fields point to the subrecord header. `DuplicateField` locates the repeated header; `WrongFieldWidth` locates data with OBND ≠ 12, SNAM/ANAM ≠ 4 or FNAM ≠ 1 byte. Report the offending tag and offset; skip the malformed contribution or use a verified copy. Do not invent or pad missing bytes. Optional absence is not an error. Generic decoding, framing, count and allocation errors in this section retain their meanings. For a combined result over 1 MiB inspect sides separately; for an oversized body or stream use metadata, not an unbounded decode.

For eligible `STAT` winners and selected contributions, only the 33 exact physical versions in `STAT_SUPPORTED_INTERNAL_VERSIONS` (`25, 34, 35, 41, 57, 59, 60, 63, 71, 76, 84, 87, 90, 98, 99, 100, 105, 106, 108, 109, 111, 118, 119, 120, 122, 124, 125, 126, 127, 128, 129, 130, 131`) are supported. Any unlisted `STAT` version (including gaps such as 107 and 132) returns `Unavailable(UnsupportedInternalVersion)` before decoding with `supported_versions=&STAT_SUPPORTED_INTERNAL_VERSIONS` and `reason=stat_internal_version_not_observed` (CLI `supported_versions=25,34,35,41,57,59,60,63,71,76,84,87,90,98,99,100,105,106,108,109,111,118,119,120,122,124,125,126,127,128,129,130,131`). Choose a listed contribution or use structural inspection. When a side is unavailable, inspect its provenance and reason before comparing another pair; comparing `STAT` against another supported type returns `IncompatibleRecordTypes`.

For supported `STAT` (v131 and verified legacy), `MalformedRecord(TypedRecordError)` with `UnsupportedStatLayout { tag, subrecord_index, offset, reason }` reports `missing_required_field` for absent `OBND` or `DNAM` (and absent `EDID` on legacy versions; no index or offset), `extended_size_not_supported` for selected `XXXX`, `unexpected_subrecord_order` for misplaced fields including `EDID` after index 0, or `invalid_edid_termination` / `invalid_modl_termination` for missing or interior NUL. Report the plugin, physical version, header offset and offending subrecord. Skip the malformed contribution or supply a verified copy. Absence of optional `EDID` (v131 only) or `MODL` (v131 and legacy) is valid. Duplicates use `DuplicateField`, and width mismatches (`OBND != 12`, `DNAM != 8` on DNAM8 legacy versions `25..=106` listed, or `DNAM != 16` on DNAM16 legacy versions `108..=130` listed and v131) use `WrongFieldWidth`; never pad or truncate. The existing body, subrecord and result budgets apply to both sides, including retained `MODL` bytes. Inspect sides separately if their combined result exceeds the cap.

For `MISC` winners and selected versions, an unlisted physical version (including 125) returns `Unavailable(UnsupportedInternalVersion)` before decoding. The CLI prints `supported_versions=86,111,112,119,120,126,127,128,129,130,131`. Choose a listed contribution. An unavailable side yields `SideUnavailable` and a different supported record type yields `IncompatibleRecordTypes`. Neither establishes equality.

For supported MISC, `MalformedRecord(UnsupportedMiscLayout { tag, subrecord_index, offset, reason })` identifies `missing_required_field` (no index or offset), `extended_size_not_supported` (selected XXXX), `unexpected_subrecord_order` (EDID must be first, then OBND before DATA), or `invalid_edid_termination` (missing final NUL or interior NUL). Present fields point to the header. `DuplicateField` locates the repeated selected header and `WrongFieldWidth` locates OBND or DATA bytes outside the 12/8-byte contract. Report the plugin, physical version, tag and file or decoded offset. Skip malformed contributions and inspect the other side separately. Never pad or trim fields. Broken compression or framing and the 8,192-subrecord cap use the shared errors above. Truncation past 256 opaque summaries is successful. For `ResultBudgetExceeded` on the shared 1 MiB result, request each side separately. Skip bodies or compressed streams over 1 MiB.

For `NPC_` winners and either selected contribution, only internal versions `127`, `129`, `130`, and `131` are supported (`NPC_SUPPORTED_INTERNAL_VERSIONS`). Any other `NPC_` internal version (including `v128`, `v126`, `v132`) returns `Unavailable(UnsupportedInternalVersion)` before body decoding with `supported_versions=&[127, 129, 130, 131]` (CLI `supported_versions=127,129,130,131`) and `reason=typed_inspection_verified_only_for_npc_internal_versions_127_129_130_131`; do not infer `v128` or other versions. Record types other than `NPC_`, `MISC`, `STAT`, `DOOR`, `ACTI`, `CONT`, and `FURN` retain their unchanged `supported_version=131` CLI token and reason strings. Corrupt/truncated compressed streams return `MalformedRecord(DecodeFailed)`. Duplicate `EDID`, `OBND`, `ACBS`, `AIDT`, `DATA`, or `DNAM` returns `MalformedRecord(DuplicateField)` at the duplicate header. Wrong width on `OBND` (`!= 12`), `ACBS` (`!= 20`), `AIDT` (`!= 24`), `DATA` (`!= 0`), or `DNAM` (`!= 8`) returns `MalformedRecord(WrongFieldWidth)` at the data start. Any `XXXX` extended size on the six selected fields (`extended_size_not_supported`), missing selected field (`missing_required_field`), or `EDID` not at index 0 / selected fields outside strict relative order `EDID < OBND < ACBS < AIDT < DATA < DNAM` (`unexpected_subrecord_order`) returns `MalformedRecord(UnsupportedNpcLayout)`. Other tags (including repeated `FULL`, `SNAM`, references, `CNAM`/`RNAM`, and `XXXX` opaque subrecords) remain bounded opaque metadata (truncated past 256 summaries with `opaque_fields_truncated=true`). `NPC_` v127/v129/v130/v131 all use `MAX_TYPED_BODY_BYTES` (1 MiB), `MAX_TYPED_EDID_BYTES` (65,536 bytes), `MAX_TYPED_SUBRECORDS` (8,192), `MAX_TYPED_OPAQUE_FIELDS` (256), and `MAX_RESULT_ALLOCATION_BYTES` (1 MiB, charging `NpcFields::allocated_bytes()` and opaque summary capacity); exceeding body/EDID/result limits returns `ResultBudgetExceeded`. Comparing `NPC_` (v131 or legacy) with another supported type returns `Unavailable(IncompatibleRecordTypes)`; comparing with an unsupported `NPC_` version returns `Unavailable(SideUnavailable)`. Skip failing versions or inspect the other side separately without inferring localized strings, references, field semantics, or full-record equality.

For `CLAS` v131 winners and either selected contribution, any internal version other than 131 returns `Unavailable(UnsupportedInternalVersion)` before body decoding with `supported_version=131`. Duplicate `EDID`, `FULL`, `DESC`, `PRPS`, or `DATA` returns `MalformedRecord(DuplicateField)` at the duplicate header. `FULL` or `DESC` width other than 4 bytes, `DATA` width other than 8 bytes, or `PRPS` width other than 56 or 64 bytes returns `MalformedRecord(WrongFieldWidth)` at the data start (`expected=4`, `expected=8`, or `expected=56` for `PRPS`). Any `XXXX` extended size (`extended_size_not_supported`), unverified tag (`unexpected_subrecord_tag`), missing required `EDID`/`DESC`/`PRPS`/`DATA` (`missing_required_field`), or order deviating from `EDID, [FULL], DESC, PRPS, DATA` (`unexpected_subrecord_order`) returns `MalformedRecord(UnsupportedClasLayout)`. `CLAS` uses `MAX_TYPED_BODY_BYTES` (1 MiB), `MAX_TYPED_EDID_BYTES` (65,536 bytes), `MAX_TYPED_SUBRECORDS` (8,192), and `MAX_RESULT_ALLOCATION_BYTES` (1 MiB, charging `edid` and `prps` heap allocations); exceeding body/EDID/result limits returns `ResultBudgetExceeded`. Absent optional `FULL` is a valid read result. Comparing `CLAS` with another supported type returns `Unavailable(IncompatibleRecordTypes)`. Skip the failing version or inspect the other side separately without inferring localized strings, pointer/PRPS/DATA semantics, or full-record equality.

For `RACE` v131 winners and either selected contribution, duplicate `EDID`, `DATA`, `BOD2`, `PNAM`, or `UNAM` returns `MalformedRecord(DuplicateField)` at the duplicate header. `DATA` of any width other than 200 bytes or `BOD2`/`PNAM`/`UNAM` of any width other than 4 bytes returns `MalformedRecord(WrongFieldWidth)` at the data start (`expected=200` or `expected=4`). Exceeding `MAX_TYPED_RACE_BODY_BYTES` (2 MiB = 2,097,152 bytes) on an uncompressed/decompressed `RACE` body or compressed stream returns `ResultBudgetExceeded { requested_bytes, budget_bytes: 2097152 }` without raising `MAX_TYPED_BODY_BYTES` (1 MiB) for other record types or `MAX_RESULT_ALLOCATION_BYTES` (1 MiB) for returned results; report the oversized input record without requesting unbounded allocation. Exceeding `MAX_TYPED_RACE_SUBRECORDS` (65,536) subrecords returns `MalformedRecord(SubrecordCountLimitExceeded { limit: 65536 })`. Any `RACE` internal version other than 131 returns `Unavailable(UnsupportedInternalVersion)` before body decoding with `supported_version=131`. Absent optional fields, repeated opaque tags, and truncated opaque summaries beyond 256 (`opaque_fields_truncated=true`) are valid read results. Report plugin, sequence, tag, index, and file or decoded-body offset on malformed inputs; skip the failing version or inspect the other side separately without padding, guessing DATA fields, or claiming full-record equality. Each side's 200-byte `RaceData` allocation counts toward the shared 1 MiB result budget; on result-budget `ResultBudgetExceeded`, inspect sides separately or report the size limit. Comparing `RACE` with another supported type returns `Unavailable(IncompatibleRecordTypes)`.

For supported FACT winners and either selected contribution, duplicate EDID, DATA, CRGR, VEND or VENC returns `MalformedRecord(DuplicateField)` at the duplicate header. A scalar width other than four returns `MalformedRecord(WrongFieldWidth)` at the data start. Report source plugin, sequence, tag, index and file or decoded-body offset. Skip that version and inspect the other separately. Never select a duplicate or pad a short field. Absent optional fields, repeated opaque tags and truncated opaque summaries are successful results. An unobserved FACT version returns `Unavailable(UnsupportedInternalVersion)` before body decoding with `reason=fact_internal_version_not_observed`. The compatibility value `supported_version=131` identifies the baseline. Select an observed version from [the inspection contract](API.md). A malformed side fails the comparison. For shared `ResultBudgetExceeded` request each side separately within the per-record limits.

Legacy FACT with missing EDID or DATA returns `MalformedRecord` with `TypedRecordErrorKind::UnsupportedFactLayout { internal_version, tag, missing: true }`. A well-framed scalar outside the verified optional set for that version gives the same kind with `missing: false`. Width and duplicate checks run during the scan before this layout check. Inspect the physical source and select a supported contribution. Do not substitute zero or decode it as v131. Two decoded FACT sides with different verified field sets retain their payloads and return `Unavailable(IncompatibleFactLayouts)` with both versions and `reason=fact_verified_field_sets_differ`. Compare contributions in the same group or inspect separately.

For raw GMST DATA, `ResultBudgetExceeded { requested_bytes, budget_bytes }` includes the fixed result size and retained allocations. On Windows x64 with a uniform GMST form type, a three-byte EDID and no opaque fields the exact maxima are 1,047,845 bytes for the winner, 1,047,821 for a selected version and 523,613 per side for self-comparison (unchanged after adding `RACE` v131, `CLAS` v131, `NPC_` v131, legacy `NPC_` v127/v129/v130, `MISC`, `STAT` v131, legacy `STAT`, `DOOR`, `ACTI`, `CONT` v131/legacy, `FURN` v131/legacy, `FLOR`, `GRAS`, `MSTT`, `SCOL`, `DEBR`, `TXST`, `ADDN`, `SOUN` v131/legacy, `SNDR` v131, and `TREE` v126). One extra byte requests 1,048,577 bytes (1,048,578 for self-comparison). The unchanged cap is 1,048,576. For a conflicting form type subtract `distinct_types.len() * size_of::<FourCc>()` for the displayed type list once per result before sharing the remaining budget across sides. Inspect sides separately only for combined result overflow. Otherwise skip the oversized result. See [measurements](reverse.md#fact-legacy).

For AVIF v131 winners and physical versions, a repeated EDID, NAM0, AVFL or NAM1 returns `MalformedRecord(DuplicateField)` at the duplicate header. NAM0, AVFL or NAM1 of any width other than four returns `MalformedRecord(WrongFieldWidth)` at the data start with expected and actual lengths. Offsets are absolute for plain records and decoded-body relative for compressed records. Report plugin, sequence, tag, index and offset. Skip the offending contribution or inspect the other side separately. Never infer equality, choose a duplicate or fill absent fields. Absent fields and repeated opaque tags are valid. For shared result overflow inspect one side at a time. Per-record limits still apply.

For DOBJ v131 winners and selected contributions, a second DNAM exceeds the supported single-field layout and returns `MalformedRecord(DuplicateField)` at its header. An incomplete entry returns `MalformedRecord(WrongFieldWidth)` with `expected=8`, `actual=1..7` remaining bytes and the first incomplete entry offset in file or decoded-body space. Report the plugin, record, DNAM index and offset, then skip the malformed input without merging fields or padding the tail. Missing or empty DNAM, repeated entries and opaque EDID are valid inspection outcomes. DOBJ EDID uses only body, scan and opaque metadata limits, including when repeated or longer than 65,536 bytes. Inspect sides separately only for combined result overflow. Otherwise report the size limit. Both retained DNAM capacities count toward the shared 1 MiB result limit.

For GMST winners and contributions, duplicate EDID or DATA and non-four-byte DATA under a verified numeric prefix are malformed. Report the offending field and skip that record. `GmstData::Unsupported` is a successful raw read for ambiguous EDID, unknown prefixes, nonlocalized `s` or `s` DATA of any width other than four. Preserve these bytes without guessing an inline encoding. For localized `s` with four bytes, display `LocalizedStringId` as a raw ID only. Zero is present. Missing DATA is a normal absence. Do not infer text equality, request a numeric edit or retry with another plugin's localization flag. If only the combined result exceeds the budget, inspect sides separately. Otherwise report the size limit.

`TypedInspectionPayload::Unavailable` (`Inactive`, `Blocked`, `UnsupportedRecordType`, `UnsupportedInternalVersion`), absent optional fields (`None`), and opaque/localized subrecords (`FULL` outside `CLAS`, `FNAM` outside `DOOR`, `ACTI`, `FURN` and `FLOR`, unknown tags in `opaque_fields`) are normal read results, not errors and not proof of corruption or editability.

## Typed version inspection and comparison (GLOB/KYWD/GMST/DOBJ/AVIF/FACT/RACE/CLAS/NPC_/MISC/STAT/DOOR/ACTI/CONT/FURN/FLOR/GRAS/MSTT/SCOL/DEBR/TXST/ADDN/SOUN/SNDR v131, TREE v126 and observed legacy FACT/NPC_/MISC/STAT/DOOR/ACTI/CONT/FURN/MSTT/SCOL/TXST/ADDN/SOUN/SNDR)

`inspect_typed_version` and `compare_typed_versions` are strictly read-only and never mutate document state, revision, selection, cursors, or history on success or failure.

| Error / outcome | Cause and recovery |
|---|---|
| `NoDocument` / `StaleRevision` | Open the intended plugins and pass the current revision from this same document. Draft edits advance `edit_sequence` and typed version reads project matching AVIF and FACT changes; refresh the revision and `FormSelection` after edits. |
| `FormNotFound` | Keyed form does not exist in the current snapshot or local ID exceeds a light master's 12-bit range (CLI). Check namespace, hex local ID, and load order. |
| `InvalidSelection` | Version index is outside the form's contribution count (`0..total_versions`), `VersionSelector::Handle` belongs to a different form in the same snapshot, or CLI form key/arity is malformed. Check `total_versions` and ensure every handle/index belongs to the target form. |
| `InvalidQuery` | CLI decimal version index is malformed or negative/non-numeric. Pass non-negative decimal indices. |
| `StaleHandle` | `FormSelection` belongs to a different document, generation, or edit sequence, or `VersionSelector::Handle` belongs to a different document or prior generation. Re-resolve the `FormSelection` on the current revision; same-generation `VersionHandle`s remain valid across draft edits, while reopen requires fresh handles. |
| `ResultBudgetExceeded { requested_bytes, budget_bytes }` | A contribution's uncompressed/decompressed body or compressed stream exceeded `MAX_TYPED_BODY_BYTES` (1 MiB) for non-RACE (including `CLAS`, `NPC_`, `MISC`, `STAT`, `DOOR`, `ACTI`, and uncompressed `CONT`, `FURN`, `FLOR`, `GRAS`, `MSTT`, `SCOL`, `DEBR`, `TXST`, `ADDN`, `SOUN`, `SNDR`, and `TREE`) or `MAX_TYPED_RACE_BODY_BYTES` (2 MiB) for `RACE`, its typed `EDID` exceeded `MAX_TYPED_EDID_BYTES` (65,536 bytes), or the total `TypedVersionInspector`/`TypedVersionComparison` allocation (comparison metadata, `form_type`, boxed `ActiVersionDiff`, `ContVersionDiff`, `FlorVersionDiff`, `ScolVersionDiff`, `DebrVersionDiff`, `MsttVersionDiff`, `GrasVersionDiff`, `FurnVersionDiff`, `SounVersionDiff`, or `SndrVersionDiff` for two supported sides of that type, and both complete sides' EDID, 200-byte RACE DATA, CLAS PRPS, `NpcV131Fields`, `MiscFields`, `StatV131Fields`, `StatLegacyFields`, `DoorFields`, `ActiV131Fields`, `ContFields`, `FlorV131Fields`, `ScolV131Fields` / `ScolFields`, `DebrV131Fields`, `MsttFields`, `GrasV131Fields`, `FurnV131Fields`, `FurnLegacyFields`, `SounV131Fields`, or `SndrV131Fields` boxed payload, STAT/DOOR/ACTI/CONT/FURN/FLOR/GRAS/MSTT/SCOL MODL bytes, SCOL pairs and DATA capacities, DEBR pairs and DATA/MODT capacities, raw GMST DATA, DNAM and opaque capacities) exceeded `MAX_RESULT_ALLOCATION_BYTES` (1 MiB). Inspect sides separately only for combined result overflow. Report input or single-result limits and skip the oversized contribution. |
| `MalformedRecord(TypedRecordError)` | A decodable `GLOB`/`KYWD`/`GMST`/`DOBJ`/`AVIF`/`FACT`/`RACE`/`CLAS`/`NPC_`/`MISC`/`STAT`/`DOOR`/`ACTI`/`CONT`/`FURN`/`FLOR`/`GRAS`/`MSTT`/`SCOL`/`DEBR`/`TXST`/`ADDN`/`SOUN`/`SNDR` v131, `TREE` v126 or verified legacy `SNDR`/`FACT`/`NPC_`/`MISC`/`STAT`/`DOOR`/`ACTI`/`CONT`/`FURN`/`MSTT`/`SCOL`/`TXST`/`ADDN`/`SOUN` contribution failed source/envelope binding (`SourceBindingMismatch`), decompression (`DecodeFailed`), subrecord framing (`MalformedSubrecordFraming`), duplicate single-valued field (`DuplicateField`), fixed-width field check (`WrongFieldWidth`), `SNDR` layout (`UnsupportedSndrLayout`), `SOUN` layout (`UnsupportedSounLayout`), `DEBR` layout (`UnsupportedDebrLayout`), `SCOL` layout (`UnsupportedScolLayout`), `MSTT` layout (`UnsupportedMsttLayout`), `GRAS` layout (`UnsupportedGrasLayout`), `FLOR` layout (`UnsupportedFlorLayout`), `FURN` layout (`UnsupportedFurnLayout`), `CONT` layout (`UnsupportedContLayout`), `ACTI` layout (`UnsupportedActiLayout`), `DOOR` layout (`UnsupportedDoorLayout`), `STAT` layout (`UnsupportedStatLayout`), `MISC` layout (`UnsupportedMiscLayout`), `NPC_` selected-field layout check (`UnsupportedNpcLayout`), `CLAS` layout check (`UnsupportedClasLayout`), legacy `FACT` layout check (`UnsupportedFactLayout`), or subrecord scan cap (`SubrecordCountLimitExceeded`, 8,192 for non-RACE or 65,536 for `RACE`). Use `plugin`, `record_seq`, `header_offset`, `kind`, and `detail` to identify the exact failing contribution; do not fabricate field values or claim equality. |

`TypedVersionPayload::Unavailable` (`Blocked`, `IgnoredVersion`, `DeletedVersion`, `UnsupportedRecordType`, `UnsupportedInternalVersion`) and `TypedVersionCompareOutcome::Unavailable` (`Blocked`, `IncompatibleRecordTypes`, `IncompatibleFactLayouts`, `SideUnavailable`) are concrete typed read outcomes, not errors and not proof of corruption or equality. `opaque_fields_compared: false` and `full_record_equality_claimed: false` indicate that unmodeled/opaque subrecords were not compared.

## Explicit GMST lookup

`lookup_gmst_string` propagates typed version errors. Refresh stale revision, selection or selector before retry. CLI syntax errors use InvalidSelection. Supply every argument, a decimal index and an unsigned decimal byte limit. Resource setup in the CLI precedes typed decoding.

| Error or status | Recovery |
|---|---|
| GmstLookup(MissingData / NotLocalizedString) | Inspect the selected contribution. Choose an available localized GMST v131 with verified s EDID and four-byte DATA. Absent DATA has no ID. |
| GmstLookup(AmbiguousPluginStem / ForeignArchive) | Resolve colliding plugin basenames or attach the archive belonging to this physical plugin. |
| GmstLookup(MissingTable / AmbiguousTable) | Check the exact plugin stem and language. Supply one unambiguous STRINGS provider. Do not substitute another family. |
| GmstLookup(ResourceLimit) | Recreate the catalog with max_read_bytes at or below 64 MiB. |
| GmstLookup(Strings(InactiveSourceRevision / UnknownPluginRevision / LanguageMismatch / ReferenceMismatch / FieldSourceMismatch / FieldIdMismatch)) | Reopen verified inputs and rebuild the catalog from this document's ordered revisions and requested language. Report persistent mismatches. |
| GmstLookup(Strings(InvalidPluginName / Path / Resource)) | Check basename, language (1–32 ASCII letters, digits, hyphen or underscore), path and nested cause. Reopen changed sources under strict read-only access. Replace malformed or unsupported archives and respect resource limits. |
| GmstLookup(Strings(Table)) | Check the nested framing, offset, terminator, entry limit or allocation error. Supply a valid bounded table or retry after freeing memory. |
| ResultBudgetExceeded | Inspect requested_bytes and budget_bytes. Increase a smaller caller limit up to 4096 for unique text. Report oversized values or excessive duplicate comparison work without truncating. |
| Missing / DuplicateIdentical / Conflicting | Successful ID observations. Preserve ID and count, report missing or duplicate rows, and obtain a corrected table before displaying text. Never synthesize empty bytes or pick a duplicate. |

## All net pending changes

`all_pending_changes`, `changes-all` and `changes-all-next` preserve draft and selection on every outcome. CLI errors preserve the previous cursor.

- `NoDocument` requires opening inputs. For `StaleRevision` refresh the revision and restart. For `StaleCursor` (foreign document, earlier generation or edit sequence) restart without a cursor. For `CursorFilterMismatch` restore the normalized namespace and scope or start a new query.
- `InvalidQuery` covers empty, nonprintable, non-ASCII or over-256-byte namespaces, limits outside 1–256, malformed limits, unknown CLI scope, unexpected arguments or any repeated `limit`, `scope` or `ns` on the same command. Supply each option at most once, even if values match. Use printable ASCII, decimal limits and scope all, flst, glob, kywd, gmst, avif or fact. Put optional decimal generation:sequence first. Unrecognized revision tokens are unexpected arguments.
- CLI `InvalidSelection` means a numeric revision component overflowed u64 or there is no continuation. Use the current revision and start with `changes-all`. Continue only while has_more is true.
- For `ResultBudgetExceeded` retry with a smaller page and report any single oversized row. `StaleHandle` indicates unresolved source or target evidence. Preserve the draft and report the inconsistent snapshot.

## SetGlobFltv and projected_glob_fltv

Both require an open document (`NoDocument`), current revision (`StaleRevision`), active file (`Edit(NoActiveFile)`) and matching handle (`Edit(UnknownForm)`). Open the intended plugin and resolve the key again. CLI `glob-fltv` and `set-glob-fltv` return `FormNotFound` for missing keys and `InvalidSelection` for wrong arity, invalid revision syntax, malformed `<ns>:<local_hex>` keys, or non-8-hex-digit FLTV arguments (for example signs, prefixes, wrong length, or non-hex bytes). CLI errors include `error=Edit reason=<variant>` or `error=InvalidSelection detail=<message>`.

| Refusal | Cause and recovery |
|---|---|
| Edit(NotActiveOwnDefinition) | No active winner, non-own contribution, multiple versions, light plugin/namespace or unsupported active plugin. Choose a unique active-owned record in a regular unflagged ESP. |
| Edit(IncompleteSchema) | Wrong scope, type, version, flags, compression, inconsistent source binding, invalid/reversed/missing EDID or FLTV framing, extra fields or decode limits. Reopen trusted bytes and inspect the immutable record. Skip unsupported records. |
| Edit(UsageNotRebuildable) | Supplied usage cannot be regenerated. Keep the snapshot read-only. |
| Edit(HistoryLimit), Edit(HistoryBudgetExceeded), RevisionExhausted | A changing write needs depth and a new sequence. Mixed revert and replay also enforce cumulative grouped history bytes. Preserve the draft and save/reopen a verified copy where supported. |
| Save(Binding), Save(InvalidChange), Save(Mismatch) | File-backed source unreadable, modified (bytes/length/mtime), replaced by another physical object (even a byte-identical copy), lacking reliable `ck-io` identity/coherence, patch proof/expected-bits/offset/overlap failed, or output differs from the draft. Retain the draft, verify original inputs and use a fresh destination. A candidate mismatch after export is wrapped in ReopenFailedAfterSave. |
| Save(Unsupported) | Existing export limits still apply, including localized masters for modified copies. Keep the draft and use supported inputs for export. |

Failures preserve the current draft, selection, revision and both stacks. `glob_changes()` is infallible.

## SetKywdScalar and projected_kywd_scalar

Both require an open document (`NoDocument`), current revision (`StaleRevision`), active file (`Edit(NoActiveFile)`), and matching handle (`Edit(UnknownForm)`). Open the intended plugin and resolve the key again. CLI `kywd-cnam`, `kywd-tnam`, `set-kywd-cnam`, and `set-kywd-tnam` return `FormNotFound` for missing keys and `InvalidSelection` for wrong arity, invalid revision syntax, malformed `<ns>:<local_hex>` keys, or non-8-hex-digit u32 arguments (for example signs, `0x` prefixes, wrong length, or non-hex bytes). CLI errors include `error=Edit reason=<variant>` or `error=InvalidSelection detail=<message>`.

| Refusal | Cause and recovery |
|---|---|
| Edit(NotActiveOwnDefinition) | No active winner, non-own contribution, multiple versions (override or duplicate in same plugin), deleted/ignored/ambiguous winner, light plugin/namespace, or non-ordinary active plugin (master/localized/flagged). Choose a unique active-owned `KYWD` in a regular unflagged non-localized ESP. |
| Edit(IncompleteSchema) | Wrong scope, record type, internal version (`!= 131`), record flags (`!= 0`), compression, inconsistent source binding, missing/invalid `EDID`, missing target field (`CNAM` or `TNAM`), duplicate field, field width `!= 4`, `XXXX` extended size, reversed field order (`TNAM` before `CNAM` or before `EDID`), extra/opaque subrecords (`FULL`, `DNAM`, `DATA`, etc.), or decode limits. Reopen trusted bytes and inspect the immutable record with `inspect_typed_*`; skip unsupported records. |
| Edit(UsageNotRebuildable) | Supplied usage evidence cannot be regenerated. Keep the snapshot read-only. |
| Edit(HistoryLimit), Edit(HistoryBudgetExceeded), RevisionExhausted | A changing write needs history depth and a new edit sequence. Mixed `RevertAllChanges` and redo replay also enforce cumulative grouped history bytes (`mixed_revert_bytes` including KYWD changes). Preserve the draft and save/reopen a verified copy where supported. |
| Save(Binding), Save(InvalidChange), Save(Mismatch) | File-backed source unreadable, modified (bytes/length/mtime), replaced by another physical object (even a byte-identical copy), lacking reliable `ck-io` identity/coherence, patch proof/expected-value/offset/non-overlap check failed, or output differs from the draft. Retain the draft, verify original inputs, and use a fresh destination. A candidate mismatch after export is wrapped in `ReopenFailedAfterSave`. |
| Save(Unsupported) | Existing export limits still apply, including localized masters for modified copies. Keep the draft and use supported inputs for export. |

Failures preserve the current draft, selection, revision, cursors, and both history stacks. `kywd_changes()` is infallible.

## SetGmstData, set_gmst_data and projected_gmst_data

The command and both methods require an open document (`NoDocument`), current revision (`StaleRevision`), active file (`Edit(NoActiveFile)`), and matching same-generation handle (`Edit(UnknownForm)`). Open the intended plugin and resolve the key again. CLI `gmst-data` and `set-gmst-data` return `FormNotFound` for missing keys and `InvalidSelection` for wrong arity, invalid revision syntax, malformed `<ns>:<local_hex>` keys, or non-8-hex-digit u32 arguments (for example signs, `0x` prefixes, wrong length, or non-hex bytes). CLI errors include `error=Edit reason=<variant>` or `error=InvalidSelection detail=<message>`.

| Refusal | Cause and recovery |
|---|---|
| Edit(NotActiveOwnDefinition) | No active winner, non-own contribution, multiple versions (override or duplicate in same plugin), deleted/ignored/ambiguous winner, light plugin/namespace, or non-ordinary active plugin (master/localized/flagged). Choose a unique active-owned `GMST` in a regular unflagged non-localized ESP. |
| Edit(IncompleteSchema) | Wrong scope, record type, internal version (`!= 131`), record flags (`!= 0`), compression, inconsistent source binding, missing/invalid/non-ASCII/single-char `EDID`, `s` string or uppercase/unsupported `EDID` prefix (only lowercase `f`, `i`, `u` are supported), missing `DATA`, duplicate `EDID` or `DATA`, `DATA` width `!= 4`, `XXXX` extended size, reversed field order (`DATA` before `EDID`), extra/opaque subrecords, or decode limits. Reopen trusted bytes and inspect the immutable record with `inspect_typed_*`; skip unsupported records. |
| Edit(UsageNotRebuildable) | Supplied usage evidence cannot be regenerated. Keep the snapshot read-only. |
| Edit(HistoryLimit), Edit(HistoryBudgetExceeded), RevisionExhausted | A changing write needs history depth and a new edit sequence. Mixed `RevertAllChanges` and redo replay also enforce cumulative grouped history bytes (including `size_of::<(usize, GmstChange)>()` per pending GMST). Preserve the draft and save/reopen a verified copy where supported. |
| Save(Binding), Save(InvalidChange), Save(Mismatch) | File-backed source missing, unreadable, modified (bytes/length/mtime), replaced by another physical object (even a byte-identical copy), lacking reliable `ck-io` identity/coherence, patch proof/prefix/expected-bits/offset/non-overlap check failed, or output differs from the draft. Retain the draft, verify original inputs, and use a fresh destination. A candidate mismatch after export is wrapped in `ReopenFailedAfterSave`. |
| Save(Unsupported) | Existing export limits still apply, including localized masters for modified copies. Keep the draft and use supported inputs for export. |

Failures preserve the current draft, selection, revision, cursors, and both history stacks. `gmst_changes()` is infallible.

## SetFactData, set_fact_data, projected_fact_data and FACT form revert

The shared errors and recovery actions in the AVIF table below apply to FACT as well (`NoDocument`, `StaleRevision`, `Edit(UnknownForm)`, `FormNotFound`, `Edit(NoActiveFile)`, `Edit(NotActiveOwnDefinition)`, `Edit(UsageNotRebuildable)`, `Edit(HistoryLimit)`, `Edit(HistoryBudgetExceeded)`, `BatchReplayBudgetExceeded`, `Save(Binding)`/`InvalidChange`/`Mismatch`, and `ReopenFailedAfterSave`). `fact_changes()` is infallible. Failed operations preserve revision, draft, selection, cursors and both history stacks.

- For `InvalidSelection` use `set-fact-data 1:0 Mod.esp:880 DEADBEEF` or omit the value for `fact-data`. In batches use uppercase `FACT.DATA`. Plain `DATA` targets GMST only.
- For `Edit(IncompleteSchema)` inspect the physical version and skip legacy or compressed records, nonzero flags, broken source binding, any `XXXX` extended subrecord (including valid extended `DATA`, which remains readable via typed inspection), non-ASCII or improperly terminated EDID or EDID outside 10–48 bytes, `FULL` outside 4–36 bytes, `XNAM` not 12 bytes or more than 42 occurrences, `DATA`/`CRGR`/`VEND`/`VENC` not 4 bytes, `CRVA` not 20 bytes, `VENV` not 12 bytes, `PLVD` not 16 bytes, missing or repeated singletons, invalid order, extra fields, or over 51 subrecords. See the [exact write layout](API.md#fact-v131-raw-data-edits). Do not synthesize DATA or edit CRGR, VEND, VENC or opaque fields.
- For `Edit(HistoryLimit)`, `Edit(HistoryBudgetExceeded { requested_bytes, budget_bytes })`, `BatchReplayBudgetExceeded { requested_bytes, budget_bytes }`, `Edit(RevisionExhausted)`, or `RevisionExhausted`, preserve the draft and save/reopen a verified copy before continuing. `SetFactData` and `RevertFormChanges` on FACT share `SCALAR_HISTORY_BYTES`/`SCALAR_REPLAY_BYTES` with `BatchSetScalars`; `RevertAllChanges` also charges `size_of::<(usize, FactChange)>()` per pending FACT to the cumulative grouped history budget.

## SetAvifScalar, set_avif_scalar and projected_avif_scalar

Failures preserve the draft, history, selection, cursors and revision. `avif_changes()` is infallible.

| Error | Cause and recovery |
|---|---|
| NoDocument, StaleRevision, Edit(UnknownForm), FormNotFound | Open the intended document, refresh its revision and resolve a current handle or exact namespace and hexadecimal local ID. |
| InvalidSelection | Correct CLI arity, revision or key syntax. Use e.g. `set-avif-avfl 1:0 Mod.esp:801 80000000`. Omit the value for `avif-avfl`. |
| Edit(NoActiveFile), Edit(NotActiveOwnDefinition) | Select a regular zero-flag active ESP with a unique own initial winner. Skip masters, localized/light files, inactive forms, overrides and duplicate versions. |
| Edit(IncompleteSchema) | Wrong scope, type, version, compression, flags, source binding, extended framing, malformed EDID, missing target, unexpected order, size, duplicate or extra field. Inspect the physical version and skip unsupported layouts. Never insert an absent NAM1. |
| Edit(UsageNotRebuildable) | Usage evidence cannot be rebuilt. Open an eligible snapshot without supplied usage evidence. |
| Edit(HistoryLimit), Edit(HistoryBudgetExceeded { requested_bytes, budget_bytes }), BatchReplayBudgetExceeded { requested_bytes, budget_bytes }, RevisionExhausted | Changing setters and form reverts need a scalar step, grouped history, replay capacity and a fresh sequence. Preserve the draft, save a verified new copy and reopen before continuing. Reads consume no history. |
| Save(Binding), Save(InvalidChange), Save(Mismatch), ReopenFailedAfterSave | Source, offset, bits or reloaded copy failed verification. Keep the draft, check original files and any exported copy, then retry with a fresh destination under the save rules below. |

## BatchSetScalars

The first failure aborts the whole batch. Draft, revision, selection, cursors, undo and redo stay intact. Correct the request before retrying.

- `NoDocument` or `StaleRevision` requires opening the intended document or refreshing its revision. `ScalarEdit::check_count` and the operation return `Edit(InvalidBatchCount { requested, maximum: 256 })` outside 1..=256. Submit one bounded batch if atomicity is required.
- `InvalidSelection` covers invalid keys and CLI syntax. Use `batch-set-scalars 1:0 Mod.esp:803:FLTV=80000000` with the current revision, a hexadecimal local ID, uppercase FLTV, CNAM, TNAM, DATA (GMST), FACT.DATA, NAM0, AVFL or NAM1 and exactly eight hex digits without sign or prefix. For `FormNotFound` or `Edit(UnknownForm)` resolve the exact loaded key or refresh the handle.
- `Edit(DuplicateScalar { index })` identifies the zero-based repeated entry after key resolution. Keep one value per form and field. `Edit(NoActiveFile)`, `Edit(NotActiveOwnDefinition)`, `Edit(IncompleteSchema)` and `Edit(UsageNotRebuildable)` have the single-field causes described above. Check active ownership, record type, existing field, framing and usage evidence. Remove ineligible entries or open an eligible source.
- `Edit(HistoryLimit)`, `Edit(HistoryBudgetExceeded { requested_bytes, budget_bytes })` and `BatchReplayBudgetExceeded { requested_bytes, budget_bytes }` indicate depth, grouped undo or shared replay exhaustion. Reduce effective writes where appropriate or save and reopen a verified copy. For `RevisionExhausted` or `Edit(RevisionExhausted)` start a fresh generation from a verified copy.

## BatchCopyListSlots

`SlotCopies::new` returns `ck_edit::Error::InvalidBatchCount { requested, maximum: 256 }` for zero or too many pairs; supply 1..=256. `DuplicateDestination { index }` rejects even identical repeats; choose one source per destination. The CLI wraps these as `Error::Edit` and reports `InvalidSelection` for malformed pairs, integers or form keys. Use decimal `destination:source` pairs and a hexadecimal local form ID.

Execution requires an open document (`NoDocument`), its current revision (`StaleRevision`), a valid same-generation handle (`Edit(UnknownForm)`; CLI unresolved key: `FormNotFound`), and an active file (`Edit(NoActiveFile)`). Refresh revision/resolve the key, or reopen with the intended active plugin. `Edit(NotActiveOwnDefinition)`, `Edit(IncompleteSchema)` and `Edit(UsageNotRebuildable)` refuse unsupported ownership, list layout/flags/scope, or usage evidence: select a proven writable list rather than overriding the refusal. `Edit(NoSlot)` means at least one endpoint does not exist: inspect current indices and fix the entire batch.

`Edit(HistoryLimit)` or `Edit(HistoryBudgetExceeded { requested_bytes, budget_bytes })` means the changing operation would exceed depth or the cumulative grouped undo payload budget; use fewer effective destinations or save to a new copy and reopen before editing further. `BatchReplayBudgetExceeded { requested_bytes, budget_bytes }` is a separate document error: the applied branch plus this batch would exceed the shared list and scalar replay ceiling. All supplied pairs count for a changing list batch, including ineffective pairs. Remove unnecessary pairs or save/reopen a verified copy. A fully unchanged batch consumes no budget and succeeds even at the ceiling. `RevisionExhausted` refuses revision wrap; reopen a verified copy. Every failure leaves the original draft, selection, cursors and both history stacks untouched.

## CopyCurrentListSlot

Failures preserve the draft, revision, selection, cursors and both history stacks. Even a same-index copy requires a valid writable list and two in-range indices.

- For `NoDocument` or `Edit(NoActiveFile)`, open the ordered inputs with an eligible active plugin. For `StaleRevision`, refresh status and inspect again. Resolve the exact key again for `StaleHandle` (selection), `Edit(UnknownForm)` (raw handle) or `FormNotFound`.
- For `InvalidSelection`, check the key and CLI syntax `copy-current-slot <gen>:<seq> <namespace>:<local_hex> <from> <to>`. Use decimal unsigned indices. For `Edit(NoSlot)`, inspect the current count and correct either out-of-range index.
- For `Edit(NotActiveOwnDefinition)`, choose an unoverridden active-owned list. For `Edit(IncompleteSchema)`, skip unsupported records, flags, compression or framing. For `Edit(UsageNotRebuildable)`, stop editing the usage-bearing snapshot.
- For `Edit(HistoryLimit)` or `RevisionExhausted`, preserve the draft and use a verified copy and reopen if appropriate. Copy adds no grouped charge. If replay of earlier grouped edits fails with `Edit(HistoryBudgetExceeded)`, retain the draft and report the requested and configured bytes.

## Edit causes

The public document error wraps these as Edit(reason). Failed and no-op edits preserve document state and history. An unsupported capability is not a request to bypass validation.

| Reason | Cause | Caller action |
|---|---|---|
| NoSnapshot | No pinned/published edit snapshot. | Open valid input. |
| NoActiveFile | No active file bound for editing. | Open ordered selection with an eligible active plugin. |
| StaleRevision | Editor revision does not match. | Refresh status and inspect the target before retry. |
| UnknownForm | Form is not bound to this editor snapshot. | Resolve fresh stable key. |
| NotActiveOwnDefinition | Target is not a unique active-owned definition. | Pick an eligible active-owned form; do not edit a master, override or ambiguous definition. |
| IncompleteSchema | Record shape/flags are not supported by the current edit schema. | Inspect capabilities and stop unsupported edit. |
| UsageNotRebuildable | Usage evidence cannot be safely rebuilt. | Preserve state; report incomplete semantic coverage. |
| NoSlot | Slot does not exist or index is outside supported list. | Inspect slot count and correct the zero-based indices. |
| InvalidBatchCount { requested, maximum } | List copy or scalar batch count outside 1..=256. | Supply 1..=256 pairs or scalar entries. |
| DuplicateScalar { index } | Repeated scalar destination at zero-based entry `index`. | Keep one entry per resolved form and field. |
| DuplicateDestination { index } | `SlotCopies::new` received duplicate destination slot `index`. | Supply at most one copy pair per destination slot. |
| UnsupportedRemap | Requested remap/create/duplicate behavior is not supported. | Use only supported slot operations. |
| IncompleteDependencies | Dependency evidence is insufficient for deletion/override removal. | Stop and report unsupported operation. |
| NoHistory | Requested single-step Undo/Redo stack is empty (or a replayed redo step produced no change). | Read undo_depth/redo_depth; disable unavailable action. |
| InvalidStepCount { requested } | Multi-step UndoSteps/RedoSteps (or `Editor::undo_steps`) requested `0` steps (`steps` must be `>= 1`). | Pass a positive step count within `1..=available`; previous draft, history, selection, cursors, and revision are unchanged. |
| InsufficientHistory { requested, available } | Multi-step UndoSteps/RedoSteps (or `Editor::undo_steps`) requested more logical steps than are currently available in that stack. | Use `available` (or refresh `status().undo_depth`/`redo_depth`) to clamp or reject the request; no steps were applied and all state is unchanged. |
| HistoryLimit | History capacity reached (`undo_depth + redo_depth > history_limit` or undo stack full). | Stop; preserve draft. If appropriate, save/reopen explicitly to start a clean history. |
| HistoryBudgetExceeded { requested_bytes, budget_bytes } | Cumulative grouped history payload (`RevertFormChanges` on FLST, AVIF and FACT, `SetAvifScalar`, `SetFactData`, `SwapListSlots`, `BatchCopyListSlots`, `BatchSetScalars`, `MoveListSlot`, and mixed FLST+GLOB+KYWD+GMST+AVIF+FACT `RevertAllChanges`, including multi-step redo replay) exceeds budget. | Reduce scope or step count if semantically acceptable; otherwise preserve state and report required/configured bytes. |
| RevisionExhausted | Edit-sequence counter exhausted (`u64::MAX`, checked before mutating single-step or multi-step operations). | Stop edits and preserve draft; export/reopen only through supported workflow. |

## Owner-qualified FLST remap (C25)

`Document::remap_list_slot` and CLI `remap` leave the draft, revision, selection, cursors and both stacks intact on failure. The document wraps editor causes in `Edit`.

| Error | Cause and recovery |
|---|---|
| NoDocument, StaleRevision, StaleHandle | Open a document or resolve both handles again against its current revision. Handles cannot cross documents or generations. |
| InvalidSelection, FormNotFound | Correct CLI arity, revision, decimal slot or owner-qualified hexadecimal local ID. Resolve the exact loaded key. A missing owner or local number has no fallback. |
| Edit(UnknownForm), Edit(NoActiveFile), Edit(NotActiveOwnDefinition), Edit(IncompleteSchema), Edit(NoSlot), Edit(UsageNotRebuildable) | Check editor snapshot handles, active own definition, root layout, flags, version, usage evidence and existing slot bounds. Select a supported list. |
| Edit(UnsupportedRemap) | Unsupported ESP or key plan, inactive, ambiguous, deleted, nonunique, light, undeclared or unencodable target. Choose a unique physical winner with a declared or active owner. Blocked and unresolved links can already fail OpenFailed at Validate. |
| Save(Binding), Creation(DraftNotClean) | Reopen verified unchanged inputs or finish the structural draft before an overlay. A byte-identical replacement can fail identity checks. |
| Cancelled at Publish, Edit(HistoryLimit), RevisionExhausted, Edit(RevisionExhausted) | Retry cancellation with a fresh control. Preserve work and start a new document history on exhaustion. Exact no-ops need no history capacity. |
| Save(InvalidChange), Save(Mismatch), Save(Io(AlreadyExists)) | Check physical target proof and reload results. For occupied output choose a new directory. Duplicate memberships are valid. |

## Save causes

The public document error wraps these as Save(reason). Failed export before publication does not publish an output; staging cleanup is attempted. Process interruption may leave staging debris. ReopenFailedAfterSave is different: output was saved and must be preserved.

| Reason | Cause | Caller action |
|---|---|---|
| Binding | Pinned source identity, order, revision or active binding mismatched; or on modified `SaveAs`, a file-backed source at its pinned canonical absolute path is missing, unreadable, sharing-violated, modified (bytes/length/mtime), replaced by another physical object (even a byte-identical copy), or cannot be reliably verified for strong `ck-io` physical identity and publication coherence. | Refresh document status and inspect inputs; do not silently substitute another source or bypass identity checks. |
| Unsupported | Source/plugin/field/localization is outside supported export scope. | Report limitation; do not overwrite originals or bypass checks. |
| InvalidChange | Pending change proof does not match its expected source slot/offset/value. | Preserve draft and inspect source provenance; treat inconsistency as an error. |
| Budget | Save byte limit exceeded. | Use a suitable explicit limit if justified, otherwise stop. |
| Output | Workspace is not a directory, output leaf name is invalid or the plugin filename is invalid. | Select a new plain directory under a trusted workspace. Never overwrite. |
| Io(io::Error) | An existing output directory returns `Save(Io(AlreadyExists))`. Other causes include filesystem read/write/permission/storage or link failure. | For AlreadyExists choose a fresh directory name. Otherwise read the OS error and fix the filesystem condition with an eligible output location. |
| Reload(ck_session::Error) | Independent output reload failed. | Inspect nested load error, sources, masters and limits. Do not publish unverified output. |
| Mismatch | Verified bytes or reloaded semantic projection differ. | Stop; report verification failure and preserve evidence. Never bypass validation. |

## Open phase diagnostics

Cancelled and OpenFailed contain phase, candidate diagnostics and (for OpenFailed) detail text. Phase is structured; detail is diagnostic text, not a stable machine error identifier. Counts describe candidate progress before publication, not the previous document.

| Phase | What failed / what to examine |
|---|---|
| Admission | Selection/configuration, resource or admission limits. |
| Sources | File access, snapshot/identity/coherence, byte budgets. |
| Masters | Required masters, load order, duplicates or dependency graph. |
| Keys | Form identity and local-ID/namespace resolution. |
| PrepareStore | Record framing, decoding, registry/structural limits. |
| Resources | Supported resource acquisition and table input. |
| Strings | String tables and coverage; check localization settings. |
| Links | Physical references and resolution evidence. |
| Usage | Available usage source/capacity; unavailable is not zero usage. |
| Init | Initialization and partial semantic projection. |
| Validate | Validation evidence, unsupported or blocked forms. |
| Publish | Final admission, revision or publication failure. |

CandidateDiagnostics includes phase history and observed optional counts (prepared forms, versions, unkeyed, edges, table coverage, scope counts, validation samples, cancellation). Inspect actual present values; missing fields do not imply zero. Validation samples can identify file offsets, record sequence, raw FormID and reason. Report the first actionable fault, not invented remediation.

## Non-error limitations

Inspector capabilities distinguish unsupported semantics (NativeOnlyOpaqueRecord, InactiveWinner, BlockedValidation, NotActiveOwnDefinition, IncompleteSchemaOrFlags, NoSlotsToReplace, UnsupportedRemap, IncompleteDependencies). These are capability/coverage facts, not proof of corruption. Typed `GLOB`/`KYWD`/`GMST`/`DOBJ`/`AVIF`/`FACT`/`RACE`/`CLAS`/`NPC_`/`MISC`/`STAT`/`DOOR`/`ACTI`/`CONT`/`FURN`/`FLOR`/`GRAS`/`MSTT`/`SCOL`/`DEBR`/`TXST`/`ADDN`/`SOUN`/`SNDR` v131, `TREE` v126, or verified legacy `SNDR`/`FACT`/`NPC_`/`MISC`/`STAT`/`DOOR`/`ACTI`/`CONT`/`FURN`/`MSTT`/`SCOL`/`TXST`/`ADDN`/`SOUN` inspection reports `TypedInspectionCoverage::PartialObservedFraming` (with localized/unknown subrecords such as `FULL` outside `CLAS`, `FNAM` outside `DOOR`, `ACTI`, `FURN` and `FLOR`, and unselected `SNDR` subrecords kept in `opaque_fields` where supported; SOUN v131 and observed legacy admit only their exact observed layouts, with no opaque fields) or `Unavailable`; version-level typed comparison reports `TypedVersionCompareCoverage::KnownFieldsOnly` (with `opaque_fields_compared: false` and `full_record_equality_claimed: false`) or `Unavailable` (`Blocked`, `IncompatibleRecordTypes`, `IncompatibleFactLayouts`, `SideUnavailable`); neither implies edit eligibility or complete native coverage. EDID availability uses explicit ProvenEditorIdStatus; absent/unknown evidence is not a confirmed empty string. Incoming references only cover the documented physical FLST scope. Usage NotSupplied does not mean no references.

## Client handling

- Treat successful responses and warnings separately from errors. Preserve revisions, history depth and dirty state.
- For failed reads or edits, fetch current status if necessary; do not perform automatic destructive recovery.
- ReopenFailedAfterSave must carry both the saved output and nested failure. Successful save alone never clears dirty state.
- CLI emits error variants and contextual detail as text (e.g. error=Edit reason=NoHistory). An unexpected error terminates the script. expect_err reports retained state for regression tests.
- When MCP is added, map actual enum variants to stable machine-readable codes, include operation, typed detail, nested cause, revision/state and actionable retry guidance. Do not parse prose as a stable API. This is a recommendation for the future adapter, not an existing JSON contract.

See [external API reference](API.md) for operation inputs and outputs.

## Unix resource preview

- A loose file or archive path now pointing to a distinct observed device/inode returns `SourceIo(StaleSource { reason: PathTargetReplaced, .. })` on path revalidation. A missing target reports `PathMissing`; an observed shorter held file reports `Truncated`. Stop using that resolution; resolve again or reattach the current archive.
- PAL descriptor inspection reports `IdentityUnavailable` for an unavailable inode or an unrepresentable link count, rather than comparing placeholder values. For a source check this propagates as `SourceError::Pal`, wrapped by `SourceIo` at the resource boundary. Do not treat unavailable identity as unchanged or fall back to size alone.
- `ImmutabilityUnproven` on a strict request is still intentional: a released loose-file probe reports `HandleReleased`; an ordinary autonomous Unix file has `NonLocalOrUnknownStorage { locality: Unknown }`. Use preview only when weak observations suffice; do not suppress a strict error for publishing.

## Strict file-backed input on Linux

When storage locality is unknown, `ck-cli` exits 1 in `phase=Input` with `ImmutabilityUnproven` before framing or publication, including with `--save-copy`. `Document::open` returns `Error::SourceLoad` with the plugin name and snapshot diagnostic. After a refused first open, `save_as` returns `Error::NoDocument`. After a refused replacement, callers can continue using the prior view and revision. Keep any unproven snapshot in preview-only use. Treat the exact diagnostic text in the [synthetic reproduction](PORTABILITY.md#r07a-linux-source-refusal) as test evidence.

### C10 Linux file admission

For [Linux file inputs](API.md#c10-linux-file-admission), keep the current publication and discard any failed candidate. No supported strict Linux disk fallback is available.

| Condition | Result and recovery |
|---|---|
| Ordinary autonomous open on unverified storage | Strict use returns `ImmutabilityUnproven` with `NonLocalOrUnknownStorage { locality: Unknown }`. Reopening, a single observed link, read-only permissions, a recognized filesystem name and matching hashes cannot certify it. Use preview only. |
| Shared open or a metadata classification that would otherwise admit a Linux file | `NonExclusiveSharing` means enforced writer exclusion is unavailable. Preserve the failure. Linux OS errors 32/33 have no Windows sharing interpretation. |
| Changed hard-link count with the same observed path target, size and timestamp | Linux live path validation returns `StaleSource { reason: LinkCountChanged { recorded, actual }, generation }` for either direction. Discard any partial copy and re-resolve for preview. A new open starts a new observation. |
| Missing or changed target, truncation or extension | Existing `PathMissing`, `PathTargetReplaced`, `Truncated` or `Extended` diagnostics take precedence over a link change. Treat the previous observation as stale. |
| Preview rejected for publication | The error uses the preview generation and the unproven reason. Do not rewrap unverified file bytes as trusted caller-owned data. `Cancelled` and `BudgetExceeded` during bounded copying return no snapshot. |

## Empty ESP header errors

`ck_masters::empty_esp::EmptyEsp::serialize` returns `ck_masters::empty_esp::Error` directly. No partial bytes escape. `Identity` distinguishes the destination from a zero-based master index.

| Variant | Cause and recovery |
|---|---|
| `UnsupportedInternalVersion`, `UnsupportedHedrVersion`, `UnsupportedNextFormId` | Input differs from the [synthetic profile](API.md#empty-esp-header-in-memory-nck-66). Proceed only if the caller intends that exact profile. |
| `TooManyMasters`, `NameTooLong` | Exceeded 253 entries or 255 bytes per name. Revise the request without silently truncating identities or dropping dependencies. |
| `InvalidName`, `AmbiguousName`, `UnsupportedExtension` | Inspect the nested `NameError` for parse failures. Supply a bare ASCII name without paths, controls, NUL, ambiguous stem punctuation or edge whitespace. Use ESP for the destination and ESM, ESP or ESL for masters. |
| `SelfMaster`, `DuplicateMaster` | A folded identity matches the destination or a previous entry. Correct the indicated indices and confirm the intended order and DATA. |
| `OutputLimit` | Required bytes exceed the supplied limit. Increase the budget to at least `required` if permitted. |
| `SizeOverflow`, `ReservationFailed` | Report a size invariant failure under current bounds. For failed output reservation, release memory before retrying. |

## Fresh ordinary ESP FormID errors

`ck_keys::propose_fresh_form_key` returns `FreshFormError` directly. Every error leaves the session and snapshot unchanged.

| Variant | Cause | Caller action |
|---|---|---|
| `Key(PolicyMismatch)`, `Key(PluginNotInSession)` | The requested plugin or an entry uses a different name policy or an unknown namespace. | Resolve every key again using the current session and its policy. Never discard an alias as foreign. |
| `NotEditableEsp` | Active selection is absent or inconsistent, the target is inactive, implicit, base, master, light or non-ESP, or another plugin depends on it. | Rebuild a validated plan with a single eligible active ordinary ESP. |
| `UnconfirmedRange` | The profile supplies no confirmed allocatable range. Current validated regular profiles supply one. | Stop until a supported profile establishes a range. |
| `InvalidCursor { start, min, max }` | The explicit start is outside the inclusive nonzero range. | Check the local cursor and supply an intentional in-range value. Never mask a raw or runtime ID. |
| `Key(LocalIdZeroNotAllowed)`, `Key(LocalIdBelowNamespaceMin)`, `Key(LocalIdExceedsNamespaceWidth)`, `Key(UnconfirmedLightLowerBound)` | An entry is zero or invalid or unconfirmed for its target profile. | Recheck the source definition, target class and profile evidence. Rebuild the complete snapshot without truncating IDs. |
| `Key(TargetPluginNotInMasterTable)` | A foreign definition targets a loaded plugin outside the ESP's MAST table. | Verify source and ordered masters before resolving overrides again. |
| `ForeignReservation(key)` | A reservation belongs to another namespace. | Rebuild reservations from the active ESP's own ledger. |
| `DuplicateOccupancy(key)` | An identity repeats within or across categories, including policy-equivalent names. | Reconcile conflicting source, deletion and reservation state before retrying. |
| `Exhausted` | Every local from the cursor through the maximum is occupied. Earlier gaps may exist. | Stop selection. Review the cursor and inventory explicitly before any new request. Never reclaim deleted or reserved IDs automatically. |

## Synthetic GLOB v131 candidate errors

`ck_fields::build_glob_v131_candidate` returns `GlobCandidateError` without partial output, reservation or changes to the session or occupancy.

| Variant | Cause | Caller action |
|---|---|---|
| `UnsupportedPluginFlags(raw)` | Trusted TES4 flags are nonzero, including localized or unknown bits. | Select an eligible zero-flags ESP and rebuild the binding. |
| `InvalidEdid` | Empty, over 255 bytes or outside ASCII letters, digits and underscore, including any NUL. | Supply a complete valid name without a terminator. |
| `NonFiniteFltv` | NaN or either infinity. | Choose a finite f32 explicitly. |
| `Proposal(FreshFormError)` | Active ESP eligibility, cursor, occupancy or availability failed. | Follow [proposal recovery](#fresh-ordinary-esp-formid-errors). Never drop deleted or reserved entries to create a gap. |
| `Encode(KeyError)` | The bound resolver rejected the proposed record definition. | Stop and verify the session, namespace and master table. Rebuild the trusted context and inventory. Report persistent failures without substituting raw IDs. |
| `SizeOverflow` | A framing length cannot be represented. Current input bounds prevent this on supported targets. | Stop and report the size and target. Never truncate. |
| `AllocationFailed` | Reserving the output buffer failed. | Release memory and retry with current inputs. |

## Synthetic top-level GLOB group errors

`ck_fields::build_glob_v131_group_candidate` propagates every [record candidate error](#synthetic-glob-v131-candidate-errors) unchanged, including nested proposal and encoding causes. Follow the same recovery steps. Failure returns no partial group or key and reserves nothing.

After record creation, `GlobCandidateError::SizeOverflow` also covers checked header addition, the 320-byte ceiling and conversion to the on-disk u32 size. Current legal inputs fit. Stop and report any mismatch without truncating the child or adjusting the declared size. `AllocationFailed` also covers reservation of the grouped buffer. Release memory and retry with a current binding and complete occupancy.

## Single GLOB ESP errors

`ck_fields::build_single_glob_esp` returns `SingleGlobEspError` without partial output or reservation. Validation and group construction precede the complete-output budget check.

| Variant | Cause and recovery |
|---|---|
| `Header(empty_esp::Error)` | The empty writer rejected the proposed name or failed to construct its fixed header. Supply an unambiguous ordinary .esp basename of at most 255 bytes. For reservation failure free memory and retry. Report unexpected fixed-profile errors. |
| `Plan(MasterError)` | Catalog or active standalone selection rejected the identity or role. Check the destination against the ordinary ESP policy and report persistent failures. |
| `Session(KeyError)`, `Binding(FieldError)` | Session construction, metadata inspection, trust validation or source binding failed for the new header. Stop and report the nested cause. Never substitute metadata or raw IDs. |
| `Group(GlobCandidateError)` | Follow [group recovery](#synthetic-top-level-glob-group-errors) for EDID or FLTV. Report unexpected internal proposal or encoding errors. |
| `UnexpectedLayout`, `SizeOverflow` | Fixed header, single-plugin layout, checked next ID or complete size bounds failed. Stop and report the contract mismatch without patching or truncating. |
| `OutputLimit { required, limit }` | Complete output exceeds the supplied limit. Retry with at least the required bytes if permitted. |
| `AllocationFailed` | Final output reservation failed. Release memory and retry. |

## Single GLOB ESP export errors

`ck_save::export_single_glob_esp` returns `SingleGlobExportError`. The first four causes occur before staging.

| Variant | Cause and recovery |
|---|---|
| `Build(ck_fields::SingleGlobEspError)` | Follow [builder recovery](#single-glob-esp-errors), including the required complete byte count for a short limit. |
| `Load(ck_session::Error)` | Initial memory session refused the generated plugin. Check the nested cause and session budget. Increase only for a justified budget error, otherwise report the failed load. |
| `Edit(ck_edit::Error)` | Active own GLOB proof or editor binding failed. Preserve inputs and report the nested error. |
| `Mismatch` | Expected exactly one form with the generated key and requested FLTV bits. Stop and report the mismatch. |
| `Save(ck_save::Error)` | Follow [save causes](#save-causes). Output includes invalid workspace or stricter leaf rejection. Io includes an occupied directory name, permission denial and hard-link failures. Reload concerns the staged bytes. Preserve existing files and retry only with a suitable fresh destination after resolving the cause. |

On failure no final file is published. Cleanup of owned staging files and the new directory is best effort. Inspect the workspace after interruption or cleanup failure. Never remove a pre-existing file to retry.

## Standalone CLI framing errors (C02)

For a single input, invalid outer framing exits 1 with `phase=Input reason=format` (file path between these fields) and a format error kind and byte offset. No framing line or published result is produced. A record extending beyond EOF gives `TruncatedPayload`. A group shorter than its header gives `MalformedGroupSize`, a top-level group extending beyond EOF gives `TruncatedGroup`, and an in-file record crossing its group end gives `RecordExceedsParent`. Discard the failed output and check declared sizes against a verified original. Unknown storage locality still fails before parsing with `ImmutabilityUnproven` (script open reports `SourceLoad`). Retry with a verified copy on supported local storage.

## Transactional GLOB creation errors (C04)

`ck_edit::CreateGlobError` applies to reservation and commit. Failure preserves the published view, original bytes, HEDR cursor, editor revision, overlays and history. Commit consumes its ticket even on error. A failed reservation never cancels another live ticket. As with ordinary Session loads, internal generation tokens for attempted validation are never recycled. `Session::is_standalone_memory` and `GlobReservation::key` are infallible observations.

| Variant | Cause | Recovery |
|---|---|---|
| `Edit(StaleRevision)` | Wrong editor, expired sequence or lease mismatch. | Drop stale state, inspect the current base and reserve anew. |
| `Edit(RevisionExhausted)`, `CounterExhausted` | Editor sequence, source generation or source revision cannot advance. | Stop and preserve the original. Never wrap or reset a live counter. |
| `DraftNotClean` | Pending deltas or undo history would be lost on replacement. | Finish that draft separately before creation. |
| `Reserved` | A live reservation already owns this revision's cursor. | Commit or drop its ticket first. |
| `SourceMismatch` | Missing concrete single-memory provenance, usage or table inputs present, wrong source instance or missing/mismatched revision. | Use the exact loaded memory object and explicit revision in a supported standalone session. |
| `UnsupportedPlugin` | Multiple plugins, masters, unsupported role, extension or header flags. | Use a single active ordinary masterless ESP. No active selection fails earlier at editor construction. |
| `UnsupportedLayout` | Unsupported TES4/HEDR shape, inconsistent counts, incomplete, unkeyed, repeated or foreign definitions, compressed data, invalid subrecords or EDID framing, nested, mismatched or ambiguous GLOB groups. | Inspect the original framing and provenance. Stop without rewriting unsupported input. |
| `Binding` | Source inspection, catalog, plan, key session or trusted source binding failed. | Revalidate the complete standalone source and plugin identity. |
| `EditorIdCollision`, `FormIdCollision` | Physical EDID already present under ASCII folding or the exact cursor is occupied with a higher free candidate. | Choose a distinct EDID or investigate stale HEDR and physical occupancy. Never recycle deleted IDs. |
| `Exhausted` | No free ID at or beyond the cursor, or the last ID has no representable successor. | Stop allocation in this namespace. |
| `Candidate(reason)` | [Group construction](#synthetic-top-level-glob-group-errors) rejected the input, including invalid EDID, nonfinite FLTV, invalid cursor, occupancy or encoding. | Follow the inner cause. Correct the request or stop on untrusted occupancy. |
| `Limit`, `Allocation` | Input/output byte cap, record cap, checked size/count or temporary reservation failed. | Use a smaller supported input or free memory before retrying. |
| `Verification` | New record, parent, header, winner or validated row inventory failed prepublication checks. | Preserve both the original and diagnostics and report the inconsistency. |
| `Session(error)` | Session admission, build, validation or publication failed. | Inspect the phase and detail. Release unused views or provision sufficient retention and stage budgets for two generations. Resolve validation failures before retry. |

### C19 GLOB envelope

The [internal renderer](API.md#c19-internal-glob-envelope) uses the C04 errors above. Public multi-plugin reservation still fails with `UnsupportedPlugin`. For a stale source instance or revision, reacquire the exact bound source. For `UnsupportedLayout`, verify complete group coverage, child labels, physical sizes and HEDR counts before starting a new transaction. For each internal C17 parent, a count mismatch, nested or repeated group label, wrong child membership, ownership or byte coverage yields `UnsupportedLayout`. Incomplete ingestion and unkeyed parent records yield `UnsupportedPlugin`. Ambiguous groups and unsupported headers are never repaired. For `Limit` or `Allocation`, discard the attempt and keep the original. A successful size observation does not guarantee commit capacity. A malformed stream may already fail at session load before reservation.

## Document GLOB history errors (C05)

[Document creation and history](API.md#document-glob-history-and-save-as-c05) preserve the current revision, selection, history, pending state and published reader on failure. Attempted validation can consume internal session generation tokens. No operation authorizes overwriting the original or an existing destination.

| Error | Cause and recovery |
|---|---|
| `NoDocument`, `StaleRevision`, `Edit(NoActiveFile)` | Open a supported active plugin, obtain the current revision and resolve fresh handles. |
| `Creation(DraftNotClean)` | Applied history or a pending creation conflicts with the operation. Undo the creation or save and reopen a verified copy before editing further. |
| `Creation(reason)` | See [C04 errors](#transactional-glob-creation-errors-c04). The same errors apply to `commit_glob_with_floor`. Floors cannot mask successor overflow. `output_len` is infallible. For `Session` on create, undo or redo, release retained views or provide enough generation and byte capacity, then retry. |
| `Edit(UsageNotRebuildable)`, `Edit(HistoryLimit)`, `RevisionExhausted` | Use a clean supported input without usage evidence and allow one history step. Preserve the draft if a counter is exhausted. Never wrap. |
| `SourceBudgetExceeded` | The result size exceeds the bytes remaining after retaining the original. Use a smaller supported input or increase the source budget. |
| `Edit(NoHistory)`, `Edit(InvalidStepCount)`, `Edit(InsufficientHistory)` | Check the active undo and redo depths. A creation is exactly one step. |
| `Save(Binding)` | Original file identity, absolute path, publication coherence or byte verification failed. Investigate replacement or mutation. Never substitute an unverified memory copy. |
| `Save(Cancelled)` | The staged checkpoint declined publication. Direct `save_copy_checked` returns `ck_save::Error::Cancelled`. Cleanup is attempted. Retry explicitly with a new destination. |
| `Save(Output)`, `Save(Budget)`, `Save(Io(_))`, other save errors | Existing save checks apply. Use a new safe directory, sufficient budget and a filesystem supporting hard links. A competing destination is preserved. Inspect staging debris in the private workspace after failure. |
| `ReopenFailedAfterSave` | Publication succeeded but strict reopen failed or was cancelled. The saved output remains. Inspect the nested error, including `SourceLoad` for unknown locality, `Save(Mismatch)` for changed bytes or `Cancelled`. Keep the original draft until verified. |

## Headless GLOB workflow (C06)

An unhandled [script](API.md#headless-glob-workflow-c06) error exits 1 with `phase=DocumentScript`, one-based line and cause on stderr. Commands after the fault never run. Keep Save As last and use a new directory. A failed mutation then produces no output file. Previous successful saves remain. Diagnostic `expect_err` explicitly handles an expected failure and continues.

| Error | Cause and recovery |
|---|---|
| `InvalidSelection` | Check argument count, revision syntax, owner/local ID and eight hexadecimal digits without a prefix. For `new-esp header` or `new-esp seed`, correct the ESP leaf, EDID or finite value according to the nested builder error. |
| `UnsavedChanges`, `NoDocument`, `StaleRevision` | Save pending work before a new synthetic open. Open a supported document and use its current generation and edit sequence. |
| `Creation`, `Edit`, budget or binding errors | Follow [C05 recovery](#document-glob-history-errors-c05). For `EditorIdCollision` choose a distinct EDID under ASCII case folding. For `DraftNotClean` finish and reopen the prior change before editing. |
| `FormNotFound`, `MalformedRecord`, `Edit(IncompleteSchema)`, `Edit(NotActiveOwnDefinition)` | Check the canonical namespace, local ID, active owner and typed framing. Stop on unsupported records. |
| `InvalidSelection` with `validate-glob` detail | The synthetic group layout, cursor, target EDID, raw ID or effective finite value failed its assertion. Inspect the input and current scalar projection. Do not publish until every expected field matches. |
| `SourceLoad`, `Save` | Use proven local storage for file input and a trusted writable workspace with a fresh directory for publication. Unknown locality remains a refusal. Synthetic memory commands cannot verify an on-disk plugin. |

## Staged incremental load and reload (C07)

The [staged session methods](API.md#staged-incremental-load-and-reload-c07) return `ck_session::Error { phase, detail }`. Use the structured phase and retain the diagnostic detail. Failure leaves the previous publication, generation and reader contents intact. A failed commit consumes the handle. Stage a fresh request after correcting the cause. Reading the staged generation and cancelling are infallible.

| Phase | Cause and recovery |
|---|---|
| Any callback boundary | False cancels staging with `cancelled at phase boundary`. No candidate is returned. Retry from the still-current view when ready. |
| Admission | No current view, stale or foreign base, non-memory publication, table or usage evidence, no incremental addition, insufficient generation/retained capacity or exhausted local counter. Reacquire the current view, use the full load path for unsupported profiles, release unused views or provision capacity. Never wrap generation counters. |
| Sources | Empty or oversized selection, invalid name, unproven source, missing absolute file origin, source byte limit, changed incremental prefix, absent or zero revision, stale replacement or reassigned revision on the same source. Check original bindings, preserve the exact prefix or use reload for intentional changes. Supply a new coherent source with advancing counters for a replacement. Never relabel unverified data. |
| Masters | Missing, cyclic, duplicate or colliding dependencies, invalid roles/slots or proposed order differing from the resolved plan. Inspect the reported dependency path and raw master name. Supply the complete valid order without rewriting MAST entries. |
| Keys through Validate | Existing [phase diagnostics](#open-phase-diagnostics) apply. Correct the source, limits or unresolved targets before retrying. A rejected build may consume an internal key-generation token. |
| Publish | Final charge or source check failed during staging, or identity, coherence or file-origin metadata failed at commit. Preserve the old reader, investigate replacement or mutation and obtain fresh trusted sources. The proposed local generation was not published. |

## Revision-bound reload (C14)

[Reload](API.md#revision-bound-reload-c14) uses the existing structured document errors. The script reports a line number and exits 1 on an unhandled failure. `expect_err` shows the retained state and continues only if the operation failed.

| Error | Cause and recovery |
|---|---|
| `InvalidSelection` on coordinates, `NoDocument`, `StaleRevision` | Supply decimal generation and sequence. Open first if closed. Bind the request to the current owner and exact revision, then review the selection and draft again. These checks precede source access. |
| `InvalidSelection` on arguments | Check phase spelling, active filename and count, paths, selection size and names. Script option validation follows the coordinate check and precedes command execution. |
| `UnsavedChanges` | Preserve or save the draft. Authorize discard explicitly only if replacing all changes is intended. The flag cannot override a stale token. |
| `SourceLoad`, `SourceBudgetExceeded`, `RevisionExhausted` | Check file availability, strong local identity, coherence, size and configured limits. Unknown storage stays refused. Do not wrap exhausted counters or bypass provenance checks. |
| `OpenFailed { phase, detail, diagnostics }` | Admission requires space for held readers and the candidate. Release unused views or configure sufficient capacity. Check the complete master-first selection at Masters. The compatibility profile can report Links / missing base before master resolution. Inspect candidate diagnostics on decode, link or validation failure. A Publish failure can mean the staged file origin changed. Obtain fresh trusted inputs and retry. |
| `Cancelled { phase, diagnostics }` | A flag or requested phase stopped the candidate, including at Publish. The old revision remains valid. Retry with a fresh cancellation control. |
| `StaleHandle`, `StaleCursor`, `StaleRevision` after success | Obtain the new revision, resolve stable names and local IDs again and start pagination afresh. A close leaves no published document. |

The [observed session method](API.md#revision-bound-reload-c14) shares [C07 session errors](#staged-incremental-load-and-reload-c07). A callback declining Prepared, Linked, Strings or Validated reports PrepareStore, Links, Strings or Validate respectively. No replacement view is published on failure. Source disappearance does not guarantee that the old pinned bytes still match a live path. Normal save-time verification remains mandatory.

### C15 / A04: active master list

- No open document: `NoDocument`. Wrong owner, generation or edit sequence:
  `StaleRevision`; obtain the current revision and query again.
- An open document **without** an active file is a successful read-only result,
  not an error. For an already accepted but nonordinary active role (e.g. a
  light ESP), the query returns `Unsupported(ActiveMasterListRole)`. For
  absent or unreadable retained TES4/MAST facts: `InvalidQuery("active TES4
  master metadata unavailable")`. Neither error is an empty master list.
- Selection/open/reload errors are unchanged: `InvalidSelection` for multiple
  actives or an absent named active; `OpenFailed` with phase `Masters` for
  missing, malformed or cyclic MAST names, a prohibited base/ESM active role,
  or wrong supplied reload order. Correct the selection/header or order before
  retrying. A refused reload, including a failed `discard` candidate, does not
  replace the published revision or discard its history. Strict file source
  checks still run first; `SourceLoad` is **not** a master-policy result.

### C16 / A05 identity planning errors

- `NoDocument` / `StaleRevision`: open a document or obtain its current
  owner-specific revision; old or foreign tickets do not authorize work.
- `OwnForm(Reserved)`: release the current live ticket or wait for its
  owner. C04 creation reports its existing `Creation(Reserved)` in this case.
- `OwnForm(UnsupportedPlugin)`: no active file or unsupported flags/header;
  the underlying key proposer can also report `Proposal(NotEditableEsp)`.
- `OwnForm(SourceMismatch)`: inputs do not match the registry's exact
  published load order, raw names, identities, roles, revisions, or
  publication coherence. `Save(Binding)` from document file verification
  means a pinned source was changed/replaced/unprovable.
- `OwnForm(IncompleteOccupancy)`: incomplete ingest, unkeyed records or
  ambiguous own definitions. No identity is promised in these conditions.
- `OwnForm(Binding)`, `OwnForm(Allocation)`: registry/TES4/master/slot
  consistency, validated plan reconstruction, or bounded storage failed.
  Reopen a validated selection.
- `OwnForm(Proposal(...))` propagates ck-keys invalid cursor, unconfirmed
  range, namespace exhaustion, or key validation. A maximum free local is
  permitted for a planning-only lease; occupied maximum is exhausted.
- `Document::cancel_own_form` and `Editor::cancel_own_form` return
  `Err((error, ticket))` on wrong-owner, stale-revision, or source-drift
  refusals (`NoDocument`, `StaleRevision`, `Save(Binding)`, or
  `OwnFormError::SourceMismatch`) without dropping the ticket or releasing
  the owning lease. Drop the returned ticket explicitly to abandon it after
  handling the refusal.
- `EditorOwnReservation` validation rejects foreign/stale editor revisions
  as `OwnFormError::StaleRevision` and failed source coherence as
  `OwnFormError::SourceMismatch`. Refusals never touch source bytes,
  histories, or the cursor. New revisions invalidate previous leases.

### C17 declared-master ESP

[Initialization](API.md#c17--a06-initialize-an-ordinary-esp-with-declared-masters) preserves the original document. The script reports line and error and exits 1 on an unhandled refusal. Use the structured variant and phase. Detail strings provide diagnostics.

| Result | Cause and recovery |
|---|---|
| `NoDocument`, `StaleRevision`, `UnsavedChanges` | Open a read-only selection, obtain its current revision and resolve pending work separately. There is no discard flag. |
| `InvalidSelection` with `init-esp` detail | Check syntax, count, inactive selection and unsupported master role, flags or TES4 metadata. Use exact published raw names, preserve order and choose a new destination. Header errors include SelfMaster, DuplicateMaster, unsupported extension, invalid name and OutputLimit. Masterless creation remains available via new-esp. |
| `OpenFailed { phase, detail, diagnostics }` | The isolated candidate could not load. Include all dependencies and check master order, stage limits, keys and resolved targets. Missing dependencies fail at Masters. Cycles are refused by the original selection loader. Compatibility mode may require its exact base. Diagnostics record started phases. |
| `OwnForm`, `Edit`, `Save(Mismatch)` | The fresh active role, complete occupancy, verified proposal, bytes or reload projection could not be established. Stop and inspect the selection. |
| `Save(Binding)`, `Save(Budget)` | A pinned identity, revision, canonical filename or file content changed, or the source budget was exceeded. Reload trusted inputs or reduce the selection. |
| `Cancelled`, `Save(Cancelled)` | Cancellation at a private phase or the save checkpoint. Retry with fresh control after checking the workspace. |
| `Save(Output)`, `Save(Io)`, `Save(Reload)`, `Save(Unsupported)` | Check the workspace, plain leaf names, available space, supported inputs and verifier limits. Existing directories and outputs are never replaced. Inspect any residual staging files after I/O failure and use a fresh destination. |

### C18 GLOB duplicate and override

[Both operations](API.md#c18-glob-duplicate-and-override) leave the published view, current revision, selection and history unchanged on refusal. A failed internal reservation is released. An existing caller reservation remains owned by the caller. CLI errors stop the script with nonzero status unless explicitly asserted by `expect_err`.

| Error | Cause and recovery |
|---|---|
| `NoDocument`, `StaleRevision`, `StaleHandle`, `FormNotFound`, `InvalidSelection` | Reopen if needed. Resolve the source by owner and local ID in the current revision. Supply an EDID only for duplicate. |
| `Creation(DraftNotClean)`, `Edit(HistoryLimit)`, `Edit(UsageNotRebuildable)` | An applied operation, disabled history or supplied usage blocks replacement. Use a clean supported draft with history enabled. Undo an applied addition before retrying. |
| `OwnForm(Reserved)`, other `OwnForm` | Release the live lease. For role, binding, occupancy or proposal errors check C16 inputs and use a regular active ESP. Missing masters can already fail at open. |
| `Creation(Binding)`, `Creation(SourceMismatch)`, `Save(Binding)` | Owner absent from exact declarations, wrong order, mismatched basename, changed identity or bytes. Reload a verified set. Never substitute a session index for a MAST ordinal. |
| `Creation(UnsupportedPlugin)`, `Creation(UnsupportedLayout)`, typed inspection errors | Use the documented standalone ESM with an empty C17 child or the [C22 growth subset](#c22-declared-glob-growth). A previously overridden parent cannot be selected as the source. Preserve unsupported files untouched. |
| `Creation(EditorIdCollision)`, `Creation(Candidate(InvalidEdid))`, `Creation(Candidate(NonFiniteFltv))` | Select distinct valid names and finite source data. The same serializer checks existing parent records. |
| `Creation(Limit)`, `SourceBudgetExceeded`, `RevisionExhausted` | Check input count, per-file and combined image limits. Start a fresh document if counters are exhausted. |
| `Cancelled`, `Creation(Session(...))`, `Creation(Verification)` | Check the failed phase, retained generations and load limits. Retry cancellation with fresh control. Stop on a mismatched identity or winner. |
| `Save(Cancelled)`, `Save(Io)`, other Save As failures | Check original pins and choose a new private output directory. Retry the existing pending change without reapplying it. |

## GLOB EDID candidate errors (C20)

[Candidate generation](API.md#glob-edid-candidate-c20) returns `GlobEdidError` without partial output or source mutation.

| Variant | Cause and recovery |
|---|---|
| `UnsupportedHeader` | Require GLOB, internal version 131 and flags zero. Keep other records read-only. |
| `InvalidLayout` | The header is truncated, the declared size differs, the record exceeds 296 bytes or the exact two short fields are absent, misordered, malformed, extended or followed by more data. Verify the complete original record span. Never trim unknown bytes to force acceptance. |
| `InvalidSourceEdid` | The original field lacks a single final NUL or fails the bounded ASCII policy. Keep it unchanged. |
| `InvalidReplacement` | Supply 1–255 ASCII letters, digits or underscores without a NUL. |
| `OutputLimit` | The result or reserved capacity exceeds the lower of the caller budget and 296 bytes. Choose a shorter valid name or check the available budget. |
| `SizeOverflow` | A length calculation or narrowing failed. Stop and check the input and implementation bounds. |
| `AllocationFailed` | Output reservation failed. Retry only when memory is available. |

### C22 declared GLOB growth

[Growth](API.md#c22-declared-glob-growth) retains the [C18 refusals](#c18-glob-duplicate-and-override). Document wraps candidate errors in `Creation`. Open or C16 may reject invalid sources earlier. On refusal retain the previous publication and history.

| CreateGlobError | Recovery |
|---|---|
| `Binding`, `UnsupportedPlugin` | Check regular roles, exact revisions, identities, occupancy, declared owner and order. Reopen the verified selection. |
| `UnsupportedLayout` | Check parent counts, one flat group, sequential own locals, cursor, prior override payloads and record framing. Choose an unoverridden parent. Leave unsupported files intact. |
| `EditorIdCollision`, `Candidate` | Supply a unique valid duplicate name and check finite parent bits. Overrides retain the original EDID. |
| `Limit`, `Allocation` | Keep four inputs or fewer and at most 1024 bytes per image, including the result. Check available memory and combined document budget. |
| `Verification` | Stop on changed prior records, stale bindings, wrong record bytes or logical winner. Do not reuse the candidate. |

### C23 GLOB EDID edit

[Document and CLI](API.md#c23-glob-edid-edit) report candidate errors as `GlobEdid(CreateGlobError)` or `error=GlobEdid reason=…`. The byte helper returns the inner error directly. Refusal retains the publication, selection and history. No edit command writes a file.

| Result | Cause and recovery |
|---|---|
| NoDocument, StaleRevision, StaleHandle, FormNotFound, InvalidSelection | Open first, resolve the active own key again and supply the current revision and exact CLI arguments. |
| DraftNotClean, Reserved, Edit(HistoryLimit), Edit(UsageNotRebuildable) | Save and reopen cleanly or undo, release any live lease, enable history and open without usage. Edit errors are top-level. |
| UnsupportedPlugin, UnsupportedLayout, Binding, SourceMismatch, Candidate | Require the documented ordinary ESP, exact selected pins and basename, canonical parent and child headers, group, counts, owner and fields. Exclude overrides as targets. Preserve unsupported inputs. Open may refuse malformed sources earlier. |
| Edid(InvalidReplacement), EditorIdCollision | Use 1–255 ASCII letters, digits or underscores without NUL. Choose a name distinct ignoring ASCII case from every other definition including selected ESMs. Resolve existing duplicates first. Other Edid reasons follow [C20](#glob-edid-candidate-errors-c20). |
| Limit, Allocation | Check source count and lengths, combined pinned plus output budget and 1024-byte image ceiling. Shorten the name or free memory before retry. |
| Verification, Session, RevisionExhausted | Candidate reload, identity or diagnostic checks failed, or a document counter exhausted. Retain the original, investigate and reopen in a fresh document. RevisionExhausted is top-level. |
| Cancelled, Save(Binding), SourceLoad | Clear cancellation and retry with the current revision. Reopen trusted unchanged sources on supported storage after a physical mismatch or strict open refusal. A no-op checks cancellation at Publish. Use existing Save As recovery for separate output failures. |

### C24 atomic GLOB EDID pair

[Document, byte helper and CLI](API.md#c24-atomic-glob-edid-pair) retain the [C23 diagnostics and recovery](#c23-glob-edid-edit). Either stale or foreign handle gives StaleHandle in Document, and a wrong revision gives StaleRevision. Resolve both again in one current view. Duplicate keys and non-own targets give Binding. Supply distinct active definitions. EditorIdCollision includes equal folded final names, swaps and reuse of a departing name. Choose independent fresh names. Limit includes combined final growth after both replacements. Reduce the final length or increase source budget within the image ceiling. On any edit refusal both original records, revision, selection, cursors and history including redo remain current. Refresh stale selections and cursors after a successful change. A later Save As refusal keeps the entire draft for retry to a new destination.

## C26 bounded Save As

For [document scripts](API.md), an extra token, missing argument or any fifth token except literal `cancel=Publish` on `save_as` yields InvalidSelection. Correct the syntax. Refresh stale coordinates on StaleRevision. Save(Cancelled) means the staged copy was stopped before publication. Retry without the token against the unchanged revision. Earlier checks can still fail. For Save(Output) or occupied output choose a fresh safe leaf, for Save(Budget) or Save(Reload) check byte and verifier limits and input validity, and for Save(Binding) reconcile the changed file identities or bytes before retrying. Preserve foreign files and the working draft.

On `save_as_reopen` cancellation targets the subsequent open. ReopenFailedAfterSave identifies an already verified copy. Keep that path, inspect the inner cause and retry opening separately on supported storage. The old draft remains live. Never assume this error rolled back the saved output.

### C27 · Failed staging, retry and close

`ck_save::Error::Output`: invalid path component, directory/stage identity unavailable or changed, unexpected entry/type/link count or reparse point. `Mismatch`: stage length/bytes or logical projection do not match. `Io`: native create/write/sync/read/hard-link failure (including AlreadyExists for a previously used leaf or occupied final filename). `Reload`: staged candidate failed the independent verifier. `Cancelled`: checkpoint declined; cleanup is not guaranteed. On a final-name collision, cleanup of a proven stage does not clear the original AlreadyExists error or authorize reuse of that directory. Refusal never authorizes adopting or deleting questionable debris. Retain the source and current draft; use a trusted workspace and fresh unused leaf, resolve storage errors or budgets before retry. `PalError::IdentityUnavailable` can indicate an unverifiable directory/identity, including lack of the required strong Windows directory ID. `UnsavedChanges` retains history/selection; explicitly discard only if intended. `ReopenFailedAfterSave` already contains the committed output: inspect/use its report instead of retrying in that directory.

## C28 projection refusals

[Projection queries](API.md#c28-selected-projection-diagnostics) return NoDocument, StaleRevision or StaleHandle for closed, foreign or expired state. Open first, refresh coordinates and resolve the selection again in that document. For InvalidSelection or FormNotFound correct command arity, coordinates and owner/local key.

`NativeOnly` (unsupported), `Inactive` (no active winner) and `Blocked` (missing evidence) provide no current check. `LimitExceeded` gives field and slot counts. Select a supported bounded list. `Inconsistent` gives the first suspect slot or count boundary. Stop and inspect the original and draft. The script's `validate` maps all these outcomes to InvalidQuery with the diagnostic summary and exits 1 unless handled by expect_err. Use `diagnose` to inspect coverage. An unpublished blocked or unbound candidate remains OpenFailed at Validate with counts and bounded samples. Correct dependencies and references before reopening.

### C29 catalog search

`catalog_page_with_search`, `catalog` and `next` return `InvalidQuery` for bad winner bytes, unknown mode, mode without EDID or invalid [bounds](API.md#c29-catalog-search). Correct the input. Unknown valid plugins yield zero matches. Missing proof increments the skipped count during an EDID scan. Check typed inspection for malformed fields. Reopen verified sources on binding errors. Reduce page size on `ResultBudgetExceeded`.
Restore the normalized filters including mode and winner on `CursorFilterMismatch`. Failed continuations retain the cursor. With no cursor (`InvalidSelection`), a stale or foreign revision (`StaleRevision`) or cursor (`StaleCursor`), restart on the current revision. Resolve stale or foreign selections (`StaleHandle`) by owner and local ID.

### C30 bounded EDID edit

[set_edid and set-edid](API.md#c30-bounded-edid-edit) reuse [C23 errors](#c23-glob-edid-edit), including the GlobEdid wrapper for KYWD. No refusal publishes a draft. Resolve StaleRevision or StaleHandle again against the same open document. For DraftNotClean, Reserved or UsageNotRebuildable, reopen a clean supported copy, release the reservation or open without usage. For Cancelled retry from unchanged state. Restore the original verified input or open again on Save(Binding), Binding or SourceMismatch. Never retry with a substituted pin.

UnsupportedPlugin, UnsupportedLayout and Edid(UnsupportedHeader/InvalidLayout/InvalidSourceEdid) include missing coverage of any sibling, masters, overrides, flags, compression, light or localized files, wrong versions, group or HEDR mismatches, unknown fields, extended sizes and invalid source encoding. Keep such inputs read-only. EditorIdCollision includes pre-existing folded duplicates even for a no-op. Resolve these separately or choose an unused valid name for replacement collisions. For Edid(InvalidReplacement) use the C30 alphabet and bounds. For Limit, OutputLimit or source budget exhaustion shorten the result or increase the caller budget within the hard caps. Stop on arithmetic overflow, verification or allocation failure. Byte helpers return the corresponding inner errors without publication. CLI syntax errors use InvalidSelection or the existing revision and key parser errors.

### C31 typed scalar values

[Typed scalar operations](API.md#c31-typed-scalar-values) leave the draft and history unchanged on refusal.

- `NoDocument`, `StaleRevision`, `FormNotFound` or `Edit(UnknownForm)` require opening the intended plugin or resolving a new handle and revision from this document. Finish or discard an exclusive creation draft for `Creation(DraftNotClean)`.
- `InvalidSelection` covers CLI arity, invalid field, key, kind, encoding or range, a mismatch with the proven kind, or a nonfinite current or replacement float on write. Read the field first and supply the reported kind with a representable value. A successful nonfinite read exposes only the raw bits and an unavailable value. Inspect the source before considering a separate raw edit.
- The existing GLOB, GMST and KYWD proof errors apply. In particular `Edit(IncompleteSchema)` includes wrong families, missing fields, unsupported framing, non-ASCII GMST names and unproven or string DATA kinds. Inspect physical fields and select a supported target. A different numeric cast cannot authorize the write.
- For active ownership, usage, history, replay and revision limits see [BatchSetScalars](#batchsetscalars). Save As retains its existing source identity, locality and publication checks. Keep the original intact and use a fresh disposable output directory.

### C32 bounded FLST creation and ordered LNAM edits

[C32 FLST operations](API.md#c32-bounded-flst-creation-and-ordered-lnam-edits) return `Error::FlstEdit(ck_edit::FlstEditError)` (CLI `error=FlstEdit reason=...`) alongside existing document/save/reservation errors. Every refusal and no-op preserves the published view, revision, selection, history (including redo), and original bytes.

| Error | Cause and recovery |
|---|---|
| `NoDocument`, `StaleRevision`, `StaleHandle`, `FormNotFound`, `InvalidSelection` | Open the document, refresh coordinates, re-resolve handles in the current generation, and check CLI arity, decimal indices, `<ns>:<hex>` specs and `cancel=Publish`. |
| `FlstEdit(DraftNotClean)`, `Edit(HistoryLimit)`, `Edit(UsageNotRebuildable)` | Save and reopen cleanly or undo prior changes, enable at least one history step, and open without usage evidence. |
| `OwnForm(Reserved)`, `FlstEdit(Reserved)` | Release the live own-FormID reservation before retrying; a failed internal create reservation releases itself without disturbing an unrelated caller lease. |
| `OwnForm(UnsupportedPlugin)`, `FlstEdit(UnsupportedPlugin)`, `FlstEdit(SourceMismatch)`, `Save(Binding)` | Require a regular zero-flags non-localized active ordinary ESP with verified unchanged pinned sources and exact basenames. Reload verified inputs if a pinned file changed on disk. |
| `FlstEdit(NotActiveOwnDefinition)` | Target FLST is owned by a master, overridden, or not an active initial own definition. Select an active-owned FLST v131. |
| `FlstEdit(UnsupportedLayout)` | Active plugin lacks flat top-level group framing, exact `HEDR` count/version 1.0, or unique `FLST` group; or the FLST record is not uncompressed zero-flags v131 LNAM-only (e.g. contains `EDID`, unknown/extended fields, pre-existing duplicate targets, or builtin targets). Leave unsupported layouts read-only. |
| `FlstEdit(EmptyList)` | Creation passed zero targets, removal would delete the sole remaining slot of a 1-slot FLST, or the source FLST has zero slots. Supply at least one distinct valid target and retain at least one slot. |
| `FlstEdit(DuplicateTarget)` | Requested creation, insertion, or slot edit would produce duplicate `LNAM` targets, which lack affirmative native CK evidence. Supply distinct targets only. |
| `FlstEdit(InvalidIndex { index, max })` | Slot index exceeded `0..=len` for insert or `0..len` for remove/set. Re-read slot count and supply an in-bounds zero-based index. |
| `FlstEdit(UnsupportedTarget)` | Requested or pre-existing `LNAM` target is deleted (tombstone), ambiguous, blocked, inactive, overridden, compact/light, self-referential (`target == form`), or owned by a plugin absent from the active ESP's `MAST` table (or encodes prefix `>= 0xFE`). Select a unique active physical regular target in the active ESP or a declared master, and leave lists containing unsupported targets read-only. |
| `FlstEdit(FormIdCollision)`, `FlstEdit(Exhausted)`, `OwnForm(Proposal(Exhausted))` | Exact `HEDR.next_form_id` is already occupied on create (never skipped silently) or the 24-bit regular namespace cannot represent `cursor + 1` (`cursor >= 0x00FF_FFFF`). Stop allocation or inspect stale cursor/occupancy. |
| `FlstEdit(Limit)`, `FlstEdit(Budget { required, limit })`, `SourceBudgetExceeded`, `FlstEdit(Allocation)`, `RevisionExhausted` | Exceeded 256 slots (`MAX_FLST_SLOTS`), 65,536 active content records (`> 65,536` on any operation or `>= 65,536` before create), 16 MiB image ceiling, remaining `source_budget`, checked arithmetic bounds, memory reservation, or `u64` document/source counters. Reduce size, increase budget within bounds, or reopen cleanly. |
| `Cancelled`, `FlstEdit(Verification)`, `FlstEdit(Session(_))` | Cancelled at a phase boundary (including `Publish` on no-op `set_flst_slot`) or reloaded candidate failed prepublication verification or session admission/validation. Retry with fresh control after resolving the reported phase/detail. |

### C33 bounded MISC v131 EDID edit

`Document::set_edid` and CLI `set-edid` for `MISC` reuse [C23/C30 errors](#c30-bounded-edid-edit) (`Error::GlobEdid(CreateGlobError)` alongside existing document, edit, and save errors). Every refusal and no-op preserves the published view, revision, selection, history (including redo), and original source bytes.

- `NoDocument`, `StaleRevision`, `StaleHandle`, `FormNotFound`, `InvalidSelection`: open the document, refresh coordinates from the same document, re-resolve the active own handle, and verify CLI syntax (`set-edid <gen>:<seq> <owner>:<hex> <edid> [cancel=Publish]`).
- `GlobEdid(DraftNotClean)`, `GlobEdid(Reserved)`, `Edit(HistoryLimit)`, `Edit(UsageNotRebuildable)`: reopen a clean copy or undo prior edits, release any live `reserve_own_form` lease, configure `history_limit >= 1`, and open without usage evidence.
- `GlobEdid(UnsupportedPlugin)`, `GlobEdid(UnsupportedLayout)`, `GlobEdid(Binding)`, `GlobEdid(SourceMismatch)`, `Save(Binding)`: require a single masterless active regular zero-flags non-localized ESP with verified unchanged pinned sources and exact basename, exact native `TES4` v131 `HEDR(12)` 1.0 + `CNAM` + `INTV(4)` (bare `HEDR`-only refuses), exact count/cursor and consecutive own locals from `0x800`, and one flat top-level `MISC` group. Masters, multiple groups, `STAT` or other unsupported types, extra `TES4` subrecords (including `EDID`/`MAST`/`SNAM`), and substituted disk files fail closed.
- `GlobEdid(Edid(UnsupportedHeader | InvalidLayout | InvalidSourceEdid))`: every `MISC` record in the group must be uncompressed zero-flags v131 with exact ordinary (non-`XXXX`) `EDID`, `OBND(12)`, non-empty single-NUL `FULL` (no interior NUL), and `DATA(8)` and valid canonical source `EDID`. Any malformed or unverified sibling refuses both changing and no-op edits.
- `GlobEdid(Edid(InvalidReplacement))`, `GlobEdid(EditorIdCollision)`: supply 1–255 ASCII `[A-Za-z0-9_]` without NUL, distinct ignoring ASCII case from every sibling record (pre-existing folded duplicates refuse even on no-op).
- `GlobEdid(Limit)`, `GlobEdid(Edid(OutputLimit))`, `SourceBudgetExceeded`, `GlobEdid(Allocation)`, `RevisionExhausted`: result exceeded `1024` bytes, caller `max_bytes`, remaining `source_budget`, memory reservation, or `u64` revision/source counters. Shorten the name or adjust budget within bounds; start a fresh document on counter exhaustion.
- `Cancelled`, `GlobEdid(Verification)`, `GlobEdid(Session(_))`: cancelled at a phase boundary (including `Publish` on an exact no-op) or reloaded candidate failed prepublication verification or session validation. Retry with fresh `CancelControl` after inspecting the reported phase/detail.

### C34 bounded MISC v131 inventory value edit

`set_misc_value` and `set-misc-value` reuse [C33 document and structural errors](#c33-bounded-misc-v131-edid-edit). The builder returns `CreateGlobError` directly, wrapped as `Error::GlobEdid` by the document. This historical error name also covers the value operation. Refusal before publication preserves revision, selection, history, redo and original bytes.

- CLI `InvalidSelection` covers bad arity, signs, decimal points, exponents, non-digits and overflow. Use a current revision, exact owner and hexadecimal local ID followed by ASCII decimal digits in `0..=2147483647`. A negative Rust input gives `GlobEdid(Edid(InvalidReplacement))`.
- `GlobEdid(UnsupportedLayout)` includes a target DATA value with the high bit set or an unsupported record type. Leave it read-only. Ambiguous plugin names can fail at open (`OpenFailed`), and missing or ambiguous ownership, mismatched source identities and unsupported siblings must be resolved before retrying. Use a single verified C33 ESP. Reopen on changed disk pins (`Save(Binding)`). Refresh both revision and handle on `StaleRevision` or `StaleHandle`.
- `GlobEdid(Limit)` includes insufficient room for the entire unchanged-length candidate. Allow the original plus candidate source bytes within the budget. C33 history, lease, usage, allocation, verification, cancellation and counter errors retain their recovery steps. A later Save As or reopen failure follows the existing save contract. Check any reported saved destination before retrying.
