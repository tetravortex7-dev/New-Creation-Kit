# ck-io (Module 05 Source & Bounded Windows) Contract

Controlling specification: `ASTRA-FINAL-PLAN.md` (§3.2, §5.1, §5.2, §8.1, §9).

## Scope and Ownership

- **Library (`ck-io`)**: `#![forbid(unsafe_code)]`, zero third-party crates, depends only on local `ck-pal` and `ck-format`.
- **Abstractions**:
  - Read-only positional `ByteSource` trait with explicit `(offset, len)` reads (`read_exact_at`, `read_available_at`), short-read and `Interrupted` retry (bounded by `MAX_CONSECUTIVE_INTERRUPTS = 1024`), exact zero-length semantics, structured EOF/truncation/protocol errors, and cooperative `CancelToken` cancellation.
  - Concrete `MemorySource` (retaining its single `Vec<u8>` allocation directly without `Vec -> Arc<[u8]>` reallocation/copy, or borrowing a caller-supplied `Arc<[u8]>`; fallible `try_clone()` and `backing_capacity()`; public constructors restricted to pure caller-owned `from_vec`, `from_arc`, `from_slice` so external callers cannot forge file-origin metadata or `SnapshotCoherence`) and `FileSource` (explicit `close()` and `Drop` handle release; no `mmap`; no whole-file copy unless bounded snapshot policy requests it).
  - Caller-owned reusable `ReadWindow` with `WindowBudget` / `WindowBudgetTracker` (`BudgetLease` RAII), checked arithmetic and `u64 -> usize` conversion before fallible `try_reserve_exact` allocation, strict verification and lease accounting of **actual** `Vec::capacity()` (`allocated_capacity()` / `leased_bytes()`), full `(SourceGeneration, SourceInstanceId)` cache-domain binding, and overlap-preserving sliding refills strictly gated on strong immutability guarantees.
  - Module 01 integration (`walk_source`, `walk_source_for_publication`, `reconstruct_source_bytes`) driving `ck_format::PluginParser` over bounded windows with byte-identical output across memory, file, snapshot, and short-read sources and exact 2-boundary (pre/post) validation.
- **No CK runtime interference**: Holds zero extra handles inside CK, makes zero modifications to CKPE sharing policies, and neither modifies nor launches `CreationKit.exe`.

## Object Identity, Immutability Guarantee, and TOCTOU Limits

Every opened `FileSource` captures `(volume_serial, volume_serial_32, file_index_64, file_id_128, byte_len, modified_100ns, file_attributes, link_count, storage_locality, share_mode, path, generation, instance_id)` directly from the opened handle in a single open (no separate stat-then-open race).

### Metadata Alone Is NOT Content Proof

- `ImmutabilityGuarantee` explicitly separates:
  - `OwnedImmutableMemory`: exclusively owned immutable bytes in memory.
  - `StableHandleExcludedWriters`: live open handle under `ShareMode::AutonomousReadOnly` (`FILE_SHARE_READ`) on a positively confirmed `StorageLocality::LocalFixedDisk` regular file (`is_regular_disk_file == true`, `link_count <= 1`, `!is_reparse_point`, and 128-bit `file_id_128`). Never inferred from `FILE_TYPE_DISK` or `FILE_ID_INFO` alone.
  - `MetadataOnlyUnproven { reason }`: recorded metadata without strong immutability proof (`NonExclusiveSharing`, `NotRegularDiskFile`, `NonLocalOrUnknownStorage { locality }`, `MultipleHardLinks { link_count }`, `ReparsePointTarget`, `MissingStrongFileId`, `SyntheticOrCustomBackend`, or `HandleReleased`).
- **Handle release downgrade**: `FileSource::close()` drops the OS `File` handle and immediately downgrades `guarantee()` to `MetadataOnlyUnproven { reason: HandleReleased }` (`!is_strong_for_reuse()`). `FileSource::guarantee()` also defensively checks `self.file.is_none()`.
- **Strict publication validation**:
  - Public `validate_for_publication(source)` checks handle/path metadata **and** `validate_publication_coherence()`, failing closed (`SourceError::ImmutabilityUnproven`) on any `MetadataOnlyUnproven` source and on any `MemorySource` snapshot with `SnapshotCoherence::UnprovenOrigin`.
  - Internal `validate_source_metadata(source)` is crate-private and used solely for preparation paths (`prepare_reusable_source`) where `RequireGuaranteeOrSnapshot` explicitly decides to materialize a bounded snapshot.
