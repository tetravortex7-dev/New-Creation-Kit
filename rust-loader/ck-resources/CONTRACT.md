# ck-resources (Module 10 Resources) Contract

Controlling architecture specification: `ASTRA-FINAL-PLAN.md` (§3.2, §5.1, §6.2, §7.1, §8.3, §9).

## Scope and Ownership

- **Library (`ck-resources`)**: `#![forbid(unsafe_code)]`, standalone Rust crate depending only on `ck-io` (Module 05), `ck-masters` (Module 02), and `flate2` (`zlib-rs` backend, already present in the offline cache from Module 06).
- **No native CK integration**: Holds zero CK hooks, zero C ABI, zero Win32 FFI, zero modification to game files, archives, INI files, or `CreationKit.exe`. Real Creation Kit retains its own native resolver.
- **Inputs**:
  - Lookup requests carrying `ResourceDomain`, `ResourceOperation`, validated `ResourcePath` (full raw + normalized path under `PathPolicyVersion`), and `LanguageTag`.
  - Catalog configuration carrying `ConfigVersion`, actual ordered attached archive list (`Vec<AttachedArchiveSlot>`), `TexturePolicy`, `FileEpoch`, active `LanguageTag`, `PrecedencePolicy`, optional `LoadOrderPlan` plugin order, and explicit `ResourceLimits`.
- **Outputs (`ResourceLookupOutcome` / `Result<_, ResourceError>`)**:
  - `Found(ResolvedResource)`: exact `ResourceOrigin`, verifiable `VerifiedByteRange` bound to Module 05 `(SourceGeneration, SourceInstanceId, ImmutabilityGuarantee)`, explicit `PolicyProvenance`, and full `LookupStamp`.
  - `NotFound(DefiniteAbsence)`: definite absence with `AbsenceReason`, searched provider counts, `LookupStamp`, and explicit `reusable_in_unchanged_space: bool`.
  - `Ambiguous(AmbiguousResource)`: explicit `AmbiguityReason` and all conflicting `CandidateDescriptor`s with zero silent winner selection.
  - `Err(ResourceError)`: structured error distinguishing invalid path/language, unsupported archive version/variant/feature, malformed archive/zlib boundaries, budget/cancellation, stale dependent results, and `ck-io` `SourceError` (including `StaleSource`, `ImmutabilityUnproven`, short-read/EOF, and handle closure).

## Evidence Reviewed From CKPE Sources

Reviewed exact repository paths at `bb4ae55cab2be70d99996630406ecaa2bb829c31`:

1. `CKPE.Fallout4/Src/EditorAPI/B/BSResourceArchive2.cpp`:
   - `Archive2::Initialize` enumerates `Data\*.ba2` into `g_arrayArchivesAvailable` and removes comma-separated trimmed names (`_stricmp`) from 5 `[Archive]` keys (`sResourceArchiveList`, `sResourceArchiveList2`, `sResourceArchiveMemoryCacheList`, `sResourceStartUpArchiveList`, `sResourceIndexFileList`), checking `CreationKitCustom.ini` first and falling back to `CreationKit.ini` when the custom value equals `<NONE>`.
   - `Archive2::HKLoadArchive` skips loading when `NoTextureLoad` is true and `StrStrIA(fileName, " - Textures") != nullptr`.
   - `Archive2::LoadPrimaryArchive` loads `"CreationKit - Textures.ba2"` once when `!NoTextureLoad`.
   - `Archive2::IsAvailableForLoad` compares against `g_arrayArchivesAvailable`.
2. `CKPE.Fallout4/Src/Patches/CKPE.Fallout4.Patch.BSArchiveManagerModded.cpp`:
   - `LoadTesFile` deduplicates console output via `g_SelectedFilesArray`, then attempts `AttachBA2File(stem + " - Main.ba2")` and (unless `NoTextureLoad`) `AttachBA2File(stem + " - Textures.ba2")` before calling `TESFile::LoadTESInfo`.
   - Patch comments note BA2 v1 vs v8 and PlayStation GNF removal; per `ASTRA-FINAL-PLAN.md` §6.2, this does not prove full compatibility across all real BA2 variants.

`ini.rs` models the documented INI exclusion and `LoadOrderPlan`-driven attachment candidate list (`AttachmentPlanProvenance::CkpeModdedDiscoveryModelNonResolver`). It explicitly does **not** claim native CK conflict precedence or idempotency of repeated `AttachBA2File` calls.

## BA2 Scope and Honest Verification Boundary

- **No real local `.ba2` files exist inside the agreed project worktree (`CKPE-Rust-Resources-20261227`)**, and no files outside the agreed workspace were searched or downloaded.
- Consequently, **real Fallout 4 v1/v8 BA2 verification is currently unavailable** and remains an explicit open verification gate. Synthetic test fixtures used in unit/integration tests are **not** claimed as proof against real game archives.
- Every opened `Ba2Archive` and resolved `ResourceOrigin::ArchiveEntry` carries `Ba2VerificationStatus::UnverifiedAgainstRealLocalSamples`.
- **Supported standalone BA2 scope**:
  - `BTDX` header (24 bytes) with `GNRL` archive type (36-byte entry records) and explicit name table (`name_table_offset != 0` when `file_count > 0`).
  - `Ba2SupportPolicy::GnrlV1AndV8` (v1 and v8) or `Ba2SupportPolicy::GnrlV1Only` (v1 only).
  - Uncompressed entries (`packed_size == 0`) and single-entry zlib-compressed entries (`packed_size > 0`) decoded with strict bounded streaming verification (zlib header, no preset dictionary, exact consumed == `packed_size`, exact produced == `unpacked_size`, Adler-32 checksum, no trailing bytes).
