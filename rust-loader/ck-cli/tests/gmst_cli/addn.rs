use super::*;
use std::io::{Read, Seek, SeekFrom};
#[path = "../../../ck-document/src/test_sha256.rs"]
mod test_sha256;
use test_sha256::sha256_hex;
#[path = "../../../ck-document/src/addn_tests/evidence.rs"]
mod evidence;
use evidence::{installed_fields, HEADER};

fn verify(
    profile: &str,
    dir: &ScratchDir,
    file: &Path,
    header: u64,
    seq: Option<u64>,
    fields: &[(&str, u64, &[u8])],
) {
    let script=format!("open \"{}\"\ninspect-typed Fallout4.esm:24A1C7\ninspect-typed-version Fallout4.esm:24A1C7 0\ncompare-typed-versions Fallout4.esm:24A1C7 0 0\nstatus",file.display());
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
    let provenance=format!("internal_version=131 flags=00000000 compressed=false record_seq={seq} header_offset={header} payload_len={len}");
    assert!(
        line(&out, "line=2 cmd=inspect-typed ").contains(&format!("raw_id=0024A1C7 {provenance}"))
    );
    for prefix in [
        "line=3 cmd=inspect-typed-version ",
        "line=4 cmd=typed_version_side side=left ",
        "line=4 cmd=typed_version_side side=right ",
    ] {
        assert!(
            line(&out, prefix).contains(&format!("raw_id=0024A1C7 record_type=ADDN {provenance}"))
        );
    }
    let mut expected = vec![];
    for (n, side) in [(2, ""), (3, ""), (4, "side=left "), (4, "side=right ")] {
        assert_eq!(
            line(&out, &format!("line={n} cmd=typed_addn {side}")),
            format!("line={n} cmd=typed_addn {side}edid_present=true")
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
        "ADDN raw field sequence or provenance mismatch"
    );
    assert_eq!(line(&out,"line=4 cmd=typed_version_diff "),"line=4 cmd=typed_version_diff kind=addn_v131 any_known_field_different=false edid=same obnd=same modl=same modt=same data=same snam=same lnam=same dnam=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false");
    assert!(line(&out, "line=5 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}

#[test]
fn addn_script_read_only() {
    let dir = ScratchDir::new("addn");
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
                0x24a1c8u32.to_le_bytes(),
            ]
            .concat(),
        ),
    );
    let header = tes.len() as u64 + 24;
    let mut body = Vec::new();
    let mut fields = vec![];
    for (tag, b) in [
        ("EDID", b"X\0".as_slice()),
        ("OBND", &[1; 12]),
        ("MODL", b"p\0"),
        ("MODT", &[2; 20]),
        ("DATA", &[3; 4]),
        ("SNAM", &[4; 4]),
        ("LNAM", &[5; 4]),
        ("DNAM", &[6; 4]),
    ] {
        fields.push((tag, header + 30 + body.len() as u64, b));
        body.extend(sub(tag.as_bytes().try_into().unwrap(), b));
    }
    let addn = record(b"ADDN", 0x24a1c7, 0, &body);
    let bytes = [tes, group(b"ADDN", &[addn])].concat();
    fs::write(&file, &bytes).unwrap();
    verify("strict", &dir, &file, header, Some(1), &fields);
    assert_eq!(fs::read(file).unwrap(), bytes);
}

#[test]
#[ignore = "requires CK_CLI_DATA with a verified single-link Fallout4.esm copy"]
fn installed_addn_read_only() {
    let dir = ScratchDir::new("addn-installed");
    let file = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let mut input = fs::File::open(&file).unwrap();
    input.seek(SeekFrom::Start(HEADER)).unwrap();
    let mut record = [0; 162];
    input.read_exact(&mut record).unwrap();
    drop(input);
    verify(
        "full-ck-1.11.246",
        &dir,
        &file,
        HEADER,
        Some(1_515_947),
        &installed_fields(&record),
    );
}
