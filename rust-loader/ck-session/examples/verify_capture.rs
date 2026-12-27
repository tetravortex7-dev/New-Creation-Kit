#[path = "../tests/support/mod.rs"]
mod support;
use ck_format::FourCc;
use ck_session::{Session, TableCoverage};
use ck_validate::{Scope, UsageEvidence};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use support::{plugin, source};

fn main() -> std::io::Result<()> {
    let mut file = File::open(
        std::env::args_os()
            .nth(1)
            .expect("local Fallout4.esm path required"),
    )?;
    assert_eq!(file.metadata()?.len(), 330776576);
    let mut groups = Vec::new();
    for (tag, records) in [
        (
            *b"KYWD",
            [
                (146504, 115, 0x24a405u32),
                (173001, 102, 0x24a1c2),
                (173103, 115, 0x24a1bf),
            ],
        ),
        (
            *b"FLST",
            [
                (324657233, 99, 0x24a404),
                (324657547, 99, 0x24a1c6),
                (324657646, 106, 0x24a1c0),
            ],
        ),
    ] {
        let mut group = Vec::new();
        for (offset, len, id) in records {
            file.seek(SeekFrom::Start(offset))?;
            let mut data = vec![0; len];
            file.read_exact(&mut data)?;
            assert_eq!(data[..4], tag);
            assert_eq!(
                u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize,
                len - 24
            );
            assert_eq!(data[12..16], id.to_le_bytes());
            assert_eq!(data[20..22], 131u16.to_le_bytes());
            group.push(data);
        }
        groups.push((FourCc(tag), group));
    }
    let src = source(groups);
    let mut session = Session::new(2, 32 * 1024 * 1024);
    let published = session.load(&[plugin(&src)]).unwrap();
    assert_eq!(published.generation(), 1);
    assert_eq!(published.forms().len(), 6);
    assert_eq!(published.tables(), TableCoverage::NotRequested);
    let registry = published.registry();
    let mut counts = (0, 0, 0);
    for (index, form) in published.forms().iter().enumerate() {
        assert_eq!(form.usage, UsageEvidence::NotSupplied);
        let vers = registry.form(form.handle).unwrap().versions[0];
        let id = registry.version(vers).unwrap().raw_form_id();
        let slots = published.slots_at(index).unwrap();
        match form.scope {
            Scope::NativeOnly { kind, version } => {
                assert_eq!((kind, version), (FourCc(*b"KYWD"), 131));
                assert!(slots.is_empty());
                counts.0 += 1;
            }
            Scope::PartialFormList => {
                let expected = match id {
                    0x24a404 => &[0x24a405][..],
                    0x24a1c6 => &[0x24a1bf][..],
                    0x24a1c0 => &[0x24a1c2, 0x24a1c6, 0x24a404][..],
                    _ => panic!("unexpected FLST"),
                };
                assert_eq!(slots.len(), expected.len());
                for (slot, target) in slots.iter().zip(expected) {
                    assert_eq!(slot.raw, *target);
                    assert_eq!(
                        registry
                            .version(slot.target.physical().unwrap())
                            .unwrap()
                            .raw_form_id(),
                        *target
                    );
                }
                counts.1 += 1;
                counts.2 += slots.len();
            }
            _ => panic!("unexpected coverage"),
        }
    }
    assert_eq!(counts, (3, 3, 5));
    println!("PASS: standalone Session published generation 1; 6 original records, 3 NativeOnly KYWD, 3 partial FLST, 5 ordered LNAM bindings. No CK handoff.");
    Ok(())
}
