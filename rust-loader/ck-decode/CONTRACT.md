# ck-decode (Module 06 Single-Record Strict Decode) Contract

Controlling specification: `ASTRA-FINAL-PLAN.md` (§3.2, §5.1, §5.2).

## Scope and Ownership

- **Library (`ck-decode`)**: `#![forbid(unsafe_code)]`, W=1 single-record strict decoder built on `ck-format` (01), `ck-io` (05), and offline pure-Rust `miniz_oxide` (0.9, `with-alloc`, `adler2`).
- **Single-executor memory ownership**: `RecordDecoder` owns one reusable boxed `InflateState` and one reusable bounded `Vec<u8>` output buffer. No background threads, no global mutable state, no streaming hook into CK, and no C++ or CK integration.
- **Synchronous lifetime-bound view (`DecodedRecordView<'a>`)**: Borrows synchronously from the caller's source slice / `ReadWindow` and/or `&'a mut RecordDecoder`. Compile-time borrow checking prevents overlapping views from aliasing the decoder's reusable buffer or escaping into long-lived registries.
- **Zero-copy uncompressed fast path**:
  - `decode_from_slice` returns `DecodedPayloadKind::UncompressedBorrowed` pointing directly into `source_bytes` with zero allocation and zero copy.
  - `decode_from_source` returns `DecodedPayloadKind::UncompressedBorrowed` pointing directly into `ReadWindow` whenever `payload_span.len <= window.capacity()`.
  - When an uncompressed payload exceeds `ReadWindow::capacity()` (still `<= max_single_record_bytes` and `<= max_decoder_buffer_bytes`), `RecordDecoder` reads directly from `ByteSource` into its pre-checked reusable buffer (`DecodedPayloadKind::UncompressedBuffered`) without intermediate window staging.

## Strict Envelope, Source Binding, and Zlib Rules

1. **Envelope & source binding**:
   - `VerifiedRecordEnvelope::bind(&SourceIdentity, &RecordEvent)` verifies `header_span.len == 24`, contiguity (`header_span.end == payload_span.offset`), `payload_span.len == header.data_size`, checked arithmetic and source bounds (`payload_span.end <= source_len`), non-compressed `TES4`, flag `0x0004_0000` agreement with `RecordPayload`, and compressed stream layout (`payload_span.len > 4`, `stream_span.offset == payload_span.offset + 4`, `stream_span.len == payload_span.len - 4`).
   - Every source-backed decode and original-record reconstruction verifies `(SourceGeneration, SourceInstanceId, source_len)` against the bound envelope (`DecodeErrorKind::SourceBindingMismatch` / `SourceLengthMismatch`).
   - Unproven sources (`!source.guarantee().is_strong_for_reuse()`) are validated via `validate_handle()` before and after reading and never served from window cache; publication walks (`walk_and_decode_source_for_publication`) fail closed via `ck_io::validate_for_publication`.
2. **Compressed record prefix (`0x0004_0000`)**:
   - Reads the actual 4-byte little-endian `u32` expected uncompressed length at `payload_span.offset..payload_span.offset + 4` and verifies equality with `CompressedEnvelope::declared_uncompressed_size` (`DecodeErrorKind::PrefixLengthMismatch`).
   - Rejects empty compressed streams (`EmptyCompressedStream`), truncated prefixes (`TruncatedCompressedPrefix`), and stream lengths exceeding `max_compressed_stream_bytes` (`CompressedStreamBudgetExceeded`).
3. **Pre-allocation cap & real capacity enforcement**:
   - Before any allocation or decompression, verifies `expected <= min(max_single_record_bytes, max_decoder_buffer_bytes)` and `usize` representability.
   - Uses fallible `Vec::try_reserve_exact`, then verifies **actual** `output_buf.capacity() as u64 <= cap_limit` before and after `resize`.
   - When configured with `ck_io::WindowBudgetTracker`, reserves exact capacity deltas (including allocator rounding) and holds `BudgetLease`s equal to `output_capacity() as u64`, releasing them on `release_output_buffer()` or `Drop`.
4. **Strict single RFC 1950 zlib stream**:
   - Explicitly validates 2-byte RFC 1950 header (`CM == 8`, `CINFO <= 7`, `(CMF*256 + FLG) % 31 == 0`) and rejects preset dictionaries (`FDICT == 1` -> `PresetDictionaryNotSupported`).
   - Inflates through a single reusable `Box<InflateState>` (`DataFormat::Zlib`, `MZFlush::Sync` on final chunk, `MZFlush::None` on intermediate chunks) with a 1-byte stack probe once `produced == expected` so EOB + Adler-32 trailer consumption works across arbitrary chunk splits (down to 1 byte) while catching any `(expected + 1)`-th byte (literal or LZ77 match) without over-allocating `output_buf`.
   - Enforces `MZStatus::StreamEnd`, exact Adler-32 checksum (`TINFLStatus::Adler32Mismatch` -> `ChecksumMismatch`), exact produced bytes (`OutputSizeMismatch` / `OutputSizeExceeded`), and exact consumed bytes (`consumed == stream_span.len`, rejecting trailing garbage or concatenated second zlib streams with `TrailingCompressedBytes`).
   - Zero-length declared uncompressed payloads (`declared == 0`) still run full zlib header, DEFLATE end-of-block, Adler-32, overflow, and trailing-byte validation using a 1-byte stack probe without heap allocation.
   - Malformed/zlib errors are never downgraded into `Opaque` subrecords. Subrecord validation (`ck_format::validate_subrecords` at base offset `0` for compressed bodies per §5.2 #5 and `payload_span.offset` for uncompressed bodies) runs strictly after decompression succeeds.
5. **Original representation for unchanged serialization**:
   - `DecodedRecordView::original()` preserves `OriginalPayload` (`payload_span`, `declared_uncompressed_size`, `stream_span`, and zero-copy borrowed `raw_payload` when resident in slice/window).
   - `reconstruct_original_from_slice` and `reconstruct_original_from_source` emit the exact original 24-byte `RecordHeader` + exact original raw payload (4-byte LE prefix + original compressed zlib stream, without re-compressing) within an explicit bounded `max_bytes` cap.

## Reference Availability & Limitations

- **Native reference `L/src/zlib_runtime.cpp:197-238`**: Outside the permitted workspace roots (`CKPE-Load-Lab` was not mounted in the allowed paths for this session) and therefore could not be read directly. All strict single-stream zlib invariants specified in `ASTRA-FINAL-PLAN.md` §5.1 (u32 LE prefix, pre-allocation cap, stream end, Adler-32 checksum, exact consumed/produced bytes, no trailing/concatenated streams, no preset dictionary, non-opaque error reporting) were implemented and verified via independent raw RFC 1950 byte vectors and `flate2` (`zlib-rs`) cross-oracle tests.
- **Scope boundaries**: W=1 single-record decode only. Multi-worker bounded queues (`ck-prep`, Module 07), C++ FFI/CK streaming hooks, and full integrated E2E tests are intentionally excluded.
- **No decompression of `TES4`**: Consistent with `ck-format` (01) and `ASTRA-FINAL-PLAN.md` §4.1 #2, compressed `TES4` headers are rejected (`CompressedTes4NotAllowed`).

## Local Optimizations Applied & Broader Proposals

### Applied Locally (with Evidence)

1. **Zero-heap-staging chunked streaming inflate**: When a compressed stream exceeds `ReadWindow::capacity()`, `decode_compressed_streamed` feeds `InflateState` in bounded stack chunks (`<= 8 KiB`, capped by `stream_chunk_bytes`) directly from `ByteSource`, avoiding an extra `compressed_len` heap allocation and copy while still supporting arbitrarily small windows (down to 1 byte, verified in `chunked_tiny_windows_and_small_chunks_match_slice_decode_byte_for_byte`).
2. **1-byte stack overflow/trailer probe**: Once `produced == expected`, the final EOB + Adler-32 verification (and `declared == 0` full validation) runs into a 1-byte stack array `[0u8; 1]`, allowing exact boundary capacity (`declared == max_decoder_buffer_bytes`) and zero heap allocation for `declared == 0` while catching `(expected + 1)`-th byte overflows immediately.
3. **Reusable decoder state + truncation without re-zeroing**: `Box<InflateState>` and `output_buf` are reused across records on the same executor; shrinking `output_buf` for a smaller subsequent record uses `truncate()` (zero memset) and clears on error so stale bytes are never exposed.
4. **Zero-copy uncompressed borrow**: `decode_from_slice` and in-window `decode_from_source` / `decode_from_walk_event` borrow `&[u8]` directly from input/window (verified by pointer equality in `uncompressed_zero_copy_borrow_slice_and_window_proof`).

### Broader Optimization Proposals (Deferred to Integrated Review / Module 07)

1. **Optional `zlib-rs` inflate backend behind a Cargo feature flag**:
   - *Expected effect*: ~2–4x higher inflate throughput on large compressed ESM records (SIMD Huffman/Adler-32; `zlib-rs 0.6.8` is already present in the offline Cargo cache and used as our independent test oracle via `flate2`).
   - *Trade-offs*: Introduces `unsafe` SIMD/pointer code inside the `zlib-rs` dependency; should be gated behind an opt-in feature and benchmarked on real `Fallout4.esm` records in Module 07 / integrated pipeline review while keeping pure-safe `miniz_oxide` as the default baseline.
2. **Non-wrapping single-shot inflate fast path (`TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF`) for in-slice records**:
   - *Expected effect*: Avoids the 32 KiB ring-buffer copy inside `InflateState` on large single-slice compressed records (hypothesis: 15–30% faster inflate on > 32 KiB payloads).
   - *Trade-offs*: Empirical testing during Module 06 showed `miniz_oxide::inflate::core::decompress` can return `HasMoreOutput` when `out_pos == out_buf.len()` on chunked EOB/trailer boundaries, so a safe single-shot fast path needs either `+1` byte slack when `expected < cap_limit` or fallback to `InflateState` at exact budget boundary.
3. **High-water mark / adaptive buffer shrinking in `RecordDecoder`**:
   - *Expected effect*: Prevents a single rare 8–16 MiB compressed record from pinning a 16 MiB `output_buf` permanently in a W=2/4 worker pool (`ck-prep`, Module 07) when typical records are < 4 KiB.
   - *Trade-offs*: Adds a soft-cap threshold (e.g., shrink back to 256 KiB after outlier records) trading occasional reallocations for much lower steady-state RSS under the 32 MiB process budget (`ASTRA-FINAL-PLAN.md` §5.2).
4. **Split-buffer / arena handoff for Module 07 (`ck-prep`)**:
   - *Expected effect*: Allowing `RecordDecoder` to inflate directly into a pre-reserved ring-slot slice (`&mut [u8]`) owned by `ck-prep` eliminates one final copy when W>1 workers hand decoded payloads to the ordered consumer.
   - *Trade-offs*: Requires careful slot-capacity pre-reservation before dispatch (`ASTRA-FINAL-PLAN.md` §5.2 #1); best designed directly when implementing Module 07.
