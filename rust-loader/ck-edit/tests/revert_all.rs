use ck_edit::{
    revert_all_group_history_entry_bytes, Change, Editor, Error, Operation,
    DEFAULT_GROUP_HISTORY_BUDGET_BYTES, REVERT_ALL_GROUP_HISTORY_SLOT_BYTES,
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
    let flst_d = record(
        b"FLST",
        0x02000804,
        0,
        &[
            sub(b"LNAM", &0x01000802u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0, 5, &[b"Base.esm\0", b"Light.esl\0"]),
        group(b"KYWD", &[own_kywd]),
        group(b"FLST", &[flst_a, flst_b, flst_dup, flst_d]),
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

#[test]
fn revert_all_multi_form_mixed_ops_exact_changes_and_undo_recovery() {
    let (mut session, view) = load_session(true, false);
    let flst_a = find_handle(&view, "mod.esp", 0x00000801);
    let flst_b = find_handle(&view, "mod.esp", 0x00000802);
    let flst_dup = find_handle(&view, "mod.esp", 0x00000803);
    let flst_d = find_handle(&view, "mod.esp", 0x00000804);
    let base_k1 = find_handle(&view, "base.esm", 0x00000801);
    let light_k1 = find_handle(&view, "light.esl", 0x00000801);
    let own_k = find_handle(&view, "mod.esp", 0x00000809);

    let mut editor = Editor::new(&mut session, 32).unwrap();
    assert_eq!(
        editor.group_history_budget(),
        DEFAULT_GROUP_HISTORY_BUDGET_BYTES
    );

    let orig_a = projected_slots(&editor, flst_a, 4);
    let orig_b = projected_slots(&editor, flst_b, 3);
    let orig_dup = projected_slots(&editor, flst_dup, 4);
    let orig_d = projected_slots(&editor, flst_d, 3);
    let orig_inc_k1 = editor.projected_incoming(base_k1).unwrap();
    let orig_inc_lk1 = editor.projected_incoming(light_k1).unwrap();
    let orig_inc_own = editor.projected_incoming(own_k).unwrap();

    let r0 = editor.revision();
    let op_copy: Operation = Operation::RevertAllChanges;
    let op_copied = op_copy;
    let r0_noop = editor.apply(&r0, op_copied).unwrap();
    assert_eq!(r0_noop.sequence(), 0);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(editor.group_history_bytes(), 0);

    let r1 = editor
        .apply(
            &r0,
            Operation::ReplaceListSlot {
                form: flst_a,
                index: 0,
                original_value_from: 2,
            },
        )
        .unwrap();
    let r2 = editor
        .apply(
            &r1,
            Operation::MoveListSlot {
                form: flst_a,
                from_index: 0,
                to_index: 3,
            },
        )
        .unwrap();
    let r3 = editor
        .apply(
            &r2,
            Operation::SwapListSlots {
                form: flst_b,
                index_a: 0,
                index_b: 2,
            },
        )
        .unwrap();
    let r4 = editor
        .apply(
            &r3,
            Operation::MoveListSlot {
                form: flst_dup,
                from_index: 0,
                to_index: 2,
            },
        )
        .unwrap();
    let r5 = editor
        .apply(
            &r4,
            Operation::ReplaceListSlot {
                form: flst_d,
                index: 0,
                original_value_from: 2,
            },
        )
        .unwrap();
    let r6 = editor
        .apply(&r5, Operation::RevertFormChanges(flst_d))
        .unwrap();
    let r7 = editor
        .apply(
            &r6,
            Operation::SwapListSlots {
                form: flst_d,
                index_a: 0,
                index_b: 1,
            },
        )
        .unwrap();

    let changes_before: Vec<Change> = editor.changes().copied().collect();
    assert_eq!(changes_before.len(), 10);
    let dirty_a = projected_slots(&editor, flst_a, 4);
    let dirty_b = projected_slots(&editor, flst_b, 3);
    let dirty_dup = projected_slots(&editor, flst_dup, 4);
    let dirty_d = projected_slots(&editor, flst_d, 3);
    let dirty_inc_k1 = editor.projected_incoming(base_k1).unwrap();
    let dirty_inc_lk1 = editor.projected_incoming(light_k1).unwrap();
    let dirty_inc_own = editor.projected_incoming(own_k).unwrap();
    let group_bytes_before = editor.group_history_bytes();

    let r8 = editor.apply(&r7, Operation::RevertAllChanges).unwrap();
    assert_eq!(r8.sequence(), 8);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(
        editor.group_history_bytes(),
        group_bytes_before + revert_all_group_history_entry_bytes(10).unwrap()
    );
    assert_eq!(projected_slots(&editor, flst_a, 4), orig_a);
    assert_eq!(projected_slots(&editor, flst_b, 3), orig_b);
    assert_eq!(projected_slots(&editor, flst_dup, 4), orig_dup);
    assert_eq!(projected_slots(&editor, flst_d, 3), orig_d);
    assert_eq!(editor.projected_incoming(base_k1).unwrap(), orig_inc_k1);
    assert_eq!(editor.projected_incoming(light_k1).unwrap(), orig_inc_lk1);
    assert_eq!(editor.projected_incoming(own_k).unwrap(), orig_inc_own);

    let r9 = editor.undo(&r8).unwrap();
    assert_eq!(r9.sequence(), 9);
    let changes_after_undo: Vec<Change> = editor.changes().copied().collect();
    assert_eq!(changes_after_undo, changes_before);
    assert_eq!(editor.group_history_bytes(), group_bytes_before);
    assert_eq!(projected_slots(&editor, flst_a, 4), dirty_a);
    assert_eq!(projected_slots(&editor, flst_b, 3), dirty_b);
    assert_eq!(projected_slots(&editor, flst_dup, 4), dirty_dup);
    assert_eq!(projected_slots(&editor, flst_d, 3), dirty_d);
    assert_eq!(editor.projected_incoming(base_k1).unwrap(), dirty_inc_k1);
    assert_eq!(editor.projected_incoming(light_k1).unwrap(), dirty_inc_lk1);
    assert_eq!(editor.projected_incoming(own_k).unwrap(), dirty_inc_own);

    let r10 = editor.apply(&r9, Operation::RevertAllChanges).unwrap();
    assert_eq!(r10.sequence(), 10);
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(
        editor.group_history_bytes(),
        group_bytes_before + 10 * REVERT_ALL_GROUP_HISTORY_SLOT_BYTES
    );

    let mut cur = r10;
    for _ in 0..8 {
        cur = editor.undo(&cur).unwrap();
    }
    assert_eq!(editor.changes().len(), 0);
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(editor.undo(&cur).unwrap_err(), Error::NoHistory);
}

#[test]
fn revert_all_readonly_usage_stale_foreign_history_limit_and_budget() {
    let (mut ro_session, _) = load_session(false, false);
    assert_eq!(
        Editor::new(&mut ro_session, 8).err(),
        Some(Error::NoActiveFile)
    );

    let (mut usage_session, _) = load_session(true, true);
    let mut usage_editor = Editor::new(&mut usage_session, 8).unwrap();
    let ur0 = usage_editor.revision();
    assert_eq!(
        usage_editor
            .apply(&ur0, Operation::RevertAllChanges)
            .unwrap_err(),
        Error::UsageNotRebuildable
    );
    assert_eq!(usage_editor.revision().sequence(), 0);

    let (mut other_session, _) = load_session(true, false);
    let other_editor = Editor::new(&mut other_session, 8).unwrap();
    let foreign_rev = other_editor.revision();

    let (mut session, view) = load_session(true, false);
    let flst_a = find_handle(&view, "mod.esp", 0x00000801);
    let flst_b = find_handle(&view, "mod.esp", 0x00000802);

    {
        let mut ed0 = Editor::new(&mut session, 0).unwrap();
        let z0 = ed0.revision();
        let z0_noop = ed0.apply(&z0, Operation::RevertAllChanges).unwrap();
        assert_eq!(z0_noop.sequence(), 0);
        assert_eq!(
            ed0.apply(&foreign_rev, Operation::RevertAllChanges)
                .unwrap_err(),
            Error::StaleRevision
        );
    }

    {
        let mut ed1 = Editor::new(&mut session, 1).unwrap();
        let r0 = ed1.revision();
        let r1 = ed1
            .apply(
                &r0,
                Operation::ReplaceListSlot {
                    form: flst_a,
                    index: 0,
                    original_value_from: 1,
                },
            )
            .unwrap();
        let before: Vec<Change> = ed1.changes().copied().collect();
        assert_eq!(
            ed1.apply(&r0, Operation::RevertAllChanges).unwrap_err(),
            Error::StaleRevision
        );
        assert_eq!(
            ed1.apply(&r1, Operation::RevertAllChanges).unwrap_err(),
            Error::HistoryLimit
        );
        assert_eq!(ed1.revision().sequence(), 1);
        assert_eq!(ed1.changes().copied().collect::<Vec<_>>(), before);
        assert_eq!(ed1.group_history_bytes(), 0);

        let r2 = ed1.undo(&r1).unwrap();
        assert_eq!(ed1.changes().len(), 0);
        let r2_noop = ed1.apply(&r2, Operation::RevertAllChanges).unwrap();
        assert_eq!(r2_noop.sequence(), r2.sequence());
    }

    {
        let mut ed2 = Editor::new(&mut session, 2).unwrap();
        let r0 = ed2.revision();
        let r1 = ed2
            .apply(
                &r0,
                Operation::ReplaceListSlot {
                    form: flst_a,
                    index: 0,
                    original_value_from: 1,
                },
            )
            .unwrap();
        let r2 = ed2
            .apply(
                &r1,
                Operation::ReplaceListSlot {
                    form: flst_a,
                    index: 0,
                    original_value_from: 0,
                },
            )
            .unwrap();
        assert_eq!(ed2.changes().len(), 0);
        let r2_noop = ed2.apply(&r2, Operation::RevertAllChanges).unwrap();
        assert_eq!(r2_noop.sequence(), r2.sequence());
    }

    let two_slot_budget = revert_all_group_history_entry_bytes(2).unwrap();
    let mut ed_budget = Editor::new(&mut session, 16)
        .unwrap()
        .with_group_history_budget(two_slot_budget);
    let r0 = ed_budget.revision();
    let r1 = ed_budget
        .apply(
            &r0,
            Operation::ReplaceListSlot {
                form: flst_a,
                index: 0,
                original_value_from: 1,
            },
        )
        .unwrap();
    let r2 = ed_budget
        .apply(
            &r1,
            Operation::ReplaceListSlot {
                form: flst_a,
                index: 1,
                original_value_from: 2,
            },
        )
        .unwrap();
    let r3 = ed_budget
        .apply(
            &r2,
            Operation::ReplaceListSlot {
                form: flst_b,
                index: 0,
                original_value_from: 1,
            },
        )
        .unwrap();
    let before3: Vec<Change> = ed_budget.changes().copied().collect();
    assert_eq!(
        ed_budget
            .apply(&r3, Operation::RevertAllChanges)
            .unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: revert_all_group_history_entry_bytes(3).unwrap(),
            budget_bytes: two_slot_budget,
        }
    );
    assert_eq!(ed_budget.revision().sequence(), 3);
    assert_eq!(ed_budget.changes().copied().collect::<Vec<_>>(), before3);
    assert_eq!(ed_budget.group_history_bytes(), 0);

    let r4 = ed_budget.undo(&r3).unwrap();
    let r5 = ed_budget.apply(&r4, Operation::RevertAllChanges).unwrap();
    assert_eq!(r5.sequence(), 5);
    assert_eq!(ed_budget.changes().len(), 0);
    assert_eq!(ed_budget.group_history_bytes(), two_slot_budget);
}
