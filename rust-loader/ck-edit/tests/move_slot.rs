use ck_edit::{
    move_group_history_entry_bytes, Change, Editor, Error, Operation,
    DEFAULT_GROUP_HISTORY_BUDGET_BYTES, MOVE_GROUP_HISTORY_SLOT_BYTES,
    SWAP_GROUP_HISTORY_ENTRY_BYTES,
};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Plugin, Session, Slot, View};
use ck_store::FormHandle;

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

fn base_bytes() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    let g1 = record(b"GLOB", 0x00000810, 0, &sub(b"EDID", b"GlobOne\0"));
    let f1 = record(
        b"FLST",
        0x00000820,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0x1, 4, &[]),
        group(b"KYWD", &[k1, k2]),
        group(b"GLOB", &[g1]),
        group(b"FLST", &[f1]),
    ]
    .concat()
}

fn light_bytes() -> Vec<u8> {
    let lk1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"LightAlpha\0"));
    let lg1 = record(b"GLOB", 0x00000802, 0, &sub(b"EDID", b"LightGlob\0"));
    [
        tes4(0x201, 2, &[]),
        group(b"KYWD", &[lk1]),
        group(b"GLOB", &[lg1]),
    ]
    .concat()
}

fn mod_bytes() -> Vec<u8> {
    let override_k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"OverrideAlpha\0"));
    let own_kywd = record(b"KYWD", 0x02000809, 0, &sub(b"EDID", b"OwnKywd\0"));
    let flst_a = record(
        b"FLST",
        0x02000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x01000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x02000809u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_b = record(
        b"FLST",
        0x02000802,
        0,
        &[
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_dup = record(
        b"FLST",
        0x02000803,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    let named = record(
        b"FLST",
        0x02000804,
        0,
        &[
            sub(b"EDID", b"Named\0"),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flagged = record(
        b"FLST",
        0x02000805,
        0x00000800,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat(),
    );
    let empty = record(b"FLST", 0x02000806, 0, &[]);
    let single = record(
        b"FLST",
        0x02000807,
        0,
        &sub(b"LNAM", &0x00000801u32.to_le_bytes()),
    );
    [
        tes4(0, 9, &[b"Base.esm\0", b"Light.esl\0"]),
        group(b"KYWD", &[override_k1, own_kywd]),
        group(
            b"FLST",
            &[flst_a, flst_b, flst_dup, named, flagged, empty, single],
        ),
    ]
    .concat()
}

fn load_session(active: bool, with_usage: bool) -> (Session, View) {
    let base_src = MemorySource::from_vec(base_bytes(), SourceGeneration::new(1));
    let light_src = MemorySource::from_vec(light_bytes(), SourceGeneration::new(2));
    let mod_src = MemorySource::from_vec(mod_bytes(), SourceGeneration::new(3));
    let plugins = [
        Plugin {
            name: b"Base.esm",
            revision: Some(SourceRevision(1)),
            active: false,
            source: &base_src,
        },
        Plugin {
            name: b"Light.esl",
            revision: Some(SourceRevision(2)),
            active: false,
            source: &light_src,
        },
        Plugin {
            name: b"Mod.esp",
            revision: Some(SourceRevision(3)),
            active,
            source: &mod_src,
        },
    ];
    let mut session = Session::new(1, 64 << 20);
    let view = if with_usage {
        let mut collector = |_: &ck_store::FormRegistry, _: &mut ck_usage::Usage| Ok(());
        session
            .load_with(&plugins, None, Some(&mut collector), |_| true)
            .unwrap()
    } else {
        session.load(&plugins).unwrap()
    };
    (session, view)
}

fn find_handle(view: &View, namespace: &str, local_id: u32) -> FormHandle {
    let reg = view.registry();
    view.forms()
        .iter()
        .find(|f| {
            let entry = reg.form(f.handle).unwrap();
            entry.stable_key.namespace().canonical_name() == namespace
                && entry.stable_key.local().raw() == local_id
        })
        .unwrap()
        .handle
}

fn projected_slots(editor: &Editor<'_>, form: FormHandle, len: usize) -> Vec<Slot> {
    (0..len)
        .map(|i| editor.projected_slot(form, i).unwrap())
        .collect()
}

fn projected_raws(editor: &Editor<'_>, form: FormHandle, len: usize) -> Vec<u32> {
    projected_slots(editor, form, len)
        .into_iter()
        .map(|s| s.raw)
        .collect()
}

#[test]
fn move_both_directions_adjacent_endpoints_overlays_coalescing_and_undo() {
    let (mut session, view) = load_session(true, false);
    let flst_a = find_handle(&view, "mod.esp", 0x00000801);
    let flst_b = find_handle(&view, "mod.esp", 0x00000802);
    let flst_dup = find_handle(&view, "mod.esp", 0x00000803);
    let base_k1 = find_handle(&view, "base.esm", 0x00000801);
    let light_k1 = find_handle(&view, "light.esl", 0x00000801);
    let own_k = find_handle(&view, "mod.esp", 0x00000809);

    let mut editor = Editor::new(&mut session, 32).unwrap();
    assert_eq!(
        editor.group_history_budget(),
        DEFAULT_GROUP_HISTORY_BUDGET_BYTES
    );
    assert_eq!(editor.group_history_bytes(), 0);
    let orig_a = projected_slots(&editor, flst_a, 4);
    let orig_b = projected_slots(&editor, flst_b, 3);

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
    assert_eq!(r1.sequence(), 1);
    assert_eq!(
        editor.group_history_bytes(),
        move_group_history_entry_bytes(4).unwrap()
    );
    assert_eq!(editor.changes().len(), 4);
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[2], orig_a[3], orig_a[0]]
    );
    assert_eq!(projected_slots(&editor, flst_b, 3), orig_b);
    let ch1: Vec<Change> = editor.changes().copied().collect();
    assert_eq!(ch1[0].index, 0);
    assert_eq!(ch1[1].file_offset, ch1[0].file_offset + 10);
    assert_eq!(ch1[2].file_offset, ch1[0].file_offset + 20);
    assert_eq!(ch1[3].file_offset, ch1[0].file_offset + 30);
    assert_eq!(
        editor.projected_incoming(light_k1).unwrap(),
        vec![(flst_a, 0)]
    );
    assert_eq!(editor.projected_incoming(own_k).unwrap(), vec![(flst_a, 2)]);
    assert!(editor
        .projected_incoming(base_k1)
        .unwrap()
        .contains(&(flst_a, 3)));

    let r2 = editor
        .apply(
            &r1,
            Operation::MoveListSlot {
                form: flst_a,
                from_index: 3,
                to_index: 0,
            },
        )
        .unwrap();
    assert_eq!(r2.sequence(), 2);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(projected_slots(&editor, flst_a, 4), orig_a);
    assert_eq!(
        editor.group_history_bytes(),
        8 * MOVE_GROUP_HISTORY_SLOT_BYTES
    );

    let r3 = editor.undo(&r2).unwrap();
    assert_eq!(r3.sequence(), 3);
    assert_eq!(editor.changes().len(), 4);
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[2], orig_a[3], orig_a[0]]
    );
    assert_eq!(
        editor.group_history_bytes(),
        4 * MOVE_GROUP_HISTORY_SLOT_BYTES
    );

    let r4 = editor
        .apply(
            &r3,
            Operation::MoveListSlot {
                form: flst_a,
                from_index: 1,
                to_index: 2,
            },
        )
        .unwrap();
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[3], orig_a[2], orig_a[0]]
    );
    assert_eq!(editor.changes().len(), 3);
    assert_eq!(
        editor.changes().map(|c| c.index).collect::<Vec<_>>(),
        vec![0, 1, 3]
    );
    assert_eq!(
        editor.group_history_bytes(),
        6 * MOVE_GROUP_HISTORY_SLOT_BYTES
    );

    let r5 = editor
        .apply(
            &r4,
            Operation::MoveListSlot {
                form: flst_a,
                from_index: 2,
                to_index: 1,
            },
        )
        .unwrap();
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[2], orig_a[3], orig_a[0]]
    );
    assert_eq!(editor.changes().len(), 4);

    let r6 = editor.undo(&r5).unwrap();
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[3], orig_a[2], orig_a[0]]
    );
    assert_eq!(editor.changes().len(), 3);
    let r7 = editor.undo(&r6).unwrap();
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[2], orig_a[3], orig_a[0]]
    );
    let r8 = editor.undo(&r7).unwrap();
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(projected_slots(&editor, flst_a, 4), orig_a);

    let r9 = editor
        .apply(
            &r8,
            Operation::ReplaceListSlot {
                form: flst_a,
                index: 0,
                original_value_from: 2,
            },
        )
        .unwrap();
    let r10 = editor
        .apply(
            &r9,
            Operation::MoveListSlot {
                form: flst_a,
                from_index: 0,
                to_index: 2,
            },
        )
        .unwrap();
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[2], orig_a[2], orig_a[3]]
    );
    assert_eq!(
        editor.changes().map(|c| c.index).collect::<Vec<_>>(),
        vec![0, 1]
    );
    let r11 = editor.undo(&r10).unwrap();
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[2], orig_a[1], orig_a[2], orig_a[3]]
    );
    assert_eq!(
        editor.changes().map(|c| c.index).collect::<Vec<_>>(),
        vec![0]
    );
    let r12 = editor.undo(&r11).unwrap();
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(editor.group_history_bytes(), 0);

    let r13 = editor
        .apply(
            &r12,
            Operation::MoveListSlot {
                form: flst_dup,
                from_index: 0,
                to_index: 2,
            },
        )
        .unwrap();
    assert_eq!(r13.sequence(), 13);
    assert_eq!(
        projected_raws(&editor, flst_dup, 4),
        vec![0x801, 0x810, 0x801, 0x801]
    );
    assert_eq!(
        editor.changes().map(|c| c.index).collect::<Vec<_>>(),
        vec![1, 2]
    );
    let r14 = editor
        .apply(
            &r13,
            Operation::MoveListSlot {
                form: flst_dup,
                from_index: 3,
                to_index: 1,
            },
        )
        .unwrap();
    assert_eq!(
        projected_raws(&editor, flst_dup, 4),
        vec![0x801, 0x801, 0x810, 0x801]
    );
    assert_eq!(editor.changes().len(), 0);
    let r15 = editor.undo(&r14).unwrap();
    assert_eq!(
        projected_raws(&editor, flst_dup, 4),
        vec![0x801, 0x810, 0x801, 0x801]
    );
    let r16 = editor.undo(&r15).unwrap();
    assert_eq!(
        projected_raws(&editor, flst_dup, 4),
        vec![0x801, 0x801, 0x810, 0x801]
    );
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(r16.sequence(), 16);
}

