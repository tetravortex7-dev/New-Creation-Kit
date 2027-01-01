# ck-pal (Module 05 Platform Layer) Contract

Controlling specification: `ASTRA-FINAL-PLAN.md` (§3.2, §5.1, §7.2, §9).

## Scope and Safety Boundary

- **Purpose**: Isolate the minimal OS descriptor-identity, storage-locality, and sharing-policy boundary required by `ck-io`, keeping `ck-io` at `#![forbid(unsafe_code)]`.
- **Dependencies**: Zero external crates; Win32 descriptor APIs and BCrypt, or the optional GNU/Linux digest backend described below.
- **Unsafe isolation**:
  - Crate root enforces `#![deny(unsafe_code)]`; `src/types.rs` and `src/fallback.rs` enforce `#![forbid(unsafe_code)]`.
  - Unsafe code is isolated to `src/win32.rs` and `src/linux_digest.rs`. The Win32 descriptor calls are `GetFileType`, `GetFileInformationByHandle`, `GetFileInformationByHandleEx`, `GetFinalPathNameByHandleW`, `GetDriveTypeW`, `GetLastError`, and `SetLastError`.
  - Positional reads (`read_at_once`) and sharing-mode opens (`open_read_only`, `inspect_path`) use safe `std::os::windows::fs::{FileExt, OpenOptionsExt}` APIs.
  - No `mmap`, no C++ code, no modification of CK or CKPE sharing modes.

## Win32 FFI Preconditions and Defensive Checks (`src/win32.rs`)

