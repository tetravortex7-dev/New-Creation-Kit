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

fn actual_group_payload_bytes(editor: &Editor<'_>) -> usize {
    editor
        .undo
        .iter()
        .map(|entry| match entry {
            UndoEntry::Single { .. } => 0,
            UndoEntry::Group { prior, .. } => size_of_val(&**prior),
            UndoEntry::Swap { prior, .. } => size_of_val(&**prior),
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
