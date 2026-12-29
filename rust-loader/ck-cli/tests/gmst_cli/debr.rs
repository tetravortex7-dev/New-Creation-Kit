use super::*;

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
    for i in [2, 3] {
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
    for i in [5, 6] {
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