- **Snapshot immutability vs. original coherence under shared writers**:
  - Copying bytes from an unproven/shared source (`ShareMode::SharedAll`, remote/unknown storage, multi-link) into a bounded `MemorySource` makes the copied bytes immutable *after* copy, but does **not** prove the copy captured a coherent single point-in-time original (a concurrent writer could tear bytes across chunks or overwrite in-place while restoring mtime).
  - `MemorySource::snapshot_coherence()` distinguishes `SnapshotCoherence::CoherentSource` from `SnapshotCoherence::UnprovenOrigin { reason }`, and only crate-internal snapshot construction can stamp file-origin snapshots.
  - `validate_for_publication`, `snapshot_coherent_within_budget`, `walk_source_for_publication`, and `ReusePolicy::RequireGuaranteeOrFailClosed` fail closed (`SourceError::ImmutabilityUnproven`) whenever coherence is unproven.
- `ReusePolicy`:
  - `RequireGuaranteeOrFailClosed`: reuses coherent `OwnedImmutableMemory` or `StableHandleExcludedWriters` without copying; fails closed with `SourceError::ImmutabilityUnproven` otherwise.
  - `RequireGuaranteeOrSnapshot { max_snapshot_bytes }`: borrows strong coherent sources; materializes a bounded owned `MemorySource` snapshot for unproven sources (checking `len <= max_bytes` and actual `Vec::capacity() <= max_bytes` without a second payload allocation).
  - `AlwaysBoundedSnapshot { max_snapshot_bytes }`: materializes a bounded snapshot and allows releasing the OS handle immediately.

### Cache-Domain Binding, Unproven Non-Caching, and Zero-Length Window Semantics

- Every `SourceIdentity` receives a process-unique monotonic `SourceInstanceId` in addition to the caller's `SourceGeneration`. Callers should allocate unique `SourceGeneration` values per cache domain via `SourceGenerationCounter`; `ReadWindow` enforces full `(SourceGeneration, SourceInstanceId)` identity on every API (`ensure_range`, `load_exact`, `contains_range`, `slice_range`) so switching between distinct sources can never leak stale bytes even if two sources reuse a `SourceGeneration`.
- **No cache or overlap reuse for unproven sources**: When `!source.guarantee().is_strong_for_reuse()` (e.g. `ShareMode::SharedAll`, remote/unknown storage, multi-link), `ReadWindow` disables cache hits (`contains_range` returns `false`, `slice_range` returns `Ok(None)`), disables overlap-tail reuse (`overlap_keep = 0`), validates handle state before and after fresh reads (`read_exact_at` and `ensure_range`), and always reads freshly from the source. `walk_source_inner` (`walk_source`, `walk_source_for_publication`, `reconstruct_source_bytes`) also resets `ReadWindow` at entry and exit whenever `!source.guarantee().is_strong_for_reuse()`, so repeated traversals with the same window never parse or reconstruct stale cached bytes after an in-place rewrite with restored mtime. External truncation (even to a size still exceeding the requested slice) fails closed with `StaleSource { reason: Truncated }`.
- `ReadWindow::ensure_range(source, offset, 0, cancel)` checks full source identity and cacheability **before** taking the zero-length fast path: it always returns `Ok(&[])` with zero data reads, clears stale bytes on source switch or unproven sources, and maintains exact binding to the current source.
- **Strict actual capacity budget**: `ReadWindow::new` and `ReadWindow::new_tracked` check real `Vec::capacity()` before and after `resize` against the effective budget limit; `new_tracked` accounts the exact `allocated_capacity()` in its `BudgetLease` (`leased_bytes() == allocated_capacity() as u64`).

### Stable Handle vs. Target-by-Name Validation

- `validate_handle()` re-inspects the **open OS handle** (`ck_pal::inspect_file_handle`) and detects `Truncated`, `Extended`, `ModifiedTimeChanged`, `ObjectIdentityChanged`, and `HandleClosed`.
- `validate_path_target()` probes the **target by path name** (`ck_pal::inspect_path`, retaining zero handle) and checks object identity (`volume + file_id`) **first**, before length and mtime. A replacement file with **identical byte length and identical 100ns mtime** produces a different `(volume_serial, file_id)` and is rejected as `StaleSource { reason: PathTargetReplaced }`.
- `validate_path_against_identity()` always returns `MetadataOnlyUnproven { reason: HandleReleased }` even when all metadata matches after handle release.

### Documented TOCTOU and OS Limitations

