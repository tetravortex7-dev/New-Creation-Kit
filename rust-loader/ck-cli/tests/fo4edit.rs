use ck_format::{walk_plugin, Limits, SubrecordIter, SubrecordPolicy, WalkEvent};
use std::collections::{HashMap, HashSet};
use std::{fs, path::PathBuf};

fn hex(value: &str) -> u32 {
    u32::from_str_radix(value, 16).unwrap()
}

#[test]
#[ignore = "requires the isolated FO4Edit InspectFour output and the four hash-checked copies"]
fn compare_each_physical_slot_to_the_external_reader() {
    let root = PathBuf::from(std::env::var_os("CK_CLI_EVIDENCE").unwrap());
    let report = fs::read_to_string(root.join("links-four.txt")).unwrap();
    let mut by_list: HashMap<&str, Vec<u32>> = HashMap::new();
    let mut virtual_ids = HashSet::new();
    let mut expected = HashMap::new();
    let mut avif_on_disk = 0;
    for text in report.lines().filter(|line| line.starts_with("REF ")) {
        let row: Vec<_> = text.split_whitespace().collect();
        let ["REF", list, index, raw, "->", target, kind, file, name] = row.as_slice() else {
            panic!("{text}")
        };
        let ids = by_list.entry(list).or_default();
        assert_eq!(ids.len(), index.parse::<usize>().unwrap());
        let (raw, target) = (hex(raw), hex(target));
        ids.push(raw);
        match (*list, *kind, *file) {
            ("HC_Rules", "GLOB", "Fallout4.esm") => {
                assert_eq!(raw >> 24, 1);
                assert_eq!(target, raw & 0xffffff);
                assert!(name.starts_with("HC_Rule_"));
                assert!(expected.insert(target, *kind).is_none());
            }
            ("kgSIM_AVTester", "AVIF", "Fallout4.esm") => {
                assert_eq!(raw, target);
                assert_eq!(raw >> 24, 0);
                avif_on_disk += 1;
                expected.insert(target, *kind);
            }
            ("kgSIM_AVTester", "AVIF", "Fallout4.exe") => {
                assert_eq!(raw, target);
                assert!((0x2bc..=0x389).contains(&target));
                assert!(virtual_ids.insert(target));
            }
            _ => panic!("{text}"),
        }
    }
    assert_eq!(
        (by_list["HC_Rules"].len(), by_list["kgSIM_AVTester"].len()),
        (9, 523)
    );
    assert_eq!((avif_on_disk, virtual_ids.len()), (359, 164));
    let mut checked = 0;
    for file in [
        "Fallout4.esm",
        "DLCCoast.esm",
        "DLCNukaWorld.esm",
        "SimSettlements.esm",
    ] {
        let bytes = fs::read(root.join("Data").join(file)).unwrap();
        let summary = walk_plugin(
            &bytes,
            Limits::load_lab_default(),
            SubrecordPolicy::Deferred,
            |event| {
                let WalkEvent::Record(record) = event else {
                    return Ok(());
                };
                let id = record.header.form_id;
                assert!(!virtual_ids.contains(&id), "{file} {id:08X}");
                if file == "Fallout4.esm" {
                    if let Some(kind) = expected.remove(&id) {
                        assert_eq!(record.header.record_type.0, kind.as_bytes());
                    }
                }
                let owner = match (file, id) {
                    ("Fallout4.esm", 0x876) => "HC_Rules",
                    ("SimSettlements.esm", 0x01006349) => "kgSIM_AVTester",
                    _ => return Ok(()),
                };
                assert_eq!(record.header.record_type.0, *b"FLST");
                assert_eq!(record.header.internal_version, 131);
                assert!(!record.header.is_compressed());
                let mut raw = Vec::new();
                let mut edid = None;
                for field in SubrecordIter::new(
                    record.payload_span.slice(0, &bytes)?,
                    record.payload_span.offset,
                ) {
                    let field = field?;
                    let value = field.data_span.slice(0, &bytes)?;
                    match &field.tag.0 {
                        b"EDID" => edid = value.strip_suffix(&[0]),
                        b"LNAM" => raw.push(u32::from_le_bytes(value.try_into().unwrap())),
                        _ => {}
                    }
                }
                assert_eq!(edid, Some(owner.as_bytes()));
                assert_eq!(raw, by_list.remove(owner).unwrap());
                checked += raw.len();
                Ok(())
            },
        )
        .unwrap();
        if file == "Fallout4.esm" {
            assert!(summary.tes4.masters.is_empty());
        } else {
            assert_eq!(summary.tes4.masters.len(), 1);
            assert_eq!(
                summary.tes4.masters[0].data_span.slice(0, &bytes).unwrap(),
                b"Fallout4.esm\0"
            );
        }
    }
    assert!(by_list.is_empty() && expected.is_empty());
    assert_eq!(checked, 532);
    println!("Compared {checked} ordered LNAM slots. FO4Edit maps 9 GLOB and 359 AVIF to the master and 164 AVIF to its virtual file.");
}
