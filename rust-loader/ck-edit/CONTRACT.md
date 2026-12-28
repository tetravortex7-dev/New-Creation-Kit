# Module 17: Edit

One mutable standalone draft borrows the Session exclusively and pins its currently published snapshot. Immutable readers keep their original view. An independent session has a separate draft; two drafts or a new publication cannot overlap on the same writer. A revision token belongs to a single editor, not just the store or numeric sequence. Any successful change or undo advances it without wrapping. Equal-value edits do not consume a revision or an undo slot. Dropping a draft discards it.

## Admitted operations

- `ReplaceListSlot`: replace one existing scalar root LNAM in an uncompressed, flag-free FLST v131 whose **entire observed body consists of LNAMs**. Require a unique, unoverridden, active-file own definition. Borrow the replacement raw ID and bound version together from an original slot of that same record: never derive wire IDs from winner headers across master namespaces. Occurrence index and order are preserved. No ID, count, size or group position changes. Unknown or extra subrecords, native-only types, overlays on a master's winner and supplied usage evidence are not silently accepted.
- `SwapListSlots`: atomically swap the current projected `(raw, target)` values of two existing scalar root LNAM slots (`index_a`, `index_b`) in one validated writable active-own FLST v131, preserving slot count, occurrence indexes, file offsets, and exact `Target::Physical` / `Target::Builtin` identities (including previously edited slots) while coalescing each slot against its original base value. Same index or identical current slot values are no-ops preserving revision, delta, history, and group bytes.
- `RevertFormChanges`: atomically revert all pending slot changes on one validated writable active-own FLST v131 without disturbing other modified forms.

## Grouped undo retention and cumulative budget

Both `RevertFormChanges` and `SwapListSlots` push a single grouped undo step onto `Editor`'s undo stack and draw from one cumulative byte budget (`DEFAULT_GROUP_HISTORY_BUDGET_BYTES = 1 MiB`, configurable via `with_group_history_budget`):

- `RevertFormChanges` retains `Box<[Change]>` and charges `count * size_of::<Change>()` bytes (matching exact retained payload size).
- `SwapListSlots` retains `Box<[SwapSlotPrior; 2]>` (each slot storing its `usize` index and `Option<Change>` prior overlay so undo restores both prior overlays and prior absence) and charges `SWAP_GROUP_HISTORY_ENTRY_BYTES = size_of::<[SwapSlotPrior; 2]>()` bytes (matching exact retained payload size).
- Cumulative charge is checked before allocating or mutating state (`Error::HistoryBudgetExceeded { requested_bytes, budget_bytes }`) and the exact entry charge is released on `undo`. No-op and failed operations preserve revision, delta, history, and `group_history_bytes`.

Initial dependency evidence comes from Session (Store, Links, Usage, Init, Validate). Draft incoming occurrences are computed from the base plus the sparse delta, in canonical owner/slot order; repeated and self references remain separate. These are known LNAM references only, **not** a native usage graph. There is no native callback, inference of native usage from links, live CK operation, source reading or write in the library. Unknown native effects remain unknown. This is not a claim of native behavioural equivalence.

`Editor::changes` exposes only net changes in deterministic snapshot-row/slot order, with original and final raw/target pairs, version handle and the absolute four-byte offset within the active source of the **pinned snapshot**. Writing results is outside this crate. Save must still verify immutable source identity/revision and original bytes, exact destination, surrounding file invariants and reload; these offsets alone are not write authorization. Returning to the starting value removes the change but can itself be undone. The caller bounds the undo history. Validation errors leave revision, delta and history untouched.

No general creation, duplication, deletion, removal of override, remapping or allocation of new FormIDs: modules 09–16 do not prove complete physical reference coverage, group children, native usage, master/nextFormID bookkeeping or semantics of opaque fields. These operations return explicit refusals, not successful no-ops. Undoing a draft edit is not equivalent to deleting a form or revealing a master. No modification to other modules or the original store.

## Checking and later optimization

Use `cargo test --locked --offline` in this crate. The round-trip test applies the advertised four-byte delta to an independent in-memory copy, reloads via Session and checks ordered targets. The optional `cargo run --locked --offline --example verify_capture -- <Fallout4.esm>` reads six known original records (file size 330,776,576), repackages them in synthetic envelopes and adds one LNAM-only active fixture. It requires a refusal on an original FLST containing other fields and a successful edit and undo linking genuine targets. Not a whole-file or editor E2E.

Potential, not measured: cache validated slot offsets per edited version in its owning draft (currently rescan that record on edit); for repeated reverse queries, reuse a generation-specific reverse occurrence index with sparse additions/removals instead of scanning all published list slots. Keep the current recomputation as the oracle and confirm demand first.
