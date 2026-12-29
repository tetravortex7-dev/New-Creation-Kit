use super::*;
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::Plugin;
use std::mem::size_of_val;

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn rec(tag: &[u8; 4], id: u32, flags: u32, body: &[u8]) -> Vec<u8> {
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

fn grup(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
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

pub(super) fn actual_group_payload_bytes(editor: &Editor<'_>) -> usize {
    editor
        .undo
        .iter()
        .map(|entry| match entry {
            UndoEntry::Glob { .. }
            | UndoEntry::Gmst { .. }
            | UndoEntry::Kywd { .. }
            | UndoEntry::KywdForm { .. }
            | UndoEntry::Single { .. } => 0,
            UndoEntry::Scalars(prior) => size_of_val(&**prior),
            UndoEntry::Group { prior, .. } => size_of_val(&**prior),
            UndoEntry::Swap { prior, .. } => size_of_val(&**prior),
            UndoEntry::Batch { prior, .. } => size_of_val(&**prior),
            UndoEntry::Move { prior, .. } => size_of_val(&**prior),
            UndoEntry::RevertAll {
                prior,
                globs,
                kywds,
                gmsts,
                avifs,
                facts,
            } => {
                size_of_val(&**prior)
                    + size_of_val(&**globs)
                    + size_of_val(&**kywds)
                    + size_of_val(&**gmsts)
                    + size_of_val(&**avifs)
                    + size_of_val(&**facts)
            }
        })
        .sum()
}

#[test]
fn mixed_swap_and_revert_actual_payload_matches_accounting_and_never_exceeds_budget() {
    assert_eq!(
        SWAP_GROUP_HISTORY_ENTRY_BYTES,
        size_of::<[SwapSlotPrior; 2]>()
    );
    assert!(SWAP_GROUP_HISTORY_ENTRY_BYTES >= 2 * (size_of::<usize>() + size_of::<Change>()));

    let hedr_base = [
        0.95f32.to_le_bytes(),
        2u32.to_le_bytes(),
        0x803u32.to_le_bytes(),
    ]
    .concat();
    let base_bytes = [
        rec(b"TES4", 0, 0x1, &sub(b"HEDR", &hedr_base)),
        grup(
            b"KYWD",
            &[
                rec(b"KYWD", 0x00000801, 0, &[]),
                rec(b"KYWD", 0x00000802, 0, &[]),
            ],
        ),
    ]
    .concat();
    let hedr_mod = [
        0.95f32.to_le_bytes(),
        2u32.to_le_bytes(),
        0x803u32.to_le_bytes(),
    ]
    .concat();
    let mod_header = rec(
        b"TES4",
        0,
        0,
        &[
            sub(b"HEDR", &hedr_mod),
            sub(b"MAST", b"Base.esm\0"),
            sub(b"DATA", &[0; 8]),
        ]
        .concat(),
    );
    let lnam_pair = [
        sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        sub(b"LNAM", &0x00000802u32.to_le_bytes()),
    ]
    .concat();
    let mod_bytes = [
        mod_header,
        grup(
            b"FLST",
            &[
                rec(b"FLST", 0x01000801, 0, &lnam_pair),
                rec(b"FLST", 0x01000802, 0, &lnam_pair),
            ],
        ),
    ]
    .concat();
    let base_src = MemorySource::from_vec(base_bytes, SourceGeneration::new(1));
    let mod_src = MemorySource::from_vec(mod_bytes, SourceGeneration::new(2));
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
    let reg = view.registry();
    let find = |local: u32| {
        view.forms()
            .iter()
            .find(|f| {
                let e = reg.form(f.handle).unwrap();
                e.stable_key.namespace().canonical_name() == "mod.esp"
                    && e.stable_key.local().raw() == local
            })
            .unwrap()
            .handle
    };
    let flst_a = find(0x00000801);
    let flst_b = find(0x00000802);

    let budget = SWAP_GROUP_HISTORY_ENTRY_BYTES + 2 * size_of::<Change>();
    let mut editor = Editor::new(&mut session, 16)
        .unwrap()
        .with_group_history_budget(budget);
    let check_exact = |ed: &Editor<'_>| {
        let actual = actual_group_payload_bytes(ed);
        assert_eq!(actual, ed.group_history_bytes());
        assert!(actual <= ed.group_history_budget());
    };

    let r0 = editor.revision();
    check_exact(&editor);
    let r1 = editor
        .apply(
            &r0,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();
    check_exact(&editor);
    assert_eq!(editor.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);

    let r2 = editor
        .apply(&r1, Operation::RevertFormChanges(flst_a))
        .unwrap();
    check_exact(&editor);
    assert_eq!(editor.group_history_bytes(), budget);

    let r3 = editor
        .apply(
            &r2,
            Operation::ReplaceListSlot {
                form: flst_b,
                index: 0,
                original_value_from: 1,
            },
        )
        .unwrap();
    check_exact(&editor);
    assert_eq!(
        editor
            .apply(&r3, Operation::RevertFormChanges(flst_b))
            .unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: budget + size_of::<Change>(),
            budget_bytes: budget,
        }
    );
    check_exact(&editor);
    assert_eq!(
        editor
            .apply(
                &r3,
                Operation::SwapListSlots {
                    form: flst_a,
                    index_a: 0,
                    index_b: 1,
                },
            )
            .unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: budget + SWAP_GROUP_HISTORY_ENTRY_BYTES,
            budget_bytes: budget,
        }
    );
    check_exact(&editor);

    let r4 = editor.undo(&r3).unwrap();
    check_exact(&editor);
    let r5 = editor.undo(&r4).unwrap();
    check_exact(&editor);
    assert_eq!(editor.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    let r6 = editor.undo(&r5).unwrap();
    check_exact(&editor);
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(r6.sequence(), 6);
}

#[test]
fn mixed_move_swap_revert_actual_payload_boundary_and_large_range_cap() {
    assert_eq!(MOVE_GROUP_HISTORY_SLOT_BYTES, size_of::<Option<Change>>());
    assert!(MOVE_GROUP_HISTORY_SLOT_BYTES >= size_of::<Change>());
    assert_eq!(move_group_history_entry_bytes(usize::MAX), None);
    assert_eq!(
        move_group_history_entry_bytes(4),
        Some(4 * size_of::<Option<Change>>())
    );

    let hedr_base = [
        0.95f32.to_le_bytes(),
        4u32.to_le_bytes(),
        0x805u32.to_le_bytes(),
    ]
    .concat();
    let base_bytes = [
        rec(b"TES4", 0, 0x1, &sub(b"HEDR", &hedr_base)),
        grup(
            b"KYWD",
            &[
                rec(b"KYWD", 0x00000801, 0, &[]),
                rec(b"KYWD", 0x00000802, 0, &[]),
                rec(b"KYWD", 0x00000803, 0, &[]),
                rec(b"KYWD", 0x00000804, 0, &[]),
            ],
        ),
    ]
    .concat();
    let large_len = (DEFAULT_GROUP_HISTORY_BUDGET_BYTES / MOVE_GROUP_HISTORY_SLOT_BYTES) + 2;
    assert!(large_len <= 32_768);
    let mut large_body = Vec::with_capacity(large_len * 10);
    for i in 0..large_len {
        let raw = if i % 2 == 0 {
            0x00000801u32
        } else {
            0x00000802u32
        };
        large_body.extend(sub(b"LNAM", &raw.to_le_bytes()));
    }
    let small_quad = [
        sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        sub(b"LNAM", &0x00000803u32.to_le_bytes()),
        sub(b"LNAM", &0x00000804u32.to_le_bytes()),
    ]
    .concat();
    let hedr_mod = [
        0.95f32.to_le_bytes(),
        3u32.to_le_bytes(),
        0x804u32.to_le_bytes(),
    ]
    .concat();
    let mod_header = rec(
        b"TES4",
        0,
        0,
        &[
            sub(b"HEDR", &hedr_mod),
            sub(b"MAST", b"Base.esm\0"),
            sub(b"DATA", &[0; 8]),
        ]
        .concat(),
    );
    let mod_bytes = [
        mod_header,
        grup(
            b"FLST",
            &[
                rec(b"FLST", 0x01000801, 0, &small_quad),
                rec(b"FLST", 0x01000802, 0, &small_quad),
                rec(b"FLST", 0x01000803, 0, &large_body),
            ],
        ),
    ]
    .concat();

    let base_src = MemorySource::from_vec(base_bytes, SourceGeneration::new(1));
    let mod_src = MemorySource::from_vec(mod_bytes, SourceGeneration::new(2));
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
    let mut session = Session::new(1, 64 << 20);
    let view = session.load(&plugins).unwrap();
    let reg = view.registry();
    let find = |local: u32| {
        view.forms()
            .iter()
            .find(|f| {
                let e = reg.form(f.handle).unwrap();
                e.stable_key.namespace().canonical_name() == "mod.esp"
                    && e.stable_key.local().raw() == local
            })
            .unwrap()
            .handle
    };
    let flst_a = find(0x00000801);
    let flst_b = find(0x00000802);
    let flst_large = find(0x00000803);

    let check_exact = |ed: &Editor<'_>| {
        let actual = actual_group_payload_bytes(ed);
        assert_eq!(actual, ed.group_history_bytes());
        assert!(actual <= ed.group_history_budget());
    };

    {
        let mut editor = Editor::new(&mut session, 16).unwrap();
        let r0 = editor.revision();
        let expected_over = move_group_history_entry_bytes(large_len).unwrap();
        assert!(expected_over > DEFAULT_GROUP_HISTORY_BUDGET_BYTES);
        assert_eq!(
            editor
                .apply(
                    &r0,
                    Operation::MoveListSlot {
                        form: flst_large,
                        from_index: 0,
                        to_index: large_len - 1,
                    },
                )
                .unwrap_err(),
            Error::HistoryBudgetExceeded {
                requested_bytes: expected_over,
                budget_bytes: DEFAULT_GROUP_HISTORY_BUDGET_BYTES,
            }
        );
        assert_eq!(editor.revision().sequence(), 0);
        assert_eq!(editor.changes().len(), 0);
        assert_eq!(editor.group_history_bytes(), 0);
        check_exact(&editor);

        let r1 = editor
            .apply(
                &r0,
                Operation::MoveListSlot {
                    form: flst_large,
                    from_index: 0,
                    to_index: 5,
                },
            )
            .unwrap();
        assert_eq!(r1.sequence(), 1);
        assert_eq!(
            editor.group_history_bytes(),
            6 * MOVE_GROUP_HISTORY_SLOT_BYTES
        );
        assert_eq!(editor.changes().len(), 6);
        check_exact(&editor);
        let r2 = editor.undo(&r1).unwrap();
        assert_eq!(r2.sequence(), 2);
        assert_eq!(editor.changes().len(), 0);
        assert_eq!(editor.group_history_bytes(), 0);
        check_exact(&editor);
    }

    let move4 = 4 * MOVE_GROUP_HISTORY_SLOT_BYTES;
    let tight_budget = move4 - 1;
    {
        let mut editor = Editor::new(&mut session, 16)
            .unwrap()
            .with_group_history_budget(tight_budget);
        let r0 = editor.revision();
        assert_eq!(
            editor
                .apply(
                    &r0,
                    Operation::MoveListSlot {
                        form: flst_a,
                        from_index: 0,
                        to_index: 3,
                    },
                )
                .unwrap_err(),
            Error::HistoryBudgetExceeded {
                requested_bytes: move4,
                budget_bytes: tight_budget,
            }
        );
        assert_eq!(editor.revision().sequence(), 0);
        assert_eq!(editor.changes().len(), 0);
        assert_eq!(editor.group_history_bytes(), 0);
        check_exact(&editor);
    }

    let budget = move4 + SWAP_GROUP_HISTORY_ENTRY_BYTES + 4 * size_of::<Change>();
    let mut editor = Editor::new(&mut session, 16)
        .unwrap()
        .with_group_history_budget(budget);
    let r0 = editor.revision();
    let r1 = editor
        .apply(
            &r0,
            Operation::MoveListSlot {
                form: flst_a,
                from_index: 0,
                to_index: 3,
            },
        )
        .unwrap();
    check_exact(&editor);
    assert_eq!(editor.group_history_bytes(), move4);

    let r2 = editor
        .apply(
            &r1,
            Operation::SwapListSlots {
                form: flst_b,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();
    check_exact(&editor);
    assert_eq!(
        editor.group_history_bytes(),
        move4 + SWAP_GROUP_HISTORY_ENTRY_BYTES
    );

    let r3 = editor
        .apply(&r2, Operation::RevertFormChanges(flst_a))
        .unwrap();
    check_exact(&editor);
    assert_eq!(editor.group_history_bytes(), budget);

    assert_eq!(
        editor
            .apply(
                &r3,
                Operation::MoveListSlot {
                    form: flst_b,
                    from_index: 1,
                    to_index: 2,
                },
            )
            .unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: budget + 2 * MOVE_GROUP_HISTORY_SLOT_BYTES,
            budget_bytes: budget,
        }
    );
    check_exact(&editor);
    assert_eq!(editor.revision().sequence(), 3);

    let r4 = editor.undo(&r3).unwrap();
    check_exact(&editor);
    assert_eq!(
        editor.group_history_bytes(),
        move4 + SWAP_GROUP_HISTORY_ENTRY_BYTES
    );
    let r5 = editor.undo(&r4).unwrap();
    check_exact(&editor);
    assert_eq!(editor.group_history_bytes(), move4);
    let r6 = editor.undo(&r5).unwrap();
    check_exact(&editor);
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(r6.sequence(), 6);
}

#[test]
fn scalar_box_matches_exact_group_charge_and_undo_releases_it() {
    let hedr = [
        1f32.to_le_bytes(),
        2u32.to_le_bytes(),
        0x803u32.to_le_bytes(),
    ]
    .concat();
    let glob = [sub(b"EDID", b"G\0"), sub(b"FLTV", &[0; 4])].concat();
    let kywd = [
        sub(b"EDID", b"K\0"),
        sub(b"CNAM", &[0; 4]),
        sub(b"TNAM", &[0; 4]),
    ]
    .concat();
    let bytes = [
        rec(b"TES4", 0, 0, &sub(b"HEDR", &hedr)),
        grup(b"GLOB", &[rec(b"GLOB", 0x801, 0, &glob)]),
        grup(b"KYWD", &[rec(b"KYWD", 0x802, 0, &kywd)]),
    ]
    .concat();
    let source = MemorySource::from_vec(bytes, SourceGeneration::new(1));
    let rev = SourceRevision(1);
    let mut session = Session::new(1, 32 << 20);
    let view = session
        .load(&[Plugin {
            name: b"Mod.esp",
            revision: Some(rev),
            active: true,
            source: &source,
        }])
        .unwrap();
    let g = prove_glob(&view, 0, view.forms()[0].handle, &source, rev).unwrap();
    let k = |field| prove_kywd(&view, 1, view.forms()[1].handle, field, &source, rev).unwrap();
    let writes = [
        ScalarWrite::Glob(g, 1),
        ScalarWrite::Kywd(k(KywdField::Cnam), 2),
        ScalarWrite::Kywd(k(KywdField::Tnam), 0),
    ];
    let exact = 2 * SCALAR_HISTORY_BYTES;
    let mut editor = Editor::new(&mut session, 1)
        .unwrap()
        .with_group_history_budget(exact);
    let plan = editor.prepare_scalars(&editor.revision(), &writes).unwrap();
    assert_eq!(size_of_val(&*plan.replay()), 2 * SCALAR_REPLAY_BYTES);
    let revision = plan.commit();
    let [UndoEntry::Scalars(prior)] = editor.undo.as_slice() else {
        panic!()
    };
    assert_eq!(prior.len(), 2);
    assert_eq!(size_of_val(&**prior), exact);
    assert_eq!(
        actual_group_payload_bytes(&editor),
        editor.group_history_bytes()
    );
    editor.undo(&revision).unwrap();
    assert_eq!(
        (
            actual_group_payload_bytes(&editor),
            editor.group_history_bytes()
        ),
        (0, 0)
    );
}