1. **Handle validity & lifetime**: `inspect_file_handle(file: &File)` borrows a live `std::fs::File`; before any Win32 call, `raw = file.as_raw_handle()` is defensively checked against null and `INVALID_HANDLE_VALUE` (`-1isize`).
2. **File type check**: `SetLastError(0)` precedes `GetFileType(raw)`. Non-disk handles (`FILE_TYPE_PIPE`, `FILE_TYPE_CHAR`, `FILE_TYPE_UNKNOWN`) fail closed with `PalErrorKind::NotRegularDiskFile` (or mapped OS error).
3. **Conservative local-disk locality proof**: `FILE_TYPE_DISK` and `FILE_ID_INFO` succeed on SMB/network shares and are **never** used to infer local storage. `probe_storage_locality` checks the open handle directly:
   - Offline/cloud placeholder attributes (`FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`) classify as `StorageLocality::Remote`.
   - `GetFileInformationByHandleEx(FileRemoteProtocolInfo = 13)` returning a non-zero protocol classifies as `StorageLocality::Remote`.
   - `GetFinalPathNameByHandleW(raw, ..., VOLUME_NAME_GUID)` (bounded to `MAX_FINAL_PATH_U16 = 32_768`, fallible `try_reserve_exact` if longer than the 512-unit stack buffer): `\\?\UNC\...` classifies as `StorageLocality::Remote`; only an explicit `\\?\Volume{...}\` root whose `GetDriveTypeW(root)` returns `DRIVE_FIXED (3)` yields `StorageLocality::LocalFixedDisk`.
   - `DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK` classify as `StorageLocality::RemovableOrOther`; any API failure, unrecognized namespace, or `DRIVE_UNKNOWN`/`DRIVE_NO_ROOT_DIR` classifies conservatively as `StorageLocality::Unknown`.
4. **ABI layout verification**: Compile-time `const _: () = assert!(...)` verifies `FileTime == 8`, `ByHandleFileInformation == 52`, `FileIdInfo == 24`, and `FileRemoteProtocolInfo == 116` bytes on both `x86_64-pc-windows-gnu` and `x86_64-pc-windows-msvc`.
5. **Zero-initialized out-buffers**: All Win32 output structs are zero-initialized prior to FFI writes; return codes are checked before reading any field.
6. **Directory rejection**: `FILE_ATTRIBUTE_DIRECTORY` fails closed with `PalErrorKind::DirectoryNotAllowed`.
7. **128-bit file ID fallback**: `GetFileInformationByHandleEx(FileIdInfo = 18)` enriches `(volume_serial, file_id_128)`; only `ERROR_INVALID_FUNCTION (1)`, `ERROR_NOT_SUPPORTED (50)`, and `ERROR_INVALID_PARAMETER (87)` fall back to `file_id_128 = None` (which `ck-io` downgrades to `MetadataOnlyUnproven`). Any other OS error fails closed.
8. **Zero retained probe handle**: `inspect_path(path)` opens with `FILE_READ_ATTRIBUTES` (`0x80`) and `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`, queries identity, and drops the handle before returning.
9. **Sharing modes**:
   - `ShareMode::AutonomousReadOnly`: `FILE_SHARE_READ` (`0x1`) — permits concurrent read-only opens while excluding incompatible writers (`ERROR_SHARING_VIOLATION`) and excluding deletion/rename while held.
   - `ShareMode::SharedAll`: `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE` (`0x7`) — non-exclusive access that never blocks external writers or save/rename; always treated as `MetadataOnlyUnproven` by `ck-io`.

## Unix regular-file metadata (preview only)

`open_read_only(path, share_mode)`, `inspect_file_handle(&file)` and the temporary handle used by `inspect_path(path)` obtain all observations from the opened descriptor. On Unix, `volume_serial` contains the full device ID, `file_index_64` the inode, `volume_serial_32` is unused (zero), and `file_id_128` is absent. `link_count` is the observed hard-link count; zero is valid for a still-open unlinked file. Missing inode (zero) or a count larger than `u32::MAX` returns `PalErrorKind::IdentityUnavailable`, not a placeholder identity. The unsupported non-Windows, non-Unix fallback has no descriptor identity provider and returns that error on an otherwise eligible regular file.

Different observed device/inode pairs distinguish different targets. A matching pair is not a content identity: an inode can be reused after release; a writer can change an existing inode; a path can change after a probe. Hard-link aliases of the same inode compare alike. Neither share mode enforces Unix writer exclusion; locality stays `Unknown`. This change adds no strong identity or strict publication capability. Windows mappings are unchanged.

On Linux, `PalError::from_io_error` uses the Rust I/O error kind and retains the raw OS code. In particular, Linux x86_64 EPIPE (32) and EDOM (33) map to `UnexpectedOsError`. Neither indicates a Windows sharing violation. The existing Windows interpretation is unchanged. The [Linux file admission rule](../../API.md#c10-linux-file-admission) treats observed metadata separately from enforced writer exclusion.

## Fingerprinting immutable bytes

`sha256(bytes: &[u8]) -> Option<[u8; 32]>` borrows the slice for one synchronous call. The maximum length is `u32::MAX` on the two supported implementations; the result does not certify the origin of those bytes. Windows keeps its existing `bcrypt!BCryptHash` implementation.

On GNU/Linux, the application can start without OpenSSL. For this operation only, the trusted process loader (including its library path and OpenSSL provider configuration) must resolve the OpenSSL 3 ABI `libcrypto.so.3` and its `EVP_Q_digest` export. There is no network, external process, SHA implementation in Rust, or OpenSSL link-time dependency. In `linux_digest.rs`, `dlopen` uses local, immediate resolution; `dlsym` must resolve the fixed function; its handle stays live until after the call. The ABI uses the default OpenSSL context/properties, borrows exactly the input slice, and receives a 64-byte EVP digest buffer plus a separate native-size length. Only success and a 32-byte result for SHA256 are accepted. Missing library, failed lookup, unavailable algorithm, library error, oversized input or unexpected output size yields `None`. Other non-Windows targets still return `None`.

The positive vector tests on GNU/Linux deliberately require a functioning OpenSSL 3 SHA256 provider; a missing provider must not count as positive evidence. Negative tests separately exercise load failure, digest failure and output-size mismatch. Linux file-backed strict checks are independent.


The optional GNU/Linux backend assumes library and provider search paths, binaries, configuration and process environment are controlled by a trusted operator. It does not authenticate loaded code or isolate it. Do not rely on this backend in a privileged process or when another party can control those inputs; use a reviewed deployment boundary before enabling it there. An unavailable provider can return `None`; that is not a defense against an untrusted provider.

`open_directory_identity(path) -> Result<(File, FileIdentity), PalError>` pins a plain directory for bounded export identity comparisons. On Unix it checks the named directory and descriptor type and obtains device/inode from the descriptor. Windows opens the directory itself with backup semantics and open-reparse-point flags, rejects reparse points and requires a strong volume/file ID. The returned handle must be kept live for the comparison. An unsupported identity or directory kind is refused. This is not proof against concurrent ancestor namespace changes.
