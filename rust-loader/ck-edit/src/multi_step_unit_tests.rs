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

fn build_session() -> (Session, View) {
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
fn editor_undo_steps_validation_exact_budget_and_mixed_grouped_history() {
    let (mut session, view) = build_session();
    let flst_a = find_mod_form(&view, 0x00000801);
    let flst_b = find_mod_form(&view, 0x00000802);
    let flst_c = find_mod_form(&view, 0x00000803);

    let move3 = 3 * MOVE_GROUP_HISTORY_SLOT_BYTES;
    let revert_form_1 = size_of::<Change>();
    let revert_all_5 = revert_all_group_history_entry_bytes(5).unwrap();
    let exact_budget = SWAP_GROUP_HISTORY_ENTRY_BYTES
        + move3
        + revert_form_1
        + revert_all_5
        + SWAP_GROUP_HISTORY_ENTRY_BYTES;

    let mut editor = Editor::new(&mut session, 16)
        .unwrap()
        .with_group_history_budget(exact_budget);

    let check_exact = |ed: &Editor<'_>| {
        let actual = actual_group_payload_bytes(ed);
        assert_eq!(actual, ed.group_history_bytes());
        assert!(actual <= ed.group_history_budget());
    };

    let r0 = editor.revision();
    assert_eq!(editor.undo_depth(), 0);
    assert_eq!(
        editor.undo_steps(&r0, 0).unwrap_err(),
        Error::InvalidStepCount { requested: 0 }
    );
    assert_eq!(
        editor.undo_steps(&r0, 1).unwrap_err(),
        Error::InsufficientHistory {
            requested: 1,
            available: 0,
        }
    );
    assert_eq!(
        editor.undo_steps(&r0, usize::MAX).unwrap_err(),
        Error::InsufficientHistory {
            requested: usize::MAX,
            available: 0,
        }
    );
    assert_eq!(editor.undo(&r0).unwrap_err(), Error::NoHistory);
    assert_eq!(editor.revision().sequence(), 0);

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
    let snap1 = editor.changes.clone();
    let bytes1 = editor.group_history_bytes();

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
        .apply(&r3, Operation::RevertFormChanges(flst_c))
        .unwrap();
    let snap4 = editor.changes.clone();
    let bytes4 = editor.group_history_bytes();
    assert_eq!(snap4.len(), 5);

    let r5 = editor.apply(&r4, Operation::RevertAllChanges).unwrap();
    let r6 = editor
        .apply(
            &r5,
            Operation::SwapListSlots {
                form: flst_a,
                index_a: 1,
                index_b: 2,
            },
        )
        .unwrap();
    assert_eq!(r6.sequence(), 6);
    assert_eq!(editor.undo_depth(), 6);
    assert_eq!(editor.group_history_bytes(), exact_budget);
    check_exact(&editor);

    assert_eq!(editor.undo_steps(&r5, 1).unwrap_err(), Error::StaleRevision);
    assert_eq!(editor.undo_steps(&r5, 0).unwrap_err(), Error::StaleRevision);
    assert_eq!(
        editor.undo_steps(&r6, 0).unwrap_err(),
        Error::InvalidStepCount { requested: 0 }
    );
    assert_eq!(
        editor.undo_steps(&r6, 7).unwrap_err(),
        Error::InsufficientHistory {
            requested: 7,
            available: 6,
        }
    );
    assert_eq!(editor.undo_depth(), 6);
    assert_eq!(editor.revision().sequence(), 6);
    assert_eq!(editor.group_history_bytes(), exact_budget);
    check_exact(&editor);

    let r7 = editor.undo_steps(&r6, 2).unwrap();
    assert_eq!(r7.sequence(), 7);
    assert_eq!(editor.undo_depth(), 4);
    assert_eq!(editor.changes, snap4);
    assert_eq!(editor.group_history_bytes(), bytes4);
    check_exact(&editor);

    let r8 = editor.undo_steps(&r7, 3).unwrap();
    assert_eq!(r8.sequence(), 8);
    assert_eq!(editor.undo_depth(), 1);
    assert_eq!(editor.changes, snap1);
    assert_eq!(editor.group_history_bytes(), bytes1);
    check_exact(&editor);

    let r9 = editor.undo_steps(&r8, 1).unwrap();
    assert_eq!(r9.sequence(), 9);
    assert_eq!(editor.undo_depth(), 0);
    assert!(editor.changes.is_empty());
    assert_eq!(editor.group_history_bytes(), 0);
    check_exact(&editor);
}

#[test]
fn editor_undo_steps_exact_depth_and_revision_exhaustion_atomic() {
    let (mut session, view) = build_session();
    let flst_a = find_mod_form(&view, 0x00000801);
    let flst_b = find_mod_form(&view, 0x00000802);

    let mut editor = Editor::new(&mut session, 8).unwrap();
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
    assert_eq!(r2.sequence(), 2);
    assert_eq!(editor.undo_depth(), 2);
    let snap_changes = editor.changes.clone();
    let snap_bytes = editor.group_history_bytes();

    editor.revision.sequence = u64::MAX;
    let rev_max = editor.revision();
    assert_eq!(
        editor.undo_steps(&rev_max, 0).unwrap_err(),
        Error::InvalidStepCount { requested: 0 }
    );
    assert_eq!(
        editor.undo_steps(&rev_max, 3).unwrap_err(),
        Error::InsufficientHistory {
            requested: 3,
            available: 2,
        }
    );
    assert_eq!(
        editor.undo_steps(&rev_max, 2).unwrap_err(),
        Error::RevisionExhausted
    );
    assert_eq!(
        editor.undo_steps(&rev_max, 1).unwrap_err(),
        Error::RevisionExhausted
    );
    assert_eq!(editor.revision().sequence(), u64::MAX);
    assert_eq!(editor.undo_depth(), 2);
    assert_eq!(editor.changes, snap_changes);
    assert_eq!(editor.group_history_bytes(), snap_bytes);

    editor.revision.sequence = 10;
    let r10 = editor.revision();
    let r11 = editor.undo_steps(&r10, 2).unwrap();
    assert_eq!(r11.sequence(), 11);
    assert_eq!(editor.undo_depth(), 0);
    assert!(editor.changes.is_empty());
    assert_eq!(editor.group_history_bytes(), 0);
    assert_eq!(actual_group_payload_bytes(&editor), 0);
}
