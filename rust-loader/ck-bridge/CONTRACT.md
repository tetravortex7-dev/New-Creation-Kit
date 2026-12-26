# ck-bridge (Module 04) Contract

Controlling architecture specification: `ASTRA-FINAL-PLAN.md` (§3.2, §7.1–7.4, §8.1, §9).

## Scope and Ownership

- **Rust library (`ck_bridge`)**: `crate-type = ["rlib", "staticlib"]`, pure `std` + local `ck-format` dependency (zero third-party crates, builds offline).
- **Unsafe boundary**: `#![deny(unsafe_code)]` at crate root; `#[forbid(unsafe_code)]` on `abi`, `flags`, and `session`. All `unsafe` is strictly isolated in `src/ffi.rs` for validated pointer reads/writes and slice creation.
- **No default CK activation**: Module 04 does not modify CKPE production sources, does not modify or run `CreationKit.exe`, does not inject patches or hook native functions, and does not claim native `LoadFileRecords`/`RecordView` consumption.
- **Zero double parse**: `extract_first_chunk_flags` reads at most the first 24 bytes via `ck_format::parse_raw_header(prefix, 0)`. It does **not** run whole-file `TES4` / `HEDR` / `MAST` parsing where the original consumer (`TESFile::GetTypeFile`) only reads raw chunk flags.
- **Zero cross-boundary allocation/free**: Caller allocates and owns input/output structs and the input byte slice; Rust stores session slots in a fixed-capacity (`MAX_SESSIONS = 16`) internal static table. Neither side ever frees memory allocated by the other.

## Target ABI, CRT, and Build Profile

- **Target platform**: Windows x64 MSVC (`x86_64-pc-windows-msvc`), Microsoft x64 C calling convention (`extern "C"`).
- **CRT alignment with `CKPE.Fallout4.vcxproj`**: `CKPE.Fallout4.vcxproj` (`Release|x64` and `Release-NoAVX2|x64`) specifies `<PlatformToolset>v143</PlatformToolset>` and `<RuntimeLibrary>MultiThreaded</RuntimeLibrary>` (`/MT`).
  - When linking `ck_bridge.lib` into an `/MT` MSVC host or future CKPE adapter, build `ck-bridge` with `RUSTFLAGS="-C target-feature=+crt-static"` on `x86_64-pc-windows-msvc` so both sides use static `libcmt.lib` without `LNK4098` CRT mismatch.
  - Verified `--print native-static-libs` for `rustc 1.100.1` (`x86_64-pc-windows-msvc` + `crt-static`): `kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib /defaultlib:libcmt`.
- **Panic profile**: Must be compiled with `panic = "unwind"` (Cargo default) so every `extern "C"` entry point catches Rust unwinds via `std::panic::catch_unwind` and returns `CK_BRIDGE_STATUS_FAULT` (`detail = CK_BRIDGE_DETAIL_PANIC_CAUGHT`). As noted in `ASTRA-FINAL-PLAN.md` §7.2, `catch_unwind` does not recover from `panic = "abort"`, Win32 SEH faults, invalid caller pointers, or unrecoverable OOM.
- **`GetLastError` / `errno` preservation**: The pure parsing path performs no Win32 or CRT I/O calls, preserving caller `GetLastError()` and `errno` across `ck_bridge_read_first_chunk_flags`.

## Fixed-Width C ABI Layout (`include/ck_bridge.h`)

ABI version: `CK_BRIDGE_ABI_VERSION = 0x0001_0000` (major `1`, minor `0`). All structures use explicit `#[repr(C)]` fixed-width integer fields with zero implicit compiler padding and compile-time `assert!` / `static_assert` verification on both Rust and C++ sides.

| Struct | Size (x64) | Align (x64) | Field Offsets (bytes) |
|---|---:|---:|---|
| `CkBridgeAbiInfo` | 32 | 4 | `abi_version`:0, `struct_size`:4, `first_chunk_size`:8, `capabilities`:12, `input_struct_size`:16, `output_struct_size`:20, `session_config_size`:24, `session_handle_size`:28 |
| `CkBridgeFirstChunkInput` | 32 | 8 | `abi_version`:0, `struct_size`:4, `bytes`:8, `bytes_len`:16, `request_flags`:24, `reserved`:28 |
| `CkBridgeFirstChunkOutput` | 40 | 4 | `abi_version`:0, `struct_size`:4, `status`:8, `detail`:12, `raw_flags`:16, `known_flags`:20, `unknown_flags`:24, `bytes_consumed`:28, `tag`:32, `is_tes4_tag`:36, `has_esm_flag`:37, `has_esl_flag`:38, `has_localized_flag`:39 |
| `CkBridgeSessionConfig` | 16 | 4 | `abi_version`:0, `struct_size`:4, `mode`:8, `reserved`:12 |
| `CkBridgeSessionHandle` | 8 | 4 | `slot`:0, `generation`:4 |

