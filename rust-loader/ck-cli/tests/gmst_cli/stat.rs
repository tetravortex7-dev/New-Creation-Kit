use super::*;

#[test]
fn stat_cli() {
    let dir = ScratchDir::new("stat");
    let minimal = [sub(b"OBND", &[1; 12]), sub(b"DNAM", &[2; 16])].concat();
    let full = [
        sub(b"EDID", b"A\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"DNAM", &[3; 16]),
    ]
    .concat();
    let mut base = plugin(false);
    let mut gap = record(b"STAT", 0x811, 0, &minimal);
    gap[20] = 130;
    base.extend(group(b"STAT", &[record(b"STAT", 0x810, 0, &minimal), gap]));
    let mut patch = plugin(true);
    patch.extend(group(
        b"STAT",
        &[
            record(
                b"STAT",
                0x810,
                ck_format::RECORD_FLAG_COMPRESSED,
                &misc::zlib_deflate_payload(&full),
            ),
            record(b"STAT", 0x01000812, 0, &minimal),
            record(b"STAT", 0x01000813, 0, &sub(b"OBND", &[0; 11])),
        ],
    ));
    fs::write(dir.path().join("Base.esm"), base).unwrap();
    fs::write(dir.path().join("Patch.esp"), patch).unwrap();
    let out = run(
        &dir,
        "strict",
        "open Base.esm Patch.esp active=Patch.esp
catalog type=STAT limit=2
next
inspect-typed Base.esm:810
inspect-typed-version Base.esm:810 0
compare-typed-versions Base.esm:810 0 1
inspect-typed Base.esm:811
inspect-typed-version Base.esm:811 0
expect_err set-fact-data 1:0 Patch.esp:812 00000001
expect_err inspect-typed Patch.esp:813
status",
        &[],
    );
    assert!(line(&out, "line=2 cmd=catalog status=ok ").contains("has_more=true"));
    assert!(line(&out, "line=3 cmd=next status=ok ").contains("has_more=false"));
    assert_eq!(line(&out,"line=4 cmd=typed_field tag=MODL "),"line=4 cmd=typed_field tag=MODL index=2 space=decoded offset=32 len=2 extended=false raw_hex=FF00");
    assert_eq!(line(&out,"line=5 cmd=typed_stat "),"line=5 cmd=typed_stat edid_present=false obnd_present=true modl_present=false dnam_present=true");
    assert_eq!(line(&out,"line=6 cmd=typed_version_diff "),"line=6 cmd=typed_version_diff kind=stat_v131 any_known_field_different=true edid=added_on_right obnd=same modl=added_on_right dnam=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false");
    for (n, cmd) in [(7, "typed_unavailable"), (8, "typed_version_unavailable")] {
        let prefix = format!("line={n} cmd={cmd} ");
        assert_eq!(line(&out,&prefix),format!("{prefix}kind=unsupported_version type=STAT version=130 supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131"));
    }
    assert!(line(
        &out,
        "line=9 expect_err=ok error=Edit reason=IncompleteSchema "
    )
    .contains("retained_dirty=false retained_changes=0"));
    assert!(line(
        &out,
        "line=10 expect_err=ok error=MalformedRecord type=STAT internal_version=131 "
    )
    .contains("WrongFieldWidth"));
    assert!(line(&out, "line=11 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm"]
fn installed_stat_read_only() {
    let dir = ScratchDir::new("stat-installed");
    let fo4 = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let mut header = sub(
        b"HEDR",
        &[
            0.95f32.to_le_bytes(),
            1u32.to_le_bytes(),
            0x900u32.to_le_bytes(),
        ]
        .concat(),
    );
    header.extend(sub(b"MAST", b"Fallout4.esm\0"));
    header.extend(sub(b"DATA", &[0; 8]));
    let body = [sub(b"OBND", &[0; 12]), sub(b"DNAM", &[0; 16])].concat();
    let mut gap = record(b"STAT", 0x01000801, 0, &body);
    gap[20] = 132;
    fs::write(
        dir.path().join("Gap.esp"),
        [record(b"TES4", 0, 0, &header), group(b"STAT", &[gap])].concat(),
    )
    .unwrap();
    let script = format!(
        "open \"{}\" Gap.esp
catalog ns=Fallout4.esm type=STAT local=24A419
inspect-typed Fallout4.esm:24A419
inspect-typed-version Fallout4.esm:24A419 0
compare-typed-versions Fallout4.esm:24A419 0 0
inspect-typed Fallout4.esm:18B996
inspect-typed Fallout4.esm:23
inspect-typed-version Fallout4.esm:23 0
inspect-typed Gap.esp:801
inspect-typed-version Gap.esp:801 0
status",
        fo4.display()
    );
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    let row = line(&out, "line=2 cmd=catalog_row ");
    assert!(row.contains(" form=fallout4.esm:24A419 ") && row.contains(" type=STAT version=131 "));
    for (n, size) in [(3, 152), (4, 152), (6, 6837)] {
        let header = line(&out, &format!("line={n} cmd=inspect-typed"));
        assert!(header.contains(&format!(" payload_len={size} ")));
        let start = header
            .split_whitespace()
            .find_map(|token| token.strip_prefix("header_offset="))
            .unwrap()
            .parse::<u64>()
            .unwrap()
            + 24;
        let (edid, obnd, model, dnam, hex) = if n == 6 {
            (33, 45, 73, 545, "71FE45FEEFFF8F01BB01FF01")
        } else {
            (21, 33, 51, 136, "1CFD25FDA0FEE600C7026601")
        };
        for (tag, off, len) in [
            ("EDID", 6u64, edid),
            ("OBND", obnd, 12),
            ("MODL", model, if n == 6 { 56 } else { 43 }),
            ("DNAM", dnam, 16),
        ] {
            let field = line(&out, &format!("line={n} cmd=typed_field tag={tag} "));
            assert!(field.contains(&format!(
                " space=file offset={} len={len} extended=false ",
                start + off
            )));
            if tag == "OBND" {
                assert!(field.ends_with(&format!("raw_hex={hex}")));
            }
            if tag == "DNAM" {
                assert!(field.ends_with("raw_hex=0000B442000000000000803F0000803F"));
            }
        }
    }
    assert!(line(&out,"line=5 cmd=typed_version_diff ").starts_with("line=5 cmd=typed_version_diff kind=stat_v131 any_known_field_different=false edid=same obnd=same modl=same dnam=same "));
    for (n, version) in [(7, 109), (8, 109), (9, 132), (10, 132)] {
        let cmd = if n % 2 == 1 {
            "typed_unavailable"
        } else {
            "typed_version_unavailable"
        };
        let prefix = format!("line={n} cmd={cmd} ");
        assert_eq!(line(&out,&prefix),format!("{prefix}kind=unsupported_version type=STAT version={version} supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131"));
    }
    assert!(line(&out, "line=11 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}
