use super::*;

#[test]
fn mstt_synthetic_document_script() {
    let dir = ScratchDir::new("mstt-synthetic");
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
            sub(b"EDID", b"Crate\0"),
            sub(b"OBND", &[i as u8; 12]),
            sub(b"MODL", b"Meshes\\Crate.nif\0"),
            sub(b"DATA", &[i as u8]),
            sub(b"MODT", &[0x11; 16]),
        ]
        .concat();
        let records = [record(b"MSTT", 0x810, 0, &body)];
        fs::write(
            dir.path().join(name),
            [
                record(b"TES4", 0, u32::from(i == 0), &header),
                group(b"MSTT", &records),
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
        line(&out, "line=2 cmd=typed_mstt "),
        "line=2 cmd=typed_mstt edid_present=true obnd_present=true modl_present=true data_present=true"
    );
    assert!(line(&out, "line=3 cmd=inspect-typed-version ").contains(
        "raw_id=00000810 record_type=MSTT internal_version=131 flags=00000000 compressed=false "
    ));
    assert!(line(&out, "line=4 cmd=typed_version_meta_diff ").contains("flags_changed=false"));
    assert_eq!(
        line(&out, "line=4 cmd=typed_version_diff "),
        "line=4 cmd=typed_version_diff kind=mstt_v131 any_known_field_different=true edid=same obnd=different_value modl=same data=different_value left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false"
    );
}

#[test]
#[ignore = "requires CK_CLI_DATA with an independent single-link Fallout4.esm copy"]
fn installed_mstt_read_only() {
    let dir = ScratchDir::new("mstt-installed");
    let file = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let script=format!("open \"{}\"\ninspect-typed Fallout4.esm:249FE1\ninspect-typed-version Fallout4.esm:249FE1 0\ncompare-typed-versions Fallout4.esm:249FE1 0 0\nstatus",file.display());
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    let v = line(&out, "line=3 cmd=inspect-typed-version ");
    assert!(v.contains(&format!("raw_id=00249FE1 record_type=MSTT internal_version=131 flags=00000300 compressed=false record_seq=40081 header_offset={} payload_len=125 read_only=true",0x100b7c9)));
    for i in [2, 3] {
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=OBND "))
            .ends_with("len=12 extended=false raw_hex=008000800080FF7FFF7FFF7F"));
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=DATA "))
            .ends_with("len=1 extended=false raw_hex=00"));
    }
    assert!(line(&out, "line=4 cmd=typed_version_diff ").contains(
        "kind=mstt_v131 any_known_field_different=false edid=same obnd=same modl=same data=same "
    ));
}
