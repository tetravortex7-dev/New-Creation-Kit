# ck-decode (Module 06 Single-Record Strict Decode) Contract

Controlling specification: `ASTRA-FINAL-PLAN.md` (§3.2, §5.1, §5.2).

## Scope and Ownership

- **Library (`ck-decode`)**: `#![forbid(unsafe_code)]`, W=1 single-record strict decoder built on `ck-format` (01), `ck-io` (05), and offline `flate2` (1.1, `zlib-rs` 0.6.8 pure-Rust zlib-ng backend).
- **Single-executor memory ownership**: `RecordDecoder` owns one reusable `flate2::Decompress` (`zlib-rs` state), one reusable bounded `output` buffer, and one optional bounded `retained_original` buffer. No background threads, no global mutable state, no streaming hook into CK, and no C++ or CK integration.
- **Explicit session memory accounting (`DecoderMemoryAccounting`)**:
  - `working_decoder_bytes` (`ZLIB_DECODER_WORKING_BYTES = 48 KiB`, reserved via a dedicated `BudgetLease` on `RecordDecoder::with_budget_tracker` and held until `Drop`).
  - `output_buffer_capacity` (exact live `Vec::capacity()`, tracked via a single O(1) dynamic `BudgetLease` using `BudgetLease::try_grow` / `shrink_to` / `release` — no `Vec<BudgetLease>`).
  - `retained_original_capacity` (exact live `Vec::capacity()` when `retain_streamed_compressed_original` is enabled, tracked via a single O(1) dynamic `BudgetLease`).
  - `stack_chunk_buffer_bytes` (`STREAM_CHUNK_STACK_BYTES = 8 KiB` fixed stack buffer used during chunked source reads).
