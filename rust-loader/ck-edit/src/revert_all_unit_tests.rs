use super::group_budget_tests::actual_group_payload_bytes;
use super::*;
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::Plugin;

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

fn build_unit_session() -> (Session, View) {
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
    let quad = [
        sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        sub(b"LNAM", &0x00000803u32.to_le_bytes()),
        sub(b"LNAM", &0x00000804u32.to_le_bytes()),
    ]
    .concat();
    let triple = [
        sub(b"LNAM", &0x00000804u32.to_le_bytes()),
        sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        sub(b"LNAM", &0x00000802u32.to_le_bytes()),
    ]
    .concat();
    let dup = [
        sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        sub(b"LNAM", &0x00000803u32.to_le_bytes()),
    ]
    .concat();
    let mod_bytes = [
        mod_header,
        grup(
            b"FLST",
            &[
                rec(b"FLST", 0x01000801, 0, &quad),
                rec(b"FLST", 0x01000802, 0, &triple),
                rec(b"FLST", 0x01000803, 0, &dup),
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
    (session, view)
}

fn find_mod_form(view: &View, local: u32) -> FormHandle {
    let reg = view.registry();
    view.forms()
        .iter()
        .find(|f| {
            let e = reg.form(f.handle).unwrap();
            e.stable_key.namespace().canonical_name() == "mod.esp"
                && e.stable_key.local().raw() == local
        })
        .unwrap()
        .handle
}

#[test]
fn revert_all_exact_key_map_recovery_and_mixed_group_budget_boundaries() {
    assert_eq!(
        REVERT_ALL_GROUP_HISTORY_SLOT_BYTES,
        size_of::<(Key, Change)>()
    );
    assert!(REVERT_ALL_GROUP_HISTORY_SLOT_BYTES >= size_of::<Key>() + size_of::<Change>());
    assert_eq!(revert_all_group_history_entry_bytes(usize::MAX), None);
    assert_eq!(
        revert_all_group_history_entry_bytes(5),
        Some(5 * REVERT_ALL_GROUP_HISTORY_SLOT_BYTES)
    );

    let (mut session, view) = build_unit_session();
    let flst_a = find_mod_form(&view, 0x00000801);
    let flst_b = find_mod_form(&view, 0x00000802);
    let flst_c = find_mod_form(&view, 0x00000803);

    let check_exact = |ed: &Editor<'_>| {
        let actual = actual_group_payload_bytes(ed);
        assert_eq!(actual, ed.group_history_bytes());
        assert!(actual <= ed.group_history_budget());
    };

    let move3 = 3 * MOVE_GROUP_HISTORY_SLOT_BYTES;
    let revert_form_2 = 2 * size_of::<Change>();
    let revert_all_5 = revert_all_group_history_entry_bytes(5).unwrap();
    let exact_budget = SWAP_GROUP_HISTORY_ENTRY_BYTES + move3 + revert_form_2 + revert_all_5;

    {
        let mut editor = Editor::new(&mut session, 16)
            .unwrap()
            .with_group_history_budget(exact_budget - 1);
        let r0 = editor.revision();
        let r1 = editor
            .apply(
                &r0,
                Operation::SwapListSlots {
                    form: flst_a,
                    index_a: 0,
                    index_b: 3,
                },
            )
            .unwrap();
        let r2 = editor
            .apply(
                &r1,
                Operation::MoveListSlot {
                    form: flst_b,
                    from_index: 0,
                    to_index: 2,
                },
            )
            .unwrap();
        let r3 = editor
            .apply(
                &r2,
                Operation::ReplaceListSlot {
                    form: flst_c,
                    index: 0,
                    original_value_from: 2,
                },
            )
            .unwrap();
        let r4 = editor
            .apply(
                &r3,
                Operation::ReplaceListSlot {
                    form: flst_c,
                    index: 1,
                    original_value_from: 2,
                },
            )
            .unwrap();
        let r5 = editor
            .apply(&r4, Operation::RevertFormChanges(flst_c))
            .unwrap();
        assert_eq!(editor.changes.len(), 5);
        let snapshot_before = editor.changes.clone();
        let bytes_before = editor.group_history_bytes();
        check_exact(&editor);

        assert_eq!(
            editor.apply(&r5, Operation::RevertAllChanges).unwrap_err(),
            Error::HistoryBudgetExceeded {
                requested_bytes: exact_budget,
                budget_bytes: exact_budget - 1,
            }
        );
        assert_eq!(editor.revision().sequence(), r5.sequence());
        assert_eq!(editor.changes, snapshot_before);
        assert_eq!(editor.group_history_bytes(), bytes_before);
        assert_eq!(editor.undo.len(), 5);
        check_exact(&editor);
    }

    let mut editor = Editor::new(&mut session, 16)
        .unwrap()
        .with_group_history_budget(exact_budget);
    let r0 = editor.revision();
    let r1 = editor
        .apply(
            &r0,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 0,
                index_b: 3,
            },
        )
        .unwrap();
    let r2 = editor
        .apply(
            &r1,
            Operation::MoveListSlot {
                form: flst_b,
                from_index: 0,
                to_index: 2,
            },
        )
        .unwrap();
    let r3 = editor
        .apply(
            &r2,
            Operation::ReplaceListSlot {
                form: flst_c,
                index: 0,
                original_value_from: 2,
            },
        )
        .unwrap();
    let r4 = editor
        .apply(
            &r3,
            Operation::ReplaceListSlot {
                form: flst_c,
                index: 1,
                original_value_from: 2,
            },
        )
        .unwrap();
    let r5 = editor
        .apply(&r4, Operation::RevertFormChanges(flst_c))
        .unwrap();
    let expected_map = editor.changes.clone();
    assert_eq!(expected_map.len(), 5);
    check_exact(&editor);

    let r6 = editor.apply(&r5, Operation::RevertAllChanges).unwrap();
    assert_eq!(r6.sequence(), 6);
    assert!(editor.changes.is_empty());
    assert_eq!(editor.group_history_bytes(), exact_budget);
    check_exact(&editor);

    let r6_noop = editor.apply(&r6, Operation::RevertAllChanges).unwrap();
    assert_eq!(r6_noop.sequence(), 6);
    assert_eq!(editor.group_history_bytes(), exact_budget);
    assert_eq!(editor.undo.len(), 6);
    check_exact(&editor);

    let r7 = editor.undo(&r6).unwrap();
    assert_eq!(r7.sequence(), 7);
    assert_eq!(editor.changes, expected_map);
    assert_eq!(
        editor.group_history_bytes(),
        SWAP_GROUP_HISTORY_ENTRY_BYTES + move3 + revert_form_2
    );
    check_exact(&editor);

    let r8 = editor.apply(&r7, Operation::RevertAllChanges).unwrap();
    assert_eq!(r8.sequence(), 8);
    assert!(editor.changes.is_empty());
    assert_eq!(editor.group_history_bytes(), exact_budget);
    check_exact(&editor);

    let mut cur = r8;
    for _ in 0..6 {
        cur = editor.undo(&cur).unwrap();
        check_exact(&editor);
    }
    assert!(editor.changes.is_empty());
    assert_eq!(editor.group_history_bytes(), 0);
}

#[test]
fn revert_all_revision_exhaustion_dirty_refusal_and_clean_noop() {
    let (mut session, view) = build_unit_session();
    let flst_a = find_mod_form(&view, 0x00000801);
    let mut editor = Editor::new(&mut session, 8).unwrap();

    editor.revision.sequence = u64::MAX;
    let max_clean = editor.revision();
    let noop = editor
        .apply(&max_clean, Operation::RevertAllChanges)
        .unwrap();
    assert_eq!(noop.sequence(), u64::MAX);
    assert!(editor.changes.is_empty());
    assert!(editor.undo.is_empty());
    assert_eq!(editor.group_history_bytes(), 0);

    editor.revision.sequence = 0;
    let r0 = editor.revision();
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
    assert_eq!(r1.sequence(), 1);
    let snapshot_changes = editor.changes.clone();
    editor.revision.sequence = u64::MAX;
    let max_dirty = editor.revision();
    assert_eq!(
        editor
            .apply(&max_dirty, Operation::RevertAllChanges)
            .unwrap_err(),
        Error::RevisionExhausted
    );
    assert_eq!(editor.revision().sequence(), u64::MAX);
    assert_eq!(editor.changes, snapshot_changes);
    assert_eq!(editor.undo.len(), 1);
    assert_eq!(editor.group_history_bytes(), 0);
}
