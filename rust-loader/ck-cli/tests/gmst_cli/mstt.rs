use super::*;

#[test]
fn mstt_synthetic_document_script() {
    let dir = ScratchDir::new("mstt-synthetic");
    for (i, name) in ["Base.esm", "Patch.esp"].iter().enumerate() {
        let mut header = sub(
            b"HEDR",
            &[
                0.95f32.to_le_bytes(),
                4u32.to_le_bytes(),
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
        let same_body = [
            sub(b"EDID", b"Crate\0"),
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", b"Meshes\\Crate.nif\0"),
            sub(b"DATA", &[1]),
        ]
        .concat();
        let mut records = vec![record(b"MSTT", 0x810, 0, &body)];
        if i == 0 {
            let mut r109 = record(b"MSTT", 0x812, 0x2000000, &body);
            r109[20..22].copy_from_slice(&109u16.to_le_bytes());
            let mut r130 = record(b"MSTT", 0x813, 0, &same_body);
            r130[20..22].copy_from_slice(&130u16.to_le_bytes());
            let mut tomb = record(b"MSTT", 0x814, 0x20, &same_body);
            tomb[20..22].copy_from_slice(&126u16.to_le_bytes());
            records.extend([r109, r130, tomb]);
        } else {
            let mut gap = record(b"MSTT", 0x01000811, 0, &[]);
            gap[20..22].copy_from_slice(&121u16.to_le_bytes());
            records.push(record(b"MSTT", 0x812, 0x300, &body));
            records.push(record(b"MSTT", 0x813, 0x10000, &same_body));
            records.push(gap);
        }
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
        "open active=Patch.esp Base.esm Patch.esp\ninspect-typed Base.esm:810\ninspect-typed-version Base.esm:810 0\ncompare-typed-versions Base.esm:810 0 1\ninspect-typed-version Base.esm:812 0\ncompare-typed-versions Base.esm:812 0 1\ncompare-typed-versions Base.esm:813 0 1\ninspect-typed Base.esm:814\ninspect-typed-version Patch.esp:811 0\nstatus",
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
    assert!(line(&out, "line=5 cmd=inspect-typed-version ").contains(
        "raw_id=00000812 record_type=MSTT internal_version=109 flags=02000000 compressed=false "
    ));
    assert!(line(&out, "line=6 cmd=typed_version_meta_diff ")
        .contains("internal_version_changed=true flags_changed=true"));
    assert_eq!(
        line(&out, "line=6 cmd=typed_version_diff "),
        "line=6 cmd=typed_version_diff kind=mstt_legacy any_known_field_different=true edid=same obnd=different_value modl=same data=different_value left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false"
    );
    assert_eq!(
        line(&out, "line=7 cmd=typed_version_diff "),
        "line=7 cmd=typed_version_diff kind=mstt_legacy any_known_field_different=false edid=same obnd=same modl=same data=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    );
    assert!(line(&out, "line=8 cmd=typed_unavailable ").contains("kind=inactive "));
    assert_eq!(
        line(&out, "line=9 cmd=typed_version_unavailable "),
        "line=9 cmd=typed_version_unavailable kind=unsupported_version type=MSTT version=121 supported_versions=99,109,119,120,122,126,127,128,129,130,131 reason=mstt_internal_version_not_observed"
    );
    assert!(line(&out, "line=10 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}

#[test]
#[ignore = "requires CK_CLI_DATA with an independent single-link Fallout4.esm copy"]
fn installed_mstt_read_only() {
    let dir = ScratchDir::new("mstt-installed");
    let file = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let script = format!(
        "open \"{}\"\ninspect-typed Fallout4.esm:249FE1\ninspect-typed-version Fallout4.esm:249FE1 0\ncompare-typed-versions Fallout4.esm:249FE1 0 0\ninspect-typed Fallout4.esm:23D900\ninspect-typed-version Fallout4.esm:23D900 0\ncompare-typed-versions Fallout4.esm:23D900 0 0\ninspect-typed-version Fallout4.esm:024855 0\nstatus",
        file.display()
    );
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    let v = line(&out, "line=3 cmd=inspect-typed-version ");
    assert!(v.contains(&format!(
        "raw_id=00249FE1 record_type=MSTT internal_version=131 flags=00000300 compressed=false record_seq=40081 header_offset={} payload_len=125 read_only=true",
        0x100b7c9
    )));
    for i in [2, 3] {
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=OBND "))
            .ends_with("len=12 extended=false raw_hex=008000800080FF7FFF7FFF7F"));
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=DATA "))
            .ends_with("len=1 extended=false raw_hex=00"));
    }
    assert!(line(&out, "line=4 cmd=typed_version_diff ").contains(
        "kind=mstt_v131 any_known_field_different=false edid=same obnd=same modl=same data=same "
    ));
    let v130 = line(&out, "line=6 cmd=inspect-typed-version ");
    assert!(v130.contains(&format!(
        "raw_id=0023D900 record_type=MSTT internal_version=130 flags=00000000 compressed=false record_seq=40098 header_offset={} payload_len=236 read_only=true",
        0x100c777
    )));
    for i in [5, 6] {
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=OBND "))
            .ends_with("len=12 extended=false raw_hex=000000000000000000000000"));
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=DATA "))
            .ends_with("len=1 extended=false raw_hex=01"));
    }
    assert!(line(&out, "line=7 cmd=typed_version_diff ").contains(
        "kind=mstt_legacy any_known_field_different=false edid=same obnd=same modl=same data=same "
    ));
    let v109 = line(&out, "line=8 cmd=inspect-typed-version ");
    assert!(v109.contains(&format!(
        "raw_id=00024855 record_type=MSTT internal_version=109 flags=02000000 compressed=false record_seq=40990 header_offset={} payload_len=146 read_only=true",
        0x10528e9
    )));
    assert!(line(&out, "line=8 cmd=typed_field tag=OBND ")
        .ends_with("len=12 extended=false raw_hex=D9FFEDFF0000280015004400"));
    assert!(
        line(&out, "line=8 cmd=typed_field tag=DATA ").ends_with("len=1 extended=false raw_hex=01")
    );
    assert!(line(&out, "line=9 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));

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
        sub(b"EDID", b"SynthMstt\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"SynthModel.nif\0"),
        sub(b"DATA", &[0]),
    ]
    .concat();
    let mut gap = record(b"MSTT", 0x01000801, 0, &[]);
    gap[20..22].copy_from_slice(&121u16.to_le_bytes());
    let patch = [
        record(b"TES4", 0, 0, &header),
        group(
            b"MSTT",
            &[record(b"MSTT", 0x0023D900, 0x10000, &override_body), gap],
        ),
    ]
    .concat();
    fs::write(dir.path().join("MsttSynth.esp"), patch).unwrap();
    let synth_script = format!(
        "open \"{}\" MsttSynth.esp\ncompare-typed-versions Fallout4.esm:23D900 0 1\ncompare-typed-versions Fallout4.esm:23D900 1 0\ninspect-typed-version MsttSynth.esp:801 0\nstatus",
        file.display()
    );
    let synth_out = run(&dir, "full-ck-1.11.246", &synth_script, &[]);
    for n in [2, 3] {
        assert!(line(
            &synth_out,
            &format!("line={n} cmd=typed_version_meta_diff ")
        )
        .contains("internal_version_changed=true flags_changed=true"));
        assert!(line(&synth_out, &format!("line={n} cmd=typed_version_diff ")).contains(
            "kind=mstt_legacy any_known_field_different=true edid=different_value obnd=different_value modl=different_value data=different_value "
        ));
    }
    assert_eq!(
        line(&synth_out, "line=4 cmd=typed_version_unavailable "),
        "line=4 cmd=typed_version_unavailable kind=unsupported_version type=MSTT version=121 supported_versions=99,109,119,120,122,126,127,128,129,130,131 reason=mstt_internal_version_not_observed"
    );
    assert!(
        line(&synth_out, "line=5 cmd=status ").contains("edit_sequence=0 dirty=false changes=0")
    );
}
