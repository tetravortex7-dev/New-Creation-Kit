# ck-io (Module 05 Source & Bounded Windows) Contract

Controlling specification: `ASTRA-FINAL-PLAN.md` (§3.2, §5.1, §5.2, §8.1, §9).

## Scope and Ownership

- **Library (`ck-io`)**: `#![forbid(unsafe_code)]`, zero third-party crates, depends only on local `ck-pal` and `ck-format`.
- **Abstractions**:
  - Read-only positional `ByteSource` trait with explicit `(offset, len)` reads (`read_exact_at`, `read_available_at`), short-read and `Interrupted` retry (bounded by `MAX_CONSECUTIVE_INTERRUPTS = 1024`), exact zero-length semantics, structured EOF/truncation/protocol errors, and cooperative `CancelToken` cancellation.
  - Concrete `MemorySource` (immutable `Arc<[u8]>`, optional originating `FileObjectIdentity`) and `FileSource` (explicit `close()` and `Drop` handle release; no `mmap`; no whole-file copy unless bounded snapshot policy requests it).
  - Caller-owned reusable `ReadWindow` with `WindowBudget` / `WindowBudgetTracker` (`BudgetLease` RAII), checked arithmetic and `u64 -> usize` conversion before fallible `try_reserve_exact` allocation, source-generation binding, and overlap-preserving sliding refills.
  - Module 01 integration (`walk_source`, `walk_source_for_publication`, `reconstruct_source_bytes`) driving `ck_format::PluginParser` over bounded windows with byte-identical output across memory, file, snapshot, and short-read sources.
- **No CK runtime interference**: Holds zero extra handles inside CK, makes zero modifications to CKPE sharing policies, and neither modifies nor launches `CreationKit.exe`.

## Object Identity, Immutability Guarantee, and TOCTOU Limits

Every opened `FileSource` captures `(volume_serial, volume_serial_32, file_index_64, file_id_128, byte_len, modified_100ns, file_attributes, link_count, share_mode, path, generation)` directly from the opened handle in a single open (no separate stat-then-open race).

### Metadata Alone Is NOT Content Proof

- `ImmutabilityGuarantee` explicitly separates:
  - `OwnedImmutableMemory`: exclusively owned immutable bytes in memory.
  - `StableHandleExcludedWriters`: open handle under `ShareMode::AutonomousReadOnly` (`FILE_SHARE_READ`) on a local regular disk file with `link_count <= 1`, `!is_reparse_point`, and a 128-bit `file_id_128`.
  - `MetadataOnlyUnproven { reason }`: recorded metadata without strong immutability proof (`NonExclusiveSharing`, `MultipleHardLinks`, `ReparsePointTarget`, `MissingStrongFileId`, `SyntheticOrCustomBackend`, or `HandleReleased`).
- `ReusePolicy`:
  - `RequireGuaranteeOrFailClosed`: reuses `OwnedImmutableMemory` or `StableHandleExcludedWriters` without copying; fails closed with `SourceError::ImmutabilityUnproven` otherwise.
  - `RequireGuaranteeOrSnapshot { max_snapshot_bytes }`: borrows strong sources; materializes a bounded owned `MemorySource` snapshot for unproven sources (or fails with `BudgetExceeded` before allocating if `len > max_snapshot_bytes`).
  - `AlwaysBoundedSnapshot { max_snapshot_bytes }`: materializes an immutable snapshot within budget and releases the OS handle immediately (suitable when holding an open handle would interfere with external save/rename).

### Stable Handle vs. Target-by-Name Validation

- `validate_handle()` re-inspects the **open OS handle** (`ck_pal::inspect_file_handle`) and detects `Truncated`, `Extended`, `ModifiedTimeChanged`, `ObjectIdentityChanged`, and `HandleClosed`.
- `validate_path_target()` probes the **target by path name** (`ck_pal::inspect_path`, retaining zero handle) and checks object identity (`volume + file_id`) **first**, before length and mtime. A replacement file with **identical byte length and identical 100ns mtime** produces a different `(volume_serial, file_id)` and is rejected as `StaleSource { reason: PathTargetReplaced }`.
- `validate_path_against_identity()` always returns `MetadataOnlyUnproven { reason: HandleReleased }` even when all metadata matches after handle release, because an in-place overwrite with restored mtime cannot be disproved by metadata alone.

