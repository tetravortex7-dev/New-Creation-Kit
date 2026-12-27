# Document and Command Facade (`ck-document`)

Independent, GUI-free document/command facade built directly on `ck-io`, `ck-masters`, `ck-session`, `ck-edit`, `ck-save`, `ck-store`, and `ck-validate`. No duplicate plugin parser, no native Creation Kit execution, and no unsupported native-only claims.

## Scope and Invariants

1. **Candidate open and diagnostics**: `Document::open` / `Command::Open` reads each requested plugin via `ck-io` (coherent autonomous snapshot within budget) or caller-supplied memory bytes, allocates fresh monotonic `SourceGeneration` and `SourceRevision` tokens, and runs `ck_session::Session::load_observed`. Phase progression, preparation totals, link counts, scope breakdown, and bounded validation diagnostics are captured in `CandidateDiagnostics` and returned on both publication and failure/cancellation.
2. **Atomic publication, close unpublish, and rollback**: `Session` defaults to 2 retained generations so a candidate snapshot can be built while an active `View` remains live. On any source, master, decode, validation, budget, or cancellation failure, nothing is published and the previously open session, `View`, active plugin selection, revision token, dirty state, and draft changes remain valid and readable. `Document::close` drops the active state and calls `Session::unpublish()` so any previously obtained `Reader::current()` immediately returns `None`, while any already cloned `View` remains readable and counted against retained generation/byte limits until dropped, and the next `open` advances to a strictly newer monotonic generation.
3. **Explicit load profiles and bounded budgets**: `DocumentConfig::default()` stays strictly conservative (`LoadProfile::StrictDefault`: 512 MiB session, 256 MiB registry, 16 MiB structural, 2,000,000 forms, `compact_opaque_records=false`, `ck_1_11_246=false`, `W1/B1`). Opt-in shared profiles are constructed explicitly via `LoadProfile`:
   - `LoadProfile::FullStandalone` (`full`): 3072 MiB registry, 64 MiB structural, 2,200,000 forms, `compact_opaque_records=true`, `ck_1_11_246=false`, `W1/B1`, 3584 MiB single-gen / 5120 MiB two-gen session budget.
   - `LoadProfile::FullCompatibleCk111246` (`full-ck-1.11.246`): same full stage limits with `ck_1_11_246=true`, `W4/B128`, 3584 MiB single-gen / 5120 MiB two-gen session budget (sized for two simultaneous `Fallout4.esm` generations ~3,072 MiB or 4-file reloads within an explicit 5120 MiB cap; per-generation registry remains capped at 3072 MiB; save verifier uses at most 3584 MiB).
   - Explicit overrides (`with_stage_overrides`, `with_session_budget`, `with_max_generations`) enforce explicit finite bounds (`1 MiB..=7168 MiB` session budget, `1..=4` generations, `workers` in `{1, 2, 4, 6}`, `batch` in `{1, 8, 32, 64, 128, 256}`). Refusals preserve the prior valid session.
4. **Active plugin and load order selection**: Ordered inputs and optional active plugin selection flow directly into `ck-session` / `ck-masters` (`resolve_standalone`). Zero or one active plugin is allowed; selecting a missing active plugin name or multiple active plugins fails before publication. Resolved load order metadata is read directly from `View::registry().plugins()`.
5. **Generation, revision, and cancellation**: Each `Document` mints an instance-scoped `DocumentRevision` carrying `(owner, generation, edit_sequence)`. Every successful publication advances `generation` and resets `edit_sequence` to `0`. Every non-no-op edit or undo advances `edit_sequence` without wrapping. Tokens from another document, an earlier generation, a closed state, or a prior edit sequence are rejected with `Error::StaleRevision` (or `Error::NoDocument` while closed). Cooperative cancellation (`CancelControl`) stops candidate open at phase boundaries (`ck_session::Phase`) without publishing.
6. **Dirty state and proven FLST edits**: Draft operations (`ReplaceListSlot`, `Undo`) and explicit refusals (`CreateForm`, `DuplicateForm`, `DeleteForm`, `RemoveOverride`) delegate directly to `ck_edit::Editor`. `is_dirty()` reflects non-empty net `Editor::changes()`. Returning a modified slot to its original value clears `is_dirty()` while preserving undo history. Opening a replacement set or closing a dirty document requires `discard_unsaved = true`, otherwise `Error::UnsavedChanges` is returned without disturbing the live document or its published `Reader`.
7. **Supported FLST Save As and reopen**: `SaveAs` delegates directly to `ck_save::save_copy` using the pinned immutable `MemorySource` inputs and explicit `SourceRevision`s of the published generation. `SaveAs` never overwrites existing directories or original plugin files, and failure retains the valid dirty session. `SaveAsAndReopen` exports the verified copy and then opens that written file on disk with a fresh `SourceGeneration` and `SourceRevision`, atomically publishing a clean next generation on success.
8. **Explicit unsupported boundaries**: `Scope::NativeOnly` forms remain explicitly read-only/non-editable. Operations outside the proven loader contract (`SaveInPlace`, `VersionControl`, `CompactFormIds`, `ConvertToLightMaster`, `NativePreferences`) return `Error::Unsupported`.

## CLI Usage

- Strict default: `ck-cli --document-script <script>`
- Explicit compatible full profile (for `Fallout4.esm` smoke/reload): `ck-cli --profile full-ck-1.11.246 --document-script <script>`
- Optional explicit overrides with `--document-script`: `--full`, `--ck-1.11.246`, `--workers 1|2|4|6`, `--batch 1|8|32|64|128|256`, `--session-budget-mib <1..=7168>`, `--max-generations <1..=4>`.

## Verification

- `cargo test --locked --offline --manifest-path rust-loader/ck-session/Cargo.toml`
- `cargo fmt --check --manifest-path rust-loader/ck-session/Cargo.toml`
- `cargo test --locked --offline --manifest-path rust-loader/ck-document/Cargo.toml`
- `cargo fmt --check --manifest-path rust-loader/ck-document/Cargo.toml`
- `cargo test --locked --offline --manifest-path rust-loader/ck-cli/Cargo.toml`
- `cargo test --release --locked --offline --manifest-path rust-loader/ck-cli/Cargo.toml`
- `cargo fmt --check --manifest-path rust-loader/ck-cli/Cargo.toml`
