use ck_edit::{Change, Editor, Error, Operation, SWAP_GROUP_HISTORY_ENTRY_BYTES};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session, View};
use ck_store::FormHandle;
use std::mem::size_of;

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn record(tag: &[u8; 4], id: u32, flags: u32, body: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.iter().flat_map(|r| r.iter().copied()).collect();
    [
        b"GRUP".as_slice(),
        &((24 + body.len()) as u32).to_le_bytes(),
        tag.as_slice(),
        &[0; 12],
        body.as_slice(),
    ]
    .concat()
}

fn tes4(flags: u32, count: u32, masters: &[&[u8]]) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        count.to_le_bytes(),
        0x2000u32.to_le_bytes(),
    ]
    .concat();
    let mut body = sub(b"HEDR", &hedr);
    for m in masters {
        body.extend(sub(b"MAST", m));
        body.extend(sub(b"DATA", &[0; 8]));
    }
    record(b"TES4", 0, flags, &body)
}

fn load_session() -> (Session, View) {
    let k1 = record(b"KYWD", 0x00000801, 0, &[]);
    let k2 = record(b"KYWD", 0x00000802, 0, &[]);
    let g1 = record(b"GLOB", 0x00000810, 0, &[]);
    let base = [
        tes4(0x1, 3, &[]),
        group(b"KYWD", &[k1, k2]),
        group(b"GLOB", &[g1]),
    ]
    .concat();
    let flst_a = record(
        b"FLST",
        0x01000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_b = record(
        b"FLST",
        0x01000802,
        0,
        &[
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat(),
    );
    let active_mod = [
        tes4(0, 2, &[b"Base.esm\0"]),
        group(b"FLST", &[flst_a, flst_b]),
    ]
    .concat();
    let base_src = MemorySource::from_vec(base, SourceGeneration::new(1));
    let mod_src = MemorySource::from_vec(active_mod, SourceGeneration::new(2));
    let plugins = [
        Plugin {
            name: b"Base.esm",
            revision: Some(SourceRevision(1)),
            active: false,
            source: &base_src,
        },
        Plugin {
            name: b"Mod.esp",
            revision: Some(SourceRevision(2)),
            active: true,
            source: &mod_src,
        },
    ];
    let mut session = Session::new(1, 32 << 20);
    let view = session.load(&plugins).unwrap();
    (session, view)
}

fn find_handle(view: &View, local_id: u32) -> FormHandle {
    let reg = view.registry();
    view.forms()
        .iter()
        .find(|f| {
            let entry = reg.form(f.handle).unwrap();
            entry.stable_key.namespace().canonical_name() == "mod.esp"
                && entry.stable_key.local().raw() == local_id
        })
        .unwrap()
        .handle
}

fn projected_raws(editor: &Editor<'_>, form: FormHandle, len: usize) -> Vec<u32> {
    (0..len)
        .map(|i| editor.projected_slot(form, i).unwrap().raw)
        .collect()
}

#[test]
fn swap_history_limits_zero_and_one() {
    let (mut session, view) = load_session();
    let flst_a = find_handle(&view, 0x00000801);

    {
        let mut ed0 = Editor::new(&mut session, 0).unwrap();
        let r0 = ed0.revision();
        let noop = ed0
            .apply(
                &r0,
                Operation::SwapListSlots {
                    form: flst_a,
                    index_a: 0,
                    index_b: 0,
                },
            )
            .unwrap();
        assert_eq!(noop.sequence(), 0);
        assert_eq!(
            ed0.apply(
                &r0,
                Operation::SwapListSlots {
                    form: flst_a,
                    index_a: 0,
                    index_b: 1,
                },
            )
            .unwrap_err(),
            Error::HistoryLimit
        );
    }

    let mut ed1 = Editor::new(&mut session, 1).unwrap();
    let r0 = ed1.revision();
    let r1 = ed1
        .apply(
            &r0,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();
    assert_eq!(r1.sequence(), 1);
    assert_eq!(ed1.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    assert_eq!(
        ed1.apply(
            &r1,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 1,
                index_b: 2,
            },
        )
        .unwrap_err(),
        Error::HistoryLimit
    );
    let r2 = ed1.undo(&r1).unwrap();
    assert_eq!(ed1.changes().len(), 0);
    assert_eq!(ed1.group_history_bytes(), 0);
    let r3 = ed1
        .apply(
            &r2,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 1,
                index_b: 2,
            },
        )
        .unwrap();
    assert_eq!(r3.sequence(), 3);
    assert_eq!(ed1.changes().len(), 2);
    assert_eq!(ed1.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
}

#[test]
fn swap_exact_group_budget_and_mixed_revert_interplay() {
    assert!(SWAP_GROUP_HISTORY_ENTRY_BYTES >= 2 * (size_of::<usize>() + size_of::<Change>()));
    assert!(SWAP_GROUP_HISTORY_ENTRY_BYTES > 2 * size_of::<Change>());

    let (mut session, view) = load_session();
    let flst_a = find_handle(&view, 0x00000801);
    let flst_b = find_handle(&view, 0x00000802);

    let below_swap = SWAP_GROUP_HISTORY_ENTRY_BYTES - 1;
    {
        let mut ed_low = Editor::new(&mut session, 16)
            .unwrap()
            .with_group_history_budget(below_swap);
        let l0 = ed_low.revision();
        assert_eq!(
            ed_low
                .apply(
                    &l0,
                    Operation::SwapListSlots {
                        form: flst_a,
                        index_a: 0,
                        index_b: 1,
                    },
                )
                .unwrap_err(),
            Error::HistoryBudgetExceeded {
                requested_bytes: SWAP_GROUP_HISTORY_ENTRY_BYTES,
                budget_bytes: below_swap,
            }
        );
        assert_eq!(ed_low.revision().sequence(), 0);
        assert_eq!(ed_low.changes().len(), 0);
        assert_eq!(ed_low.group_history_bytes(), 0);

        let l1 = ed_low
            .apply(
                &l0,
                Operation::ReplaceListSlot {
                    form: flst_a,
                    index: 0,
                    original_value_from: 1,
                },
            )
            .unwrap();
        assert_eq!(ed_low.group_history_bytes(), 0);
        let l2 = ed_low
            .apply(&l1, Operation::RevertFormChanges(flst_a))
            .unwrap();
        assert_eq!(l2.sequence(), 2);
        assert_eq!(ed_low.group_history_bytes(), size_of::<Change>());
    }

    let swap_plus_one = SWAP_GROUP_HISTORY_ENTRY_BYTES + size_of::<Change>();
    let mut ed = Editor::new(&mut session, 16)
        .unwrap()
        .with_group_history_budget(swap_plus_one);
    let r0 = ed.revision();
    let r1 = ed
        .apply(
            &r0,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();
    assert_eq!(ed.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    assert_eq!(
        ed.apply(&r1, Operation::RevertFormChanges(flst_a))
            .unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: SWAP_GROUP_HISTORY_ENTRY_BYTES + 2 * size_of::<Change>(),
            budget_bytes: swap_plus_one,
        }
    );
    assert_eq!(
        ed.apply(
            &r1,
            Operation::SwapListSlots {
                form: flst_b,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: 2 * SWAP_GROUP_HISTORY_ENTRY_BYTES,
            budget_bytes: swap_plus_one,
        }
    );
    assert_eq!(ed.revision().sequence(), 1);
    assert_eq!(ed.changes().len(), 2);
    assert_eq!(ed.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);

    let r2 = ed
        .apply(
            &r1,
            Operation::ReplaceListSlot {
                form: flst_b,
                index: 0,
                original_value_from: 1,
            },
        )
        .unwrap();
    let r3 = ed.apply(&r2, Operation::RevertFormChanges(flst_b)).unwrap();
    assert_eq!(ed.group_history_bytes(), swap_plus_one);
    assert_eq!(ed.changes().len(), 2);

    let r4 = ed.undo(&r3).unwrap();
    assert_eq!(ed.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    assert_eq!(ed.changes().len(), 3);
    let r5 = ed.undo(&r4).unwrap();
    assert_eq!(ed.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    let r6 = ed.undo(&r5).unwrap();
    assert_eq!(ed.group_history_bytes(), 0);
    assert_eq!(ed.changes().len(), 0);

    let r7 = ed
        .apply(
            &r6,
            Operation::SwapListSlots {
                form: flst_b,
                index_a: 0,
                index_b: 2,
            },
        )
        .unwrap();
    assert_eq!(r7.sequence(), 7);
    assert_eq!(ed.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    assert_eq!(projected_raws(&ed, flst_b, 3), vec![0x802, 0x801, 0x810]);
}

#[test]
fn batch_group_payload_releases_only_changed_prior_slots_and_rejects_stale_or_full() {
    use ck_edit::{SlotCopies, BATCH_HISTORY_SLOT_BYTES};
    let (mut session, view) = load_session();
    let f = find_handle(&view, 0x801);
    let copies = SlotCopies::new(&[(2, 2), (0, 1)]).unwrap();
    let swap = SlotCopies::new(&[(0, 2), (2, 0)]).unwrap();
    let noop = SlotCopies::new(&[(1, 0), (2, 2)]).unwrap();
    let b = BATCH_HISTORY_SLOT_BYTES;
    let mut ed = Editor::new(&mut session, 2)
        .unwrap()
        .with_group_history_budget(3 * b);
    let initial = ed.revision();
    let (r, n) = ed.batch_copy_list_slots(&initial, f, &copies).unwrap();
    assert_eq!((n, ed.group_history_bytes(), ed.undo_depth()), (1, b, 1));
    let old = ed.changes().copied().collect::<Vec<_>>();
    assert_eq!(
        ed.batch_copy_list_slots(&initial, f, &noop).unwrap_err(),
        Error::StaleRevision
    );
    let (r, n) = ed.batch_copy_list_slots(&r, f, &noop).unwrap();
    assert_eq!((n, ed.group_history_bytes(), ed.undo_depth()), (0, b, 1));
    let (r, n) = ed.batch_copy_list_slots(&r, f, &swap).unwrap();
    assert_eq!(
        (n, ed.group_history_bytes(), ed.undo_depth()),
        (2, 3 * b, 2)
    );
    assert_eq!(
        ed.batch_copy_list_slots(&r, f, &swap).unwrap_err(),
        Error::HistoryLimit
    );
    let full = ed.changes().copied().collect::<Vec<_>>();
    let (same, n) = ed
        .batch_copy_list_slots(&r, f, &SlotCopies::new(&[(0, 0), (2, 2)]).unwrap())
        .unwrap();
    assert_eq!((same.sequence(), n), (r.sequence(), 0));
    assert_eq!((ed.undo_depth(), ed.group_history_bytes()), (2, 3 * b));
    assert_eq!(ed.changes().copied().collect::<Vec<_>>(), full);
    let r = ed.undo(&r).unwrap();
    assert_eq!(ed.group_history_bytes(), b);
    assert_eq!(ed.changes().copied().collect::<Vec<_>>(), old);
    let r = ed.undo_steps(&r, 1).unwrap();
    assert_eq!(
        (
            ed.group_history_bytes(),
            ed.undo_depth(),
            ed.changes().len()
        ),
        (0, 0, 0)
    );
    let mut ed = ed.with_group_history_budget(b - 1);
    assert_eq!(
        ed.batch_copy_list_slots(&r, f, &copies).unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: b,
            budget_bytes: b - 1
        }
    );
    assert_eq!(
        (
            ed.group_history_bytes(),
            ed.undo_depth(),
            ed.changes().len()
        ),
        (0, 0, 0)
    );
}
