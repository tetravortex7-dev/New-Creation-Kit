use super::*;

#[derive(Debug, Clone)]
struct RawSub {
    tag: [u8; 4],
    index: usize,
    offset: u64,
    data: Vec<u8>,
    extended: bool,
    selected: bool,
}

#[derive(Debug, Clone)]
struct RawSndrRecord {
    version: u16,
    form_id: u32,
    seq: u64,
    header_offset: u64,
    payload_len: usize,
    selected: Vec<RawSub>,
    opaque: Vec<RawSub>,
    total_subrecords: usize,
}

fn is_selected_tag(tag: &[u8; 4]) -> bool {
    matches!(tag, b"EDID" | b"CNAM" | b"GNAM" | b"ONAM" | b"LNAM")
}

fn display_raw_tag(tag: [u8; 4]) -> String {
    tag.into_iter()
        .map(|b| {
            if (0x20..=0x7E).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect()
}

#[test]
fn sndr_oracle_preserves_non_utf8_opaque_tag() {
    let tag = [0xFF, b'T', b'A', b'G'];
    let body = [
        sub(b"EDID", b"Synth\0"),
        sub(b"CNAM", &[1, 2, 3, 4]),
        sub(&tag, &[5, 6]),
    ]
    .concat();
    let (selected, opaque, count) = parse_raw_sndr_body(131, &body, 0).unwrap();
    assert_eq!((selected.len(), opaque.len(), count), (2, 1, 3));
    assert_eq!(opaque[0].tag, tag);
    assert_eq!(opaque[0].data, [5, 6]);
    assert_eq!(display_raw_tag(opaque[0].tag), ".TAG");
}

fn parse_raw_sndr_body(
    version: u16,
    body: &[u8],
    header_offset: u64,
) -> Option<(Vec<RawSub>, Vec<RawSub>, usize)> {
    let mut pos = 0usize;
    let mut index = 0usize;
    let mut selected: Vec<RawSub> = Vec::new();
    let mut opaque: Vec<RawSub> = Vec::new();
    while pos < body.len() {
        if pos + 6 > body.len() {
            return None;
        }
        let raw_tag: [u8; 4] = body[pos..pos + 4].try_into().ok()?;
        let len = u16::from_le_bytes(body[pos + 4..pos + 6].try_into().ok()?) as usize;
        let (tag, data_offset, data, extended) = if &raw_tag == b"XXXX" {
            if len != 4 || pos + 16 > body.len() {
                return None;
            }
            let ext_len = u32::from_le_bytes(body[pos + 6..pos + 10].try_into().ok()?) as usize;
            let next_tag: [u8; 4] = body[pos + 10..pos + 14].try_into().ok()?;
            if &next_tag == b"XXXX" {
                return None;
            }
            let data_start = pos + 16;
            if data_start + ext_len > body.len() {
                return None;
            }
            let data = body[data_start..data_start + ext_len].to_vec();
            pos = data_start + ext_len;
            (next_tag, header_offset + 24 + data_start as u64, data, true)
        } else {
            let data_start = pos + 6;
            if data_start + len > body.len() {
                return None;
            }
            let data = body[data_start..data_start + len].to_vec();
            pos = data_start + len;
            (raw_tag, header_offset + 24 + data_start as u64, data, false)
        };
        let sel = is_selected_tag(&tag);
        if sel {
            if extended || selected.iter().any(|s| s.tag == tag) {
                return None;
            }
            if &tag == b"EDID" {
                if !matches!(data.split_last(), Some((&0, text)) if !text.contains(&0)) {
                    return None;
                }
            } else if data.len() != 4 {
                return None;
            }
            selected.push(RawSub {
                tag,
                index,
                offset: data_offset,
                data,
                extended,
                selected: true,
            });
        } else {
            opaque.push(RawSub {
                tag,
                index,
                offset: data_offset,
                data,
                extended,
                selected: false,
            });
        }
        index += 1;
    }
    if (!selected.iter().any(|s| s.tag == *b"EDID")
        && !(version == 130 && selected.len() == 1 && selected[0].tag == *b"CNAM"))
        || !selected.iter().any(|s| s.tag == *b"CNAM")
    {
        return None;
    }
    Some((selected, opaque, index))
}

fn scan_sndr_records(raw: &[u8], legacy: bool) -> (usize, Vec<RawSndrRecord>, usize) {
    let mut total = 0usize;
    let mut outliers = 0usize;
    let mut out = Vec::new();
    let mut ends = vec![raw.len()];
    let mut h = 0usize;
    let mut seq = 0u64;
    while let Some(&end) = ends.last() {
        if h == end {
            ends.pop();
            continue;
        }
        assert!(h + 24 <= end);
        let size = u32::from_le_bytes(raw[h + 4..h + 8].try_into().unwrap()) as usize;
        match &raw[h..h + 4] {
            b"GRUP" => {
                assert!(size >= 24 && h + size <= end);
                ends.push(h + size);
                h += 24;
            }
            tag => {
                assert!(h + 24 + size <= end);
                if tag == b"SNDR"
                    && (u16::from_le_bytes(raw[h + 20..h + 22].try_into().unwrap()) != 131)
                        == legacy
                {
                    total += 1;
                    let flags = u32::from_le_bytes(raw[h + 8..h + 12].try_into().unwrap());
                    let form_id = u32::from_le_bytes(raw[h + 12..h + 16].try_into().unwrap());
                    let version = u16::from_le_bytes(raw[h + 20..h + 22].try_into().unwrap());
                    assert_eq!(flags, 0);
                    assert_eq!(version != 131, legacy);
                    if let Some((selected, opaque, total_subrecords)) =
                        parse_raw_sndr_body(version, &raw[h + 24..h + 24 + size], h as u64)
                    {
                        out.push(RawSndrRecord {
                            version,
                            form_id,
                            seq,
                            header_offset: h as u64,
                            payload_len: size,
                            selected,
                            opaque,
                            total_subrecords,
                        });
                    } else {
                        outliers += 1;
                    }
                }
                seq += 1;
                h += 24 + size;
            }
        }
    }
    (total, out, outliers)
}

fn verify_cli_record(
    profile: &str,
    dir: &ScratchDir,
    files: &[&Path],
    namespace: &str,
    rec: &RawSndrRecord,
) {
    let open_args = files
        .iter()
        .map(|p| format!("\"{}\"", p.display()))
        .collect::<Vec<_>>()
        .join(" ");
    let local = rec.form_id & 0x00ff_ffff;
    let script = format!(
        "open {open_args}\ninspect-typed {namespace}:{local:06X}\ninspect-typed-version {namespace}:{local:06X} 0\ncompare-typed-versions {namespace}:{local:06X} 0 0\nstatus"
    );
    let out = run(dir, profile, &script, &[]);
    let provenance = format!(
        "internal_version={} flags=00000000 compressed=false record_seq={} header_offset={} payload_len={}",
        rec.version,rec.seq, rec.header_offset, rec.payload_len
    );
    assert!(line(&out, "line=2 cmd=inspect-typed ")
        .contains(&format!("raw_id={:08X} {provenance}", rec.form_id)));
    for prefix in [
        "line=3 cmd=inspect-typed-version ",
        "line=4 cmd=typed_version_side side=left ",
        "line=4 cmd=typed_version_side side=right ",
    ] {
        assert!(line(&out, prefix).contains(&format!(
            "raw_id={:08X} record_type=SNDR {provenance}",
            rec.form_id
        )));
    }
    let has = |tag: &[u8; 4]| rec.selected.iter().any(|s| &s.tag == tag);
    let expected_meta_tail = format!(
        "decoded_bytes={} total_subrecords={} opaque_fields={} opaque_truncated={}",
        rec.payload_len,
        rec.total_subrecords,
        rec.opaque.len(),
        rec.opaque.len() > 256
    );
    let expected_sndr_tail = format!(
        "edid_present={} cnam_present=true gnam_present={} onam_present={} lnam_present={}",
        has(b"EDID"),
        has(b"GNAM"),
        has(b"ONAM"),
        has(b"LNAM")
    );
    let mut expected_fields = Vec::new();
    let mut expected_opaques = Vec::new();
    for (n, side) in [(2, ""), (3, ""), (4, "side=left "), (4, "side=right ")] {
        assert_eq!(
            line(&out, &format!("line={n} cmd=typed_meta {side}")),
            format!("line={n} cmd=typed_meta {side}{expected_meta_tail}")
        );
        assert_eq!(
            line(&out, &format!("line={n} cmd=typed_sndr {side}")),
            format!("line={n} cmd=typed_sndr {side}{expected_sndr_tail}")
        );
        for s in &rec.selected {
            assert!(s.selected);
            let raw = s
                .data
                .iter()
                .map(|v| format!("{v:02X}"))
                .collect::<String>();
            expected_fields.push(format!(
                "line={n} cmd=typed_field {side}tag={} index={} space=file offset={} len={} extended=false raw_hex={raw}",
                display_raw_tag(s.tag),
                s.index,
                s.offset,
                s.data.len()
            ));
        }
        for s in rec.opaque.iter().take(256) {
            expected_opaques.push(format!(
                "line={n} cmd=typed_opaque {side}tag={} index={} space=file offset={} len={} extended={}",
                display_raw_tag(s.tag),
                s.index,
                s.offset,
                s.data.len(),
                s.extended
            ));
        }
    }
    let actual_fields: Vec<&str> = out
        .lines()
        .filter(|s| s.contains(" cmd=typed_field "))
        .collect();
    let actual_opaques: Vec<&str> = out
        .lines()
        .filter(|s| s.contains(" cmd=typed_opaque "))
        .collect();
    assert_eq!(actual_fields, expected_fields);
    assert_eq!(actual_opaques, expected_opaques);
    let diff_state = |tag: &[u8; 4]| if has(tag) { "same" } else { "both_absent" };
    assert_eq!(
        line(&out, "line=4 cmd=typed_version_diff "),
        format!(
            "line=4 cmd=typed_version_diff kind={} any_known_field_different=false edid={} cnam=same gnam={} onam={} lnam={} left_opaque_fields={} right_opaque_fields={} opaque_fields_compared=false",
            if rec.version==131 {"sndr_v131"} else {"sndr_legacy"},diff_state(b"EDID"),diff_state(b"GNAM"),
            diff_state(b"ONAM"),
            diff_state(b"LNAM"),
            rec.opaque.len(),
            rec.opaque.len()
        )
    );
    assert!(line(&out, "line=5 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}

#[test]
fn sndr_scan_filters_legacy_physical_versions() {
    let body = [sub(b"EDID", b"Synth\0"), sub(b"CNAM", &[1, 2, 3, 4])].concat();
    let current = record(b"SNDR", 0x810, 0, &body);
    let mut legacy = record(b"SNDR", 0x811, 0, &body);
    legacy[20..22].copy_from_slice(&130u16.to_le_bytes());
    let raw = group(b"SNDR", &[legacy, current]);
    let (count, records, outliers) = scan_sndr_records(&raw, false);
    assert_eq!((count, records.len(), outliers), (1, 1, 0));
    assert_eq!(records[0].form_id, 0x810);
    assert_eq!(records[0].seq, 1);
}

#[test]
fn sndr_script_read_only() {
    let dir = ScratchDir::new("sndr");
    let file = dir.path().join("Fallout4.esm");
    let tes = record(
        b"TES4",
        0,
        1,
        &sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                1u32.to_le_bytes(),
                0x900u32.to_le_bytes(),
            ]
            .concat(),
        ),
    );
    let cases: [Vec<(&[u8; 4], &[u8])>; 3] = [
        vec![
            (b"EDID", b"SynthBare\0"),
            (b"CNAM", &[0x53, 0x54, 0x44, 0x53]),
            (b"ANAM", b"dummy.wav\0"),
        ],
        vec![
            (b"EDID", b"SynthFull\0"),
            (b"CNAM", &[0x53, 0x54, 0x44, 0x53]),
            (b"GNAM", &[1, 2, 3, 0]),
            (b"ANAM", b"a.wav\0"),
            (b"ONAM", &[4, 5, 6, 0]),
            (b"CTDA", &[0xaa; 32]),
            (b"LNAM", &[7, 8, 9, 0]),
            (b"BNAM", &[0; 6]),
            (b"DNAM", &[1; 8]),
        ],
        vec![
            (b"BNAM", &[0; 10]),
            (&[0xFF, b'T', b'A', b'G'], &[5, 6]),
            (b"ONAM", &[4, 5, 6, 0]),
            (b"CNAM", &[0x43, 0x4f, 0x4d, 0x50]),
            (b"EDID", b"SynthOrder\0"),
        ],
    ];
    for sections in cases {
        let mut body = Vec::new();
        for (tag, data) in &sections {
            body.extend(sub(tag, data));
        }
        let sndr = record(b"SNDR", 0x810, 0, &body);
        let bytes = [tes.clone(), group(b"SNDR", &[sndr])].concat();
        fs::write(&file, &bytes).unwrap();
        let (total, scanned, outliers) = scan_sndr_records(&bytes, false);
        assert_eq!((total, scanned.len(), outliers), (1, 1, 0));
        verify_cli_record("strict", &dir, &[&file], "Fallout4.esm", &scanned[0]);
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
}

#[test]
#[ignore = "requires CK_CLI_DATA with verified single-link ESM copies"]
fn installed_sndr_read_only() {
    let dir = ScratchDir::new("sndr-installed");
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base_path = data.join("Fallout4.esm");
    let base_raw = fs::read(&base_path).unwrap();
    let (base_total, base_records, base_outliers) = scan_sndr_records(&base_raw, false);
    assert_eq!(base_total, 2311);
    assert_eq!(
        base_outliers, 0,
        "unsupported SNDR v131 outliers in Fallout4.esm: {base_outliers}"
    );

    let full_sample = base_records
        .iter()
        .find(|r| r.selected.len() == 5 && !r.opaque.is_empty() && (r.form_id >> 24) == 0)
        .unwrap();
    let partial_sample = base_records
        .iter()
        .find(|r| r.selected.len() < 5 && (r.form_id >> 24) == 0)
        .unwrap();
    verify_cli_record(
        "full-ck-1.11.246",
        &dir,
        &[&base_path],
        "Fallout4.esm",
        full_sample,
    );
    verify_cli_record(
        "full-ck-1.11.246",
        &dir,
        &[&base_path],
        "Fallout4.esm",
        partial_sample,
    );

    let (legacy_total, legacy_records, legacy_outliers) = scan_sndr_records(&base_raw, true);
    assert_eq!(
        (legacy_total, legacy_records.len(), legacy_outliers),
        (3164, 3164, 0)
    );
    for (version, tags) in [
        (35, &[b"EDID", b"CNAM", b"GNAM", b"ONAM", b"LNAM"][..]),
        (40, &[b"EDID", b"CNAM", b"ONAM", b"LNAM"][..]),
        (60, &[b"EDID", b"CNAM"][..]),
        (83, &[b"EDID", b"CNAM", b"GNAM"][..]),
        (130, &[b"CNAM"][..]),
    ] {
        let rec = legacy_records
            .iter()
            .find(|r| {
                r.version == version && r.selected.iter().map(|s| &s.tag).eq(tags.iter().copied())
            })
            .unwrap();
        verify_cli_record("full-ck-1.11.246", &dir, &[&base_path], "Fallout4.esm", rec);
    }
    let robot_path = data.join("DLCRobot.esm");
    let robot_raw = fs::read(&robot_path).unwrap();
    let (robot_total, robot_records, robot_outliers) = scan_sndr_records(&robot_raw, false);
    assert_eq!(robot_total, 476);
    assert_eq!(
        robot_outliers, 0,
        "unsupported SNDR v131 outliers in DLCRobot.esm: {robot_outliers}"
    );
    let robot_own = robot_records
        .iter()
        .find(|r| (r.form_id >> 24) == 1)
        .unwrap();
    verify_cli_record(
        "full-ck-1.11.246",
        &dir,
        &[&base_path, &robot_path],
        "DLCRobot.esm",
        robot_own,
    );

    let sim_path = data.join("SimSettlements.esm");
    let sim_raw = fs::read(&sim_path).unwrap();
    let (sim_total, sim_records, sim_outliers) = scan_sndr_records(&sim_raw, false);
    assert_eq!(sim_total, 177);
    assert_eq!(
        sim_outliers, 0,
        "unsupported SNDR v131 outliers in SimSettlements.esm: {sim_outliers}"
    );
    let sim_own = sim_records.iter().find(|r| (r.form_id >> 24) == 1).unwrap();
    verify_cli_record(
        "full-ck-1.11.246",
        &dir,
        &[&base_path, &sim_path],
        "SimSettlements.esm",
        sim_own,
    );
}
