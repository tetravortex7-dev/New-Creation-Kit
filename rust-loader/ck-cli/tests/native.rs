use ck_format::{walk_plugin, Limits, SubrecordIter, SubrecordPolicy, WalkEvent};
use std::{collections::HashMap, fs, path::PathBuf};

const OBSERVED: &str = include_str!("ck-1.11.246.tsv");

#[derive(Debug)]
struct Member {
    id: u32,
    kind: &'static str,
    name: &'static str,
    builtin: bool,
}

fn observations() -> HashMap<&'static str, Vec<Member>> {
    let mut lists: HashMap<_, Vec<Member>> = HashMap::new();
    for line in OBSERVED.lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        let &[owner, index, kind, id, name, before] = fields.as_slice() else {
            panic!("{line}")
        };
        let list = lists.entry(owner).or_default();
        assert_eq!(list.len(), index.parse::<usize>().unwrap());
        assert_eq!(
            kind,
            match owner {
                "HC_Rules" => "GLOB",
                "kgSIM_AVTester" => "AVIF",
                _ => panic!("{line}"),
            }
        );
        assert!(!name.is_empty() && (before == "-" || before == name));
        list.push(Member {
            id: u32::from_str_radix(id, 16).unwrap(),
            kind,
            name,
            builtin: before != "-",
        });
    }
    assert_eq!(lists["HC_Rules"].len(), 9);
    assert_eq!(lists["kgSIM_AVTester"].len(), 523);
    lists
}

#[test]
fn observed_bootstrap_inventory() {
    let lists = observations();
    let mut ids = HashMap::new();
    for row in lists.values().flatten() {
        assert_eq!(row.id >> 24, 0);
        assert!(ids.insert(row.id, row).is_none());
        if row.builtin {
            assert_eq!(row.kind, "AVIF");
        }
    }
    assert_eq!(ids.values().filter(|m| m.builtin).count(), 204);
    assert_eq!(ids[&0x310].name, "AbsorbChance");
    assert_eq!(ids[&0x2d5].name, "ActionPoints");
    assert!(ids[&0x310].builtin && ids[&0x2d5].builtin);
}

#[test]
#[ignore = "requires the four original hash-checked ESM files under CK_NATIVE_DATA"]
fn verify_native_members_against_physical_records() {
    let dir = PathBuf::from(std::env::var_os("CK_NATIVE_DATA").unwrap());
    let lists = observations();
    let mut remaining = HashMap::new();
    for member in lists.values().flatten() {
        assert!(remaining.insert(member.id, member).is_none());
    }
    let mut checked = 0;
    let mut physical_av = 0;
    let mut overlap = 0;
    for file in [
        "Fallout4.esm",
        "DLCCoast.esm",
        "DLCNukaWorld.esm",
        "SimSettlements.esm",
    ] {
        let bytes = fs::read(dir.join(file)).unwrap();
        let base = file == "Fallout4.esm";
        let info = walk_plugin(
            &bytes,
            Limits::load_lab_default(),
            SubrecordPolicy::Deferred,
            |event| {
                let WalkEvent::Record(record) = event else {
                    return Ok(());
                };
                let id = record.header.form_id;
                let owner = match (file, id) {
                    ("Fallout4.esm", 0x876) => Some("HC_Rules"),
                    ("SimSettlements.esm", 0x01006349) => Some("kgSIM_AVTester"),
                    _ => None,
                };
                let member = remaining.remove(&id);
                if member.is_none() && owner.is_none() {
                    return Ok(());
                }
                assert!(
                    base || owner.is_some(),
                    "unexpected target in {file} {id:08X}"
                );
                assert!(!record.header.is_compressed());
                let mut name = None;
                let mut raw = Vec::new();
                for field in SubrecordIter::new(
                    record.payload_span.slice(0, &bytes)?,
                    record.payload_span.offset,
                ) {
                    let field = field?;
                    let data = field.data_span.slice(0, &bytes)?;
                    match &field.tag.0 {
                        b"EDID" => name = data.strip_suffix(&[0]),
                        b"LNAM" if owner.is_some() => {
                            raw.push(u32::from_le_bytes(data.try_into().unwrap()))
                        }
                        _ => {}
                    }
                }
                if let Some(row) = member {
                    assert_eq!(record.header.record_type.0, row.kind.as_bytes());
                    let disk = std::str::from_utf8(name.unwrap()).unwrap();
                    if id == 0x0012a935 {
                        assert_eq!((disk, row.name), ("overheating", "Overheating"));
                    } else {
                        assert_eq!(disk, row.name, "{id:08X}");
                    }
                    physical_av += usize::from(row.kind == "AVIF");
                    overlap += usize::from(row.builtin);
                }
                if let Some(owner) = owner {
                    assert_eq!(name, Some(owner.as_bytes()));
                    assert_eq!(record.header.record_type.0, *b"FLST");
                    assert_eq!(record.header.internal_version, 131);
                    assert_eq!(raw.len(), lists[owner].len());
                    for (value, row) in raw.iter().zip(&lists[owner]) {
                        let prefix = if base { 0x01000000 } else { 0 };
                        assert_eq!(*value, row.id | prefix, "{row:?}");
                        checked += 1;
                    }
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(info.tes4.masters.len(), usize::from(!base));
        if !base {
            assert_eq!(
                info.tes4.masters[0].data_span.slice(0, &bytes).unwrap(),
                b"Fallout4.esm\0"
            );
        }
    }
    assert_eq!(
        (checked, physical_av, overlap, remaining.len()),
        (532, 359, 40, 164)
    );
    assert!(remaining.values().all(|m| m.builtin && m.kind == "AVIF"));
    assert!(remaining.contains_key(&0x310) && !remaining.contains_key(&0x2d5));
    println!("{checked} ordered slots, {physical_av} physical AVIF, {overlap} pre-existing, {} built-in only", remaining.len());
}