1. **Parent directory rename / mount replacement**: Windows `FILE_SHARE_READ` prevents deleting or renaming the opened file entry itself, not renaming an ancestor directory or swapping a junction above the file. `validate_path_target()` catches path divergence at check time, with a residual TOCTOU window after the final check.
2. **Pre-existing writable section mappings & raw volume/admin writes**: Windows `FILE_SHARE_READ` blocks new `GENERIC_WRITE` opens and rejects our open if a writer is already active, but cannot prevent writes through an already-established writable section mapping or raw volume writes.
3. **Remote / removable / cloud storage**: Detected via `GetFinalPathNameByHandleW(VOLUME_NAME_GUID)` + `GetDriveTypeW` + `FileRemoteProtocolInfo` + offline/recall attributes and conservatively downgraded to `MetadataOnlyUnproven`.
4. **In-place overwrite under `SharedAll` or post-close**: Metadata alone cannot prove unchanged bytes when a writer modifies in-place and restores `LastWriteTime`. `ReadWindow` never caches or overlaps bytes from `SharedAll`, and publication fails closed unless the source held an exclusive-writer guarantee.
5. **Non-Windows fallback**: `ck-pal/src/fallback.rs` sets `StorageLocality::Unknown` and `file_id_128: None`, so `ck-io` automatically downgrades to `MetadataOnlyUnproven`. Unix snapshots carry a weak device/inode pair and the observed hard-link count. Distinct pairs signal a changed target even at equal size and mtime; matching values are observations, not immutable identity or content proofs. See the [PAL contract](../ck-pal/CONTRACT.md#unix-regular-file-metadata-preview-only).

## C10 Linux file admission

The [Linux decision](../../API.md#c10-linux-file-admission) is an explicit refusal. The cross-platform `classify_open_file` describes metadata policy. Linux applies a separate restriction at concrete descriptor open, preserving every unproven reason and refusing any stronger classification because the PAL cannot exclude writers. This covers both share modes, path-based snapshot construction and window reuse. Closed handles still report `HandleReleased` for the guarantee.

Only the live Linux file path check adds [link-count transition detection](../../API_ERRORS.md#c10-linux-file-admission). A change on the same target between open and either preview boundary fails with the original generation. Handle-only reads and released-origin probes retain their previous semantics. A change reversed between probes can be invisible. The guard never promotes a matching observation. No verified Linux file class exists for this API. See [test setup](../../PORTABILITY.md#c10-linux-refusal-controls).

## Local Optimizations Applied & Cross-Module Proposals

### Applied Locally (with Evidence)

1. **Eliminated redundant traversal-boundary OS descriptor checks (`format_bridge.rs`)**: Extracted private `walk_source_inner` so `walk_source_for_publication` performs exactly 2 boundary `validate_handle` + 2 `validate_path_target` checks (pre + post) instead of 4 `validate_handle` checks, and `reconstruct_source_bytes` performs 2 instead of 3. Verified in `publication_walk_performs_exact_two_boundary_checks_not_four` (`validate_handle_calls() == 2`, `validate_path_calls() == 2`).
2. **Single-allocation bounded snapshots (`1x` peak memory)**: `MemorySource` owns its `Vec<u8>` directly (eliminating `Vec -> Arc<[u8]>` reallocation and memcpy), using fallible `Vec::try_reserve_exact` and verifying real `capacity() <= max_bytes`. Verified in `memory_source_keeps_backing_vec_without_second_allocation_or_copy` (`ptr_before == mem.as_slice().as_ptr()`, `backing_capacity() == len`).
3. **Zero-overhead hot path for strong sources**: `read_exact_at` skips per-read `validate_handle()` when `guarantee().is_strong_for_reuse()` is true, while enforcing handle validation on unproven (`SharedAll`) sources.
4. **Overlap-preserving sliding `ReadWindow`** for strong sources (`overlap_bytes_reused == 16`, `bytes_fetched == 112` vs `128`, `cache_hits == 1`, `bytes_fetched <= plugin.len()`).

### Broader Optimization Proposals (Deferred to Integrated Pipeline Review)

1. **Adaptive window sizing by consumer phase (hypothesis)**: Use small `4–16 KiB` windows for S0/S1 header scans (`TES4`/`MAST`) and `256–512 KiB` windows for S2 `ck-prep` full-file scans, avoiding over-allocating `512 KiB` buffers for small `< 64 KiB` ESP plugins.
2. **Zero-copy slice handoff into Modules 06/07 (hypothesis)**: Pass borrowed `&[u8]` directly from `ReadWindow` for in-window uncompressed records; reserve staging copies solely for cross-window records or decompression outputs (`ASTRA-FINAL-PLAN.md` §5.2 #3).
3. **Offset-sorted batched reads for random-access consumers (Modules 10/18, hypothesis)**: Sort disjoint byte spans by ascending offset to maximize `ReadWindow` hits and reduce disk seeks if integrated profiling shows random-read cost.