### Documented TOCTOU and OS Limitations

1. **Parent directory rename / mount replacement**: Windows `FILE_SHARE_READ` prevents deleting or renaming the opened file entry itself, but does not prevent renaming an ancestor directory or changing a symlink/junction above the file. `validate_path_target()` before publication catches path divergence at check time, leaving a narrow window between final check and external consumer action.
2. **Pre-existing writable section mappings & raw volume/remote FS**: Windows `FILE_SHARE_READ` blocks new `GENERIC_WRITE` opens and rejects our open if a writer is already active, but cannot prevent writes through an already-established writable section mapping, raw volume writes, or non-compliant remote SMB/network filesystems.
3. **In-place overwrite under `SharedAll` or post-close**: If a writer modifies bytes in-place without changing length and explicitly restores `LastWriteTime` via `SetFileTime`, metadata checks alone cannot detect the mutation. Callers requiring reuse across handle release or under non-exclusive sharing must either take a bounded immutable snapshot (and validate before/after copy) or perform explicit content verification in a future cache module (`ASTRA-FINAL-PLAN.md` §10).
4. **Non-Windows fallback**: `ck-pal/src/fallback.rs` provides portable metadata checks without 128-bit file IDs or Windows share-mode locks; `ck-io` automatically downgrades such handles to `MetadataOnlyUnproven { reason: MissingStrongFileId }` and fails closed unless snapshotted.

## Local Optimizations Applied & Cross-Module Proposals

### Applied Locally (with Evidence)

1. **Single-open identity capture**: `open_read_only` queries `GetFileInformationByHandle` + `GetFileInformationByHandleEx` on the already-open `File`, avoiding a redundant open/stat cycle per file.
2. **Overlap-preserving sliding `ReadWindow`**: `ReadWindow::ensure_range` preserves overlapping unread tail bytes via `copy_within` and fetches only the missing suffix, while cache hits serve directly from the caller buffer with zero OS reads. Verified in `window_reuse_overlap_slide_generation_isolation_and_budget_leases` (`overlap_bytes_reused == 16`, `bytes_fetched == 112` instead of `128`, `cache_hits == 1`) and `sliding_window_avoids_redundant_rereads_on_sequential_walk` (`bytes_fetched <= plugin.len()`, `read_ops <= ceil(len / win_cap) + 1`).
3. **Zero-copy borrow when guarantee holds**: `prepare_reusable_source` borrows `MemorySource` and autonomous `FileSource` directly without whole-file copying; zero-length `load_exact` performs zero OS calls.
4. **Checked fallible allocation**: All snapshot and window allocations validate budgets and arithmetic before `Vec::try_reserve_exact`.

### Broader Optimization Proposals (Deferred to Integrated Pipeline Review)

1. **Adaptive window sizing by file size & consumer pattern (hypothesis)**: Use a small window (e.g., `4–16 KiB`) for S0/S1 header-only scans (`TES4`/`MAST`), and `256–512 KiB` sequential windows for S2 `ck-prep` full-file scans, avoiding over-allocating `512 KiB` buffers for small `< 64 KiB` ESP plugins. Trade-off: caller passes policy hint; zero API break because `ReadWindow::new(capacity, budget)` already accepts caller-selected sizes.
2. **Zero-copy streaming slice handoff into Module 06 (`ck-decode`) & Module 07 (`ck-prep`) (hypothesis)**: For uncompressed records fitting within `ReadWindow`, pass `&[u8]` directly to Module 06/08 without staging copies; only records straddling windows or requiring decompression allocate from the bounded `ck-prep` slab/stitch budget (`ASTRA-FINAL-PLAN.md` §5.2 #3). Trade-off: requires ephemeral `RecordView` borrow lifetime enforcement in Module 07.
3. **Vectored/batched offset reads for random-access consumers (Module 10 BA2 / Module 18 save) (hypothesis)**: Once Modules 10 and 18 are implemented, sorting disjoint byte spans by ascending offset before issuing positional reads can reduce disk seeks and maximize `ReadWindow` reuse across nearby entries. Trade-off: only worthwhile if profiling in the integrated pipeline shows random-read latency is material; do not add speculative caching in Module 05.
