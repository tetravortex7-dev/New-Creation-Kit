# ck-format (Module 01) Contract

Controlling architecture specification: `ASTRA-FINAL-PLAN.md` (§3, §4.1, §8.1, §9).

## Scope and Ownership

- **Library (`ck_format`)**: pure, `#![forbid(unsafe_code)]`, no filesystem/network/process I/O, `std`-only (zero external dependencies).
- **Inputs**: immutable byte slice `&[u8]` (or sliding window `(window_start: u64, window: &[u8])` with `total_len: u64`), explicit `Limits`, and `SubrecordPolicy`.
- **Outputs**: sequential `WalkEvent` stream (`BeginGroup`, `Record`, `EndGroup`), `StepOutcome::NeedMoreBytes` for future windowed I/O (module 05), `Tes4Header`, `SubrecordIter`, and component-based `Reconstructor`.
- **Test consumer (`src/bin/ck_format_inspect.rs`)**: read-only local file verifier; never modifies input files, never touches CK or CKPE.
- **Explicit non-goals for Module 01**: zlib decompression (module 06), master dependency/conflict resolution (module 02), ESL/FormID key resolution (module 03), C ABI / CK integration (module 04), file/handle I/O and stale-source checks (module 05), record field schemas (module 08).

## Limits vs. Format Errors vs. Unknown Semantics

| Category | Meaning | Examples |
|---|---|---|
| `ErrorCategory::Malformed` | Structural corruption or framing violation in input bytes | Truncated 24-byte header, non-`TES4` first record, compressed `TES4`, duplicate `TES4`, invalid/non-12-byte first `HEDR`, orphan/non-8-byte `DATA` in `TES4`, `GRUP` size `< 24`, group/record exceeding parent `GRUP` or EOF, unclosed group, trailing extra bytes, compressed payload `<= 4` bytes, `u64`/`usize` arithmetic overflow, truncated subrecord header/data, `XXXX` with size `!= 4`, dangling `XXXX`, nested `XXXX` |
| `ErrorCategory::LimitExceeded` | Validly framed input exceeded an implementation safety quota (does **not** prove the plugin is corrupt) | `GroupDepthExceeded`, `GroupCountExceeded`, `RecordCountExceeded`, `OversizedRecord` (raw payload or compressed declared size), `TotalDecodedBytesExceeded` |
| Unknown semantics (not an error) | Structurally valid bytes whose higher-level meaning is deferred or unrecognized | Unknown `GRUP` `group_type: i32` (`GroupType::Unknown(i32)` with raw `[u8; 4]` label), unknown record FourCC tags (`RecordSemantics::UnknownSchema`), unknown flag bits in `TES4` or record headers (preserved verbatim), arbitrary opaque non-subrecord record payloads under `SubrecordPolicy::AllowOpaque` (e.g. Load-Lab synthetic payloads) |

### Default Limit Profile (`Limits::load_lab_default`)

Matches `CKPE-Load-Lab` `IndexLimits`:

- `max_group_depth`: `32`
- `max_single_record_bytes`: `16 MiB` (`16_777_216`)
- `max_total_records`: `2_000_000`
- `max_total_groups`: `500_000`
- `max_total_decoded_bytes`: `2 GiB` (`2_147_483_648`)

No memory is pre-allocated from untrusted counters inside the plugin (e.g., `HEDR.num_records`).

## Error Context Guarantees

Every `FormatError` reports:

- `category`: `Malformed` | `LimitExceeded` | `Unsupported`
- `kind`: specific variant
- `offset`: absolute byte offset in the plugin
- `group`: innermost active `GroupContext` (when inside a `GRUP`)
- `record_seq`: 0-based record sequence number (`TES4` = `0`; `GRUP` does not increment `seq`) when applicable
- `expected` and `available`: byte counts or quota vs. actual values when applicable
