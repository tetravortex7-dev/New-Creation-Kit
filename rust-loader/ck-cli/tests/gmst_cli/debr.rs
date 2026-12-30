use super::*;

fn expected_debr_raw(file: &Path, header: u64, body_len: usize) -> Vec<(String, String)> {
    use std::fmt::Write;
    use std::io::{Read, Seek, SeekFrom};
    let mut input = fs::File::open(file).unwrap();
    input.seek(SeekFrom::Start(header)).unwrap();
    let mut head = [0u8; 24];
    input.read_exact(&mut head).unwrap();
    assert_eq!(&head[..4], b"DEBR");
    assert_eq!(
        u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize,
        body_len
    );
    let mut body = vec![0u8; body_len];
    input.read_exact(&mut body).unwrap();
    let mut offset = 0;
    let mut index = 0;
    let mut expected = Vec::new();
    while offset < body.len() {
        let tag = std::str::from_utf8(&body[offset..offset + 4]).unwrap();
        let len = u16::from_le_bytes(body[offset + 4..offset + 6].try_into().unwrap()) as usize;
        let start = offset + 6;
        let end = start + len;
        if index == 0 {
            assert_eq!(tag, "EDID");
        } else {
            assert_eq!(tag, if index % 2 == 1 { "DATA" } else { "MODT" });
            let mut raw = String::new();
            for byte in &body[start..end] {
                write!(raw, "{byte:02X}").unwrap();
            }
            expected.push((format!("{tag} index={index}"), raw));
        }
        offset = end;
        index += 1;
    }
    assert_eq!(offset, body_len);
    assert_eq!(expected.len() % 2, 0);
    expected
}

fn assert_ordered_debr_raw(output: &str, i: usize, expected: &[(String, String)]) {
    let prefix = format!("line={i} cmd=typed_field ");
    let actual: Vec<_> = output
        .lines()
        .filter(|s| s.starts_with(&prefix) && (s.contains("tag=DATA ") || s.contains("tag=MODT ")))
        .map(|s| {
            let tag = s
                .split_once("tag=")
                .unwrap()
                .1
                .split_once(" space=")
                .unwrap()
                .0;
            let raw = s.split_once("raw_hex=").unwrap().1;
            (tag.to_owned(), raw.to_owned())
        })
        .collect();
    assert_eq!(actual, expected);
}

#[test]
#[ignore = "requires CK_CLI_DATA with an independent single-link Fallout4.esm copy"]
fn installed_debr_read_only() {
    let dir = ScratchDir::new("debr-installed");
    let file = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let script = format!(
        "open \"{}\"\ninspect-typed Fallout4.esm:C1C14\ninspect-typed-version Fallout4.esm:C1C14 0\ncompare-typed-versions Fallout4.esm:C1C14 0 0\ninspect-typed Fallout4.esm:3E252\ninspect-typed-version Fallout4.esm:3E252 0\ncompare-typed-versions Fallout4.esm:3E252 0 0\nstatus",
        file.display()
    );
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    assert!(line(&out, "line=3 cmd=inspect-typed-version ").contains(&format!(
        "raw_id=000C1C14 record_type=DEBR internal_version=131 flags=00000000 compressed=false record_seq=1514238 header_offset={} payload_len=861 read_only=true",
        0x1352B20F
    )));
    let expected_a = expected_debr_raw(&file, 0x1352B20F, 861);
    for i in [2, 3] {
        assert_ordered_debr_raw(&out, i, &expected_a);
        assert!(line(&out, &format!("line={i} cmd=typed_debr "))
            .ends_with("edid_present=true pair_count=7"));
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=EDID ")).contains("len=15 "));
        let data_lens: Vec<usize> = out
            .lines()
            .filter(|s| s.starts_with(&format!("line={i} cmd=typed_field tag=DATA ")))
            .map(|s| s.split_once("raw_hex=").unwrap().1.len() / 2)
            .collect();
        let modt_lens: Vec<usize> = out
            .lines()
            .filter(|s| s.starts_with(&format!("line={i} cmd=typed_field tag=MODT ")))
            .map(|s| s.split_once("raw_hex=").unwrap().1.len() / 2)
            .collect();
        assert_eq!(data_lens, vec![40; 7]);
        assert_eq!(modt_lens, vec![68; 7]);
    }
    assert!(line(&out, "line=4 cmd=typed_version_diff ").contains(
        "kind=debr_v131 any_known_field_different=false edid=same pairs=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    ));

    assert!(line(&out, "line=6 cmd=inspect-typed-version ").contains(&format!(
        "raw_id=0003E252 record_type=DEBR internal_version=131 flags=00000000 compressed=false record_seq=1514241 header_offset={} payload_len=526 read_only=true",
        0x1352BD5D
    )));
    let expected_b = expected_debr_raw(&file, 0x1352BD5D, 526);
    for i in [5, 6] {
        assert_ordered_debr_raw(&out, i, &expected_b);
        assert!(line(&out, &format!("line={i} cmd=typed_debr "))
            .ends_with("edid_present=true pair_count=4"));
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=EDID ")).contains("len=20 "));
        let data_lens: Vec<usize> = out
            .lines()
            .filter(|s| s.starts_with(&format!("line={i} cmd=typed_field tag=DATA ")))
            .map(|s| s.split_once("raw_hex=").unwrap().1.len() / 2)
            .collect();
        let modt_lens: Vec<usize> = out
            .lines()
            .filter(|s| s.starts_with(&format!("line={i} cmd=typed_field tag=MODT ")))
            .map(|s| s.split_once("raw_hex=").unwrap().1.len() / 2)
            .collect();
        assert_eq!(data_lens, vec![33; 4]);
        assert_eq!(modt_lens, vec![80; 4]);
    }
    assert!(line(&out, "line=7 cmd=typed_version_diff ").contains(
        "kind=debr_v131 any_known_field_different=false edid=same pairs=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    ));
    assert!(line(&out, "line=8 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}
