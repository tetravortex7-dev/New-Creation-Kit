#[path = "../tests/support/mod.rs"]
mod support;
use ck_edit::{Editor, Error, Operation};
use ck_session::Session;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use support::{envelope, find, plugin, record, source, sub};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut f = File::open(
        std::env::args_os()
            .nth(1)
            .ok_or("local Fallout4.esm path required")?,
    )?;
    assert_eq!(f.metadata()?.len(), 330776576);
    let mut groups = Vec::new();
    for (tag, rows) in [
        (
            b"KYWD",
            [
                (146504, 115, 0x24a405u32),
                (173001, 102, 0x24a1c2),
                (173103, 115, 0x24a1bf),
            ],
        ),
        (
            b"FLST",
            [
                (324657233, 99, 0x24a404),
                (324657547, 99, 0x24a1c6),
                (324657646, 106, 0x24a1c0),
            ],
        ),
    ] {
        let mut group = Vec::new();
        for (offset, len, id) in rows {
            f.seek(SeekFrom::Start(offset))?;
            let mut bytes = vec![0; len];
            f.read_exact(&mut bytes)?;
            assert_eq!(&bytes[..4], tag);
            assert_eq!(&bytes[12..16], &id.to_le_bytes());
            assert_eq!(
                u32::from_le_bytes(bytes[4..8].try_into()?) as usize,
                len - 24
            );
            assert_eq!(bytes[20..22], 131u16.to_le_bytes());
            group.push(bytes);
        }
        if tag == b"FLST" {
            let entries = [0x24a1c2u32, 0x24a1bf]
                .into_iter()
                .flat_map(|id| sub(b"LNAM", &id.to_le_bytes()))
                .collect::<Vec<_>>();
            group.push(record(b"FLST", 0x280000, &entries));
        }
        groups.push((tag, group));
    }
    let src = source(envelope(&groups));
    let mut session = Session::new(2, 32 << 20);
    let v = session.load(&[plugin(&src, true)]).unwrap();
    let owner = find(&v, 0x280000);
    let mixed = find(&v, 0x24a1c0);
    let mut e = Editor::new(&mut session, 4).unwrap();
    let op = |form| Operation::ReplaceListSlot {
        form,
        index: 0,
        original_value_from: 1,
    };
    let start = e.revision();
    assert_eq!(
        e.apply(&start, op(mixed)).unwrap_err(),
        Error::IncompleteSchema
    );
    assert_eq!(e.changes().len(), 0);
    let r = e.apply(&start, op(owner)).unwrap();
    assert_eq!(e.projected_slot(owner, 0).unwrap().raw, 0x24a1bf);
    assert!(e
        .projected_incoming(find(&v, 0x24a1bf))
        .unwrap()
        .contains(&(owner, 0)));
    e.undo(&r).unwrap();
    assert_eq!(e.changes().len(), 0);
    assert_eq!(e.projected_slot(owner, 0).unwrap().raw, 0x24a1c2);
    println!("PASS: six original records read only; mixed original FLST refused, synthetic LNAM-only active FLST referencing real targets edited and undone. No game writes or CK run.");
    Ok(())
}