- **Explicit unsupported statuses (fail closed)**:
  - `DX10`, `GNMF`, and any other non-`GNRL` 4CC -> `ResourceErrorKind::UnsupportedArchiveVariant`.
  - Versions outside `Ba2SupportPolicy` (e.g., `0`, `2`, `3`, `7`, `9`) -> `ResourceErrorKind::UnsupportedArchiveVersion`.
  - Missing name table (`name_table_offset == 0` with `file_count > 0`) -> `ResourceErrorKind::UnsupportedArchiveFeature(MissingNameTable)`.
  - Duplicate canonical paths inside the same BA2 archive -> `ResourceLookupOutcome::Ambiguous` (`AmbiguityReason::DuplicateEntryInSameArchive`), never silently overwritten.

## Precedence Policy (No Assumed `loose > BA2` and No Filename Tie-Breaking)

- Default policy is `PrecedencePolicy::UnknownNativeCkOrder`:
  - `0` candidates -> `NotFound`.
  - `1` uncontested candidate -> `Found` (`PolicyProvenance::SingleCandidateUncontested`).
  - `2+` candidates -> `Ambiguous` (`AmbiguityReason::UnknownNativeCkPrecedence`) returning all candidates without choosing a winner.
- Explicit stream bindings resolve directly with `PolicyProvenance::ExplicitStreamDirect`.
- Standalone conflict resolution requires explicitly setting `PrecedencePolicy::StandaloneNonCk(StandalonePrecedencePolicy)` specifying `StandaloneSourceOrder` (`LooseBeforeArchives`, `ArchivesBeforeLoose`, `RequireSingleSourceKind`) and `ArchiveTieOrder` (`FirstAttachedWins`, `LastAttachedWins`, `AmbiguousOnMultipleArchives`).
- Every winner chosen under standalone precedence is tagged `PolicyProvenance::StandaloneNonCk { .. }`.
- Archive conflicts are **never** broken by archive filename; only the actual ordered attachment index (`attach_index`) is used when explicitly permitted.

## Invalidation, Freshness, and Negative Lookup Reuse

- Every lookup result embeds a `LookupStamp` recording `(catalog_epoch, unknown_mutation_epoch, file_epoch, config_version, language, texture_policy, archive_order_revision, plugin_order_revision, precedence_revision)`.
- Any change to language, config version, texture policy, precedence policy, plugin load order, archive attachment/detachment/order, loose sources/roots, or `file_epoch` immediately invalidates dependent results (`ResourceErrorKind::StaleResult`).
- `invalidate_unknown_mutation()` bumps `unknown_mutation_epoch` and `file_epoch`, performing full invalidation of all dependent positive, negative, and ambiguous results.
- `verify_resolution` and `read_resolved` additionally validate live `ck-io` `ByteSource` / `FileObjectIdentity` freshness (detecting file replacement with identical size and mtime, truncation, extension, deletion, handle closure, and `SharedAll` under `strict_publication`).
- `DefiniteAbsence::reusable_in_unchanged_space` is `true` **only** when the catalog has zero open filesystem `LooseDirectoryRoot`s and every attached source holds a strong `ImmutabilityGuarantee` (`OwnedImmutableMemory` or `StableHandleExcludedWriters`). Otherwise `verify_negative_lookup` fails closed with `NegativeLookupNotReusable`.

## Local Optimizations Applied and Cross-Module Proposals

### Applied Locally (Safe, Zero Hot-Path Bloat)

1. **Contiguous path arenas + sorted entry index in `Ba2Archive`**: All canonical and raw archive paths are stored in two flat `Vec<u8>` buffers indexed by `(u32 offset, u16 len)` with a sorted `Vec<u32>` lookup table. Eliminates per-entry heap `String` allocations and `HashMap` bucket overhead, performs zero-allocation binary search on lookup, and detects intra-archive duplicate paths deterministically.
2. **Bounded sliding `ReadWindow` for BA2 metadata parsing**: Uses `ck-io::ReadWindow` to scan entry and name tables sequentially instead of issuing one OS read per 36-byte entry and two reads per path string.
3. **Single-allocation streaming zlib inflate**: Reads compressed BA2 entries into a fixed 8 KiB stack buffer directly into `flate2::Decompress` -> single pre-sized output `Vec<u8>`, avoiding a second heap buffer for compressed input.
4. **Early texture-policy filtering**: Skips `" - Textures"` archives (under `NoTextureArchives`/`DisableTexturesDomain`) and short-circuits `ResourceDomain::Textures` (under `DisableTexturesDomain`) before probing sources.

### Cross-Module Optimization Hypotheses (Deferred to Integrated Review, No Speedup Promises)

1. **Reusable `ReadWindow` and `flate2::Decompress` state across sequential archive reads (Module 11 `strings`)**: Hypothesis — reusing one decoder instance across `.STRINGS`/`.DLSTRINGS`/`.ILSTRINGS` reads avoids repeatedly allocating ~48 KiB zlib state per entry; trade-off is passing explicit mutable scratch context rather than `&self`.
2. **Offset-sorted batch archive reads**: Hypothesis — when extracting multiple entries from the same BA2 archive, sorting by ascending `data_offset` may improve OS page-cache / `ReadWindow` sequentiality; trade-off is reordering read work before mapping back to caller order.
3. **Case-insensitive membership index for `Archive2::IsAvailableForLoad` (`ASTRA-FINAL-PLAN.md` §7.1 #3)**: Deferred to a separate branch (`feat/rust-loader-archive-membership`) only if native profiling justifies it; linear scan over a small list may already be negligible.
