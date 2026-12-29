use super::*;

#[test]
#[ignore = "requires CK_CLI_DATA with independent single-link Fallout4.esm and DLCRobot.esm"]
fn installed_cont_read_only() {
    let dir = ScratchDir::new("cont-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let script=format!("open \"{}\" \"{}\"\ninspect-typed Fallout4.esm:247E89\ninspect-typed-version Fallout4.esm:247E89 0\ncompare-typed-versions Fallout4.esm:247E89 0 0\ninspect-typed-version DLCRobot.esm:A5F4 0\ncompare-typed-versions DLCRobot.esm:A5F4 0 0\nstatus",root.join("Fallout4.esm").display(),root.join("DLCRobot.esm").display());
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    for (i, id, body, n, has, tags) in [
        (
            3,
            "00247E89",
            311,
            10,
            true,
            vec![
                ("EDID", 6, 42, None),
                ("OBND", 54, 12, Some("E9FFF3FFE6FF180000001A00")),
                ("MODL", 72, 60, None),
                ("DATA", 286, 5, Some("0300000000")),
                ("SNAM", 297, 4, Some("3E1D0B00")),
                ("QNAM", 307, 4, Some("3D1D0B00")),
            ],
        ),
        (
            5,
            "0100A5F4",
            130,
            6,
            false,
            vec![
                ("EDID", 6, 17, None),
                ("OBND", 29, 12, Some("EFFFECFF0000110010009400")),
                ("MODL", 57, 36, None),
                ("DATA", 125, 5, Some("0200000000")),
            ],
        ),
    ] {
        let p = line(&out, &format!("line={i} cmd=inspect-typed-version "));
        assert!(
            p.contains(&format!(
                "raw_id={id} record_type=CONT internal_version=131 "
            )) && p.contains(&format!("payload_len={body} read_only=true "))
        );
        let h: u64 = p
            .split_whitespace()
            .find_map(|w| w.strip_prefix("header_offset="))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(line(&out,&format!("line={i} cmd=typed_cont ")),format!("line={i} cmd=typed_cont edid_present=true obnd_present=true modl_present=true data_present=true snam_present={has} qnam_present={has}"));
        assert_eq!(line(&out,&format!("line={i} cmd=typed_meta ")),format!("line={i} cmd=typed_meta decoded_bytes={body} total_subrecords={n} opaque_fields={} opaque_truncated=false",n-tags.len()));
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
        let same = if has { "same" } else { "both_absent" };
        assert!(line(&out,&format!("line={} cmd=typed_version_diff ",i+1)).contains(&format!("kind=cont_v131 any_known_field_different=false edid=same obnd=same modl=same data=same snam={same} qnam={same} ")));
    }
    assert!(line(&out, "line=7 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));

    let header = [
        sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                2u32.to_le_bytes(),
                0x900u32.to_le_bytes(),
            ]
            .concat(),
        ),
        sub(b"MAST", b"Fallout4.esm\0"),
        sub(b"DATA", &[0; 8]),
    ]
    .concat();
    let override_body = [
        sub(b"EDID", b"SynthCont\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"SynthModel\0"),
        sub(b"DATA", &[3, 0, 0, 0, 0]),
        sub(b"SNAM", &[1, 2, 3, 4]),
        sub(b"QNAM", &[5, 6, 7, 8]),
    ]
    .concat();
    let mut gap = record(b"CONT", 0x01000801, 0, &[]);
    gap[20..22].copy_from_slice(&126u16.to_le_bytes());
    let patch = [
        record(b"TES4", 0, 0, &header),
        group(
            b"CONT",
            &[record(b"CONT", 0x0000000E, 0, &override_body), gap],
        ),
    ]
    .concat();
    fs::write(dir.path().join("ContSynth.esp"), patch).unwrap();
    let legacy_script = format!(
        "open \"{}\" ContSynth.esp\ninspect-typed-version Fallout4.esm:00000E 0\ncompare-typed-versions Fallout4.esm:00000E 0 1\ncompare-typed-versions Fallout4.esm:00000E 1 0\ninspect-typed-version ContSynth.esp:801 0\nstatus",
        root.join("Fallout4.esm").display()
    );
    let legacy_out = run(&dir, "full-ck-1.11.246", &legacy_script, &[]);
    let source = line(&legacy_out, "line=2 cmd=inspect-typed-version ");
    assert!(
        source.contains("raw_id=0000000E record_type=CONT internal_version=121 ")
            && source.contains("flags=00000000 compressed=false ")
            && source.contains("payload_len=110 read_only=true ")
    );
    let start: u64 = source
        .split_whitespace()
        .find_map(|w| w.strip_prefix("header_offset="))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        line(&legacy_out, "line=2 cmd=typed_cont "),
        "line=2 cmd=typed_cont edid_present=true obnd_present=true modl_present=true data_present=true snam_present=false qnam_present=false"
    );
    assert_eq!(
        line(&legacy_out, "line=2 cmd=typed_meta "),
        "line=2 cmd=typed_meta decoded_bytes=110 total_subrecords=7 opaque_fields=3 opaque_truncated=false"
    );
    for (tag, off, len, hex) in [
        ("EDID", 6u64, 8u64, None),
        ("OBND", 20, 12, Some("000000000000000000000000")),
        ("MODL", 38, 19, None),
        ("DATA", 85, 5, Some("0200000000")),
    ] {
        let l = line(&legacy_out, &format!("line=2 cmd=typed_field tag={tag} "));
        assert!(l.contains(&format!(
            "space=file offset={} len={len} extended=false ",
            start + 24 + off
        )));
        if let Some(hex) = hex {
            assert!(l.ends_with(&format!("raw_hex={hex}")));
        }
    }
    for (n, pair_diff, lo, ro) in [(3, "added_on_right", 3, 0), (4, "removed_on_right", 0, 3)] {
        assert!(line(
            &legacy_out,
            &format!("line={n} cmd=typed_version_meta_diff ")
        )
        .contains("internal_version_changed=true"));
        assert_eq!(
            line(&legacy_out, &format!("line={n} cmd=typed_version_diff ")),
            format!("line={n} cmd=typed_version_diff kind=cont_legacy any_known_field_different=true edid=different_value obnd=different_value modl=different_value data=different_value snam={pair_diff} qnam={pair_diff} left_opaque_fields={lo} right_opaque_fields={ro} opaque_fields_compared=false")
        );
    }
    assert_eq!(
        line(&legacy_out, "line=5 cmd=typed_version_unavailable "),
        "line=5 cmd=typed_version_unavailable kind=unsupported_version type=CONT version=126 supported_versions=121,127,128,129,130,131 reason=cont_internal_version_not_observed"
    );
    assert!(
        line(&legacy_out, "line=6 cmd=status ").contains("edit_sequence=0 dirty=false changes=0")
    );
}

