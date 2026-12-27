#[path = "../../ck-init/tests/fixture/mod.rs"]
mod fixture;

use ck_format::FourCc;
use ck_init::{flst_projection_schema, InitOutcome, InitPlan, FLST};
use ck_links::{ExpectedTypes, LinkGraph};
use ck_validate::{validate, Scope};
use fixture::{handle, policy, registry};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

fn main() {
    let mut file = File::open(std::env::args_os().nth(1).expect("path to Fallout4.esm")).unwrap();
    assert_eq!(file.metadata().unwrap().len(), 330776576);
    let mut groups = Vec::new();
    for (kind, records) in [
        (
            FourCc(*b"KYWD"),
            [
                (146504, 115, 0x24a405u32),
                (173001, 102, 0x24a1c2),
                (173103, 115, 0x24a1bf),
            ],
        ),
        (
            FLST,
            [
                (324657233, 99, 0x24a404),
                (324657547, 99, 0x24a1c6),
                (324657646, 106, 0x24a1c0),
            ],
        ),
    ] {
        let mut original = Vec::new();
        for (offset, len, id) in records {
            file.seek(SeekFrom::Start(offset)).unwrap();
            let mut bytes = vec![0; len];
            file.read_exact(&mut bytes).unwrap();
            assert_eq!(&bytes[..4], &kind.0);
            assert_eq!(
                u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
                len - 24
            );
            assert_eq!(bytes[12..16], id.to_le_bytes());
            assert_eq!(bytes[20..22], 131u16.to_le_bytes());
            original.push(bytes);
        }
        groups.push((kind, original));
    }
    let r = registry(groups, Some(flst_projection_schema()), true);
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    let mut execution = InitPlan::new(&g).start();
    let rows = execution.run().unwrap();
    let report = validate(&g, rows, None).unwrap();
    assert_eq!(report.forms.len(), 6);
    assert!(report.forms.iter().all(|f| f.diagnostics.is_empty()));
    assert!(report.repair.groups().is_empty());
    assert_eq!(
        report
            .forms
            .iter()
            .filter(|f| matches!(
                f.scope,
                Scope::NativeOnly {
                    kind: FourCc([b'K', b'Y', b'W', b'D']),
                    version: 131
                }
            ))
            .count(),
        3
    );
    for (src, ids) in [
        (0x24a404, &[0x24a405][..]),
        (0x24a1c6, &[0x24a1bf][..]),
        (0x24a1c0, &[0x24a1c2, 0x24a1c6, 0x24a404][..]),
    ] {
        let i = rows
            .iter()
            .position(|row| row.form == handle(&r, src))
            .unwrap();
        assert_eq!(report.forms[i].scope, Scope::PartialFormList);
        let InitOutcome::PartialFormList(slots) = &rows[i].outcome else {
            panic!()
        };
        assert_eq!(slots.len(), ids.len());
        for (s, &id) in slots.iter().zip(ids) {
            assert_eq!(s.raw_id, id);
            assert_eq!(
                s.target.physical(),
                g.row(handle(&r, id)).unwrap().winner.active_version()
            );
        }
    }
    println!("PASS: 6 original records, 3 partial FLST, 5 ordered LNAM bindings, 3 KYWD native-only; no edits, no native callback");
}
