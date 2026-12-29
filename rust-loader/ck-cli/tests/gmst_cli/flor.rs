use super::*;

#[test]
#[ignore = "requires CK_CLI_DATA with independent single-link Fallout4.esm and DLCCoast.esm"]
fn installed_flor_read_only() {
    let dir = ScratchDir::new("flor-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let script = format!(
        "open \"{}\" \"{}\"\ninspect-typed Fallout4.esm:1F24B5\ninspect-typed-version Fallout4.esm:1F24B5 0\ncompare-typed-versions Fallout4.esm:1F24B5 0 0\ninspect-typed-version DLCCoast.esm:4DCB5 0\ncompare-typed-versions DLCCoast.esm:4DCB5 0 0\nstatus",
        root.join("Fallout4.esm").display(),
        root.join("DLCCoast.esm").display()
    );
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    for (i, id, flags, body, n, tags) in [
        (
            3,
            "001F24B5",
            "00000000",
            427u64,
            18usize,
            vec![
                ("EDID", 6u64, 23u64, None),
                ("OBND", 35u64, 12u64, Some("90FFA6FFFCFF610067001700")),
                ("MODL", 73u64, 37u64, None),
                ("PNAM", 375u64, 4u64, Some("CC4C3300")),
                ("FNAM", 395u64, 2u64, Some("0000")),
                ("PFIG", 403u64, 4u64, Some("B6241F00")),
                ("SNAM", 413u64, 4u64, Some("0C3D2200")),
            ],
        ),
        (
            5,
            "0104DCB5",
            "00000000",
            255u64,
            11usize,
            vec![
                ("EDID", 6u64, 22u64, None),
                ("OBND", 34u64, 12u64, Some("E5FFF2FFDBFF09000E000200")),
                ("MODL", 62u64, 49u64, None),
                ("PNAM", 203u64, 4u64, Some("CC4C3300")),
                ("FNAM", 223u64, 2u64, Some("0000")),
                ("PFIG", 231u64, 4u64, Some("73E70401")),
                ("SNAM", 241u64, 4u64, Some("23A52300")),
            ],
        ),
    ] {
        let p = line(&out, &format!("line={i} cmd=inspect-typed-version "));
        assert!(
            p.contains(&format!(
                "raw_id={id} record_type=FLOR internal_version=131 flags={flags} compressed=false "
            )) && p.contains(&format!("payload_len={body} read_only=true "))
        );
        let h: u64 = p
            .split_whitespace()
            .find_map(|w| w.strip_prefix("header_offset="))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            line(&out, &format!("line={i} cmd=typed_flor ")),
            format!("line={i} cmd=typed_flor edid_present=true obnd_present=true modl_present=true pnam_present=true fnam_present=true pfig_present=true snam_present=true")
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
        assert!(line(&out, &format!("line={} cmd=typed_version_diff ", i + 1)).contains("kind=flor_v131 any_known_field_different=false edid=same obnd=same modl=same pnam=same fnam=same pfig=same snam=same "));
    }
}

#[test]
fn flor_synthetic_document_script() {
    let dir = ScratchDir::new("flor-synthetic");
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
            sub(b"PNAM", &[0; 4]),
            sub(b"FNAM", &[0, 0]),
            sub(b"PFIG", &[1, 0, 0, 0x40]),
            sub(b"SNAM", &[i as u8; 4]),
            sub(b"MODT", &[0x11; 16]),
        ]
        .concat();
        let records = [record(b"FLOR", 0x810, 0, &body)];
        fs::write(
            dir.path().join(name),
            [
                record(b"TES4", 0, u32::from(i == 0), &header),
                group(b"FLOR", &records),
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
        line(&out, "line=2 cmd=typed_flor "),
        "line=2 cmd=typed_flor edid_present=true obnd_present=true modl_present=true pnam_present=true fnam_present=true pfig_present=true snam_present=true"
    );
    assert!(line(&out, "line=3 cmd=inspect-typed-version ").contains(
        "raw_id=00000810 record_type=FLOR internal_version=131 flags=00000000 compressed=false "
    ));
    assert!(line(&out, "line=4 cmd=typed_version_meta_diff ").contains("flags_changed=false"));
    assert_eq!(
        line(&out, "line=4 cmd=typed_version_diff "),
        "line=4 cmd=typed_version_diff kind=flor_v131 any_known_field_different=true edid=same obnd=different_value modl=same pnam=same fnam=same pfig=same snam=different_value left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false"
    );
}
