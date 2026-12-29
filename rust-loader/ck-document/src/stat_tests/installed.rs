use super::*;
use ck_format::RECORD_HEADER_SIZE;
use std::collections::HashSet;
use std::path::Path;

const PLUGINS: [&str; 8] = [
    "Fallout4.esm",
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
    "SimSettlements.esm",
];
const EXPECTED: [usize; 8] = [18260, 364, 105, 1367, 280, 480, 1615, 14316];
const DNAM: &str = "0000b442000000000000803f0000803f";

#[derive(Default)]
struct Scan {
    offsets: [HashSet<u64>; 8],
    counts: [usize; 8],
    legacy: usize,
    legacy_23: bool,
    legacy_125: bool,
    shapes: [usize; 4],
    oracles: HashSet<(usize, u32)>,
}

fn check_oracle(slot: usize, p: &TypedVersionProvenance, f: &StatV131Fields, scan: &mut Scan) {
    let key = (slot, p.raw_form_id);
    let (body, edid, obnd_off, obnd, modl, dnam_off, dnam) = match key {
        (0, 0x0024A419) => (
            152,
            Some(21),
            33,
            "1cfd25fda0fee600c7026601",
            Some((51, 43)),
            136,
            Some(DNAM),
        ),
        (0, 0x0018B996) => (
            6837,
            Some(33),
            45,
            "71fe45feefff8f01bb01ff01",
            Some((73, 56)),
            545,
            Some(DNAM),
        ),
        (1, 0x01009273) => (
            131,
            None,
            6,
            "8bffe4ff8bff75001c007500",
            Some((24, 59)),
            115,
            None,
        ),
        (3, 0x0100DAB2) => (
            40,
            None,
            6,
            "000000000000000000000000",
            None,
            24,
            Some(DNAM),
        ),
        (7, 0x01000809) => (
            244,
            Some(37),
            49,
            "c0ff0000c0ff400000004000",
            Some((67, 69)),
            228,
            Some(DNAM),
        ),
        (7, 0x01009C33) => (
            148,
            Some(59),
            71,
            "edfff5fff5ff0a000b000b00",
            None,
            132,
            Some("00000000000000000000000000000000"),
        ),
        _ => return,
    };
    assert!(scan.oracles.insert(key));
    let start = p.header_offset + RECORD_HEADER_SIZE;
    let position = |frame: TypedFieldFraming| {
        let TypedFieldOffset::SourceFile(off) = frame.offset else {
            panic!("{p:?}")
        };
        (off - start, frame.data_len)
    };
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(p.payload_len, body);
    assert_eq!(
        f.edid().map(|e| position(e.framing)),
        edid.map(|len| (6, len))
    );
    assert_eq!(position(f.obnd().framing), (obnd_off, 12));
    assert_eq!(hex(f.obnd().raw_bytes()), obnd);
    assert_eq!(f.modl().map(|m| position(m.framing)), modl);
    assert_eq!(position(f.dnam().framing), (dnam_off, 16));
    if let Some(dnam) = dnam {
        assert_eq!(hex(f.dnam().raw_bytes()), dnam);
    }
}

fn check_fields(f: &StatV131Fields, p: &TypedVersionProvenance, scan: &mut Scan) {
    let mut previous = None;
    for frame in [
        f.edid().map(|e| e.framing),
        Some(f.obnd().framing),
        f.modl().map(|m| m.framing),
        Some(f.dnam().framing),
    ]
    .into_iter()
    .flatten()
    {
        assert!(!frame.extended_size);
        assert!(previous.is_none_or(|i| i < frame.subrecord_index));
        previous = Some(frame.subrecord_index);
        let TypedFieldOffset::SourceFile(off) = frame.offset else {
            panic!("{p:?}")
        };
        let start = p.header_offset + RECORD_HEADER_SIZE;
        assert!(off >= start + 6 && off + frame.data_len <= start + p.payload_len);
    }
    assert_eq!(f.obnd().framing.data_len, 12);
    assert_eq!(f.dnam().framing.data_len, 16);
    if let Some(e) = f.edid() {
        assert_eq!(e.framing.subrecord_index, 0);
        assert!((6..=72).contains(&e.raw_bytes().len()));
        assert!(e.nul_terminated() && !e.has_interior_nul());
    }
    if let Some(m) = f.modl() {
        assert!((12..=108).contains(&m.raw_bytes().len()));
        assert!(matches!(m.raw_bytes().split_last(),Some((&0,b)) if !b.contains(&0)));
    }
    let mask = usize::from(f.edid().is_none()) * 2 + usize::from(f.modl().is_none());
    scan.shapes[mask] += 1;
}

