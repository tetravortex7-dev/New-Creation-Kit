# ck-pal (Module 05 Platform Layer) Contract

Controlling specification: `ASTRA-FINAL-PLAN.md` (§3.2, §5.1, §7.2, §9).

## Scope and Safety Boundary

- **Purpose**: Isolate the minimal OS descriptor-identity and sharing-policy boundary required by `ck-io`, keeping `ck-io` at `#![forbid(unsafe_code)]`.
- **Dependencies**: Zero external crates (`std` + Win32 `kernel32` FFI only).
- **Unsafe isolation**:
  - Crate root enforces `#![deny(unsafe_code)]`; `src/types.rs` and `src/fallback.rs` enforce `#![forbid(unsafe_code)]`.
  - `#[allow(unsafe_code)]` exists only in `src/win32.rs` for three `kernel32` queries (`GetFileType`, `GetFileInformationByHandle`, `GetFileInformationByHandleEx`) plus `GetLastError` / `SetLastError`.
  - Positional reads (`read_at_once`) and sharing-mode opens (`open_read_only`, `inspect_path`) use safe `std::os::windows::fs::{FileExt, OpenOptionsExt}` APIs.
  - No `mmap`, no C++ code, no modification of CK or CKPE sharing modes.

## Win32 FFI Preconditions and Defensive Checks (`src/win32.rs`)

1. **Handle validity & lifetime**: `inspect_file_handle(file: &File)` borrows a live `std::fs::File`; before any Win32 call, `raw = file.as_raw_handle()` is defensively checked against null and `INVALID_HANDLE_VALUE` (`-1isize`).
2. **File type check**: `SetLastError(0)` precedes `GetFileType(raw)`. Non-disk handles (`FILE_TYPE_PIPE`, `FILE_TYPE_CHAR`, `FILE_TYPE_UNKNOWN`) fail closed with `PalErrorKind::NotRegularDiskFile` (or mapped OS error).
3. **ABI layout verification**: Compile-time `const _: () = assert!(...)` verifies `FileTime == 8`, `ByHandleFileInformation == 52`, and `FileIdInfo == 24` bytes against Win32 x64 headers on both `x86_64-pc-windows-gnu` and `x86_64-pc-windows-msvc`.
4. **Zero-initialized out-buffers**: Both `ByHandleFileInformation` and `FileIdInfo` are zero-initialized prior to FFI writes; return codes are checked before reading any field.
5. **Directory rejection**: `FILE_ATTRIBUTE_DIRECTORY` fails closed with `PalErrorKind::DirectoryNotAllowed`.
6. **128-bit file ID fallback**: `GetFileInformationByHandleEx(FileIdInfo = 18)` enriches `(volume_serial, file_id_128)` on NTFS/ReFS; only `ERROR_INVALID_FUNCTION (1)`, `ERROR_NOT_SUPPORTED (50)`, and `ERROR_INVALID_PARAMETER (87)` fall back to `file_id_128 = None` (which `ck-io` classifies as `ImmutabilityGuarantee::MetadataOnlyUnproven`). Any other OS error fails closed.
7. **Zero retained probe handle**: `inspect_path(path)` opens with `FILE_READ_ATTRIBUTES` (`0x80`) and `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`, queries identity, and drops the handle before returning.
8. **Sharing modes**:
   - `ShareMode::AutonomousReadOnly`: `FILE_SHARE_READ` (`0x1`) — permits concurrent read-only opens while excluding incompatible writers (`ERROR_SHARING_VIOLATION`) and excluding deletion/rename while held.
   - `ShareMode::SharedAll`: `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE` (`0x7`) — non-exclusive access that never blocks external writers or save/rename; always treated as `MetadataOnlyUnproven` by `ck-io`.
