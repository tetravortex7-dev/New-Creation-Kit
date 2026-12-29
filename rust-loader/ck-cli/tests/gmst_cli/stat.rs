use super::*;

const STAT_VERSIONS: &str =
    "25,34,35,41,57,59,60,63,71,76,84,87,90,98,99,100,105,106,108,109,111,118,119,120,122,124,125,126,127,128,129,130,131";

fn record_ver(tag: &[u8; 4], id: u32, flags: u32, version: u16, body: &[u8]) -> Vec<u8> {
    let mut rec = record(tag, id, flags, body);
    rec[20..22].copy_from_slice(&version.to_le_bytes());
    rec
}

#[test]
fn stat_cli() {
    let dir = ScratchDir::new("stat");
    let dnam8 = [0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00];
    let dnam16 = [
        0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x80,
        0x3f,
    ];
    let minimal = [sub(b"OBND", &[1; 12]), sub(b"DNAM", &[2; 16])].concat();
    let full = [
        sub(b"EDID", b"A\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"DNAM", &[3; 16]),
    ]
    .concat();
    let leg99 = [
        sub(b"EDID", b"L99\0"),
        sub(b"OBND", &[4; 12]),
        sub(b"MODL", b"M\0"),
        sub(b"DNAM", &dnam8),
    ]
    .concat();
    let leg_v131_override = [
        sub(b"EDID", b"L99\0"),
        sub(b"OBND", &[4; 12]),
        sub(b"MODL", b"M\0"),
        sub(b"DNAM", &dnam16),
    ]
    .concat();
    let leg130 = [
        sub(b"EDID", b"L130\0"),
        sub(b"OBND", &[5; 12]),
        sub(b"DNAM", &dnam16),
    ]
    .concat();
    let mut base = plugin(false);
    base.extend(group(
        b"STAT",
        &[
            record(b"STAT", 0x810, 0, &minimal),
            record_ver(b"STAT", 0x811, 0, 107, &minimal),
            record_ver(b"STAT", 0x814, 0, 99, &leg99),
            record_ver(b"STAT", 0x815, 0, 130, &leg130),
        ],
    ));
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
            record(b"STAT", 0x814, 0, &leg_v131_override),
            record(b"STAT", 0x01000812, 0, &minimal),
            record(b"STAT", 0x01000813, 0, &sub(b"OBND", &[0; 11])),
            record_ver(
                b"STAT",
                0x01000816,
                0,
                106,
                &[sub(b"OBND", &[0; 12]), sub(b"DNAM", &dnam8)].concat(),
            ),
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
inspect-typed Base.esm:815
inspect-typed-version Base.esm:814 0
compare-typed-versions Base.esm:814 0 1
expect_err inspect-typed Patch.esp:816
status",
        &[],
    );
    assert!(line(&out, "line=2 cmd=catalog status=ok ").contains("has_more=true"));
    assert!(line(&out, "line=3 cmd=next status=ok ").contains("has_more=true"));
    assert_eq!(line(&out,"line=4 cmd=typed_field tag=MODL "),"line=4 cmd=typed_field tag=MODL index=2 space=decoded offset=32 len=2 extended=false raw_hex=FF00");
    assert_eq!(line(&out,"line=5 cmd=typed_stat "),"line=5 cmd=typed_stat edid_present=false obnd_present=true modl_present=false dnam_present=true");
    assert_eq!(line(&out,"line=6 cmd=typed_version_diff "),"line=6 cmd=typed_version_diff kind=stat_v131 any_known_field_different=true edid=added_on_right obnd=same modl=added_on_right dnam=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false");
    for (n, cmd) in [(7, "typed_unavailable"), (8, "typed_version_unavailable")] {
        let prefix = format!("line={n} cmd={cmd} ");
        assert_eq!(
            line(&out, &prefix),
            format!("{prefix}kind=unsupported_version type=STAT version=107 supported_versions={STAT_VERSIONS} reason=stat_internal_version_not_observed")
        );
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
    assert!(line(&out, "line=11 cmd=inspect-typed ").contains(" internal_version=130 "));
    assert_eq!(
        line(&out, "line=11 cmd=typed_stat "),
        "line=11 cmd=typed_stat edid_present=true obnd_present=true modl_present=false dnam_present=true"
    );
    assert!(line(&out, "line=12 cmd=inspect-typed-version ").contains(" internal_version=99 "));
    assert!(line(&out, "line=12 cmd=typed_field tag=DNAM ")
        .ends_with(" len=8 extended=false raw_hex=0000B44200000000"));
    assert!(line(&out, "line=13 cmd=typed_version_meta_diff ")
        .contains("internal_version_changed=true"));
    assert_eq!(
        line(&out, "line=13 cmd=typed_version_diff "),
        "line=13 cmd=typed_version_diff kind=stat_legacy any_known_field_different=true edid=same obnd=same modl=same dnam=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    );
    assert!(line(
        &out,
        "line=14 expect_err=ok error=MalformedRecord type=STAT internal_version=106 "
    )
    .contains("missing_required_field"));
    assert!(line(&out, "line=15 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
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
            3u32.to_le_bytes(),
            0x900u32.to_le_bytes(),
        ]
        .concat(),
    );
    header.extend(sub(b"MAST", b"Fallout4.esm\0"));
    header.extend(sub(b"DATA", &[0; 8]));
    let dnam16 = [
        0x00, 0x00, 0xb4, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x80,
        0x3f,
    ];
    let body = [sub(b"OBND", &[0; 12]), sub(b"DNAM", &dnam16)].concat();
    let ovr = record_ver(b"STAT", 0x00000020, 0, 131, &body);
    let gap107 = record_ver(b"STAT", 0x01000801, 0, 107, &body);
    let gap132 = record_ver(b"STAT", 0x01000802, 0, 132, &body);
    fs::write(
        dir.path().join("Gap.esp"),
        [
            record(b"TES4", 0, 0, &header),
            group(b"STAT", &[ovr, gap107, gap132]),
        ]
        .concat(),
    )
    .unwrap();
    let script = format!(
        "open \"{}\"
catalog ns=Fallout4.esm type=STAT local=24A419
inspect-typed Fallout4.esm:24A419
inspect-typed-version Fallout4.esm:24A419 0
compare-typed-versions Fallout4.esm:24A419 0 0
inspect-typed Fallout4.esm:18B996
inspect-typed Fallout4.esm:20
compare-typed-versions Fallout4.esm:20 0 0
inspect-typed Fallout4.esm:E3542
inspect-typed Fallout4.esm:129DB6
inspect-typed Fallout4.esm:DFFD1
inspect-typed Fallout4.esm:23
inspect-typed Fallout4.esm:231F9A
compare-typed-versions Fallout4.esm:231F9A 0 0
close
open \"{}\" Gap.esp
compare-typed-versions Fallout4.esm:20 0 1
inspect-typed Gap.esp:801
inspect-typed-version Gap.esp:801 0
inspect-typed Gap.esp:802
inspect-typed-version Gap.esp:802 0
status",
        fo4.display(),
        fo4.display()
    );
    let out = run(&dir, "full-ck-1.11.246", &script, &[]);
    let row = line(&out, "line=2 cmd=catalog_row ");
    assert!(row.contains(" form=fallout4.esm:24A419 ") && row.contains(" type=STAT version=131 "));

    let check_oracle_line = |n: usize,
                             ver: u16,
                             size: u64,
                             edid_len: u64,
                             obnd_off: u64,
                             obnd_hex: &str,
                             modl: Option<(u64, u64)>,
                             dnam_off: u64,
                             dnam_len: u64,
                             dnam_hex: &str| {
        let header = line(&out, &format!("line={n} cmd=inspect-typed"));
        assert!(header.contains(&format!(" internal_version={ver} ")));
        assert!(header.contains(&format!(" payload_len={size} ")));
        let start = header
            .split_whitespace()
            .find_map(|token| token.strip_prefix("header_offset="))
            .unwrap()
            .parse::<u64>()
            .unwrap()
            + 24;
        assert_eq!(
            line(&out, &format!("line={n} cmd=typed_stat ")),
            format!(
                "line={n} cmd=typed_stat edid_present=true obnd_present=true modl_present={} dnam_present=true",
                modl.is_some()
            )
        );
        assert!(
            line(&out, &format!("line={n} cmd=typed_field tag=EDID ")).contains(&format!(
                " space=file offset={} len={edid_len} extended=false ",
                start + 6
            ))
        );
        let obnd_line = line(&out, &format!("line={n} cmd=typed_field tag=OBND "));
        assert!(obnd_line.contains(&format!(
            " space=file offset={} len=12 extended=false ",
            start + obnd_off
        )));
        assert!(obnd_line.ends_with(&format!("raw_hex={obnd_hex}")));
        if let Some((moff, mlen)) = modl {
            assert!(
                line(&out, &format!("line={n} cmd=typed_field tag=MODL ")).contains(&format!(
                    " space=file offset={} len={mlen} extended=false ",
                    start + moff
                ))
            );
        }
        let dnam_line = line(&out, &format!("line={n} cmd=typed_field tag=DNAM "));
        assert!(dnam_line.contains(&format!(
            " space=file offset={} len={dnam_len} extended=false ",
            start + dnam_off
        )));
        assert!(dnam_line.ends_with(&format!("raw_hex={dnam_hex}")));
    };

    const D8: &str = "0000B44200000000";
    const D16: &str = "0000B442000000000000803F0000803F";
    const Z12: &str = "000000000000000000000000";
    check_oracle_line(
        3,
        131,
        152,
        21,
        33,
        "1CFD25FDA0FEE600C7026601",
        Some((51, 43)),
        136,
        16,
        D16,
    );
    check_oracle_line(
        4,
        131,
        152,
        21,
        33,
        "1CFD25FDA0FEE600C7026601",
        Some((51, 43)),
        136,
        16,
        D16,
    );
    check_oracle_line(
        6,
        131,
        6837,
        33,
        45,
        "71FE45FEEFFF8F01BB01FF01",
        Some((73, 56)),
        545,
        16,
        D16,
    );
    check_oracle_line(7, 25, 51, 13, 25, Z12, None, 43, 8, D8);
    check_oracle_line(
        9,
        99,
        180,
        18,
        30,
        "F2FFFCFF00000E000C001300",
        Some((48, 48)),
        172,
        8,
        D8,
    );
    check_oracle_line(
        10,
        106,
        110,
        16,
        28,
        "F7FEF5FF06005D000B006201",
        Some((46, 28)),
        102,
        8,
        D8,
    );
    check_oracle_line(
        11,
        108,
        200,
        13,
        25,
        "EAFFEAFF0000160016008F00",
        Some((43, 41)),
        184,
        16,
        D16,
    );
    check_oracle_line(12, 109, 60, 14, 26, Z12, None, 44, 16, D16);
    check_oracle_line(
        13,
        130,
        228,
        20,
        32,
        "00002BFF55FF560181004C00",
        Some((50, 58)),
        212,
        16,
        D16,
    );

    assert!(line(&out, "line=5 cmd=typed_version_diff ").starts_with(
        "line=5 cmd=typed_version_diff kind=stat_v131 any_known_field_different=false edid=same obnd=same modl=same dnam=same "
    ));
    assert!(line(&out, "line=8 cmd=typed_version_diff ").starts_with(
        "line=8 cmd=typed_version_diff kind=stat_legacy any_known_field_different=false edid=same obnd=same modl=both_absent dnam=same "
    ));
    assert!(line(&out, "line=14 cmd=typed_version_diff ").starts_with(
        "line=14 cmd=typed_version_diff kind=stat_legacy any_known_field_different=false edid=same obnd=same modl=same dnam=same "
    ));
    assert!(line(&out, "line=17 cmd=typed_version_meta_diff ")
        .contains("internal_version_changed=true"));
    assert_eq!(
        line(&out, "line=17 cmd=typed_version_diff "),
        "line=17 cmd=typed_version_diff kind=stat_legacy any_known_field_different=true edid=removed_on_right obnd=same modl=both_absent dnam=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false"
    );
    for (n, version) in [(18, 107), (19, 107), (20, 132), (21, 132)] {
        let cmd = if n % 2 == 0 {
            "typed_unavailable"
        } else {
            "typed_version_unavailable"
        };
        let prefix = format!("line={n} cmd={cmd} ");
        assert_eq!(
            line(&out, &prefix),
            format!("{prefix}kind=unsupported_version type=STAT version={version} supported_versions={STAT_VERSIONS} reason=stat_internal_version_not_observed")
        );
    }
    assert!(line(&out, "line=22 cmd=status ").contains("edit_sequence=0 dirty=false changes=0"));
}