fn session(root: &Path, slots: &[usize], scan: &mut Scan) {
    let inputs = slots
        .iter()
        .map(|&i| PluginInput::from_file(root.join(PLUGINS[i]), false).unwrap())
        .collect();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    let rev = doc.revision();
    let query = CatalogQuery {
        record_type: Some(FourCc(*b"STAT")),
        ..Default::default()
    };
    let mut cursor = None;
    let mut base_offsets = HashSet::new();
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            for index in 0..row.version_count {
                let side = doc
                    .inspect_typed_version(&rev, &sel, VersionSelector::Index(index))
                    .unwrap()
                    .version;
                let p = &side.provenance;
                let slot = PLUGINS
                    .iter()
                    .position(|name| name.eq_ignore_ascii_case(p.plugin_name.as_str()))
                    .unwrap();
                assert!(slots.contains(&slot));
                assert_eq!(p.record_type.0, *b"STAT");
                assert_eq!(row.local_id, p.raw_form_id & 0x00ff_ffff);
                if slot == 0 && slots.len() > 1 {
                    assert!(base_offsets.insert(p.header_offset));
                    continue;
                }
                assert!(
                    scan.offsets[slot].insert(p.header_offset),
                    "duplicate {p:?}"
                );
                if p.internal_version != 131 {
                    assert_eq!(slot, 0);
                    assert!(matches!(
                        side.payload,
                        TypedVersionPayload::Unavailable(TypedVersionUnavailable::UnsupportedInternalVersion {
                            internal_version, supported_versions: &[131], ..
                        }) if internal_version == p.internal_version
                    ));
                    scan.legacy += 1;
                    scan.legacy_23 |= p.raw_form_id == 0x23 && p.internal_version == 109;
                    scan.legacy_125 |= p.internal_version == 125;
                    if p.is_winner {
                        assert!(matches!(
                            doc.inspect_typed_form(&rev, row.handle).unwrap().payload,
                            TypedInspectionPayload::Unavailable(TypedInspectionUnavailable::UnsupportedInternalVersion {
                                internal_version, ..
                            }) if internal_version == p.internal_version
                        ));
                    }
                    continue;
                }
                let TypedVersionPayload::StatV131 {
                    decoded_body_bytes,
                    total_subrecords,
                    fields,
                    opaque_fields,
                    total_opaque_fields,
                    opaque_fields_truncated,
                } = side.payload
                else {
                    panic!("{p:?}")
                };
                assert!(!p.is_compressed);
                assert_eq!(decoded_body_bytes, p.payload_len);
                assert!((40..=6837).contains(&decoded_body_bytes));
                assert!((2..=10).contains(&total_subrecords));
                assert!(!opaque_fields_truncated);
                assert_eq!(opaque_fields.len(), total_opaque_fields);
                assert_eq!(
                    total_subrecords,
                    total_opaque_fields
                        + 2
                        + usize::from(fields.edid().is_some())
                        + usize::from(fields.modl().is_some())
                );
                check_fields(&fields, p, scan);
                check_oracle(slot, p, &fields, scan);
                scan.counts[slot] += 1;
                if p.is_winner {
                    let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
                    assert!(winner.read_only && winner.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
                    assert_eq!(winner.winner_header_offset, Some(p.header_offset));
                    let TypedInspectionPayload::StatV131 { fields: w, .. } = winner.payload else {
                        panic!("{p:?}")
                    };
                    assert_eq!(w, fields);
                }
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    if slots.len() > 1 {
        assert_eq!(base_offsets, scan.offsets[0]);
    }
    assert!(!doc.is_dirty());
    doc.check_revision(&rev).unwrap();
}

#[test]
#[ignore = "requires CK_CLI_DATA with eight single-link ESM copies"]
fn installed_stat_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let mut scan = Scan::default();
    for slots in [&[0][..], &[0, 1, 2, 3, 4, 5, 6], &[0, 7]] {
        session(&root, slots, &mut scan);
    }
    assert_eq!(scan.counts, EXPECTED);
    assert_eq!(scan.counts.iter().sum::<usize>(), 36787);
    assert_eq!(scan.legacy, 1108);
    assert!(scan.legacy_23 && scan.legacy_125);
    assert_eq!(scan.shapes, [36780, 5, 1, 1]);
    assert_eq!(scan.shapes[2] + scan.shapes[3], 2);
    assert_eq!(scan.shapes[1] + scan.shapes[3], 6);
    assert_eq!(scan.oracles.len(), 6);
    assert_eq!(scan.offsets.iter().map(HashSet::len).sum::<usize>(), 37895);
}