#[test]
fn move_noop_validation_scopes_readonly_usage_foreign_and_swap_revert_interplay() {
    let (mut ro_session, _) = load_session(false, false);
    assert_eq!(
        Editor::new(&mut ro_session, 8).err(),
        Some(Error::NoActiveFile)
    );

    let (mut usage_session, usage_view) = load_session(true, true);
    let usage_flst = find_handle(&usage_view, "mod.esp", 0x00000801);
    let mut usage_editor = Editor::new(&mut usage_session, 8).unwrap();
    let ur0 = usage_editor.revision();
    assert_eq!(
        usage_editor
            .apply(
                &ur0,
                Operation::MoveListSlot {
                    form: usage_flst,
                    from_index: 0,
                    to_index: 0,
                },
            )
            .unwrap_err(),
        Error::UsageNotRebuildable
    );
    assert_eq!(usage_editor.revision().sequence(), 0);

    let (mut other_session, other_view) = load_session(true, false);
    let foreign_handle = find_handle(&other_view, "mod.esp", 0x00000801);
    let other_editor = Editor::new(&mut other_session, 8).unwrap();
    let foreign_rev = other_editor.revision();

    let (mut session, view) = load_session(true, false);
    let flst_a = find_handle(&view, "mod.esp", 0x00000801);
    let flst_b = find_handle(&view, "mod.esp", 0x00000802);
    let flst_dup = find_handle(&view, "mod.esp", 0x00000803);
    let named = find_handle(&view, "mod.esp", 0x00000804);
    let flagged = find_handle(&view, "mod.esp", 0x00000805);
    let empty = find_handle(&view, "mod.esp", 0x00000806);
    let single = find_handle(&view, "mod.esp", 0x00000807);
    let own_kywd = find_handle(&view, "mod.esp", 0x00000809);
    let base_k1 = find_handle(&view, "base.esm", 0x00000801);
    let base_flst = find_handle(&view, "base.esm", 0x00000820);
    let light_k1 = find_handle(&view, "light.esl", 0x00000801);

    {
        let mut ed0 = Editor::new(&mut session, 0).unwrap();
        let z0 = ed0.revision();
        assert_eq!(
            ed0.apply(
                &z0,
                Operation::MoveListSlot {
                    form: flst_a,
                    from_index: 1,
                    to_index: 1,
                },
            )
            .unwrap()
            .sequence(),
            0
        );
        assert_eq!(
            ed0.apply(
                &z0,
                Operation::MoveListSlot {
                    form: flst_dup,
                    from_index: 0,
                    to_index: 1,
                },
            )
            .unwrap()
            .sequence(),
            0
        );
        assert_eq!(
            ed0.apply(
                &z0,
                Operation::MoveListSlot {
                    form: flst_a,
                    from_index: 0,
                    to_index: 1,
                },
            )
            .unwrap_err(),
            Error::HistoryLimit
        );
    }

    let mut editor = Editor::new(&mut session, 16).unwrap();
    let r0 = editor.revision();

    for (form, from_index, to_index) in [
        (flst_a, 2, 2),
        (single, 0, 0),
        (flst_dup, 0, 1),
        (flst_dup, 1, 0),
    ] {
        let same = editor
            .apply(
                &r0,
                Operation::MoveListSlot {
                    form,
                    from_index,
                    to_index,
                },
            )
            .unwrap();
        assert_eq!(same.sequence(), 0);
        assert_eq!(editor.changes().len(), 0);
        assert_eq!(editor.group_history_bytes(), 0);
    }

    assert_eq!(
        editor
            .apply(
                &foreign_rev,
                Operation::MoveListSlot {
                    form: flst_a,
                    from_index: 0,
                    to_index: 1,
                },
            )
            .unwrap_err(),
        Error::StaleRevision
    );
    assert_eq!(
        editor
            .apply(
                &r0,
                Operation::MoveListSlot {
                    form: foreign_handle,
                    from_index: 0,
                    to_index: 1,
                },
            )
            .unwrap_err(),
        Error::UnknownForm
    );

    for (form, from_index, to_index, expected) in [
        (flst_a, 4, 0, Error::NoSlot),
        (flst_a, 0, 4, Error::NoSlot),
        (flst_a, 9, 9, Error::NoSlot),
        (empty, 0, 0, Error::NoSlot),
        (single, 0, 1, Error::NoSlot),
        (single, 1, 0, Error::NoSlot),
        (base_k1, 0, 0, Error::NotActiveOwnDefinition),
        (base_flst, 0, 1, Error::NotActiveOwnDefinition),
        (light_k1, 0, 0, Error::NotActiveOwnDefinition),
        (named, 0, 0, Error::IncompleteSchema),
        (named, 0, 1, Error::IncompleteSchema),
        (named, 9, 0, Error::IncompleteSchema),
        (flagged, 0, 1, Error::IncompleteSchema),
        (own_kywd, 0, 0, Error::IncompleteSchema),
    ] {
        assert_eq!(
            editor
                .apply(
                    &r0,
                    Operation::MoveListSlot {
                        form,
                        from_index,
                        to_index,
                    },
                )
                .unwrap_err(),
            expected
        );
    }
    assert_eq!(editor.revision().sequence(), 0);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(editor.group_history_bytes(), 0);

    let r1 = editor
        .apply(
            &r0,
            Operation::ReplaceListSlot {
                form: flst_a,
                index: 0,
                original_value_from: 1,
            },
        )
        .unwrap();
    assert_eq!(
        editor
            .apply(
                &r0,
                Operation::MoveListSlot {
                    form: flst_a,
                    from_index: 0,
                    to_index: 2,
                },
            )
            .unwrap_err(),
        Error::StaleRevision
    );
    let overlaid_noop = editor
        .apply(
            &r1,
            Operation::MoveListSlot {
                form: flst_a,
                from_index: 1,
                to_index: 0,
            },
        )
        .unwrap();
    assert_eq!(overlaid_noop.sequence(), 1);
    assert_eq!(editor.group_history_bytes(), 0);

    let r2 = editor
        .apply(
            &r1,
            Operation::SwapListSlots {
                form: flst_b,
                index_a: 0,
                index_b: 2,
            },
        )
        .unwrap();
    let r3 = editor
        .apply(
            &r2,
            Operation::MoveListSlot {
                form: flst_b,
                from_index: 2,
                to_index: 0,
            },
        )
        .unwrap();
    assert_eq!(
        projected_raws(&editor, flst_b, 3),
        vec![0x820, 0x802, 0x801]
    );
    assert_eq!(
        editor.group_history_bytes(),
        SWAP_GROUP_HISTORY_ENTRY_BYTES + 3 * MOVE_GROUP_HISTORY_SLOT_BYTES
    );
    let r4 = editor
        .apply(&r3, Operation::RevertFormChanges(flst_b))
        .unwrap();
    assert_eq!(
        projected_raws(&editor, flst_b, 3),
        vec![0x820, 0x801, 0x802]
    );
    assert_eq!(editor.changes().len(), 1);
    let r5 = editor.undo(&r4).unwrap();
    assert_eq!(
        projected_raws(&editor, flst_b, 3),
        vec![0x820, 0x802, 0x801]
    );
    let r6 = editor.undo(&r5).unwrap();
    assert_eq!(
        projected_raws(&editor, flst_b, 3),
        vec![0x802, 0x801, 0x820]
    );
    let r7 = editor.undo(&r6).unwrap();
    assert_eq!(
        projected_raws(&editor, flst_b, 3),
        vec![0x820, 0x801, 0x802]
    );
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(r7.sequence(), 7);
}

