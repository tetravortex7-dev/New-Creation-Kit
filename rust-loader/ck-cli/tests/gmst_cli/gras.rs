use super::*;

#[test]
#[ignore = "requires CK_CLI_DATA with independent single-link Fallout4.esm, DLCCoast.esm and DLCNukaWorld.esm"]
fn installed_gras_read_only() {
    let dir = ScratchDir::new("gras-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let script = format!(
        "open \"{}\" \"{}\" \"{}\"\ninspect-typed Fallout4.esm:23AD22\ninspect-typed-version Fallout4.esm:23AD22 0\ncompare-typed-versions Fallout4.esm:23AD22 0 0\ninspect-typed-version DLCCoast.esm:D821 0\ncompare-typed-versions DLCCoast.esm:D821 0 0\ninspect-typed-version DLCNukaWorld.esm:B8FE 0\ncompare-typed-versions DLCNukaWorld.esm:B8FE 0 0\nstatus",
        root.join("Fallout4.esm").display(),
        root.join("DLCCoast.esm").display(),root.join("DLCNukaWorld.esm").display()
    );
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    for (i, id, flags, body, n, tags) in [
        (
            3,
            "0023AD22",
            "00000000",
            193u64,
            5usize,
            vec![
                ("EDID", 6u64, 17u64, None),
                ("OBND", 29, 12, Some("EEFFE7FFFDFF200012000800")),
                ("MODL", 47, 34, None),
                (
                    "DATA",
                    161,
                    32,
                    Some("0200373F4000803E07000000000000429A99993E8FC2753C0000204107000000"),
                ),
            ],
        ),
        (
            5,
            "0100D821",
            "00000000",
            226u64,
            5usize,
            vec![
                ("EDID", 6u64, 32u64, None),
                ("OBND", 44, 12, Some("F0FFF1FFFFFF10000F000900")),
                ("MODL", 62, 52, None),
                (
                    "DATA",
                    194,
                    32,
                    Some("0A003C3F0000803E00000000000000420000803ECDCC4C3D0000204105000000"),
                ),
            ],
        ),
        (
            7,
            "0100B8FE",
            "00000000",
            196u64,
            5usize,
            vec![
                ("EDID", 6u64, 23u64, None),
                ("OBND", 35, 12, Some("DDFFF5FFFDFF340021001E00")),
                ("MODL", 53, 31, None),
                (
                    "DATA",
                    164,
                    32,
                    Some("03001E0000000000000000000000A0419A99993E9A99193E0000C84207000000"),
                ),
            ],
        ),
    ] {
        let p = line(&out, &format!("line={i} cmd=inspect-typed-version "));
        assert!(
            p.contains(&format!(
                "raw_id={id} record_type=GRAS internal_version=131 flags={flags} compressed=false "
            )) && p.contains(&format!("payload_len={body} read_only=true "))
        );
        let h: u64 = p
            .split_whitespace()
            .find_map(|w| w.strip_prefix("header_offset="))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            line(&out, &format!("line={i} cmd=typed_gras ")),
            format!("line={i} cmd=typed_gras edid_present=true obnd_present=true modl_present=true data_present=true")
        );
        assert_eq!(
            line(&out, &format!("line={i} cmd=typed_meta ")),
            format!(
                "line={i} cmd=typed_meta decoded_bytes={body} total_subrecords={n} opaque_fields={} opaque_truncated=false",
                n - 4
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
        assert!(line(&out, &format!("line={} cmd=typed_version_diff ", i + 1)).contains("kind=gras_v131 any_known_field_different=false edid=same obnd=same modl=same data=same "));
    }
}

#[test]
fn gras_synthetic_document_script() {
    let dir = ScratchDir::new("gras-synthetic");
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
        let body = [
            sub(b"EDID", b"Plant\0"),
            sub(b"OBND", &[i as u8; 12]),
            sub(b"MODL", b"Meshes\\Plant.nif\0"),
            sub(b"DATA", &[i as u8; 32]),
            sub(b"MODT", &[0x11; 16]),
        ]
        .concat();
        let records = [record(b"GRAS", 0x810, 0, &body)];
        fs::write(
            dir.path().join(name),
            [
                record(b"TES4", 0, u32::from(i == 0), &header),
                group(b"GRAS", &records),
            ]
            .concat(),
        )
        .unwrap();
    }
    let out = run(
        &dir,
        "strict",
        "open active=Patch.esp Base.esm Patch.esp\ninspect-typed Base.esm:810\ninspect-typed-version Base.esm:810 0\ncompare-typed-versions Base.esm:810 0 1\nstatus",
        &[],
    );
    assert!(line(&out, "line=2 cmd=inspect-typed ").contains("flags=00000000 compressed=false "));
    assert_eq!(
        line(&out, "line=2 cmd=typed_gras "),
        "line=2 cmd=typed_gras edid_present=true obnd_present=true modl_present=true data_present=true"
    );
    assert!(line(&out, "line=3 cmd=inspect-typed-version ").contains(
        "raw_id=00000810 record_type=GRAS internal_version=131 flags=00000000 compressed=false "
    ));
    assert!(line(&out, "line=4 cmd=typed_version_meta_diff ").contains("flags_changed=false"));
    assert_eq!(
        line(&out, "line=4 cmd=typed_version_diff "),
        "line=4 cmd=typed_version_diff kind=gras_v131 any_known_field_different=true edid=same obnd=different_value modl=same data=different_value left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false"
    );
}
