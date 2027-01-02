use super::{
    AvifChange, AvifKey, Change, FactChange, GlobChange, GmstChange, Key, KywdChange, KywdKey,
    SwapSlotPrior,
};
use std::mem::size_of;

pub const DEFAULT_GROUP_HISTORY_BUDGET_BYTES: usize = 1 << 20;
pub const SWAP_GROUP_HISTORY_ENTRY_BYTES: usize = size_of::<[SwapSlotPrior; 2]>();
pub const MOVE_GROUP_HISTORY_SLOT_BYTES: usize = size_of::<Option<Change>>();
pub const REVERT_ALL_GROUP_HISTORY_SLOT_BYTES: usize = size_of::<(Key, Change)>();

pub const fn move_group_history_entry_bytes(affected_slots: usize) -> Option<usize> {
    affected_slots.checked_mul(MOVE_GROUP_HISTORY_SLOT_BYTES)
}

pub const fn revert_all_group_history_entry_bytes(affected_slots: usize) -> Option<usize> {
    affected_slots.checked_mul(REVERT_ALL_GROUP_HISTORY_SLOT_BYTES)
}

pub fn mixed_revert_bytes(slots: usize, globs: usize, kywds: usize) -> Option<usize> {
    mixed_revert_bytes_all(slots, globs, kywds, 0)
}

pub fn mixed_revert_bytes_all(
    slots: usize,
    globs: usize,
    kywds: usize,
    gmsts: usize,
) -> Option<usize> {
    mixed_revert_bytes_with_avif(slots, globs, kywds, gmsts, 0)
}

pub fn mixed_revert_bytes_with_avif(
    slots: usize,
    globs: usize,
    kywds: usize,
    gmsts: usize,
    avifs: usize,
) -> Option<usize> {
    mixed_revert_bytes_with_fact(slots, globs, kywds, gmsts, avifs, 0)
}

pub fn mixed_revert_bytes_with_fact(
    slots: usize,
    globs: usize,
    kywds: usize,
    gmsts: usize,
    avifs: usize,
    facts: usize,
) -> Option<usize> {
    revert_all_group_history_entry_bytes(slots)?
        .checked_add(facts.checked_mul(size_of::<(usize, FactChange)>())?)?
        .checked_add(globs.checked_mul(size_of::<(usize, GlobChange)>())?)?
        .checked_add(kywds.checked_mul(size_of::<(KywdKey, KywdChange)>())?)?
        .checked_add(gmsts.checked_mul(size_of::<(usize, GmstChange)>())?)?
        .checked_add(avifs.checked_mul(size_of::<(AvifKey, AvifChange)>())?)
}
