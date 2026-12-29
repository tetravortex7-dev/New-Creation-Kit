use super::*;

fn sample_bytes<const N: usize>(seed: u8) -> [u8; N] {
    let mut out = [0u8; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = seed.wrapping_add((i as u8).wrapping_mul(5));
    }
    out
}

fn xxxx_sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        sub(b"XXXX", &(data.len() as u32).to_le_bytes()),
        tag.as_slice().to_vec(),
        0u16.to_le_bytes().to_vec(),
        data.to_vec(),
    ]
    .concat()
}

pub(super) fn zlib_deflate_payload(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 16);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01]);
    let mut cur = 0u8;
    let mut nbits = 0u8;
    let mut push_bit = |bit: u8, buf: &mut Vec<u8>| {
        cur |= (bit & 1) << nbits;
        nbits += 1;
        if nbits == 8 {
            buf.push(cur);
            cur = 0;
            nbits = 0;
        }
    };
    let push_msb =
        |code: u16, width: u8, push: &mut dyn FnMut(u8, &mut Vec<u8>), buf: &mut Vec<u8>| {
            for shift in (0..width).rev() {
                push(((code >> shift) & 1) as u8, buf);
            }
        };
    let push_lit = |b: u8, push: &mut dyn FnMut(u8, &mut Vec<u8>), buf: &mut Vec<u8>| {
        if b <= 143 {
            push_msb(48 + u16::from(b), 8, push, buf);
        } else {
            push_msb(400 + u16::from(b - 144), 9, push, buf);
        }
    };
    push_bit(1, &mut out);
    push_bit(1, &mut out);
    push_bit(0, &mut out);
    let mut i = 0usize;
    while i < body.len() {
        let b = body[i];
        let mut run = 1usize;
        while i + run < body.len() && body[i + run] == b {
            run += 1;
        }
        push_lit(b, &mut push_bit, &mut out);
        let mut rem = run - 1;
        while rem >= 258 {
            push_msb(197, 8, &mut push_bit, &mut out);
            push_msb(0, 5, &mut push_bit, &mut out);
            rem -= 258;
        }
        while rem >= 3 {
            let take = rem.min(10);
            push_msb((take - 2) as u16, 7, &mut push_bit, &mut out);
            push_msb(0, 5, &mut push_bit, &mut out);
            rem -= take;
        }
        for _ in 0..rem {
            push_lit(b, &mut push_bit, &mut out);
        }
        i += run;
    }
    push_msb(0, 7, &mut push_bit, &mut out);
    if nbits > 0 {
        out.push(cur);
    }
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in body {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    out.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    out
}

fn misc_body(edid: &[u8], seed: u8, extra_opaque: usize) -> Vec<u8> {
    let obnd = sample_bytes::<12>(seed);
    let data = sample_bytes::<8>(seed.wrapping_add(1));
    let mut body = sub(b"EDID", edid);
    body.extend(sub(b"VMAD", &[0u8; 8]));
    body.extend(sub(b"OBND", &obnd));
    body.extend(sub(b"FULL", &[1, 2, 3, 4]));
    for _ in 0..extra_opaque {
        body.extend(sub(b"CVPA", &[0u8; 8]));
    }
    body.extend(sub(b"DATA", &data));
    body.extend(sub(b"KWDA", &[0u8; 4]));
    body
}

fn matches_form_key(form: &str, namespace: &str, local_id: u32) -> bool {
    let Some((ns, hex)) = form.rsplit_once(':') else {
        return false;
    };
    ns.eq_ignore_ascii_case(namespace)
        && hex.len() == 6
        && u32::from_str_radix(hex, 16).ok() == Some(local_id)
}

