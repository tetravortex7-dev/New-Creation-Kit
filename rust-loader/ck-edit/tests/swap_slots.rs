use ck_edit::{
    Change, Editor, Error, Operation, DEFAULT_GROUP_HISTORY_BUDGET_BYTES,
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
fn swap_clean_previously_edited_coalescing_exact_targets_and_absence_undo() {
    let (mut session, view) = load_session(true, false);
    let flst_a = find_handle(&view, "mod.esp", 0x00000801);
    let flst_b = find_handle(&view, "mod.esp", 0x00000802);
    let flst_dup = find_handle(&view, "mod.esp", 0x00000803);
    let base_k1 = find_handle(&view, "base.esm", 0x00000801);
    let light_k1 = find_handle(&view, "light.esl", 0x00000801);
    let base_g1 = find_handle(&view, "base.esm", 0x00000810);
    let own_k = find_handle(&view, "mod.esp", 0x00000809);

    let mut editor = Editor::new(&mut session, 32).unwrap();
    assert_eq!(
        editor.group_history_budget(),
        DEFAULT_GROUP_HISTORY_BUDGET_BYTES
    );
    assert_eq!(editor.group_history_bytes(), 0);
    let orig_a = projected_slots(&editor, flst_a, 4);
    let orig_b = projected_slots(&editor, flst_b, 3);
    assert_eq!(
        orig_a.iter().map(|s| s.raw).collect::<Vec<_>>(),
        vec![0x801, 0x01000801, 0x810, 0x02000809]
    );

    let r0 = editor.revision();
    let r1 = editor
        .apply(
            &r0,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 3,
                index_b: 0,
            },
        )
        .unwrap();
    assert_eq!(r1.sequence(), 1);
    assert_eq!(editor.group_history_bytes(), SWAP_GROUP_HISTORY_ENTRY_BYTES);
    assert_eq!(editor.changes().len(), 2);
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[3], orig_a[1], orig_a[2], orig_a[0]]
    );
    assert_eq!(projected_slots(&editor, flst_b, 3), orig_b);
    let ch1: Vec<Change> = editor.changes().copied().collect();
    assert_eq!(ch1[0].index, 0);
    assert_eq!(ch1[0].before, orig_a[0]);
    assert_eq!(ch1[0].after, orig_a[3]);
    assert_eq!(ch1[1].index, 3);
    assert_eq!(ch1[1].before, orig_a[3]);
    assert_eq!(ch1[1].after, orig_a[0]);
    assert_eq!(ch1[1].file_offset, ch1[0].file_offset + 30);
    assert!(editor
        .projected_incoming(base_k1)
        .unwrap()
        .contains(&(flst_a, 3)));
    assert!(!editor
        .projected_incoming(base_k1)
        .unwrap()
        .contains(&(flst_a, 0)));
    assert_eq!(editor.projected_incoming(own_k).unwrap(), vec![(flst_a, 0)]);

    let r2 = editor
        .apply(
            &r1,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();
    assert_eq!(r2.sequence(), 2);
    assert_eq!(
        editor.group_history_bytes(),
        2 * SWAP_GROUP_HISTORY_ENTRY_BYTES
    );
    assert_eq!(editor.changes().len(), 3);
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[3], orig_a[2], orig_a[0]]
    );
    assert_eq!(
        editor.projected_incoming(light_k1).unwrap(),
        vec![(flst_a, 0)]
    );
    assert_eq!(editor.projected_incoming(own_k).unwrap(), vec![(flst_a, 1)]);

    let r3 = editor
        .apply(
            &r2,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 0,
                index_b: 3,
            },
        )
        .unwrap();
    assert_eq!(r3.sequence(), 3);
    assert_eq!(editor.changes().len(), 2);
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[0], orig_a[3], orig_a[2], orig_a[1]]
    );
    let ch3: Vec<usize> = editor.changes().map(|c| c.index).collect();
    assert_eq!(ch3, vec![1, 3]);

    let r4 = editor
        .apply(
            &r3,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 1,
                index_b: 3,
            },
        )
        .unwrap();
    assert_eq!(r4.sequence(), 4);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(projected_slots(&editor, flst_a, 4), orig_a);
    assert_eq!(
        editor.group_history_bytes(),
        4 * SWAP_GROUP_HISTORY_ENTRY_BYTES
    );

    let r5 = editor.undo(&r4).unwrap();
    assert_eq!(r5.sequence(), 5);
    assert_eq!(editor.changes().len(), 2);
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[0], orig_a[3], orig_a[2], orig_a[1]]
    );
    let r6 = editor.undo(&r5).unwrap();
    assert_eq!(editor.changes().len(), 3);
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[1], orig_a[3], orig_a[2], orig_a[0]]
    );
    let r7 = editor.undo(&r6).unwrap();
    assert_eq!(editor.changes().len(), 2);
    assert_eq!(
        projected_slots(&editor, flst_a, 4),
        vec![orig_a[3], orig_a[1], orig_a[2], orig_a[0]]
    );
    let r8 = editor.undo(&r7).unwrap();
    assert_eq!(r8.sequence(), 8);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(projected_slots(&editor, flst_a, 4), orig_a);
    assert_eq!(editor.projected_incoming(base_g1).unwrap().len(), 3);

    let r9 = editor
        .apply(
            &r8,
            Operation::ReplaceListSlot {
                form: flst_dup,
                index: 1,
                original_value_from: 2,
            },
        )
        .unwrap();
    assert_eq!(
        projected_raws(&editor, flst_dup, 3),
        vec![0x801, 0x810, 0x810]
    );
    let r10 = editor
        .apply(
            &r9,
            Operation::SwapListSlots {
                form: flst_dup,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();
    assert_eq!(r10.sequence(), 10);
    assert_eq!(
        projected_raws(&editor, flst_dup, 3),
        vec![0x810, 0x801, 0x810]
    );
    let ch10: Vec<(usize, u32, u32)> = editor
        .changes()
        .map(|c| (c.index, c.before.raw, c.after.raw))
        .collect();
    assert_eq!(ch10, vec![(0, 0x801, 0x810)]);

    let r11 = editor.undo(&r10).unwrap();
    assert_eq!(r11.sequence(), 11);
    assert_eq!(
        projected_raws(&editor, flst_dup, 3),
        vec![0x801, 0x810, 0x810]
    );
    let ch11: Vec<(usize, u32, u32)> = editor
        .changes()
        .map(|c| (c.index, c.before.raw, c.after.raw))
        .collect();
    assert_eq!(ch11, vec![(1, 0x801, 0x810)]);
    assert_eq!(editor.group_history_bytes(), 0);
}

#[test]
fn swap_noop_validation_scopes_readonly_usage_and_foreign_stale() {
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
                Operation::SwapListSlots {
                    form: usage_flst,
                    index_a: 0,
                    index_b: 0,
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
    let flst_dup = find_handle(&view, "mod.esp", 0x00000803);
    let named = find_handle(&view, "mod.esp", 0x00000804);
    let flagged = find_handle(&view, "mod.esp", 0x00000805);
    let empty = find_handle(&view, "mod.esp", 0x00000806);
    let single = find_handle(&view, "mod.esp", 0x00000807);
    let own_kywd = find_handle(&view, "mod.esp", 0x00000809);
    let base_k1 = find_handle(&view, "base.esm", 0x00000801);
    let base_flst = find_handle(&view, "base.esm", 0x00000820);
    let light_k1 = find_handle(&view, "light.esl", 0x00000801);

    let mut editor = Editor::new(&mut session, 16).unwrap();
    let r0 = editor.revision();

    let same_idx = editor
        .apply(
            &r0,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 2,
                index_b: 2,
            },
        )
        .unwrap();
    assert_eq!(same_idx.sequence(), 0);
    let single_same = editor
        .apply(
            &r0,
            Operation::SwapListSlots {
                form: single,
                index_a: 0,
                index_b: 0,
            },
        )
        .unwrap();
    assert_eq!(single_same.sequence(), 0);
    let equal_vals = editor
        .apply(
            &r0,
            Operation::SwapListSlots {
                form: flst_dup,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();
    assert_eq!(equal_vals.sequence(), 0);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(editor.group_history_bytes(), 0);

    assert_eq!(
        editor
            .apply(
                &foreign_rev,
                Operation::SwapListSlots {
                    form: flst_a,
                    index_a: 0,
                    index_b: 1,
                },
            )
            .unwrap_err(),
        Error::StaleRevision
    );
    assert_eq!(
        editor
            .apply(
                &r0,
                Operation::SwapListSlots {
                    form: foreign_handle,
                    index_a: 0,
                    index_b: 1,
                },
            )
            .unwrap_err(),
        Error::UnknownForm
    );
    for (form, index_a, index_b, expected) in [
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
                    Operation::SwapListSlots {
                        form,
                        index_a,
                        index_b,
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
                Operation::SwapListSlots {
                    form: flst_a,
                    index_a: 0,
                    index_b: 2,
                },
            )
            .unwrap_err(),
        Error::StaleRevision
    );
    let projected_eq = editor
        .apply(
            &r1,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();
    assert_eq!(projected_eq.sequence(), 1);
    assert_eq!(editor.changes().len(), 1);
    assert_eq!(editor.group_history_bytes(), 0);
}
