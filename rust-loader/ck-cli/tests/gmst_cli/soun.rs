use super::*;
use std::io::{Read, Seek, SeekFrom};
#[path = "../../../ck-document/src/test_sha256.rs"]
mod test_sha256;
use test_sha256::sha256_hex;
#[path = "../../../ck-document/src/soun_tests/evidence.rs"]
mod evidence;
use evidence::{installed_fields, HEADER, LEGACY_ANCHORS};

fn verify(
    profile: &str,
    dir: &ScratchDir,
    file: &Path,
    header: u64,
    seq: Option<u64>,
    fields: &[(&str, u64, &[u8])],
    id: u32,
    version: u16,
) {
    let script=format!("open \"{}\"\ninspect-typed Fallout4.esm:{id:06X}\ninspect-typed-version Fallout4.esm:{id:06X} 0\ncompare-typed-versions Fallout4.esm:{id:06X} 0 0\nstatus",file.display());
    let out = run(dir, profile, &script, &[]);
    let len: usize = fields.iter().map(|(_, _, b)| 6 + b.len()).sum();
    let winner = line(&out, "line=2 cmd=inspect-typed ");
    let actual_seq = winner
        .split_ascii_whitespace()
        .find_map(|i| i.strip_prefix("record_seq="))
        .unwrap()
        .parse::<u64>()
        .unwrap();
    if let Some(expected) = seq {
        assert_eq!(actual_seq, expected);
    }
    let seq = actual_seq;
    let provenance=format!("internal_version={version} flags=00000000 compressed=false record_seq={seq} header_offset={header} payload_len={len}");
    assert!(
        line(&out, "line=2 cmd=inspect-typed ").contains(&format!("raw_id={id:08X} {provenance}"))
    );
    for prefix in [
        "line=3 cmd=inspect-typed-version ",
        "line=4 cmd=typed_version_side side=left ",
        "line=4 cmd=typed_version_side side=right ",
    ] {
        assert!(
            line(&out, prefix).contains(&format!("raw_id={id:08X} record_type=SOUN {provenance}"))
        );
    }
    let mut expected = vec![];
    for (n, side) in [(2, ""), (3, ""), (4, "side=left "), (4, "side=right ")] {
        assert_eq!(
            line(&out, &format!("line={n} cmd=typed_soun {side}")),
            format!("line={n} cmd=typed_soun {side}edid_present=true")
        );
        for (i, (tag, offset, b)) in fields.iter().enumerate() {
            let raw = b.iter().map(|v| format!("{v:02X}")).collect::<String>();
            expected.push(format!("line={n} cmd=typed_field {side}tag={tag} index={i} space=file offset={offset} len={} extended=false raw_hex={raw}",b.len()));
        }
    }
    let actual = out
        .lines()
        .filter(|s| s.contains(" cmd=typed_field "))
        .collect::<Vec<_>>();
    assert!(
        actual == expected,
        "SOUN raw field sequence or provenance mismatch"
    );
    let kind = if version == 131 {
        "soun_v131"
    } else {
        "soun_legacy"
    };
    let rept = if fields.iter().any(|(t, _, _)| *t == "REPT") {
        "same"
    } else {
        "both_absent"
    };
    assert_eq!(
        line(&out, "line=4 cmd=typed_version_diff "),
        format!("line=4 cmd=typed_version_diff kind={kind} any_known_field_different=false edid=same obnd=same sdsc=same rept={rept} left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false")
    );
    assert!(line(&out, "line=5 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}

#[test]
fn soun_script_read_only() {
    let dir = ScratchDir::new("soun");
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
                0x22bec1u32.to_le_bytes(),
            ]
            .concat(),
        ),
    );
    let header = tes.len() as u64 + 24;
    for (version, rept) in [
        (131u16, Some([3u8; 9].as_slice())),
        (112, Some([3u8; 8].as_slice())),
        (113, Some([3u8; 9].as_slice())),
        (57, None),
    ] {
        let mut body = Vec::new();
        let mut fields = vec![];
        let mut sections: Vec<(&str, &[u8])> =
            vec![("EDID", b"X\0"), ("OBND", &[1; 12]), ("SDSC", &[2; 4])];
        if let Some(r) = rept {
            sections.push(("REPT", r));
        }
        for (tag, b) in sections {
            fields.push((tag, header + 30 + body.len() as u64, b));
            body.extend(sub(tag.as_bytes().try_into().unwrap(), b));
        }
        let mut soun = record(b"SOUN", 0x22bec0, 0, &body);
        soun[20..22].copy_from_slice(&version.to_le_bytes());
        let bytes = [tes.clone(), group(b"SOUN", &[soun])].concat();
        fs::write(&file, &bytes).unwrap();
        verify(
            "strict",
            &dir,
            &file,
            header,
            Some(1),
            &fields,
            0x22bec0,
            version,
        );
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
}

#[test]
#[ignore = "requires CK_CLI_DATA with a verified single-link Fallout4.esm copy"]
fn installed_soun_read_only() {
    let dir = ScratchDir::new("soun-installed");
    let file = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let mut input = fs::File::open(&file).unwrap();
    input.seek(SeekFrom::Start(HEADER)).unwrap();
    let mut record = [0; 114];
    input.read_exact(&mut record).unwrap();
    verify(
        "full-ck-1.11.246",
        &dir,
        &file,
        HEADER,
        Some(10375),
        &installed_fields(&record),
        0x22bec0,
        131,
    );
    let mut script = format!("open \"{}\"", file.display());
    let mut anchored = Vec::new();
    for &(version, id, seq, header_off, len, hash, spans) in LEGACY_ANCHORS {
        input.seek(SeekFrom::Start(header_off)).unwrap();
        let mut raw = vec![0u8; 24 + len];
        input.read_exact(&mut raw).unwrap();
        assert_eq!(&raw[..4], b"SOUN");
        assert_eq!(&raw[4..8], &(len as u32).to_le_bytes());
        assert_eq!(&raw[8..12], &[0; 4]);
        assert_eq!(&raw[12..16], &id.to_le_bytes());
        assert_eq!(&raw[20..22], &version.to_le_bytes());
        assert_eq!(sha256_hex(&raw[24..]), hash);
        let parsed = evidence::framing(&raw[24..], header_off, version);
        let actual_spans: Vec<(usize, usize)> = parsed
            .iter()
            .map(|(_, o, b)| ((*o - header_off - 24) as usize, b.len()))
            .collect();
        assert_eq!(actual_spans, spans);
        let owned_fields: Vec<(String, u64, Vec<u8>)> = parsed
            .into_iter()
            .map(|(t, o, b)| (t.to_owned(), o, b.to_vec()))
            .collect();
        script.push_str(&format!(
            "\ninspect-typed Fallout4.esm:{id:06X}\ninspect-typed-version Fallout4.esm:{id:06X} 0\ncompare-typed-versions Fallout4.esm:{id:06X} 0 0"
        ));
        anchored.push((version, id, seq, header_off, len, owned_fields));
    }
    drop(input);
    script.push_str("\nstatus");
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    let mut expected_fields = Vec::new();
    for (idx, (version, id, seq, header_off, len, fields)) in anchored.iter().enumerate() {
        let base = 2 + idx * 3;
        let provenance = format!(
            "internal_version={version} flags=00000000 compressed=false record_seq={seq} header_offset={header_off} payload_len={len}"
        );
        assert!(line(&out, &format!("line={base} cmd=inspect-typed "))
            .contains(&format!("raw_id={id:08X} {provenance}")));
        for prefix in [
            format!("line={} cmd=inspect-typed-version ", base + 1),
            format!("line={} cmd=typed_version_side side=left ", base + 2),
            format!("line={} cmd=typed_version_side side=right ", base + 2),
        ] {
            assert!(line(&out, &prefix)
                .contains(&format!("raw_id={id:08X} record_type=SOUN {provenance}")));
        }
        for (n, side) in [
            (base, ""),
            (base + 1, ""),
            (base + 2, "side=left "),
            (base + 2, "side=right "),
        ] {
            assert_eq!(
                line(&out, &format!("line={n} cmd=typed_soun {side}")),
                format!("line={n} cmd=typed_soun {side}edid_present=true")
            );
            for (i, (tag, offset, b)) in fields.iter().enumerate() {
                let raw_hex = b.iter().map(|v| format!("{v:02X}")).collect::<String>();
                expected_fields.push(format!(
                    "line={n} cmd=typed_field {side}tag={tag} index={i} space=file offset={offset} len={} extended=false raw_hex={raw_hex}",
                    b.len()
                ));
            }
        }
        let rept = if fields.iter().any(|(t, _, _)| t == "REPT") {
            "same"
        } else {
            "both_absent"
        };
        assert_eq!(
            line(&out, &format!("line={} cmd=typed_version_diff ", base + 2)),
            format!(
                "line={} cmd=typed_version_diff kind=soun_legacy any_known_field_different=false edid=same obnd=same sdsc=same rept={rept} left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false",
                base + 2
            )
        );
    }
    let actual_fields: Vec<&str> = out
        .lines()
        .filter(|s| s.contains(" cmd=typed_field "))
        .collect();
    assert!(
        actual_fields == expected_fields,
        "SOUN legacy raw field sequence or provenance mismatch"
    );
    let status_line = 2 + anchored.len() * 3;
    assert!(line(&out, &format!("line={status_line} cmd=status "))
        .contains("edit_sequence=0 dirty=false changes=0"));
}