#[test]
fn cont_legacy_synthetic_document_script() {
    let dir = ScratchDir::new("cont-legacy");
    for (i, name) in ["Base.esm", "Patch.esp"].iter().enumerate() {
        let mut header = sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                (if i == 0 { 1u32 } else { 2u32 }).to_le_bytes(),
                0x900u32.to_le_bytes(),
            ]
            .concat(),
        );
        if i == 1 {
            header.extend(sub(b"MAST", b"Base.esm\0"));
            header.extend(sub(b"DATA", &[0; 8]));
        }
        let mut body = [
            sub(b"EDID", b"Container\0"),
            sub(b"OBND", &[i as u8; 12]),
            sub(b"MODL", b"Meshes\\Box.nif\0"),
            sub(b"DATA", &[2, 0, 0, 0, 0]),
        ]
        .concat();
        if i == 1 {
            body.extend(sub(b"SNAM", &[1, 2, 3, 4]));
            body.extend(sub(b"QNAM", &[5, 6, 7, 8]));
        }
        let mut cont = record(b"CONT", 0x810, 0, &body);
        if i == 0 {
            cont[20..22].copy_from_slice(&121u16.to_le_bytes());
        }
        let mut records = vec![cont];
        if i == 1 {
            let mut gap = record(b"CONT", 0x01000811, 0, &[]);
            gap[20..22].copy_from_slice(&126u16.to_le_bytes());
            records.push(gap);
        }
        fs::write(
            dir.path().join(name),
            [
                record(b"TES4", 0, u32::from(i == 0), &header),
                group(b"CONT", &records),
            ]
            .concat(),
        )
        .unwrap();
    }
    let out = run(
        &dir,
        "strict",
        "open active=Patch.esp Base.esm Patch.esp\ninspect-typed-version Base.esm:810 0\ncompare-typed-versions Base.esm:810 0 1\ncompare-typed-versions Base.esm:810 1 0\ninspect-typed-version Patch.esp:811 0\nstatus",
        &[],
    );
    assert!(line(&out, "line=2 cmd=inspect-typed-version ")
        .contains("raw_id=00000810 record_type=CONT internal_version=121 "));
    assert_eq!(
        line(&out, "line=2 cmd=typed_cont "),
        "line=2 cmd=typed_cont edid_present=true obnd_present=true modl_present=true data_present=true snam_present=false qnam_present=false"
    );
    for (n, pair_diff) in [(3, "added_on_right"), (4, "removed_on_right")] {
        assert!(
            line(&out, &format!("line={n} cmd=typed_version_meta_diff "))
                .contains("internal_version_changed=true")
        );
        assert_eq!(
            line(&out, &format!("line={n} cmd=typed_version_diff ")),
            format!("line={n} cmd=typed_version_diff kind=cont_legacy any_known_field_different=true edid=same obnd=different_value modl=same data=same snam={pair_diff} qnam={pair_diff} left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false")
        );
    }
    assert_eq!(
        line(&out, "line=5 cmd=typed_version_unavailable "),
        "line=5 cmd=typed_version_unavailable kind=unsupported_version type=CONT version=126 supported_versions=121,127,128,129,130,131 reason=cont_internal_version_not_observed"
    );
    assert!(line(&out, "line=6 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}
