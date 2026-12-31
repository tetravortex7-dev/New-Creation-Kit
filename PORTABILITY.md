# Windows and Linux portability map

**Audit baseline** — `main` at `825c2f93fad3068f6550b801585fd4f7bfee993e`, accepted stage 40 source `37a7fc1`. [ROADMAP.md at the audit baseline](https://github.com/tetravortex7-dev/New-Creation-Kit/blob/825c2f93fad3068f6550b801585fd4f7bfee993e/ROADMAP.md) records 384 Debug, 384 Release and 50 installed E2E checks, with 19 source/copy hashes unchanged. Installed evidence is from Windows. Linux builds and many synthetic tests have been reported successful, alongside a file-backed CLI failure with `ImmutabilityUnproven`. Linux file-backed operation remains unverified. The baseline audit was a static review. Later test evidence appears below.

The [task queue](tasks/TASKS.md) tracks the status of NCK-R07 and each bounded work item. GUI and MCP are planned under NCK-R08. The experimental CLI and `ck-document` command API exist. There is no production GUI, finalized UI design or MCP server.

Paths below are relative to `rust-loader/`.

## Confirmed boundaries

| Area | Implementation and consequence |
|---|---|
| File access | `ck-pal/src/lib.rs` selects `win32.rs` or `fallback.rs`. Windows uses `OpenOptionsExt::share_mode`, `FileExt::seek_read`, `GetFileType`, `GetFileInformationByHandle[Ex]`, `GetFinalPathNameByHandleW` and `GetDriveTypeW`. `AutonomousReadOnly` grants `FILE_SHARE_READ` only. `SharedAll` cannot certify immutability. Unix `FileExt::read_at` supports positional reads. At the audit baseline the fallback used placeholder identity and link fields. [Current Unix observations](#r07b-linux-source-proof-decision-matrix) distinguish some replacements by device and inode and report live link counts. Locality remains unknown and sharing mode unenforced. |
| Publication | `ck-io/src/identity.rs` → `ImmutabilityGuarantee::classify_open_file` checks autonomous mode, regular file, local fixed storage, reparse status, link count and strong identity. On an ordinary Linux file, unknown storage fails first. `ck-io/src/source.rs` → `snapshot_coherent_within_budget` rejects the source before copying. `ck-cli/src/main.rs::read` and `ck-document/src/open.rs::load_pinned_sources` require this proof. Document open also pins a canonical absolute path and strong ID. |
| Snapshot safety | `snapshot_source_within_budget` can return immutable bytes with `SnapshotCoherence::UnprovenOrigin`. Publication still fails. Preserve handle and path checks, generation/instance binding, bounded capacity, cancellation, and `ck-io/src/window.rs::ReadWindow` cache restrictions. `compare_snapshots` checks identity before length and mtime. Equal metadata cannot rule out replacement or a torn copy. |
| CK 1.11.246 profile | Independently, `ck-pal/src/win32.rs::sha256` uses `bcrypt!BCryptHash`. At the audit baseline the non-Windows implementation returned `None`; see the private GNU/Linux candidate below. `ck-links/src/native.rs::Profile::verify` requires the exact concrete base snapshot, size and digest. Even a valid memory input cannot satisfy this profile without a digest provider. See the updated ck-pal provider contract. |
| Names and resources | `ck-cli/src/main.rs` uses `args_os`, `document_cli.rs::run_script` reads UTF-8, and `ck-document/src/types.rs::PluginInput::from_file` requires a UTF-8 basename. `ck-masters/src/identity.rs` applies explicit ASCII plugin-name policies. `ck-resources/src/types.rs::ResourcePath` canonicalizes ASCII separators and case for lookup but builds disk paths from raw segments. `provider.rs::LooseDirectoryRoot::probe` opens that spelling, checks canonical suffix case under exact policy and releases the handle. Strict reads reject released probes. `ck-strings/src/lib.rs::TableOptions` defaults to strict publication. `table.rs::TableValue::as_utf8` is opt-in. Preserve raw bytes and ambiguity. |
| Verified SaveAs | For modified saves, `ck-document/src/document.rs::save_as` calls `glob.rs::verify_files` to reopen every pinned file, compare physical identity and bytes, and revalidate. `ck-save/src/lib.rs::save_copy` creates a private output directory in a trusted workspace, exclusively stages `.ck-save-part`, calls `sync_all`, rereads, verifies bytes and reloads the projection. It publishes via **non-replacing same-directory `fs::hard_link`**, then attempts cleanup. There is no production rename or directory sync and no crash-durability claim. `save_as_and_reopen` can return `ReopenFailedAfterSave` with a saved copy and the previous document intact. |
| Native integration | `ck-bridge/CONTRACT.md` targets Windows x64 MSVC. `cpp/host_test.cpp` uses Windows APIs. The standalone CLI calls the Rust flag parser. `ck-cli/Read-CkList.ps1` uses Windows UI Automation and `oleacc.dll`. Neither a Rust build nor synthetic tests establish native host compatibility. |

## Independent contributor work

1. **NCK-R07A — Reproduce the failure first.** NCK-64 records the tested Linux target, filesystem, first error and regressions for refusal and absence of output. The original save-success assertion is the focused Windows gate. [Reproduction and commands](#r07a-linux-source-refusal).
2. **NCK-R07B — Design Linux source proofs after reproduction.** Separate proven writer exclusion, storage locality and stable identity from the requested share mode. Evaluate descriptor identity, link count, symlink traversal, mount changes, inode reuse and concurrent writers. Advisory locks, read-only permissions, metadata, hashes and unverified copies alone cannot certify coherence. Keep unknown cases closed. Review `ck-pal/src/types.rs::PalError::from_io_error`, which interprets raw codes 32/33 as Windows sharing violations on every target.
3. **NCK-R07C — Test resource paths independently.** `ck-resources/tests/common/mod.rs::write_file` joins raw strings such as `Meshes\\Box.nif` as one Unix filename, while production splits segments. Build host paths component by component. Keep logical resource strings unchanged. Cover mixed case, collisions, Unicode parent directories, invalid basenames, stale identical-size replacements, loose/BA2 ambiguity and strict versus preview reads. Case-insensitive disk resolution on case-sensitive volumes needs evidence and a reviewed policy.
4. **NCK-R07D — Verify the fingerprint provider independently.** Compare known SHA-256 vectors and snapshot binding on both targets. Preserve missing-provider refusal, wrong-base rejection and cancellation ordering. Successful installed-profile testing also requires coherent file input.
5. **NCK-R07E — Exercise export separately, then integrate.** Use `ck-save/tests/export.rs` with memory inputs first. Cover existing destinations, unavailable hard links, verification failure and staging cleanup. After source proof is available, repeat `ck-document/src/glob_tests.rs`, `kywd_save_tests.rs` and `ck-cli/tests/document_e2e.rs` for identical-copy replacement, working-directory changes, byte-exact output and failed reopen. Any proposed rename or durability protocol needs separate review and failure tests.

## Acceptance gates

Run focused formatting, checks and Debug/Release suites on both platforms. Preserve Windows-only assertions in `ck-pal/tests/pal_contract.rs`, `ck-io/tests/{identity_stale_and_races,format_equivalence}.rs`, `ck-prep/tests/pipeline.rs`, `ck-links/src/native.rs` and `ck-session/tests/profile.rs`. Add equivalent Linux coverage where guarantees are demonstrated. Retain target-specific layout checks and shared GMST/STAT budget boundaries. Report skipped and failing tests separately.

Windows installed E2E remains required. Use legally installed read-only inputs, disposable outputs and before/after hashes. Report Linux installed results separately before claiming support. Follow [AGENTS.md](AGENTS.md) and [rust-loader/AGENTS.md](rust-loader/AGENTS.md) when claiming bounded work. No port implementation or task claim was made in this audit. Claim one bounded scope in an issue before implementing it. A supported Linux port requires validated end-to-end behavior, not simply a Rust build.

## NCK-61 / R07C: synthetic resource paths

The private candidate based on `11d9227` changes **test fixtures only**. Production lookup policy and public APIs are unchanged. A game resource name can contain either separator. Its canonical lookup key depends on the selected ASCII case policy; the host path must retain the original spelling, with one path component per segment. Passing `Meshes\\Box.nif` to a single host `join` created a literal backslash filename on Unix. The fixture now builds its host path component by component, independently of the production conversion. A replacement used by the freshness test is staged next to its target.

The [synthetic tests](rust-loader/ck-resources/tests/resource_path_portability.rs) cover mixed separators, a Unicode host parent versus an invalid logical basename, case-folded memory entries with distinct origins, and preview versus strict reads of a released disk probe. An exact-case disk test tries to create two spellings exclusively and checks the lookup for each, according to what the volume actually allowed. It does not assume a filesystem's case behavior from the OS name, perform a case-insensitive disk scan, or establish containment beyond the documented path policy. The existing loose-file versus BA2 ambiguity test retains all its assertions.

**Linux reproduction (x86_64, Rust 1.100.1, synthetic fixtures only):** baseline ck-resources Debug: 19 of 27 passed. Changing only the two existing fixture paths: 23 of 27 passed. Four previous failures disappeared: disk appearance after an earlier miss, former archive winner invalidation, exact disk spelling, and canonicalization error versus spelling mismatch. With the original writer, the new mixed-component and Unicode-parent checks also failed; both pass with the correction.

The complete candidate crate in both Debug and Release has 28 passing and **four failing** tests in each profile (five new checks included). Do not treat either crate run as green:

- Three existing checks expect Windows autonomous handle guarantees that the Linux PAL does not establish: reattached archive strict read, multichunk file inflate with strict publication, and held-source writer exclusion.
- The fourth is **not** a conservative refusal. In `disk_loose_file_and_ba2_freshness_detect_same_size_same_mtime_replacement_and_truncation`, `verify_resolution(..., false)` returns success on Linux after a same-size, same-mtime replacement. The original broken fixture failed before reaching that assertion. With only fixture paths repaired, unchanged production code exhibits the defect. The Unix fallback's placeholder identities do not distinguish the two files. Preview freshness is not a guarantee against replacement. Strict publication of a released loose probe is still refused. The existing regression remains enabled; source identity and coherence require separate R07B work.

From the repository root, run `cargo test --locked --offline --manifest-path rust-loader/ck-resources/Cargo.toml --test resource_path_portability` to verify the five focused cases; repeat with `--release`. Run the same crate with `--no-fail-fast` and no target filter to see the outstanding failures. Independent review confirmed the focused cases and the outstanding Linux failures. Windows Release on exact candidate `d5fe19e` passed all 32 ck-resources tests, including the five new tests, with no failed or ignored tests. This fixture-only scope does not require installed game files. Coordination: [Issue #22](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/22). No Linux installed support is claimed.

## NCK-62 Unix preview identity

[Issue #23](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/23) tracks the bounded R07B change from `b27b457` (parent `d5fe19e`), reconciled onto accepted NCK-61 `1c09292`. Unix descriptor inspection now observes device, inode and link count instead of the historical placeholders. Different observed device/inode pairs invalidate a previous resource target. A match permits ordinary preview checks to continue; it does **not** prove continuity across inode reuse, content immutability, safe containment, local fixed storage, writer exclusion or a transaction across path lookups. Linux installed loading, strict disk-backed publication and verified save/reopen are not established.

Linux x86_64 synthetic checks reproduced the private candidate results in both Debug and Release. Each profile passed **5/5 ck-pal**, **26/26 ck-io** and **29/33 ck-resources**, with zero ignored. From the repository root run `cargo test --locked --offline --no-fail-fast --manifest-path rust-loader/ck-pal/Cargo.toml` for each of `ck-pal`, `ck-io` and `ck-resources`, substituting the crate directory. Repeat with `--release`.

The new `preview_distinguishes_replaced_loose_files_and_reresolves_the_new_bytes` passes with both stamp settings, including fresh bytes, stale verification and read, re-resolution and continued strict refusal. Four existing Linux failures remain enabled in both profiles. Each reports unknown storage locality.

- `disk_loose_file_and_ba2_freshness_detect_same_size_same_mtime_replacement_and_truncation` previously stopped at line 100 when stale verification unexpectedly succeeded. It now passes stale verification and read, missing loose target, shared archive strict refusal and archive truncation. It stops at line 256 on the final strict autonomous archive read.
- `unknown_mutation_invalidates_mutable_shared_ba2_index_until_reattached` expects a strict read after reattachment.
- `multi_chunk_zlib_stream_over_8192_compressed_bytes_decodes_and_detects_errors` expects strict publication of the inflated file.
- `path_policy_provenance_range_and_empty_read_cancellation_are_strictly_enforced` expects held-source writer exclusion.

Separate historical evidence covers the full chain through NCK-65. Windows passed 372 Debug, 455 Release and 77 installed E2E checks with 26 unchanged hashes. Cloud recorded 636 passes and 80 platform-related failures per profile. Standalone Windows Release on exact original source `b27b457`: 3/3 ck-pal, 26/26 ck-io and 32/32 ck-resources, 61 PASS with zero failed or ignored. The five PAL checks and 33 resource checks on Linux include platform-specific tests. No standalone installed E2E or full regression was repeated for this integration; the separate exact later chain evidence above remains distinct.

## NCK-63 GNU/Linux fingerprint candidate

[Issue #24](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/24) integrates R07D source `5c3101e` onto `2a36907`. Scope is limited to unprivileged GNU/Linux processes with a trusted dynamic loader, library search path, system libraries and OpenSSL configuration. The optional [OpenSSL 3 provider](rust-loader/ck-pal/CONTRACT.md#fingerprinting-immutable-bytes) hashes an immutable memory snapshot. Missing or unusable providers yield no fingerprint and cannot admit a base. Windows retains BCrypt. Other Unix targets remain unchanged.

A matching digest cannot establish disk coherence, writer exclusion, strict Linux publication or installed CK 1.11.246 compatibility.

Run `cargo test --locked --offline --manifest-path rust-loader/ck-pal/Cargo.toml` for ck-pal, ck-io and ck-links, substituting the crate directory. For ck-session append `--test profile`. Repeat with `--release`. These checks cover known vectors, provider failures, exact-size synthetic wrong bytes, snapshot binding, cancellation and admission limits.

GNU/Linux x86_64 integration results matched the original candidate. Debug and Release each passed 10 ck-pal, 26 ck-io, 15 ck-links and 7 ck-session profile tests (58 per profile, zero failed or ignored). All formatting, locked offline compilation checks with tests and targeted test commands exited 0. Neither fingerprint executable listed libcrypto in ELF NEEDED entries. Standalone Windows Release on exact original source `5c3101e` passed 5 ck-pal, 26 ck-io, 15 ck-links and 22 ck-session tests (68 PASS, 0 failed, one installed test intentionally ignored). The later chain’s Windows installed E2E evidence above is separate; the installed test and full regression were not repeated for this narrow integration. The Linux provider limitation remains unchanged.

## R07A Linux source refusal

NCK-64 ([Issue #25](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/25)) integrates original `cf4a2ce` (parent `5c3101e`) onto accepted NCK-63 `4e3867ca41fc1e7687c4a3b591ef587b4fd31990`. The integration adds synthetic tests and documentation. `git diff --exit-code cf4a2ce -- rust-loader` confirms identical Rust trees.

The reproduction used Debian 13.7, Linux 6.18.64 x86_64, Rust 1.100.1 (`x86_64-unknown-linux-gnu`) and OpenSSL 3.5.10. The scratch filesystem was ext4 mounted `rw,nosuid,nodev,relatime`. PAL reported `Unknown` storage locality.

From the repository root, set `TMPDIR` to a fresh scratch directory on the filesystem being tested. Run each command with and without `--release`.

```sh
cargo test --locked --offline --manifest-path rust-loader/ck-cli/Cargo.toml --test linux_source_refusal
cargo test --locked --offline --manifest-path rust-loader/ck-cli/Cargo.toml --test entry cli_no_op_save_is_an_exclusive_verified_copy -- --exact
```

The five [Linux refusal tests](rust-loader/ck-cli/tests/linux_source_refusal.rs) passed in each profile (5 passed, 0 failed, 0 ignored, exit 0). The `cargo fmt --manifest-path rust-loader/ck-cli/Cargo.toml --check` command also exited 0. The tests cover:

- Ordinary CLI load and `--save-copy` each exit at input. The input bytes stay intact and the scratch workspace contains only the input.
- A first file-backed `Document::open` reports `Error::SourceLoad`, leaves the reader empty and causes `save_as` to return `NoDocument` without creating output.
- A refused mixed memory/file replacement preserves the prior memory document's status, published generation and revision token.
- On GNU/Linux with OpenSSL 3, an autonomous reader and a write-capable handle can identify the same device/inode, and the preview digest matches the fixture. Strict publication rejects both the file source and preview with their respective generations. The test opens the write-capable handle without writing through it.

The existing `cli_no_op_save_is_an_exclusive_verified_copy` test remains enabled and reports 0 passed, 1 failed, 0 ignored and 1 filtered out (Cargo exit 101) in each Linux profile. The CLI exits 1 before framing, publication or save. Stdout contains startup and partial-coverage messages. Stderr includes the following diagnostic.

```text
phase=Input file="<input>" reason=snapshot ImmutabilityUnproven { reason: NonLocalOrUnknownStorage { locality: Unknown }, generation: SourceGeneration(1) }
```

The old test leaves its 42-byte synthetic input in scratch when the assertion fails. This run found only that input in each failed test's scratch directory and removed the disposable files. The evidence covers this synthetic Linux run. Strict file-backed load, save and reopen on Linux remain unverified.

The focused Windows gate is the existing `entry` command above with `--release`, expecting one passing test. Its assertions verify `phase=Save status=verified` and byte equality for both the input and the saved copy. `linux_source_refusal` is Linux-only. The earlier full Windows chain through NCK-65 passed as recorded above. Standalone focused Windows Release on exact original source `cf4a2ce` passed the one existing `entry` test (1 passed, 0 failed, 0 ignored, 1 filtered, exit 0), preserving the verified-copy contract. Installed E2E and full regression were not repeated for this test-only integration.

## R07E synthetic export retry and destination preservation

NCK-65 ([Issue #26](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/26)) covers the bounded synthetic R07E subset. The original candidate `60f4f45ef7ef322395a3719ecf7e667841b16f79` from `cf4a2ce393803cf05c70ae1ef366393a63c0d437` was integrated onto accepted NCK-64 `ede35885599fabbb31e147dd56ffecd8a9e14ae5`. The Rust tree matches the original candidate. Two new [ck-save tests](rust-loader/ck-save/tests/export_boundaries.rs) use an immutable synthetic ESP and a trusted temporary workspace. Production code, public contracts and existing tests are unchanged.

- One byte below the plugin length is refused with `Budget`. An exact byte limit with insufficient reload budget is refused with `Reload`. Neither attempt leaves the new export directory or touches an unrelated workspace file named `.ck-save-part`. A retry at the exact byte limit with sufficient reload budget succeeds without reapplying the edit. An independently constructed expected plugin checks every byte, including an opaque field. A fresh in-memory Session using a new source revision resolves both exported FLST slots to the expected record.
- A second export to an already published directory fails with `Io(AlreadyExists)`. The first output and an unrelated file in that directory both survive unchanged. A different directory receives only the updated plugin. This covers refusal to create an existing directory. The final hard link is never attempted on that path.

Run from the repository root on Linux.

```sh
cargo test --locked --offline --manifest-path rust-loader/ck-save/Cargo.toml --no-fail-fast
cargo test --locked --offline --manifest-path rust-loader/ck-save/Cargo.toml --no-fail-fast --release
cargo fmt --manifest-path rust-loader/ck-save/Cargo.toml --check
```

Both profiles passed 15 tests each (4 unit, 9 existing export, 2 new), with zero failures or ignored tests. All three commands exited 0. Elapsed times including builds were 14.453 s for Debug and 12.700 s for Release. Formatting took 0.101 s.

The earlier Windows chain on `60f4f45` passed 15 Release ck-save tests and 77 installed checks with 26 hashes unchanged. Standalone Windows Release on exact original source `60f4f45` passed 15 ck-save tests (4 unit, 9 existing integration, 2 new integration; zero failed or ignored, exit 0). No installed E2E or full regression was rerun for this integration. These tests do not establish behavior on filesystems without hard links, failure at the final hard link, crash durability or strict Linux file-backed save and reopen.

<a id="r07d-provider-verification"></a>
## R07D independent GNU/Linux fingerprint verification

[Issue #37](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/37) tested unchanged source `c93a7d43955735a5ef1aa69bcabb6cf10fbbc59b` in one unprivileged cloud environment. Debian 13.7, Linux 6.18.64 x86_64, rustc and Cargo 1.100.1, `x86_64-unknown-linux-gnu`. A caller of `ck_pal::sha256` mapped `/usr/lib/x86_64-linux-gnu/libcrypto.so.3` (OpenSSL 3.5.10). OpenSSL listed SHA256 under the active default provider. Across all 22 test executables, `readelf -d` showed only `libgcc_s.so.1`, `libc.so.6` and `ld-linux-x86-64.so.2` in NEEDED.

From the repository root run `cargo test --locked --offline --manifest-path rust-loader/<crate>/Cargo.toml`, adding `--test profile` only for ck-session. Repeat with `--release`. Each Cargo run and a second direct run of each emitted test executable exited 0. Counts below are per run, with **0 failed, 0 ignored and 0 filtered** in every row.

| Scope | Debug passed | Release passed |
|---|---:|---:|
| ck-pal | 10 | 10 |
| ck-io | 26 | 26 |
| ck-links | 15 | 15 |
| ck-session profile | 7 | 7 |
| Total | 58 | 58 |

- **Bytes.** Twice per profile, all ten PAL outputs matched GNU `sha256sum` 9.7 and Python 3.12.16 `_sha2.sha256` byte for byte (40/40). The latter supplied the independent implementation because this host's `sha256sum` links libcrypto. Inputs were the [six published and boundary vectors](rust-loader/ck-pal/tests/fingerprint.rs) (empty, ASCII `abc`, first 63/64/65/128 bytes of 0 through 127), hex `00 01 02`, `00 09 02`, one zero and 330,776,576 zeros. The exact-size zero digest was `ce32ede9a0191f9ef7018e945c69d435f561c7ad91ad82c5456541e4aba4de50`, different from the pinned base.
- **Binding.** [ck-links](rust-loader/ck-links/src/native.rs) used the original proof for its own snapshot. Changing the middle byte from 01 to 09 returned the new digest at both generation 1 and generation 2. A failed proof on its own source stayed unavailable. Exact-size zeros, absent digest and a one-byte source carrying the pinned digest all failed admission. [Session](rust-loader/ck-session/tests/profile.rs) refused an unverified base, a borrowed identity with different reads and a missing base at Links. Cancellation stopped at PrepareStore. None published.
- **Provider controls.** [PAL](rust-loader/ck-pal/src/linux_digest.rs) returned `None` for load failure (`/dev/null`), missing symbol (`libc.so.6`), unknown algorithm and SHA512 output length. A naturally absent provider, a second Linux configuration and Windows were **NOT RUN** in this cloud check. Strict installed Linux CK 1.11.246 remains **BLOCKED pending verified C10 implementation**. Memory fingerprints cannot establish file coherence.

### R07D Windows verification and independent review

On Windows NT 10.0.26300.0 x86_64, Rust/Cargo 1.100.1 (`x86_64-pc-windows-gnu`), the same immutable Rust tree `0dab1c0d70e5e87dabe89958499e99b43a1e374a` ran the same four locked/offline commands in both profiles. All commands exited 0.

| Scope | Debug passed | Release passed | Ignored per profile |
|---|---:|---:|---:|
| ck-pal | 5 | 5 | 0 |
| ck-io | 26 | 26 | 0 |
| ck-links | 15 | 15 | 0 |
| ck-session `--test profile` | 7 | 7 | 1 |
| Total | 53 | 53 | 1 |

There were zero failures or filtered tests. The ignored Windows-only `changed_author_byte_fails_at_links_unless_cancelled_earlier` requires installed Fallout4.esm and was not run: R07D verifies the provider and memory binding, not the installed profile. Both executed Windows fingerprint test binaries imported `bcrypt.dll`; both passed the empty, abc, and block-boundary vectors. Python 3.15.2 `_sha2.sha256` independently reproduced all six expected digests twice (12/12). No installed game data was read or modified by this verification.

Fresh independent Linux review of report candidate `e7a3368f7bab5608369f57529314be9bb2c583b5` returned GO with no findings: 58 Debug and 58 Release tests passed again; 40/40 fresh oracle comparisons and 22 ELF dependency checks reproduced. The coordinating reviewer separately verified the Windows logs, provider import and oracle. A naturally missing OpenSSL provider and another Linux distribution were not exercised; strict installed Linux remains blocked pending C10 implementation and verification. No production code or test changed.

## R07B Linux source-proof decision matrix

[Issue #36](https://github.com/tetravortex7-dev/New-Creation-Kit/issues/36) evaluates unchanged source `9a5def30c5f9ac3ec880e4a74227b6540f426dd0` on Debian GNU/Linux 13.7, Linux 6.18.64 x86_64, rustc and Cargo 1.100.1 (`x86_64-unknown-linux-gnu`). The disposable fixture directory was on ext4 (`rw,nosuid,nodev,relatime`, observed with `findmnt -T "$TMPDIR" -no FSTYPE,OPTIONS`). **Refuse strict disk input on this deployment.** Acceptance of this evidence establishes no Linux source-integrity guarantee.

| Required proof | Proven observation on this run | Unknown or unsupported property and strict decision |
|---|---|---|
| Local fixed storage | The mount reported ext4. [PAL](rust-loader/ck-pal/src/fallback.rs) returned `Unknown` on the opened regular file. | Backing storage and mount stability are unknown. A filesystem name or device number cannot certify locality. Refuse autonomous input with `NonLocalOrUnknownStorage { locality: Unknown }`. |
| Descriptor continuity | PAL matched the descriptor's device and inode. With the original still named elsewhere, replacing 128 bytes of `0xAA` with 128 of `0xBB` at equal mtime changed the pair. The 256-byte shared-handle control still validated the original after rename. | The pair is weak. Reuse after release and changes to bytes on the same inode remain possible. No 128-bit ID. Reject changed targets as stale and refuse strict reuse even on a match. |
| Names, links and containment | For `first.esp` containing ASCII `preview`, PAL observed link counts 1 → 2 → 1 → 0 through alias creation and both unlinks. The alias and the detached descriptor matched the original identity. | Neither one link nor a canonical path proves containment. A detached object has no surviving name here. Unix `is_reparse_point = false` does not check symlink traversal. Ancestor swaps, mount changes and alias races remain unproven. Refuse ambiguous or unbound paths. |
| Writer exclusion | A write-capable open succeeded alongside an autonomous reader on the same pair, without writing. Separately, a shared 256-byte `0xAA` → `0xBB` rewrite with restored mtime returned fresh `0xBB` bytes with zero cache hits or overlap reuse. | The requested mode provides no Unix exclusion. Shared mode returns `NonExclusiveSharing`. Refuse strict use even with matching metadata, read-only permissions or an advisory lock. |
| Coherent snapshot origin | The bounded preview digest matched the synthetic input. Publication rejected both file (generation 4) and preview (5). A shared-source copy had `OwnedImmutableMemory` and `UnprovenOrigin`. | No evidence that all chunks came from one source state. Neither a digest nor immutable copied bytes supplies that proof. Refuse a coherent snapshot and publication. |

The [classifier](rust-loader/ck-io/src/identity.rs) checks sharing, regular file, locality, reparse status, link count above one and strong ID in that order. Unknown locality masks later checks on ordinary autonomous Linux opens, including two links. No separate Linux `MultipleHardLinks` result was observed. The synthetic local/remote/removable/unknown classifier controls exercise policy only. [PAL error mapping](rust-loader/ck-pal/src/types.rs) also treats raw 32/33 as sharing violations across targets. On this Linux host they mean EPIPE/EDOM, so that diagnostic cannot establish exclusion.

### Reproduction and controls

Set `TMPDIR` to a fresh empty directory on the measured filesystem. From the repository root run each command twice in Debug and twice with `--release`. For each manifest also run `cargo fmt --manifest-path <manifest> --check` once and `cargo check --locked --offline --manifest-path <manifest> --tests` in both profiles.

```sh
cargo test --locked --offline --manifest-path rust-loader/ck-pal/Cargo.toml
cargo test --locked --offline --manifest-path rust-loader/ck-io/Cargo.toml
cargo test --locked --offline --manifest-path rust-loader/ck-resources/Cargo.toml --test resource_path_portability
cargo test --locked --offline --manifest-path rust-loader/ck-cli/Cargo.toml --test linux_source_refusal
```

All formatting and compilation checks exited 0. Both runs agreed in each profile. Every row had **0 failed, 0 ignored, 0 filtered, Cargo exit 0** per run.

| Suite | Debug passes (1 / 2) | Release passes (1 / 2) |
|---|---:|---:|
| ck-pal (4 unit, 2 fingerprint, 4 pal_contract) | 10 / 10 | 10 / 10 |
| ck-io (4 format_equivalence, 9 identity_stale_and_races, 6 review_regressions, 7 source_and_window) | 26 / 26 | 26 / 26 |
| ck-resources resource_path_portability | 6 / 6 | 6 / 6 |
| ck-cli linux_source_refusal | 5 / 5 | 5 / 5 |

These are harness counts. Empty unit/doc targets contribute zero. The conditional hard-link block and Windows-only assertions in [ck-io](rust-loader/ck-io/tests/identity_stale_and_races.rs) supply no Linux exclusion or alias-refusal evidence. The [Unix PAL test](rust-loader/ck-pal/tests/pal_contract.rs) requires hard-link creation to succeed. The [resource preview test](rust-loader/ck-resources/tests/resource_path_portability.rs) replaced `Meshes/Item.nif` (`one` → `two`, identical length and mtime). Verification of the old lookup and preview reads with both stamp settings returned `PathTargetReplaced`. Fresh preview returned `two`, strict verification returned `HandleReleased`.

All five [CLI/document cases](rust-loader/ck-cli/tests/linux_source_refusal.rs) executed, including the GNU digest control. First open left no view and save returned `NoDocument`. Refusing a mixed replacement preserved the memory view, generation and revision. [Strict snapshot construction](rust-loader/ck-io/src/source.rs) validates before calling the copy routine. The input error returns no coherent snapshot.

For a separate CLI control, reproduce the test's 42-byte TES4/HEDR `Test.esp` (SHA-256 `5fd7b1e2616b925b5ae232fe33248515a867830141e85cde117221b6d220e986`). With that directory as working directory and `TMPDIR`, run the built `ck-cli` with the absolute input path, then with `--save-copy` before the path. Add a hard link named `Alias.esp` and repeat both commands on the original. Twice per profile with fresh fixtures, all 16 processes exited **1** with the [R07A input diagnostic](#r07a-linux-source-refusal) at generation 1. No framing, publish, save or completion marker appeared on stdout. Bytes, directory entries and link counts matched the pre-command state each time. No output workspace remained.

### C10 handoff

[C10](tasks/core.md#c10) must restrict any positive decision to a verified deployment and filesystem class. Require descriptor-bound local fixed backing, strong identity across the required lifetime, trusted path resolution with stable ancestors and mount binding, and a single bound name. Require enforced exclusion of existing and new writers, including writable mappings, through the entire verified copy. Bind coherent bytes to the validated source, generation and instance. Preserve pre/post handle and path checks, cancellation, capacity bounds and refusal on loss of proof. No such positive class was established here.

Inject replacement, truncation, link and mount ambiguity around open and verified copy. Require explicit refusal on unknowns and unchanged integrity guarantees on supported controls. Run `cargo test --locked --offline --manifest-path rust-loader/ck-io/Cargo.toml --test source_and_window` plus a new `register_c10` or equivalent named regression in both profiles. This report did not exercise mount or symlink races, inode reuse, torn copies, other deployments, Windows, installed files, verified export/reopen or native compatibility. Strict Linux publication remains blocked.

### R07B independent review and acceptance

Fresh independent review of exact report candidate `ea8c790531a28e5a6ee13e8f26dc7431eee0d514` returned GO for report-only evidence, with no blocking findings. On the same Linux configuration, all four test suites passed 47/47 in two Debug and two Release runs (188 executions), no failed, ignored or filtered tests. The reviewer independently repeated all 16 CLI refusal controls with the same synthetic fixture digest, unchanged directory entries, contents, link counts and descriptor identity. Formatting, compile checks and `git diff --check` passed; the Rust tree remained `0dab1c0d70e5e87dabe89958499e99b43a1e374a`. Windows and installed files were not tested because the card evaluates Linux-only proof limitations. R07B report accepted; C10 is eligible for separate scoped work, but no positive strict Linux storage class was established.

## C10 Linux refusal controls

The [implementation](rust-loader/ck-io/CONTRACT.md#c10-linux-file-admission) admits no Linux disk deployment for strict publication. No fixture or mount type supplies all of the [R07B proofs](#c10-handoff). The positive copy control uses independently constructed immutable memory. Linux file preview is a separate, untrusted operation.

Use two existing private writable scratch locations on different filesystems. Set `TMPDIR` to the first and `NCK_C10_SECOND_ROOT` to the second. Both must permit regular files and the first must support symlinks, hard links and timestamp restoration. The Linux GNU digest control requires the trusted provider described under [R07D](#r07d-provider-verification). From the repository root run these commands and repeat with `--release` before the test selector.

```sh
cargo test --manifest-path rust-loader/ck-io/Cargo.toml --locked --offline --lib
cargo test --manifest-path rust-loader/ck-io/Cargo.toml --locked --offline --test source_and_window
cargo test --manifest-path rust-loader/ck-io/Cargo.toml --locked --offline --test register_c10 -- --include-ignored --nocapture --test-threads=1
cargo test --manifest-path rust-loader/ck-cli/Cargo.toml --locked --offline --test linux_source_refusal
```

Require the [cross-filesystem test](rust-loader/ck-io/tests/register_c10.rs) to execute. It checks distinct device numbers, opens through an ancestor symlink and switches that route to the second fixture after the first preview read. A missing second location or the same device fails this explicit test. A default run skips it. The test changes only disposable names. It does not remount storage or test a privileged mount race.

Each original consists of 262181 bytes of 0x41 (one 256 KiB chunk and 37 bytes), SHA-256 `f68f452036a9b070d68a7976071f18beec52469b980a3e909c3a258958dae0ab`. The controls require all of the following.

- A real autonomous descriptor permits both pre-existing and new write-capable handles. Neither matching device/inode nor the preview digest permits strict use. Strict source generation 13 and preview generation 17 fail independently.
- The read observer delegates to the actual open descriptor, including all guarantee and validation calls. Strict copy refuses before the first payload read. Only the bounded preview reaches the deliberate mutation. Replacement at equal size and mtime and cross-device retargeting invalidate the path. Truncation, unlink and link transitions 1 → 2 and 2 → 1 discard the preview.
- An ancestor substitution that resolves to the same target and a same-inode rewrite with restored mtime can escape metadata detection. The latter yields a mixed preview with first byte 0x41 and last byte 0x42. Both remain unpublishable. No positive continuity, path containment, mapping exclusion or alias-free interval is inferred.
- Verify cancellation between reads, the size ceiling, and a successful independent owned-memory copy with a new instance and generation. Keep Windows and installed verification separate.