### Capabilities Bitmask

- `CK_BRIDGE_CAP_FIRST_CHUNK_FLAGS = 1 << 0`
- `CK_BRIDGE_CAP_SESSION_LIFECYCLE = 1 << 1`
- No record-stream, `LoadFileRecords`, or native hook capability bits are advertised.

### Status Codes (`uint32_t`)

| Value | Constant | Meaning |
|---:|---|---|
| 0 | `CK_BRIDGE_STATUS_OK` | Success; all output fields populated |
| 1 | `CK_BRIDGE_STATUS_INVALID_ARGUMENT` | Null/misaligned pointer, overlapping buffers, non-zero reserved field, null `bytes` with `bytes_len > 0`, or length overflow |
| 2 | `CK_BRIDGE_STATUS_ABI_MISMATCH` | `abi_version` or `struct_size` mismatch |
| 3 | `CK_BRIDGE_STATUS_UNSUPPORTED` | Non-zero `request_flags`, unsupported session mode, or call against a `CK_BRIDGE_MODE_DISABLED` session |
| 4 | `CK_BRIDGE_STATUS_MALFORMED` | Short input (`bytes_len < 24`); `raw_flags = 0`, matching `TESFile::GetTypeFile` returning `0` |
| 5 | `CK_BRIDGE_STATUS_STALE_SOURCE` | Reserved lifecycle status for future source-backed modules |
| 6 | `CK_BRIDGE_STATUS_CANCELLED` | Reserved cancellation status |
| 7 | `CK_BRIDGE_STATUS_BUDGET_EXCEEDED` | Session table capacity (`MAX_SESSIONS`) exhausted |
| 8 | `CK_BRIDGE_STATUS_FAULT` | Caught Rust panic or internal lock poison fault |
| 9 | `CK_BRIDGE_STATUS_INVALID_HANDLE` | Closed session, stale generation, out-of-range slot, or foreign thread access |
| 10 | `CK_BRIDGE_STATUS_REENTRANT_CALL` | Re-entrant read or close while an active call lease is held on the same session |

## Pointer, Overlap, Ownership, and Error-State Rules

1. **Caller initialization**: Before calling `ck_bridge_query_abi`, caller sets `out_info->struct_size = sizeof(CkBridgeAbiInfo)`. Before calling `ck_bridge_*read_first_chunk_flags`, caller sets `output->struct_size = sizeof(CkBridgeFirstChunkOutput)`.
2. **Pre-write safety**: If `output` is null, misaligned, has a wrong `struct_size`, or overlaps `[input, input + sizeof(CkBridgeFirstChunkInput))` or `[bytes, bytes + bytes_len)`, Rust returns the error status immediately **without writing to `output`** (preventing out-of-bounds writes or input clobbering).
3. **Deterministic error output**: For all other errors (null `input`, version/size mismatch, non-zero `reserved`, unsupported `request_flags`, null `bytes` with nonzero length, length overflow, short chunk `< 24`, invalid/disabled/foreign/re-entrant session handle, caught panic), Rust writes a deterministic `CkBridgeFirstChunkOutput` with `abi_version = CK_BRIDGE_ABI_VERSION`, `struct_size = 40`, exact `status` and `detail`, and all flag/tag/count fields zeroed (`raw_flags = 0`).
4. **Input lifetime**: Caller guarantees `input` and `input->bytes[0..min(bytes_len, 24)]` remain valid and immutable for the synchronous duration of the call. Rust never retains any caller pointer after returning.
5. **Session ownership**: Each opened session binds to the creating OS thread (`ThreadId`), enforces single-threaded non-reentrant access via an active call lease guard (`Drop`-safe), rejects double close and stale generations, and permanently retires a slot if `generation == u32::MAX`.