#[test]
fn copy_current_slot_is_inline_even_at_exact_group_budget() {
    let (mut session, view) = load_session(true, false);
    let form = find_handle(&view, "mod.esp", 0x801);
    let mut editor = Editor::new(&mut session, 2)
        .unwrap()
        .with_group_history_budget(SWAP_GROUP_HISTORY_ENTRY_BYTES);
    let base = projected_slots(&editor, form, 4);
    let swap = Operation::SwapListSlots {
        form,
        index_a: 0,
        index_b: 1,
    };
    let rev = editor.apply(&editor.revision(), swap).unwrap();
    let copy = |from_index, to_index| Operation::CopyCurrentListSlot {
        form,
        from_index,
        to_index,
    };
    let rev = editor.apply(&rev, copy(0, 2)).unwrap();
    assert_eq!(editor.projected_slot(form, 2).unwrap(), base[1]);
    assert_eq!(editor.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    assert_eq!(
        editor.apply(&rev, copy(2, 0)).unwrap().sequence(),
        rev.sequence()
    );
    assert_eq!(
        editor.apply(&rev, copy(1, 2)).unwrap_err(),
        Error::HistoryLimit
    );
    assert_eq!(editor.undo_depth(), 2);
    let rev = editor.undo(&rev).unwrap();
    assert_eq!(editor.projected_slot(form, 2).unwrap(), base[2]);
    assert_eq!(editor.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    editor.undo(&rev).unwrap();
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(editor.changes().len(), 0);
}
