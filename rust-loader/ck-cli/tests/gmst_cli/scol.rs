use super::*;

#[test]
#[ignore = "requires CK_CLI_DATA with an independent single-link Fallout4.esm copy"]
fn installed_scol_read_only() {
    let dir = ScratchDir::new("scol-installed");
    let file = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let script=format!("open \"{}\"\ninspect-typed Fallout4.esm:249DF2\ninspect-typed-version Fallout4.esm:249DF2 0\ncompare-typed-versions Fallout4.esm:249DF2 0 0\nstatus\ninspect-typed Fallout4.esm:854A0\ninspect-typed-version Fallout4.esm:537C1 0\ncompare-typed-versions Fallout4.esm:854A0 0 0\nstatus",file.display());
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    assert!(line(&out,"line=3 cmd=inspect-typed-version ").contains(&format!("raw_id=00249DF2 record_type=SCOL internal_version=131 flags=00000000 compressed=false record_seq=37464 header_offset={} payload_len=924 read_only=true",0xdb38e9)));
    for i in [2, 3] {
        assert!(line(&out, &format!("line={i} cmd=typed_scol ")).ends_with("pair_count=4"));
        assert!(line(&out, &format!("line={i} cmd=typed_field tag=OBND "))
            .ends_with("len=12 extended=false raw_hex=00FE00FEF4FF080108020002"));
        let mut bytes = 0;
        let mut count = 0;
        for field in out
            .lines()
            .filter(|s| s.starts_with(&format!("line={i} cmd=typed_field tag=DATA ")))
        {
            bytes += field.split_once("raw_hex=").unwrap().1.len() / 2;
            count += 1;
        }
        assert_eq!((count, bytes), (4, 560));
    }
    assert!(line(&out, "line=4 cmd=typed_version_diff ").contains(
        "kind=scol_v131 any_known_field_different=false edid=same obnd=same modl=same pairs=same "
    ));
    assert!(line(&out, "line=5 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));

    assert!(line(&out, "line=6 cmd=typed_scol ").ends_with("modl_present=false pair_count=0"));
    assert!(!out.contains("line=6 cmd=typed_field tag=MODL "));
    assert!(line(&out, "line=7 cmd=typed_scol ").ends_with("modl_present=true pair_count=0"));
    assert!(line(&out, "line=7 cmd=typed_field tag=MODL ").contains("len=33 "));
    assert!(line(&out,"line=8 cmd=typed_version_diff ").contains("kind=scol_legacy any_known_field_different=false edid=same obnd=same modl=both_absent pairs=same "));
    assert!(line(&out, "line=9 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}