## Narrow Flags Contract Parity with `TESFile::GetTypeFile`

- `bytes_len >= 24`: parses bytes `[0..24]` via `ck_format::parse_raw_header(prefix, 0)`. Returns `CK_BRIDGE_STATUS_OK`, `bytes_consumed = 24`, and `raw_flags` equal to the little-endian `uint32_t` at byte offsets `[8..12]`.
  - Preserves all known bits (`ESM = 0x1`, `LOCALIZED = 0x80`, `ESL = 0x200`, plus CKPE runtime bits `CHECKED = 0x4`, `ACTIVE = 0x8`) and all unknown bits verbatim (`raw_flags == known_flags | unknown_flags`).
  - Preserves `ESM | ESL` (`0x201`) and any combination with unknown bits.
  - Accepts foreign tags (e.g. `GRUP`, `REFR`, `\0\0\0\0`) without rejecting them, while reporting exact `tag[4]` and `is_tes4_tag = 0` so callers can observe non-`TES4` headers without breaking parity with `TESFile::GetTypeFile`.
  - Ignores bytes beyond offset 24 (no whole-file parse, no `HEDR`/`MAST` requirement).
- `bytes_len < 24` (including `bytes_len == 0` with null or non-null `bytes`): returns `CK_BRIDGE_STATUS_MALFORMED`, `detail = CK_BRIDGE_DETAIL_SHORT_CHUNK`, `raw_flags = 0`, `bytes_consumed = 0`.

## C++ Adapter (`cpp/tes_file_flags_adapter.hpp`)

- Models the narrow substitution boundary for `TESFile::ReadFirstChunk` + `TESFile::GetTypeFile`:
  - `AdapterMode::Disabled` (default): C++ reads up to 24 bytes once and extracts `chunk.flags` in C++; zero Rust FFI calls.
  - `AdapterMode::VerifyShadow`: C++ reads up to 24 bytes once, invokes Rust on the already-read buffer, compares Rust against C++, increments `shadow_mismatches` on divergence, and returns the C++ value.
  - `AdapterMode::ConsumeRust`: C++ retains file opening and single 24-byte read; Rust substitutes flag extraction from the already-read buffer (`CK_BRIDGE_STATUS_OK -> output.raw_flags`, `CK_BRIDGE_STATUS_MALFORMED -> 0`), falling back to the already-read C++ buffer only on ABI/session mismatch without re-opening the file.

## Local Optimizations Applied and Broader Hypotheses

- **Applied locally**:
  1. Bounded slice creation (`total_len.min(24)`) inside `src/ffi.rs` after full-range overflow/overlap validation, guaranteeing O(1) memory touch even if a caller passes a multi-megabyte buffer.
  2. Zero-allocation static fixed-slot session table (`[SessionSlot; 16]`) instead of heap-allocated maps or cross-boundary raw handles, eliminating allocator coupling and per-call allocation overhead.
  3. Zero-copy stack-only 24-byte handoff in `tes_file_flags_adapter.hpp` (`open_attempts == 1`, `read_attempts == 1`, no double open/read/parse).
- **Broader hypotheses (for integrated review, NOT implemented here)**:
  1. *Do not keep a per-file FFI call for a single `u32` read in production release*: per `ASTRA-FINAL-PLAN.md` §7.1 #2, crossing FFI inside `DataWindow::DoListViewDraw` solely to read `u32` flags adds call overhead on a UI paint path outside the `OK -> ready` timer; this consumer is an ABI & handoff proof, not a release speed win.
  2. *Batching S0 plugin header scans (hypothesis)*: `DataWindow::DoListViewDraw` currently re-opens and reads 24 bytes on every `WM_DRAWITEM` repaint of each visible row; caching validated `(path, file_id/mtime/size) -> flags` for the lifetime of an open Data dialog would avoid repeated `fopen`/`fread`/`fclose` on repaints (trade-off: requires invalidation on dialog reopen or file change, and is outside `OK -> ready` load time).
  3. *Future S1/S2 bridge expansion (hypothesis)*: when Modules 05–07 and 10 complete and native boundaries are proven (§7.1 #3–4, §7.4), coarser-grained ABI entry points (e.g., batch membership query or full compressed-record decode into caller-owned buffer) will amortize FFI boundary checks over real CPU work instead of 24-byte reads.