#[test]
fn misc_cli() {
    let dir = ScratchDir::new("misc");
    let compressed_flag = ck_format::RECORD_FLAG_COMPRESSED;
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        let body = misc_body(
            if patch { b"MiscB\0" } else { b"MiscA\0" },
            if patch { 2 } else { 1 },
            if patch { 4 } else { 2 },
        );
        let same_three = misc_body(b"SameMisc\0", 5, if patch { 6 } else { 2 });

        let mut gap = record(b"MISC", 0x811, 0, &body);
        if !patch {
            gap[20] = 125;
        }
        let mut leg_same = record(b"MISC", 0x81D, 0, &same_three);
        if !patch {
            leg_same[20] = 111;
        }
        let mut leg_pair = record(b"MISC", 0x81E, 0, &body);
        leg_pair[20] = if patch { 130 } else { 86 };

        let obnd = sample_bytes::<12>(1);
        let data = sample_bytes::<8>(2);
        let bad_width = if patch {
            [sub(b"EDID", b"W\0"), sub(b"OBND", &[0; 11])].concat()
        } else {
            body.clone()
        };
        let bad_ext = [sub(b"EDID", b"X\0"), xxxx_sub(b"OBND", &obnd)].concat();
        let bad_dup_or_ext_legacy = if patch {
            record(
                b"MISC",
                0x813,
                0,
                &[sub(b"EDID", b"D\0"), sub(b"EDID", b"D\0")].concat(),
            )
        } else {
            let mut r = record(b"MISC", 0x813, 0, &bad_ext);
            r[20] = 128;
            r
        };
        let bad_missing = [sub(b"EDID", b"M\0"), sub(b"OBND", &obnd)].concat();
        let bad_order = [
            sub(b"EDID", b"O\0"),
            sub(b"DATA", &data),
            sub(b"OBND", &obnd),
        ]
        .concat();
        let over_1m = xxxx_sub(b"VMAD", &vec![0u8; (1 << 20) - 15]);
        let trunc_opaque = misc_body(b"Many\0", 6, 260);
        let comp = zlib_deflate_payload(&misc_body(b"CompMisc\0", 8, 1));

        let mut misc_records = vec![
            record(b"MISC", 0x810, 0, &body),
            gap,
            record(b"MISC", 0x812, 0, &bad_width),
            bad_dup_or_ext_legacy,
            record(b"MISC", 0x814, 0, &same_three),
            leg_same,
            leg_pair,
        ];
        if !patch {
            misc_records.push(record(b"MISC", 0x815, 0, &body));
            misc_records.push(record(b"MISC", 0x816, 0, &bad_ext));
            misc_records.push(record(b"MISC", 0x817, 0, &bad_missing));
            misc_records.push(record(b"MISC", 0x818, 0, &bad_order));
            misc_records.push(record(b"MISC", 0x819, 0, b"EDI"));
            misc_records.push(record(b"MISC", 0x81A, 0, &over_1m));
            misc_records.push(record(b"MISC", 0x81B, 0, &trunc_opaque));
            misc_records.push(record(b"MISC", 0x81C, compressed_flag, &comp));
        }
        bytes.extend(group(b"MISC", &misc_records));
        if patch {
            bytes.extend(group(
                b"FACT",
                &[record(
                    b"FACT",
                    0x815,
                    0,
                    &[sub(b"EDID", b"F\0"), sub(b"DATA", &[0; 4])].concat(),
                )],
            ));
        }
        fs::write(
            dir.path()
                .join(if patch { "Patch.esp" } else { "Base.esm" }),
            bytes,
        )
        .unwrap();
    }
    let out = run(
        &dir,
        "strict",
        "open Base.esm Patch.esp active=Patch.esp
inspect-typed Base.esm:810
inspect-typed-version Base.esm:810 0
compare-typed-versions Base.esm:810 0 1
compare-typed-versions Base.esm:814 0 1
compare-typed-versions Base.esm:811 0 1
expect_err compare-typed-versions Base.esm:812 0 1
expect_err inspect-typed Base.esm:813
expect_err inspect-typed Base.esm:816
expect_err inspect-typed Base.esm:817
expect_err inspect-typed Base.esm:818
expect_err inspect-typed Base.esm:819
expect_err inspect-typed Base.esm:81A
inspect-typed Base.esm:81B
inspect-typed Base.esm:81C
compare-typed-versions Base.esm:815 0 1
expect_err set-fact-data 1:0 Base.esm:810 00000001
catalog type=MISC limit=4
next
next
next
inspect-typed Base.esm:81E
compare-typed-versions Base.esm:81D 0 1
compare-typed-versions Base.esm:81E 0 1
expect_err inspect-typed-version Base.esm:813 0
status",
        &[
            "line=2 cmd=typed_misc edid_present=true obnd_present=true data_present=true",
            "line=3 cmd=typed_misc edid_present=true obnd_present=true data_present=true",
            "tag=OBND index=2 space=file",
            "len=12 extended=false raw_hex=",
            "tag=DATA ",
            "len=8 extended=false raw_hex=",
            "line=4 cmd=typed_version_diff kind=misc_v131 any_known_field_different=true edid=different_value obnd=different_value data=different_value left_opaque_fields=5 right_opaque_fields=7 opaque_fields_compared=false",
            "line=5 cmd=compare-typed-versions status=ok ",
            "full_record_equality_claimed=false coverage=known_fields_only",
            "line=5 cmd=typed_version_diff kind=misc_v131 any_known_field_different=false edid=same obnd=same data=same left_opaque_fields=5 right_opaque_fields=9 opaque_fields_compared=false",
            "kind=unsupported_version type=MISC version=125 supported_versions=86,111,112,119,120,126,127,128,129,130,131 reason=typed_inspection_verified_only_for_misc_internal_versions_86_111_112_119_120_126_127_128_129_130_131",
            "kind=side_unavailable left_available=false right_available=true",
            "WrongFieldWidth",
            "DuplicateField",
            "line=9 expect_err=ok error=MalformedRecord type=MISC internal_version=131 ",
            "extended_size_not_supported",
            "detail=\"MISC v131 does not support XXXX extended size on selected OBND subrecord\"",
            "missing_required_field",
            "unexpected_subrecord_order",
            "MalformedSubrecordFraming",
            "ResultBudgetExceeded requested_bytes=1048577 budget_bytes=1048576",
            "line=14 cmd=typed_meta ",
            "opaque_fields=263 opaque_truncated=true",
            "line=15 cmd=inspect-typed status=ok ",
            "compressed=true",
            "line=15 cmd=typed_field tag=EDID index=0 space=decoded offset=6 ",
            "kind=incompatible_record_types left_type=MISC right_type=FACT",
            "NotActiveOwnDefinition",
            "line=18 cmd=catalog status=ok",
            "has_more=true",
            "line=21 cmd=next status=ok",
            "has_more=false",
            "line=22 cmd=inspect-typed status=ok ",
            "internal_version=130",
            "line=23 cmd=typed_version_meta_diff same_version=false plugin_changed=true type_changed=false internal_version_changed=true",
            "line=23 cmd=typed_version_diff kind=misc_legacy any_known_field_different=false edid=same obnd=same data=same left_opaque_fields=5 right_opaque_fields=9 opaque_fields_compared=false",
            "line=24 cmd=typed_version_meta_diff same_version=false plugin_changed=true type_changed=false internal_version_changed=true",
            "line=24 cmd=typed_version_diff kind=misc_legacy any_known_field_different=true edid=different_value obnd=different_value data=different_value",
            "line=25 expect_err=ok error=MalformedRecord type=MISC internal_version=128 ",
            "detail=\"MISC v128 does not support XXXX extended size on selected OBND subrecord\"",
            "dirty=false changes=0",
        ],
    );

    for (n, expected) in [
        (7, "WrongFieldWidth"),
        (8, "DuplicateField"),
        (9, "extended_size_not_supported"),
        (10, "missing_required_field"),
        (11, "unexpected_subrecord_order"),
        (12, "MalformedSubrecordFraming"),
        (13, "ResultBudgetExceeded"),
        (17, "NotActiveOwnDefinition"),
        (25, "extended_size_not_supported"),
    ] {
        assert!(
            line(&out, &format!("line={n} expect_err=ok ")).contains(expected),
            "{out}"
        );
    }
    for (n, seed, index) in [(2, 2, 8), (3, 1, 6)] {
        for (tag, idx, bytes) in [
            ("OBND", 2, sample_bytes::<12>(seed).to_vec()),
            ("DATA", index, sample_bytes::<8>(seed + 1).to_vec()),
        ] {
            let hex = bytes.iter().map(|b| format!("{b:02X}")).collect::<String>();
            let field = line(&out, &format!("line={n} cmd=typed_field tag={tag} "));
            assert!(field.contains(&format!(" index={idx} space=file ")));
            assert!(field.ends_with(&format!(
                " len={} extended=false raw_hex={hex}",
                bytes.len()
            )));
        }
    }
    assert!(
        line(&out, "line=14 cmd=typed_meta ").ends_with("opaque_fields=263 opaque_truncated=true")
    );
    assert!(line(&out, "line=15 cmd=inspect-typed ").contains(" compressed=true "));
    assert!(line(&out, "line=22 cmd=inspect-typed ").contains(" internal_version=130 "));
    assert!(line(&out, "line=26 cmd=status ").contains("dirty=false changes=0"));
    assert_eq!(out.matches("cmd=typed_misc ").count(), 15, "{out}");
    assert_eq!(
        out.lines()
            .filter(|l| l.starts_with("line=14 cmd=typed_opaque "))
            .count(),
        256,
        "{out}"
    );
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm and SimSettlements.esm"]
fn installed_misc_read_only() {
    let dir = ScratchDir::new("misc-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let fo4 = root.join("Fallout4.esm");
    let sim = root.join("SimSettlements.esm");

    let mut gap_rec = record(b"MISC", 0x0100_0801, 0, &misc_body(b"GapMisc\0", 1, 0));
    gap_rec[20] = 125;
    let mut hedr = sub(
        b"HEDR",
        &[
            0.95f32.to_le_bytes(),
            1u32.to_le_bytes(),
            0x900u32.to_le_bytes(),
        ]
        .concat(),
    );
    hedr.extend(sub(b"MAST", b"Fallout4.esm\0"));
    hedr.extend(sub(b"DATA", &[0; 8]));
    let gap_plugin = [record(b"TES4", 0, 0, &hedr), group(b"MISC", &[gap_rec])].concat();
    let gap_path = dir.path().join("Gap.esp");
    fs::write(&gap_path, gap_plugin).unwrap();

    let script = format!(
        "open \"{}\" \"{}\"\n\
         catalog ns=Fallout4.esm type=MISC local=24A06C\n\
         catalog ns=SimSettlements.esm type=MISC local=0105A6\n\
         catalog type=MISC limit=4\n\
         next\n\
         inspect-typed Fallout4.esm:24A06C\n\
         inspect-typed-version Fallout4.esm:24A06C 0\n\
         compare-typed-versions Fallout4.esm:24A06C 0 0\n\
         inspect-typed Fallout4.esm:1EED33\n\
         inspect-typed-version Fallout4.esm:1EED33 0\n\
         compare-typed-versions Fallout4.esm:1EED33 0 0\n\
         inspect-typed SimSettlements.esm:0105A6\n\
         inspect-typed-version SimSettlements.esm:0105A6 0\n\
         compare-typed-versions SimSettlements.esm:0105A6 0 0\n\
         expect_err set-fact-data 1:0 Fallout4.esm:24A06C DEADBEEF\n\
         close\n\
         open \"{}\" \"{}\"\n\
         inspect-typed Gap.esp:801\n\
         inspect-typed-version Gap.esp:801 0\n\
         status",
        fo4.display(),
        sim.display(),
        fo4.display(),
        gap_path.display()
    );
    let out = run(
        &dir,
        "full-ck-1.11.246",
        &script,
        &[
            "line=2 cmd=catalog status=ok",
            "line=3 cmd=catalog status=ok",
            "line=4 cmd=catalog status=ok",
            "line=5 cmd=next status=ok",
            "line=6 cmd=inspect-typed status=ok",
            "shipment_Copper_large",
            "line=6 cmd=typed_meta decoded_bytes=267 ",
            "line=6 cmd=typed_field tag=EDID index=0 space=file ",
            "len=22 extended=false nul_terminated=true interior_nul=false",
            "line=6 cmd=typed_field tag=OBND index=2 space=file ",
            "len=12 extended=false raw_hex=FAFFF9FF0000060007000100",
            "line=6 cmd=typed_field tag=DATA index=7 space=file ",
            "len=8 extended=false raw_hex=E803000000000000",
            "line=7 cmd=inspect-typed-version status=ok",
            "plugin=fallout4.esm",
            "internal_version=131",
            "compressed=false",
            "payload_len=267",
            "line=8 cmd=typed_version_meta_diff same_version=true plugin_changed=false type_changed=false internal_version_changed=false",
            "line=8 cmd=typed_version_diff kind=misc_v131 any_known_field_different=false edid=same obnd=same data=same",
            "line=9 cmd=inspect-typed status=ok",
            "CharGen_BaseballGlove_PreWar_NoActivate",
            "internal_version=130",
            "payload_len=220",
            "line=9 cmd=typed_meta decoded_bytes=220 ",
            "len=8 extended=false raw_hex=060000000000803F",
            "line=10 cmd=inspect-typed-version status=ok",
            "line=11 cmd=typed_version_diff kind=misc_legacy any_known_field_different=false edid=same obnd=same data=same",
            "line=12 cmd=inspect-typed status=ok",
            "line=12 cmd=typed_meta decoded_bytes=303274 ",
            "line=12 cmd=typed_field tag=EDID index=0 space=file ",
            "len=40 extended=false nul_terminated=true interior_nul=false",
            "line=12 cmd=typed_field tag=OBND index=2 space=file ",
            "len=12 extended=false raw_hex=FAFFF9FF0000060007000100",
            "line=12 cmd=typed_field tag=DATA index=6 space=file ",
            "len=8 extended=false raw_hex=0000000000000000",
            "line=13 cmd=inspect-typed-version status=ok",
            "plugin=simsettlements.esm",
            "payload_len=303274",
            "line=14 cmd=typed_version_diff kind=misc_v131 any_known_field_different=false edid=same obnd=same data=same",
            "NoActiveFile",
            "line=18 cmd=typed_unavailable kind=unsupported_version type=MISC version=125 supported_versions=86,111,112,119,120,126,127,128,129,130,131 reason=typed_inspection_verified_only_for_misc_internal_versions_86_111_112_119_120_126_127_128_129_130_131",
            "line=19 cmd=typed_version_unavailable kind=unsupported_version type=MISC version=125 supported_versions=86,111,112,119,120,126,127,128,129,130,131 reason=typed_inspection_verified_only_for_misc_internal_versions_86_111_112_119_120_126_127_128_129_130_131",
            "dirty=false changes=0",
        ],
    );

    for (n, tag, hex) in [
        (6, "DATA", "E803000000000000"),
        (9, "DATA", "060000000000803F"),
        (12, "DATA", "0000000000000000"),
        (6, "OBND", "FAFFF9FF0000060007000100"),
        (12, "OBND", "FAFFF9FF0000060007000100"),
    ] {
        assert!(line(&out, &format!("line={n} cmd=typed_field tag={tag} "))
            .ends_with(&format!(" raw_hex={hex}")));
    }
    for (n, plugin, version, len) in [
        (7, "fallout4.esm", 131, 267),
        (10, "fallout4.esm", 130, 220),
        (13, "simsettlements.esm", 131, 303274),
    ] {
        let header = line(&out, &format!("line={n} cmd=inspect-typed-version "));
        for token in [
            format!(" plugin={plugin} "),
            format!(" internal_version={version} "),
            format!(" payload_len={len} "),
        ] {
            assert!(header.contains(&token));
        }
    }
    assert!(line(&out, "line=15 expect_err=ok ").contains("NoActiveFile"));
    assert!(line(&out, "line=20 cmd=status ").contains("dirty=false changes=0"));
    let find_catalog_form = |line_prefix: &str| {
        out.lines()
            .find(|l| l.starts_with(line_prefix) && l.contains("cmd=catalog_row "))
            .and_then(|l| {
                l.split_whitespace()
                    .find_map(|tok| tok.strip_prefix("form="))
            })
    };
    let form_24a06c = find_catalog_form("line=2 ").expect("missing catalog row for 0024A06C");
    assert!(matches_form_key(form_24a06c, "Fallout4.esm", 0x0024_A06C));
    let form_0105a6 = find_catalog_form("line=3 ").expect("missing catalog row for 000105A6");
    assert!(matches_form_key(
        form_0105a6,
        "SimSettlements.esm",
        0x0001_05A6
    ));
    assert!(
        out.lines()
            .any(|l| l.starts_with("line=4 cmd=catalog status=ok ") && l.contains("has_more=true")),
        "{out}"
    );
    assert_eq!(out.matches("cmd=typed_misc ").count(), 12, "{out}");
}
