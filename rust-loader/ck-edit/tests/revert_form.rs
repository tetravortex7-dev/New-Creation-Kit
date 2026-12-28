use ck_edit::{Change, Editor, Error, Operation, DEFAULT_GROUP_HISTORY_BUDGET_BYTES};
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

fn mod_bytes() -> Vec<u8> {
    let flst_a = record(
        b"FLST",
        0x01000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_b = record(
        b"FLST",
        0x01000802,
        0,
        &[
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat(),
    );
    let named = record(
        b"FLST",
        0x01000803,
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
        0x01000804,
        0x00000800,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat(),
    );
    let own_kywd = record(b"KYWD", 0x01000805, 0, &sub(b"EDID", b"OwnKywd\0"));
    let clean = record(
        b"FLST",
        0x01000806,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0, 6, &[b"Base.esm\0"]),
        group(b"KYWD", &[own_kywd]),
        group(b"FLST", &[flst_a, flst_b, named, flagged, clean]),
    ]
    .concat()
}

fn load_session(active: bool) -> (Session, View) {
    let base_src = MemorySource::from_vec(base_bytes(), SourceGeneration::new(1));
    let mod_src = MemorySource::from_vec(mod_bytes(), SourceGeneration::new(2));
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
            active,
            source: &mod_src,
        },
    ];
    let mut session = Session::new(1, 64 << 20);
    let view = session.load(&plugins).unwrap();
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

fn projected_raws(editor: &Editor<'_>, form: FormHandle, len: usize) -> Vec<u32> {
    (0..len)
        .map(|i| editor.projected_slot(form, i).unwrap().raw)
        .collect()
}

#[test]
fn revert_form_coalesced_slots_atomic_undo_and_other_form_preserved() {
    let (mut session, view) = load_session(true);
    let flst_a = find_handle(&view, "mod.esp", 0x00000801);
    let flst_b = find_handle(&view, "mod.esp", 0x00000802);

    let mut editor = Editor::new(&mut session, 32).unwrap();
    assert_eq!(
        editor.group_history_budget(),
        DEFAULT_GROUP_HISTORY_BUDGET_BYTES
    );
    assert_eq!(editor.group_history_bytes(), 0);

    let mut rev = editor.revision();
    let edits = [
        (flst_a, 0, 1),
        (flst_a, 0, 2),
        (flst_a, 1, 3),
        (flst_a, 2, 0),
        (flst_a, 2, 1),
        (flst_a, 3, 0),
        (flst_a, 3, 3),
        (flst_b, 0, 1),
        (flst_b, 2, 0),
    ];
    for (form, index, original_value_from) in edits {
        rev = editor
            .apply(
                &rev,
                Operation::ReplaceListSlot {
                    form,
                    index,
                    original_value_from,
                },
            )
            .unwrap();
    }
    assert_eq!(rev.sequence(), 9);
    assert_eq!(editor.changes().len(), 5);
    assert_eq!(
        projected_raws(&editor, flst_a, 4),
        vec![0x810, 0x820, 0x802, 0x820]
    );
    assert_eq!(
        projected_raws(&editor, flst_b, 3),
        vec![0x801, 0x801, 0x820]
    );

    let rev_reverted = editor
        .apply(&rev, Operation::RevertFormChanges(flst_a))
        .unwrap();
    assert_eq!(rev_reverted.sequence(), 10);
    assert_eq!(editor.changes().len(), 2);
    assert_eq!(editor.group_history_bytes(), 3 * size_of::<Change>());
    assert_eq!(
        projected_raws(&editor, flst_a, 4),
        vec![0x801, 0x802, 0x810, 0x820]
    );
    assert_eq!(
        projected_raws(&editor, flst_b, 3),
        vec![0x801, 0x801, 0x820]
    );
    let remaining: Vec<(FormHandle, usize, u32, u32)> = editor
        .changes()
        .map(|c| (c.form, c.index, c.before.raw, c.after.raw))
        .collect();
    assert_eq!(
        remaining,
        vec![(flst_b, 0, 0x820, 0x801), (flst_b, 2, 0x802, 0x820)]
    );

    let rev_undone = editor.undo(&rev_reverted).unwrap();
    assert_eq!(rev_undone.sequence(), 11);
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(editor.changes().len(), 5);
    assert_eq!(
        projected_raws(&editor, flst_a, 4),
        vec![0x810, 0x820, 0x802, 0x820]
    );
    assert_eq!(
        projected_raws(&editor, flst_b, 3),
        vec![0x801, 0x801, 0x820]
    );

    let rev_reapplied = editor
        .apply(&rev_undone, Operation::RevertFormChanges(flst_a))
        .unwrap();
    assert_eq!(rev_reapplied.sequence(), 12);
    assert_eq!(editor.changes().len(), 2);
    assert_eq!(editor.group_history_bytes(), 3 * size_of::<Change>());
    assert_eq!(
        projected_raws(&editor, flst_a, 4),
        vec![0x801, 0x802, 0x810, 0x820]
    );
}