- **Synchronous lifetime & thread contract (`DecodedRecordView<'a>`)**: Borrows synchronously from the caller's `MemorySource` / `ReadWindow` and/or `&'a mut RecordDecoder` and carries `PhantomData<*const ()>` (`!Send`, `!Sync`), preventing cross-thread transfer or long-lived retention at compile time.
- **Zero-copy uncompressed fast path**:
  - `decode_from_memory_source` returns `DecodedPayloadKind::UncompressedBorrowed` pointing directly into `MemorySource::as_slice()` with zero allocation and zero copy.
  - `decode_from_source` returns `DecodedPayloadKind::UncompressedBorrowed` pointing directly into `ReadWindow` whenever `payload_span.len <= window.capacity()`.
  - When an uncompressed payload exceeds `ReadWindow::capacity()` (still within `max_single_record_bytes` and `max_decoder_buffer_bytes`), `RecordDecoder` reads directly from `ByteSource` into `output` (`DecodedPayloadKind::UncompressedBuffered`) and exposes that already-buffered slice in `OriginalPayload::Uncompressed { bytes: Some(body) }` so original reconstruction performs zero reread.

## Strict Envelope, Source Binding, and Zlib Rules

1. **Verified envelope & full 24-byte header binding**:
   - Public APIs never accept arbitrary `(SourceIdentity, &[u8])` or arbitrary `(win_start, &[u8])` pairs; `decode_from_walk_event` is crate-private and invoked only from internal `walk_and_decode_source*`.
   - `VerifiedRecordEnvelope::from_memory_source` and `VerifiedRecordEnvelope::from_source` validate envelope invariants (`header_span.len == 24`, contiguity, `payload_span.len == header.data_size`, checked bounds, non-compressed `TES4`, flag `0x0004_0000` parity, compressed stream bounds), read the actual 24-byte header at `header_span`, parse it via `ck_format::parse_record_header`, verify full 24-byte equality (`record_type`, `data_size`, `flags`, `form_id`, `timestamp`, `version_control_info`, `internal_version`, `unknown` -> `DecodeErrorKind::HeaderMismatch`), and verify the 4-byte LE prefix for compressed records.
   - `decode_from_memory_source` and `decode_from_source` verify `(SourceGeneration, SourceInstanceId, source_len)` and re-verify actual 24-byte header bytes (for `MemorySource` and for unproven `ByteSource` handles).
2. **Strict single RFC 1950 zlib stream (`zlib-rs` via `flate2::Decompress`)**:
   - Explicitly validates 2-byte RFC 1950 header (`CM == 8`, `CINFO <= 7`, `(CMF*256 + FLG) % 31 == 0`) and rejects preset dictionaries (`FDICT == 1` -> `PresetDictionaryNotSupported`).
   - Rejects invalid LZ77 back-reference distances before produced history even when Adler-32 matches hypothetical zero bytes (verified in both slice and 1-byte chunked modes).
   - Enforces `Status::StreamEnd`, Adler-32 checksum (`ChecksumMismatch`), exact produced bytes (`OutputSizeMismatch` / `OutputSizeExceeded` via 1-byte stack probe), and exact consumed bytes (`TrailingCompressedBytes` for trailing garbage or concatenated streams).
   - Zero-length declared payloads (`declared == 0`) run full zlib validation via the 1-byte stack probe with zero heap allocation.
   - Malformed/zlib errors are never downgraded into `Opaque` subrecords.
3. **Cooperative cancellation**:
   - Checked before I/O, between chunks, across long in-memory slices (`stream_chunk_bytes` granularity when `cancel.is_some()`, zero overhead when `cancel.is_none()`), after final successful reads/decompression/subrecord checks, and immediately before invoking `on_record` callbacks in `walk_and_decode_source*`.
4. **Separated stored-original retrieval vs. live-source validation**:
   - `reconstruct_held_original(max_bytes)`: pure in-memory reconstruction from retained `header` + `borrowed_raw_payload()` with zero source I/O (returns `OriginalBytesNotHeld` if streamed compressed original was not retained).
   - `reconstruct_original_from_memory_source(source, max_bytes)`: verifies `MemorySource` identity + length and emits exact original bytes without re-compression.
   - `reconstruct_original_from_source(source, cancel, max_bytes)`: always validates live source (`ensure_open`, `validate_handle`, `validate_path_target`, catching closed handles and same-length replaced files). If raw payload is already held (`UncompressedBorrowed`, `UncompressedBuffered`, in-window `Decompressed`, or streamed with `retain_streamed_compressed_original: true`), emits held bytes with **zero reread**. If not held, requires `ck_io::validate_for_publication(source)` before and after reading (failing closed on unproven/closed/replaced sources) and re-verifies header + prefix bytes.

## Reference Parity (`L`) & Limitations

- **Native L oracle:** tests/fixtures/l-w1 contains a 191-byte input and the exact four records emitted by CKPE-Load-Lab commit 2f3226e7c5f08819c28e2999430568d19ebfdb5d with zlib1.dll 1.3.2. The Rust test compares the sequence and all nine descriptor fields and every payload byte, including TES4, compressed and empty records. The larger source-model/digest test supplements this sample; it is not a native oracle. Error-status tests exercise the Rust contract, not both binaries.
- **Budget and allocation:** A decoder with a tracker reserves 48 KiB for pinned zlib-rs 0.6.8 backend heap (47,552 requested on the checked x86_64 GNU configuration). This is not a full RSS or stack bound: the 8 KiB streaming stack chunk, temporary stack state, allocator metadata and allocator failure inside the backend are separate. Tracker denial is recoverable; actual backend allocation failure is not guaranteed to return a DecodeError. On shared-budget denial, discard previous surplus buffer capacity and retry once before feeding any bytes to inflate.
- **Scope boundaries**: W=1 single-record decode only. Multi-worker bounded queues (`ck-prep`, Module 07), C++ FFI/CK streaming hooks, and full integrated E2E tests remain out of scope.

## Local Optimizations Applied & Broader Proposals

### Applied Locally (with Evidence)

1. **Switched to reusable `zlib-rs` backend (`flate2::Decompress`)**: Eliminates `miniz_oxide` streaming invalid-history acceptance while reusing inflate state across records via `reset(true)` with zero per-record state allocation.
2. **Eliminated redundant reread on buffered uncompressed reconstruction**: `decode_uncompressed_buffered` exposes its already-buffered `body` in `OriginalPayload::Uncompressed { bytes: Some(body) }`, cutting reconstruction I/O to 0 reads (verified by `source.read_calls()` regression).
3. **O(1) single dynamic `BudgetLease`**: Replaced `Vec<BudgetLease>` scans with a single `BudgetLease` (`try_grow` / `shrink_to` / `release`) in `ck-io`, eliminating auxiliary vector allocation and linear scans.
4. **Zero-overhead cancel path when `cancel.is_none()` + bounded cancel latency when `cancel.is_some()`**: Single-pass `inflate_slice` without cancel token; chunked zero-copy slicing (`stream_chunk_bytes`) when a `CancelToken` is attached.
5. **Single-pass optional original retention for streamed compressed records**: When `retain_streamed_compressed_original` is enabled, raw compressed bytes are copied during the streaming inflate pass with zero second read pass.

### Broader Optimization Proposals (Recorded for Integrated Review / `HYPOTHESES`)

1. **Adaptive high-water mark shrinking for `output` / `retained_original` in `ck-prep` (Module 07)**:
   - *Expected effect*: Prevents one rare 8–16 MiB record from pinning peak RSS across W=2/4 workers under the 32 MiB process budget (`ASTRA-FINAL-PLAN.md` §5.2).
   - *Trade-offs*: Occasional reallocation after outlier records; requires profiling record-size distribution on real `Fallout4.esm` before choosing shrink threshold.
2. **Direct-to-ring-slot inflate handoff for Module 07 (`ck-prep`)**:
   - *Expected effect*: Inflating directly into a pre-reserved `&mut [u8]` ring slot removes one final memcpy between worker and ordered consumer.
   - *Trade-offs*: Couples buffer ownership with Module 07 slot reservation lifecycle; defer to Module 07 design.
3. **Benchmarking `zlib-rs` vs `zlib1.dll` / `libdeflate` on real `Fallout4.esm` compressed records**:
   - *Expected effect*: Quantifies actual wall-clock inflate throughput vs `L`'s baseline (`1771.9 ms` W=1) before considering any native/SIMD codec changes.
   - *Trade-offs*: Requires host-side real fixture benchmarking; no unsupported speedup claims before measurement.
