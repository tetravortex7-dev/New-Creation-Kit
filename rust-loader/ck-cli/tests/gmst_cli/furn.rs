use super::*;

#[test]
#[ignore = "requires CK_CLI_DATA with independent single-link Fallout4.esm and DLCRobot.esm"]
fn installed_furn_read_only() {
    let dir = ScratchDir::new("furn-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let script = format!(
        "open \"{}\" \"{}\"\ninspect-typed Fallout4.esm:24A33A\ninspect-typed-version Fallout4.esm:24A33A 0\ncompare-typed-versions Fallout4.esm:24A33A 0 0\ninspect-typed-version DLCRobot.esm:C579 0\ncompare-typed-versions DLCRobot.esm:C579 0 0\nstatus",
        root.join("Fallout4.esm").display(),
        root.join("DLCRobot.esm").display()
    );
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    for (i, id, flags, body, n, tags) in [
        (
            3,
            "0024A33A",
            "00002010",
            1664u64,
            21usize,
            vec![
                ("EDID", 6u64, 32u64, None),
                ("OBND", 1340, 12, Some("CFFF93FF0000320059005300")),
                ("MODL", 1378, 73, None),
                ("PNAM", 1555, 4, Some("00000000")),
                ("FNAM", 1565, 2, Some("0200")),
                ("MNAM", 1573, 4, Some("01000040")),
                ("WBDT", 1583, 1, Some("00")),
            ],
        ),
        (
            5,
            "0100C579",
            "02002000",
            661,
            22,
            vec![
                ("EDID", 6, 31, None),
                ("OBND", 236, 12, Some("D8FFE1FF000028000E008A00")),
                ("MODL", 264, 61, None),
                ("PNAM", 389, 4, Some("00000000")),
                ("FNAM", 409, 2, Some("0200")),
                ("MNAM", 455, 4, Some("03000040")),
                ("WBDT", 465, 1, Some("08")),
            ],
        ),
    ] {
        let p = line(&out, &format!("line={i} cmd=inspect-typed-version "));
        assert!(
            p.contains(&format!(
                "raw_id={id} record_type=FURN internal_version=131 flags={flags} compressed=false "
            )) && p.contains(&format!("payload_len={body} read_only=true "))
        );
        let h: u64 = p
            .split_whitespace()
            .find_map(|w| w.strip_prefix("header_offset="))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            line(&out, &format!("line={i} cmd=typed_furn ")),
            format!("line={i} cmd=typed_furn edid_present=true obnd_present=true modl_present=true pnam_present=true fnam_present=true mnam_present=true wbdt_present=true")
        );
        assert_eq!(
            line(&out, &format!("line={i} cmd=typed_meta ")),
            format!(
                "line={i} cmd=typed_meta decoded_bytes={body} total_subrecords={n} opaque_fields={} opaque_truncated=false",
                n - 7
            )
        );
        for (tag, off, len, hex) in tags {
            let l = line(&out, &format!("line={i} cmd=typed_field tag={tag} "));
            assert!(l.contains(&format!(
                "space=file offset={} len={len} extended=false ",
                h + 24 + off
            )));
            if let Some(hex) = hex {
                assert!(l.ends_with(&format!("raw_hex={hex}")));
            }
            if i == 3 {
                assert_eq!(
                    line(&out, &format!("line=2 cmd=typed_field tag={tag} "))
                        .strip_prefix("line=2 "),
                    l.strip_prefix("line=3 ")
                );
            }
        }
        assert!(line(&out, &format!("line={} cmd=typed_version_diff ", i + 1)).contains("kind=furn_v131 any_known_field_different=false edid=same obnd=same modl=same pnam=same fnam=same mnam=same wbdt=same "));
    }
    assert!(line(&out, "line=7 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));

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
    let override_body = [
        sub(b"EDID", b"SynthFurn\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"SynthModel.nif\0"),
        sub(b"PNAM", &[1, 0, 0, 0]),
        sub(b"FNAM", &[0x00, 0x00]),
        sub(b"MNAM", &[0x03, 0x00, 0x00, 0x40]),
        sub(b"WBDT", &[0x08]),
    ]
    .concat();
    let mut gap = record(b"FURN", 0x01000801, 0, &[]);
    gap[20..22].copy_from_slice(&121u16.to_le_bytes());
    let patch = [
        record(b"TES4", 0, 0, &header),
        group(
            b"FURN",
            &[
                record(b"FURN", 0x0024A33A, 0, &override_body),
                record(b"FURN", 0x0004944E, 0x2010, &override_body),
                gap,
            ],
        ),
    ]
    .concat();
    fs::write(dir.path().join("FurnSynth.esp"), patch).unwrap();
    let synth_script = format!(
        "open \"{}\" FurnSynth.esp\ncompare-typed-versions Fallout4.esm:24A33A 0 1\ncompare-typed-versions Fallout4.esm:24A33A 1 0\ninspect-typed-version Fallout4.esm:04944E 0\ncompare-typed-versions Fallout4.esm:04944E 0 1\ncompare-typed-versions Fallout4.esm:04944E 1 0\ninspect-typed-version FurnSynth.esp:801 0\nstatus",
        root.join("Fallout4.esm").display()
    );
    let synth_out = run(&dir, "full-ck-1.11.246", &synth_script, &[]);
    for (n, lo, ro) in [(2, 14, 0), (3, 0, 14)] {
        assert!(line(
            &synth_out,
            &format!("line={n} cmd=typed_version_meta_diff ")
        )
        .contains("flags_changed=true"));
        assert_eq!(
            line(&synth_out, &format!("line={n} cmd=typed_version_diff ")),
            format!("line={n} cmd=typed_version_diff kind=furn_v131 any_known_field_different=true edid=different_value obnd=different_value modl=different_value pnam=different_value fnam=different_value mnam=different_value wbdt=different_value left_opaque_fields={lo} right_opaque_fields={ro} opaque_fields_compared=false")
        );
    }
    let v74_line = line(&synth_out, "line=4 cmd=inspect-typed-version ");
    assert!(
        v74_line.contains(
            "raw_id=0004944E record_type=FURN internal_version=74 flags=00000000 compressed=false "
        ) && v74_line.contains("payload_len=229 read_only=true ")
    );
    let v74_h: u64 = v74_line
        .split_whitespace()
        .find_map(|w| w.strip_prefix("header_offset="))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        line(&synth_out, "line=4 cmd=typed_meta "),
        "line=4 cmd=typed_meta decoded_bytes=229 total_subrecords=12 opaque_fields=5 opaque_truncated=false"
    );
    for (tag, off, len, hex) in [
        ("EDID", 6u64, 24u64, None),
        ("OBND", 36, 12, Some("000000000000000000000000")),
        ("MODL", 54, 31, None),
        ("PNAM", 129, 4, Some("00000000")),
        ("FNAM", 139, 2, Some("0000")),
        ("MNAM", 147, 4, Some("01000040")),
        ("WBDT", 157, 2, Some("00FF")),
    ] {
        let l = line(&synth_out, &format!("line=4 cmd=typed_field tag={tag} "));
        assert!(l.contains(&format!(
            "space=file offset={} len={len} extended=false ",
            v74_h + 24 + off
        )));
        if let Some(hex) = hex {
            assert!(l.ends_with(&format!("raw_hex={hex}")));
        }
    }
    for (n, lo, ro) in [(5, 5, 0), (6, 0, 5)] {
        assert!(line(
            &synth_out,
            &format!("line={n} cmd=typed_version_meta_diff ")
        )
        .contains("internal_version_changed=true flags_changed=true"));
        assert_eq!(
            line(&synth_out, &format!("line={n} cmd=typed_version_diff ")),
            format!("line={n} cmd=typed_version_diff kind=furn_legacy any_known_field_different=true edid=different_value obnd=different_value modl=different_value pnam=different_value fnam=same mnam=different_value wbdt=different_value left_opaque_fields={lo} right_opaque_fields={ro} opaque_fields_compared=false")
        );
    }
    assert_eq!(
        line(&synth_out, "line=7 cmd=typed_version_unavailable "),
        "line=7 cmd=typed_version_unavailable kind=unsupported_version type=FURN version=121 supported_versions=74,99,101,103,105,106,109,111,112,116,118,119,120,122,123,124,125,126,127,128,129,130,131 reason=furn_internal_version_not_observed"
    );
    assert!(
        line(&synth_out, "line=8 cmd=status ").contains("edit_sequence=0 dirty=false changes=0")
    );
}

#[test]
fn furn_synthetic_document_script() {
    let dir = ScratchDir::new("furn-synthetic");
    for (i, name) in ["Base.esm", "Patch.esp"].iter().enumerate() {
        let mut header = sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                (if i == 0 { 4u32 } else { 4u32 }).to_le_bytes(),
                0x900u32.to_le_bytes(),
            ]
            .concat(),
        );
        if i == 1 {
            header.extend(sub(b"MAST", b"Base.esm\0"));
            header.extend(sub(b"DATA", &[0; 8]));
        }
        let body = [
            sub(b"EDID", b"Bench\0"),
            sub(b"OBND", &[i as u8; 12]),
            sub(b"MODL", b"Meshes\\Bench.nif\0"),
            sub(b"PNAM", &[0; 4]),
            sub(b"FNAM", &[0, 0]),
            sub(b"MNAM", &[1, 0, 0, 0x40]),
            sub(b"WBDT", &[if i == 0 { 0 } else { 8 }]),
            sub(b"SNAM", &[0x11; 16]),
        ]
        .concat();
        let v74_body = [
            sub(b"EDID", b"Bench\0"),
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", b"Meshes\\Bench.nif\0"),
            sub(b"PNAM", &[0; 4]),
            sub(b"FNAM", &[0, 0]),
            sub(b"MNAM", &[1, 0, 0, 0x40]),
            sub(b"WBDT", &[0, 0xFF]),
        ]
        .concat();
        let v130_body = [
            sub(b"EDID", b"Bench\0"),
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", b"Meshes\\Bench.nif\0"),
            sub(b"PNAM", &[0; 4]),
            sub(b"FNAM", &[0, 0]),
            sub(b"MNAM", &[1, 0, 0, 0x40]),
            sub(b"WBDT", &[0]),
        ]
        .concat();
        let flags = if i == 0 { 0x2000 } else { 0x0200_2000 };
        let mut records = vec![record(b"FURN", 0x810, flags, &body)];
        if i == 0 {
            let mut r74 = record(b"FURN", 0x812, 0, &v74_body);
            r74[20..22].copy_from_slice(&74u16.to_le_bytes());
            let mut r130 = record(b"FURN", 0x813, 0x1000_2010, &v130_body);
            r130[20..22].copy_from_slice(&130u16.to_le_bytes());
            let mut tomb = record(b"FURN", 0x814, 0x20, &v130_body);
            tomb[20..22].copy_from_slice(&129u16.to_le_bytes());
            records.extend([r74, r130, tomb]);
        } else {
            let mut gap = record(b"FURN", 0x01000811, 0, &[]);
            gap[20..22].copy_from_slice(&121u16.to_le_bytes());
            records.push(record(b"FURN", 0x812, 0x2010, &v130_body));
            records.push(record(b"FURN", 0x813, 0x2010, &v130_body));
            records.push(gap);
        }
        fs::write(
            dir.path().join(name),
            [
                record(b"TES4", 0, u32::from(i == 0), &header),
                group(b"FURN", &records),
            ]
            .concat(),
        )
        .unwrap();
    }
    let out = run(
        &dir,
        "strict",
        "open active=Patch.esp Base.esm Patch.esp\ninspect-typed Base.esm:810\ninspect-typed-version Base.esm:810 0\ncompare-typed-versions Base.esm:810 0 1\ninspect-typed-version Base.esm:812 0\ncompare-typed-versions Base.esm:812 0 1\ncompare-typed-versions Base.esm:813 0 1\ninspect-typed Base.esm:814\ninspect-typed-version Patch.esp:811 0\nstatus",
        &[],
    );
    assert!(line(&out, "line=2 cmd=inspect-typed ").contains("flags=02002000 compressed=false "));
    assert_eq!(
        line(&out, "line=2 cmd=typed_furn "),
        "line=2 cmd=typed_furn edid_present=true obnd_present=true modl_present=true pnam_present=true fnam_present=true mnam_present=true wbdt_present=true"
    );
    assert!(line(&out, "line=3 cmd=inspect-typed-version ").contains(
        "raw_id=00000810 record_type=FURN internal_version=131 flags=00002000 compressed=false "
    ));
    assert!(line(&out, "line=4 cmd=typed_version_meta_diff ").contains("flags_changed=true"));
    assert_eq!(
        line(&out, "line=4 cmd=typed_version_diff "),
        "line=4 cmd=typed_version_diff kind=furn_v131 any_known_field_different=true edid=same obnd=different_value modl=same pnam=same fnam=same mnam=same wbdt=different_value left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false"
    );
    assert!(line(&out, "line=5 cmd=inspect-typed-version ").contains(
        "raw_id=00000812 record_type=FURN internal_version=74 flags=00000000 compressed=false "
    ));
    assert!(line(&out, "line=5 cmd=typed_field tag=WBDT ")
        .contains("len=2 extended=false raw_hex=00FF"));
    assert!(line(&out, "line=6 cmd=typed_version_meta_diff ")
        .contains("internal_version_changed=true flags_changed=true"));
    assert_eq!(
        line(&out, "line=6 cmd=typed_version_diff "),
        "line=6 cmd=typed_version_diff kind=furn_legacy any_known_field_different=true edid=same obnd=same modl=same pnam=same fnam=same mnam=same wbdt=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    );
    assert_eq!(
        line(&out, "line=7 cmd=typed_version_diff "),
        "line=7 cmd=typed_version_diff kind=furn_legacy any_known_field_different=false edid=same obnd=same modl=same pnam=same fnam=same mnam=same wbdt=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    );
    assert!(line(&out, "line=8 cmd=typed_unavailable ").contains("kind=inactive "));
    assert_eq!(
        line(&out, "line=9 cmd=typed_version_unavailable "),
        "line=9 cmd=typed_version_unavailable kind=unsupported_version type=FURN version=121 supported_versions=74,99,101,103,105,106,109,111,112,116,118,119,120,122,123,124,125,126,127,128,129,130,131 reason=furn_internal_version_not_observed"
    );
    assert!(line(&out, "line=10 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}
