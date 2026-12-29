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
}