#[test]
fn revert_form_noop_wrong_scope_history_limit_and_group_budget_failure() {
    let (mut other_session, other_view) = load_session(true);
    let foreign_handle = find_handle(&other_view, "mod.esp", 0x00000801);
    let _other_editor = Editor::new(&mut other_session, 4).unwrap();

    let (mut session, view) = load_session(true);
    let flst_a = find_handle(&view, "mod.esp", 0x00000801);
    let flst_b = find_handle(&view, "mod.esp", 0x00000802);
    let named = find_handle(&view, "mod.esp", 0x00000803);
    let flagged = find_handle(&view, "mod.esp", 0x00000804);
    let own_kywd = find_handle(&view, "mod.esp", 0x00000805);
    let clean = find_handle(&view, "mod.esp", 0x00000806);
    let base_kywd = find_handle(&view, "base.esm", 0x00000801);
    let base_flst = find_handle(&view, "base.esm", 0x00000820);

    {
        let mut editor0 = Editor::new(&mut session, 0).unwrap();
        let r0 = editor0.revision();
        let noop = editor0
            .apply(&r0, Operation::RevertFormChanges(clean))
            .unwrap();
        assert_eq!(noop.sequence(), 0);
        assert_eq!(
            editor0
                .apply(&r0, Operation::RevertFormChanges(base_kywd))
                .unwrap_err(),
            Error::NotActiveOwnDefinition
        );
        assert_eq!(
            editor0
                .apply(&r0, Operation::RevertFormChanges(base_flst))
                .unwrap_err(),
            Error::NotActiveOwnDefinition
        );
        assert_eq!(
            editor0
                .apply(&r0, Operation::RevertFormChanges(named))
                .unwrap_err(),
            Error::IncompleteSchema
        );
        assert_eq!(
            editor0
                .apply(&r0, Operation::RevertFormChanges(flagged))
                .unwrap_err(),
            Error::IncompleteSchema
        );
        assert_eq!(
            editor0
                .apply(&r0, Operation::RevertFormChanges(own_kywd))
                .unwrap_err(),
            Error::IncompleteSchema
        );
        assert_eq!(
            editor0
                .apply(&r0, Operation::RevertFormChanges(foreign_handle))
                .unwrap_err(),
            Error::UnknownForm
        );
    }

    let two_slot_budget = 2 * size_of::<Change>();
    let mut editor = Editor::new(&mut session, 16)
        .unwrap()
        .with_group_history_budget(two_slot_budget);
    let r0 = editor.revision();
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
    let r2 = editor
        .apply(
            &r1,
            Operation::ReplaceListSlot {
                form: flst_a,
                index: 1,
                original_value_from: 2,
            },
        )
        .unwrap();
    let r3 = editor
        .apply(
            &r2,
            Operation::ReplaceListSlot {
                form: flst_a,
                index: 2,
                original_value_from: 3,
            },
        )
        .unwrap();
    let r4 = editor
        .apply(
            &r3,
            Operation::ReplaceListSlot {
                form: flst_b,
                index: 0,
                original_value_from: 1,
            },
        )
        .unwrap();
    let r5 = editor
        .apply(
            &r4,
            Operation::ReplaceListSlot {
                form: flst_b,
                index: 1,
                original_value_from: 2,
            },
        )
        .unwrap();

    assert_eq!(
        editor
            .apply(&r0, Operation::RevertFormChanges(flst_b))
            .unwrap_err(),
        Error::StaleRevision
    );
    assert_eq!(
        editor
            .apply(&r5, Operation::RevertFormChanges(flst_a))
            .unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: 3 * size_of::<Change>(),
            budget_bytes: two_slot_budget,
        }
    );
    assert_eq!(editor.revision().sequence(), 5);
    assert_eq!(editor.changes().len(), 5);
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(
        projected_raws(&editor, flst_a, 4),
        vec![0x802, 0x810, 0x820, 0x820]
    );

    let r6 = editor
        .apply(&r5, Operation::RevertFormChanges(flst_b))
        .unwrap();
    assert_eq!(r6.sequence(), 6);
    assert_eq!(editor.group_history_bytes(), two_slot_budget);
    assert_eq!(editor.changes().len(), 3);

    let r7 = editor
        .apply(
            &r6,
            Operation::ReplaceListSlot {
                form: flst_b,
                index: 0,
                original_value_from: 1,
            },
        )
        .unwrap();
    assert_eq!(
        editor
            .apply(&r7, Operation::RevertFormChanges(flst_b))
            .unwrap_err(),
        Error::HistoryBudgetExceeded {
            requested_bytes: 3 * size_of::<Change>(),
            budget_bytes: two_slot_budget,
        }
    );
    assert_eq!(editor.revision().sequence(), 7);
    assert_eq!(editor.group_history_bytes(), two_slot_budget);
    assert_eq!(editor.projected_slot(flst_b, 0).unwrap().raw, 0x801);

    let r8 = editor.undo(&r7).unwrap();
    let r9 = editor.undo(&r8).unwrap();
    assert_eq!(editor.group_history_bytes(), 0);
    let r10 = editor
        .apply(&r9, Operation::RevertFormChanges(flst_b))
        .unwrap();
    assert_eq!(r10.sequence(), 10);
    assert_eq!(editor.group_history_bytes(), two_slot_budget);
}
