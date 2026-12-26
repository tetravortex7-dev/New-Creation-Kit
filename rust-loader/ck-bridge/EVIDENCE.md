# ck-bridge (Module 04) Source Evidence & Substitution Design

## 1. Verified Source Pins (Snapshot A vs. Integration Tree R)

Checked authorized CKPE open-source snapshot `C:\Users\Almas\Documents\CKPE-Load-Review\native-buffer-abc\source\` (Snapshot A) against git `HEAD` `79f0288157b878f7ab5162a18a673cddd7eeb31a` (Tree R, `feat/rust-loader-bridge`):

| File | Snapshot A Blob SHA-1 | Tree R (`79f0288`) Blob SHA-1 | Match |
|---|---|---|---|
| `CKPE.Fallout4/Src/EditorAPI/T/TESFile.cpp` | `950067fa3e9ed1f9e08b31199cf09b7cef963c2b` | `950067fa3e9ed1f9e08b31199cf09b7cef963c2b` | Identical |
| `CKPE.Fallout4/Src/Patches/CKPE.Fallout4.Patch.DataWindow.cpp` | `13ff231ab9865c0a82b0dee3243b21ae1c87e68f` | `13ff231ab9865c0a82b0dee3243b21ae1c87e68f` | Identical |
| `CKPE.PluginAPI/Include/CKPE.PluginAPI.PluginAPI.h` | `7ca4b32e598df9efe6d32ebc0ac02a735073ffdf` | `7ca4b32e598df9efe6d32ebc0ac02a735073ffdf` | Identical |
| `CKPE.Fallout4/Include/EditorAPI/T/TESFile.h` | `3b81c1b0d58e921ac2267713ad5696c168780ca9` | `afdf10d10db69752a46a61400bdb8c108b86f927` | Differs elsewhere; `TESChunk` (size `0x18`, `identifier` at `0xC`), `FILE_RECORD_*` enum, `ReadFirstChunk`, `GetTypeFile`, and `sizeof(TESFile) == 0x8D8` confirmed identical in both blobs |
| `CKPE.Fallout4/CKPE.Fallout4.vcxproj` | `ced849ae4c79cccea64a1b9f87b176b971d1bfcb` | `8022f637bdf2aab805825db04d8a1c82e4d419ee` | Both specify `DynamicLibrary`, `PlatformToolset=v143`, `RuntimeLibrary=MultiThreaded` (`/MT`), `LanguageStandard=stdcpplatest`, and compile `TESFile.cpp` + `DataWindow.cpp` |

## 2. Exact Existing Read-Only Consumer & Call Path

1. **Patch registration**:
   - `CKPE.Fallout4/Src/CKPE.Fallout4.Runner.cpp:139`: `mgr->Register(new Patch::DataWindow);`
   - `CKPE.Fallout4/Src/Patches/CKPE.Fallout4.Patch.DataWindow.cpp:170–175`: `DataWindow::DataWindow()` registers `Common::UI::ListView::InstallCustomDrawPluginsHandler(&DoListViewDraw);` (line 173).
2. **UI call site (S0 plugin selection list, prior to `LoadFiles`)**:
   - `CKPE.Fallout4/Src/Patches/CKPE.Fallout4.Patch.DataWindow.cpp:427–443`: `DataWindow::DoListViewDraw(...)`:
     - Lines 433–434: `auto type = EditorAPI::TESFile::GetTypeFile((EditorAPI::BSString::Utils::GetRelativeDataPath() + lpstrFileName).Get());`
     - Lines 436–442: checks `(type & FILE_RECORD_ESM) == FILE_RECORD_ESM` (`0x1`) and `(type & FILE_RECORD_ESL) == FILE_RECORD_ESL` (`0x200`) to pick row highlight color (`ESM && ESL` -> `RGB(124,252,0)`, `ESM` -> `RGB(255,0,0)`, `ESL` -> `RGB(0,250,154)`).
3. **Chunk layout & consumer implementation**:
   - `CKPE.Fallout4/Include/EditorAPI/T/TESFile.h:109–121`:
     - `struct TESChunk` (`sizeof == 0x18` = 24 bytes): `char type[4]` (`0x00`), `uint32_t size` (`0x04`), `uint32_t flags` (`0x08`), `uint32_t identifier` (`0x0C`), `uint16_t timestamp` (`0x10`), `uint16_t vercontrol` (`0x12`), `uint16_t internalver` (`0x14`), `uint16_t unk` (`0x16`).
   - `CKPE.Fallout4/Include/EditorAPI/T/TESFile.h:128–136`:
     - `FILE_RECORD_ESM = 0x1`, `FILE_RECORD_CHECKED = 0x4`, `FILE_RECORD_ACTIVE = 0x8`, `FILE_RECORD_LOCALIZED = 0x80`, `FILE_RECORD_ESL = 0x200`.
   - `CKPE.Fallout4/Include/EditorAPI/T/TESFile.h:282–283`: static declarations of `ReadFirstChunk` and `GetTypeFile`.
   - `CKPE.Fallout4/Src/EditorAPI/T/TESFile.cpp:120–134`: `TESFile::ReadFirstChunk(const char* fileName, TESChunk& chunk)`:
     - Zeroes `chunk` via `ZeroMemory(&chunk, sizeof(TESChunk))`.
     - Opens `fileName` with `FileStream fstm(fileName, FileStream::fmOpenRead)` (`CKPE/Src/CKPE.Stream.cpp`: `_wfsopen` with `L"rb"`, `_SH_DENYWR`, throwing `std::exception` on open failure).
     - Calls `fstm.Read(&chunk, sizeof(TESChunk))` (`fread(buf, 1, 24, _Handle)`).
     - Returns `true` iff exactly 24 bytes were read; returns `false` on short read (`< 24` bytes) or caught `std::exception` (after `_ERROR("TESFile: %s", e.what())`).
   - `CKPE.Fallout4/Src/EditorAPI/T/TESFile.cpp:136–142`: `TESFile::GetTypeFile(const char* fileName)`:
     - Calls `ReadFirstChunk(fileName, chunk)`.
     - On `true` (exact 24 bytes read): returns `chunk.flags` verbatim (little-endian `uint32_t` at offsets `[8..12]`), preserving all known and unknown bits, `ESM | ESL`, and **any** 4-byte leading tag (it does **not** check `chunk.type == "TES4"` and does **not** read beyond byte 24).
     - On `false` (open error or short read `< 24` bytes): returns `0`.

## 3. Why `CKPE.PluginAPI` Is Not the Integration Surface

- `CKPE.PluginAPI/Include/CKPE.PluginAPI.PluginAPI.h:54–96` exposes only `CKPEPluginInterface` (versions, `QueryInterface`, `GetPluginHandle`), `kInterface_DialogManager` (`CKPEDialogManagerInterface`), and `UserPluginLogger`.
- It provides **no** interface to supply plugin records, intercept `TESFile`, replace `TESDataHandler::LoadFileRecords`, or access `RelocatorDB`.
- Per `ASTRA-FINAL-PLAN.md` §7.1, the bridge must be an internal Rust `staticlib` + narrow C++ adapter compiled within `CKPE.Fallout4` (disabled by default), not an external PluginAPI plugin.

## 4. Established Source Behavior vs. Absent Native `RecordView` / `LoadFileRecords` Consumption

| Aspect | Status | Source Evidence |
|---|---|---|
| `TESFile::GetTypeFile` / `ReadFirstChunk` 24-byte flags contract | **Established in open-source C++** | `TESFile.cpp:120–142`, `TESFile.h:109–136,282–283`, `DataWindow.cpp:173,427–443` |
| Rust `staticlib` C ABI parity & MSVC x64 `/MT` linking | **Established in standalone host** | `ck-bridge` Rust tests + standalone MSVC x64 `host_test.cpp` |
| Feeding Rust `RecordView` into native `TESDataHandler::LoadFileRecords` | **NOT established (absent)** | `TESDataHandler.h:295–301`, `IDs.h:43,730–731` show `LoadFileRecords(TESFile*, bool)` is a closed native `CreationKit.exe` call (`1.11.246.0` `0x140868710`). CKPE only patches two jump/call sites inside it (`DontMatchForms.cpp:53`, `ProgressWindow.cpp:89`). No native consumer accepts a pre-parsed `RecordView`. |
| Live CK runtime substitution | **NOT established / NOT activated** | No production CKPE source modified, no CK binary modified or launched, no native hooks installed. |

## 5. Per-Operation Substitution Design (Disabling/Substituting Original Action Without Duplicating Work)

For the verified narrow consumer `TESFile::GetTypeFile` (`TESFile.cpp:136–142`):

| Original Operation in `TESFile.cpp` | Role After Substitution | Avoids Duplication By |
|---|---|---|
| 1. `FileStream fstm(fileName, FileStream::fmOpenRead)` + `catch (std::exception)` + `_ERROR(...)` (`TESFile.cpp:124–133`) | **Kept in C++** | Preserves exact CKPE sharing mode (`_SH_DENYWR`), UTF-8/UTF-16 conversion, and `_ERROR` logging; never opens the file twice. |
| 2. Single 24-byte `fstm.Read(buf, 24)` (`TESFile.cpp:127`) | **Kept in C++** | Reads at most 24 bytes once into a stack buffer; passes `(buf, bytes_read)` directly to Rust. |
| 3. Extracting `uint32_t` flags from the 24-byte buffer and returning `0` on short read (`TESFile.cpp:127,139–141`) | **Substituted by Rust** (`ck_bridge_read_first_chunk_flags`) when `ConsumeRust` mode is explicitly enabled | Original `chunk.flags` decode is skipped in `ConsumeRust` mode; Rust parses `[0..24]` once via `ck_format::parse_raw_header` without whole-file `TES4` parsing. On ABI/session error, C++ falls back to the **already-read** stack buffer (never re-opens). |
| 4. `DataWindow::DoListViewDraw` color selection (`DataWindow.cpp:436–442`) | **Unchanged in C++** | Consumes the exact `uint32_t` returned by `TESFile::GetTypeFile`; no UI or DataWindow changes required. |

### Mode Switch & Reversible Rollback

- **Disabled (default)**: Original C++ path runs directly; zero Rust calls, zero session open.
- **VerifyShadow (test-only)**: Single C++ 24-byte read feeds both C++ `chunk.flags` and Rust `ck_bridge_read_first_chunk_flags` for equality verification; returns C++ result.
- **ConsumeRust (opt-in)**: Single C++ 24-byte read feeds Rust only; Rust return value (`output.raw_flags` on `OK`, `0` on `MALFORMED`) replaces C++ extraction.
- **Release discipline (§7.1 #2)**: Do **not** enable an FFI call solely to read 4 bytes (`u32` flags) in a shipping CKPE release; this boundary exists to prove MSVC x64 ABI, CRT compatibility, lifecycle/ownership enforcement, and non-duplicating substitution mechanics before higher-value consumers (S1 membership, S2 decompression/streaming) are proven.

## 6. What Remains Unknown / Unestablished

1. **No native `RecordView` consumer in `CreationKit.exe`**: `TESDataHandler::LoadFileRecords` (`0x140868710`) expects a mutable `TESFile*` (`sizeof == 0x8D8`) with live `BSFile*`, group list, saved offsets, and decompression buffers (`TESFile.h:139–237`). Replacing it requires proving every reader/writer of `TESFile` state and `TESForm::Load(TESFile*)`.
2. **Closed-source `TESFile` / `BSFile` / `NiFile` stream contract**: Factory return convention (`ICreateInstance` / `HKCreateInstance`), dual `_Pos` / `_Pos2` invariants, `seek`/`reopen` side effects, and global Form count interactions remain unproven (`ASTRA-FINAL-PLAN.md` §7.4).
3. **Closed-source `inflate` (`OptimizationLoad`) stream lifecycle**: Full `z_stream` init/reset/end, thread migration, partial-input, and address-reuse behavior in live CK remain unproven (§7.4).
4. **Full CKPE.Fallout4 DLL link verification**: Only standalone MSVC x64 `/MT` linking (`cl.exe` v19.44 / toolset v143) against `ck_bridge.lib` is verified here; full `CKPE.Fallout4.vcxproj` linking is explicitly deferred until a full (non-sparse) integration checkout and native verification gate are approved.
