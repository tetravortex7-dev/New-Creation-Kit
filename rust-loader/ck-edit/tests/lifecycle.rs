mod support;
use ck_edit::{Editor, Error, Operation};
use ck_session::{Plugin, Session};
use support::*;
fn self_list() -> Vec<u8> {
    let body = [0x810u32, 0x812]
        .into_iter()
        .flat_map(|id| sub(b"LNAM", &id.to_le_bytes()))
        .collect::<Vec<_>>();
    envelope(&[
        (b"KYWD", vec![record(b"KYWD", 0x810, &[])]),
        (b"FLST", vec![record(b"FLST", 0x812, &body)]),
    ])
}
#[test]
fn self_links_are_occurrences_and_old_tokens_expire_across_publication() {
    let src = source(self_list());
    let mut session = Session::new(2, 8 << 20);
    assert_eq!(Editor::new(&mut session, 1).err(), Some(Error::NoSnapshot));
    let first = session.load(&[plugin(&src, true)]).unwrap();
    let f = find(&first, 0x812);
    let old = {
        let mut e = Editor::new(&mut session, 4).unwrap();
        let r = e
            .apply(
                &e.revision(),
                Operation::ReplaceListSlot {
                    form: f,
                    index: 0,
                    original_value_from: 1,
                },
            )
            .unwrap();
        assert_eq!(e.projected_incoming(f).unwrap(), vec![(f, 0), (f, 1)]);
        r
    };
    let new = session.load(&[plugin(&src, true)]).unwrap();
    let current = find(&new, 0x812);
    let mut e = Editor::new(&mut session, 4).unwrap();
    assert_eq!(e.projected_slot(f, 0), Err(Error::UnknownForm));
    assert_eq!(e.projected_incoming(current).unwrap(), vec![(current, 1)]);
    assert_eq!(e.undo(&old).unwrap_err(), Error::StaleRevision);
}
#[test]
fn writable_file_does_not_grant_editability_to_a_different_plugins_own_definition() {
    let base = source(self_list());
    let active = source(envelope(&[]));
    let mut session = Session::new(2, 8 << 20);
    let view = session
        .load(&[
            Plugin {
                name: b"Other.esp",
                ..plugin(&base, false)
            },
            plugin(&active, true),
        ])
        .unwrap();
    let f = find(&view, 0x812);
    let mut e = Editor::new(&mut session, 4).unwrap();
    assert_eq!(
        e.apply(
            &e.revision(),
            Operation::ReplaceListSlot {
                form: f,
                index: 0,
                original_value_from: 1
            }
        )
        .unwrap_err(),
        Error::NotActiveOwnDefinition
    );
    assert_eq!(e.changes().len(), 0);
    assert_eq!(e.revision().sequence(), 0);
}
