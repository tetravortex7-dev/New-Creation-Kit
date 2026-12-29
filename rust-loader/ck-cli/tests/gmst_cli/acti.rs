use super::*;
#[test]
#[ignore = "requires CK_CLI_DATA with an independent single-link Fallout4.esm"]
fn installed_acti_read_only() {
    let dir = ScratchDir::new("acti-installed");
    let fo4 = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let header = [
        sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                3u32.to_le_bytes(),
                0x900u32.to_le_bytes(),
            ]
            .concat(),
        ),
        sub(b"MAST", b"Fallout4.esm\0"),
        sub(b"DATA", &[0; 8]),
    ]
    .concat();
    let b = [
        sub(
            b"OBND",
            &[0x58, 0, 0x5d, 1, 0xfe, 0xff, 0x89, 0, 0x8d, 1, 0x0b, 0],
        ),
        sub(b"PNAM", &[0xcc, 0x4c, 0x33, 0]),
        sub(b"VNAM", &[0x44, 0xcc, 9, 0]),
        sub(b"FNAM", &[0, 1]),
    ]
    .concat();
    let mut gap = record(b"ACTI", 0x01000801, 0, &[]);
    gap[20..22].copy_from_slice(&125u16.to_le_bytes());
    let patch = [
        record(b"TES4", 0, 0, &header),
        group(
            b"ACTI",
            &[
                record(b"ACTI", 0x00092015, 0, &b),
                gap,
                record(b"ACTI", 0x0002D19D, 0, &b),
            ],
        ),
    ]
    .concat();
    fs::write(dir.path().join("ActiSynth.esp"), patch).unwrap();
    let script=format!("open \"{}\" ActiSynth.esp\ncatalog ns=Fallout4.esm type=ACTI local=092015\ninspect-typed Fallout4.esm:092015\ninspect-typed-version Fallout4.esm:092015 0\ncompare-typed-versions Fallout4.esm:092015 0 1\ninspect-typed-version ActiSynth.esp:801 0\nstatus\ninspect-typed-version Fallout4.esm:02D19D 0\ncompare-typed-versions Fallout4.esm:02D19D 0 1\ncompare-typed-versions Fallout4.esm:02D19D 1 0\nstatus",fo4.display());
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    assert!(line(&out, "line=2 cmd=catalog_row ").contains("form=fallout4.esm:092015 "));
    assert_eq!(line(&out,"line=3 cmd=typed_acti "),"line=3 cmd=typed_acti edid_present=false obnd_present=true modl_present=false pnam_present=true snam_present=false vnam_present=true fnam_present=true");
    assert_eq!(line(&out,"line=4 cmd=typed_acti "),"line=4 cmd=typed_acti edid_present=true obnd_present=true modl_present=true pnam_present=true snam_present=true vnam_present=false fnam_present=true");
    let physical = line(&out, "line=4 cmd=inspect-typed-version ");
    assert!(
        physical.contains("raw_id=00092015 record_type=ACTI internal_version=131 ")
            && physical.contains("payload_len=270 read_only=true ")
    );
    let header_offset: u64 = physical
        .split_whitespace()
        .find_map(|s| s.strip_prefix("header_offset="))
        .unwrap()
        .parse()
        .unwrap();
    for (tag, relative, len, hex) in [
        ("EDID", 6, 34, None),
        ("OBND", 46, 12, Some("58005D01FEFF89008D010B00")),
        ("MODL", 74, 94, None),
        ("PNAM", 248, 4, Some("CC4C3300")),
        ("SNAM", 258, 4, Some("7C070500")),
        ("FNAM", 268, 2, Some("0000")),
    ] {
        let field = line(&out, &format!("line=4 cmd=typed_field tag={tag} "));
        assert!(field.contains(&format!(
            "space=file offset={} len={len} extended=false ",
            header_offset + 24 + relative
        )));
        if let Some(raw) = hex {
            assert!(field.ends_with(&format!("raw_hex={raw}")));
        }
    }
    assert_eq!(line(&out,"line=3 cmd=typed_meta "),"line=3 cmd=typed_meta decoded_bytes=46 total_subrecords=4 opaque_fields=0 opaque_truncated=false");
    assert_eq!(line(&out,"line=4 cmd=typed_meta "),"line=4 cmd=typed_meta decoded_bytes=270 total_subrecords=8 opaque_fields=2 opaque_truncated=false");
    assert_eq!(line(&out,"line=5 cmd=typed_version_diff "),"line=5 cmd=typed_version_diff kind=acti_v131 any_known_field_different=true edid=removed_on_right obnd=same modl=removed_on_right pnam=same snam=removed_on_right vnam=added_on_right fnam=different_value left_opaque_fields=2 right_opaque_fields=0 opaque_fields_compared=false");
    assert_eq!(line(&out,"line=6 cmd=typed_version_unavailable "),"line=6 cmd=typed_version_unavailable kind=unsupported_version type=ACTI version=125 supported_versions=54,55,63,76,77,78,81,86,99,100,105,106,109,110,111,112,116,118,119,120,122,124,126,127,128,129,130,131 reason=acti_internal_version_not_observed");
    assert!(line(&out, "line=7 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
    let source = line(&out, "line=8 cmd=inspect-typed-version ");
    assert!(source.contains("raw_id=0002D19D record_type=ACTI internal_version=126 "));
    assert!(source.contains("payload_len=53 read_only=true "));
    let start: u64 = source
        .split_whitespace()
        .find_map(|s| s.strip_prefix("header_offset="))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(line(&out,"line=8 cmd=typed_meta "),"line=8 cmd=typed_meta decoded_bytes=53 total_subrecords=4 opaque_fields=0 opaque_truncated=false");
    for (tag, idx, off, n, bytes) in [
        ("EDID", 0, 6, 11, None),
        ("OBND", 1, 23, 12, Some("000000000000000000000000")),
        ("PNAM", 2, 41, 4, Some("FF000000")),
        ("FNAM", 3, 51, 2, Some("0000")),
    ] {
        let l = line(&out, &format!("line=8 cmd=typed_field tag={tag} "));
        assert!(l.contains(&format!(
            "index={idx} space=file offset={} len={n} extended=false ",
            start + 24 + off
        )));
        if let Some(hex) = bytes {
            assert!(l.ends_with(&format!("raw_hex={hex}")));
        }
    }
    for (n, edid, vnam) in [
        (9, "removed_on_right", "added_on_right"),
        (10, "added_on_right", "removed_on_right"),
    ] {
        assert!(
            line(&out, &format!("line={n} cmd=typed_version_meta_diff "))
                .contains("internal_version_changed=true")
        );
        assert_eq!(line(&out,&format!("line={n} cmd=typed_version_diff ")),format!("line={n} cmd=typed_version_diff kind=acti_legacy any_known_field_different=true edid={edid} obnd=different_value modl=both_absent pnam=different_value snam=both_absent vnam={vnam} fnam=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"));
    }
    assert!(line(&out, "line=11 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}

#[test]
fn acti_legacy_synthetic_document_script() {
    let dir = ScratchDir::new("acti-legacy");
    for (i, name) in ["Base.esm", "Patch.esp"].iter().enumerate() {
        let mut header = sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                1u32.to_le_bytes(),
                0x900u32.to_le_bytes(),
            ]
            .concat(),
        );
        if i == 1 {
            header.extend(sub(b"MAST", b"Base.esm\0"));
            header.extend(sub(b"DATA", &[0; 8]));
        }
        let mut body = if i == 0 {
            sub(b"EDID", b"Activator\0")
        } else {
            Vec::new()
        };
        body.extend(sub(b"OBND", &[i as u8; 12]));
        body.extend(sub(b"PNAM", &[0; 4]));
        body.extend(sub(b"FNAM", &[0; 2]));
        let mut acti = record(b"ACTI", 0x810, 0, &body);
        if i == 0 {
            acti[20..22].copy_from_slice(&54u16.to_le_bytes());
        }
        fs::write(
            dir.path().join(name),
            [
                record(b"TES4", 0, u32::from(i == 0), &header),
                group(b"ACTI", &[acti]),
            ]
            .concat(),
        )
        .unwrap();
    }
    let out = run(&dir,"full-ck-1.11.246","open active=Patch.esp Base.esm Patch.esp\ninspect-typed-version Base.esm:810 0\ncompare-typed-versions Base.esm:810 0 1\ncompare-typed-versions Base.esm:810 1 0\nstatus",&[]);
    assert!(line(&out, "line=2 cmd=inspect-typed-version ")
        .contains("raw_id=00000810 record_type=ACTI internal_version=54 "));
    assert_eq!(line(&out,"line=2 cmd=typed_acti "),"line=2 cmd=typed_acti edid_present=true obnd_present=true modl_present=false pnam_present=true snam_present=false vnam_present=false fnam_present=true");
    for (n, edid) in [(3, "removed_on_right"), (4, "added_on_right")] {
        assert!(
            line(&out, &format!("line={n} cmd=typed_version_meta_diff "))
                .contains("internal_version_changed=true")
        );
        assert_eq!(line(&out,&format!("line={n} cmd=typed_version_diff ")),format!("line={n} cmd=typed_version_diff kind=acti_legacy any_known_field_different=true edid={edid} obnd=different_value modl=both_absent pnam=same snam=both_absent vnam=both_absent fnam=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"));
    }
    assert!(line(&out, "line=5 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}
