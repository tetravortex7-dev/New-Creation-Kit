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

fn zlib_deflate_payload(body: &[u8]) -> Vec<u8> {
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

fn npc_body(edid: &[u8], seed: u8, extra_full: usize) -> Vec<u8> {
    let obnd = sample_bytes::<12>(seed);
    let acbs = sample_bytes::<20>(seed.wrapping_add(1));
    let aidt = sample_bytes::<24>(seed.wrapping_add(2));
    let dnam = sample_bytes::<8>(seed.wrapping_add(3));
    let mut body = sub(b"EDID", edid);
    body.extend(sub(b"OBND", &obnd));
    body.extend(sub(b"ACBS", &acbs));
    body.extend(sub(b"SNAM", &[0u8; 8]));
    body.extend(sub(b"AIDT", &aidt));
    for _ in 0..extra_full {
        body.extend(sub(b"FULL", &[0u8; 16]));
    }
    body.extend(sub(b"DATA", &[]));
    body.extend(sub(b"DNAM", &dnam));
    body.extend(sub(b"RNAM", &[0u8; 4]));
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
fn npc_cli() {
    let dir = ScratchDir::new("npc");
    let compressed_flag = ck_format::RECORD_FLAG_COMPRESSED;
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        let body = npc_body(
            if patch { b"NpcA" } else { b"NpcA\0" },
            if patch { 2 } else { 1 },
            if patch { 5 } else { 4 },
        );
        let comp = zlib_deflate_payload(&body);
        assert!(comp.len() < body.len());

        let same_six = npc_body(b"Turret\0", 5, if patch { 7 } else { 4 });
        let same_six_comp = zlib_deflate_payload(&same_six);

        let mut old = record(b"NPC_", 0x811, compressed_flag, &comp);
        if !patch {
            old[20] = 128;
        }
        let mut leg_same = record(b"NPC_", 0x81D, compressed_flag, &same_six_comp);
        if !patch {
            leg_same[20] = 129;
        }
        let mut leg_127 = record(b"NPC_", 0x81E, compressed_flag, &comp);
        leg_127[20] = if patch { 130 } else { 127 };
        let bad_width = if patch {
            zlib_deflate_payload(&[sub(b"EDID", b"W\0"), sub(b"OBND", &[0; 11])].concat())
        } else {
            comp.clone()
        };
        let obnd = sample_bytes::<12>(1);
        let acbs = sample_bytes::<20>(2);
        let aidt = sample_bytes::<24>(3);
        let dnam = sample_bytes::<8>(4);
        let bad_ext =
            zlib_deflate_payload(&[sub(b"EDID", b"X\0"), xxxx_sub(b"OBND", &obnd)].concat());
        let bad_dup_or_ext_legacy = if patch {
            record(
                b"NPC_",
                0x813,
                compressed_flag,
                &zlib_deflate_payload(&[sub(b"EDID", b"D\0"), sub(b"EDID", b"D\0")].concat()),
            )
        } else {
            let mut r = record(b"NPC_", 0x813, compressed_flag, &bad_ext);
            r[20] = 129;
            r
        };
        let bad_missing = zlib_deflate_payload(
            &[
                sub(b"EDID", b"M\0"),
                sub(b"OBND", &obnd),
                sub(b"ACBS", &acbs),
                sub(b"AIDT", &aidt),
                sub(b"DATA", &[]),
            ]
            .concat(),
        );
        let bad_order = zlib_deflate_payload(
            &[
                sub(b"EDID", b"O\0"),
                sub(b"ACBS", &acbs),
                sub(b"OBND", &obnd),
                sub(b"AIDT", &aidt),
                sub(b"DATA", &[]),
                sub(b"DNAM", &dnam),
            ]
            .concat(),
        );
        let bad_framing = zlib_deflate_payload(b"EDI");
        let over_1m = xxxx_sub(b"FULL", &vec![0u8; (1 << 20) - 15]);
        let trunc_opaque = zlib_deflate_payload(&npc_body(b"Many\0", 6, 260));
        let plain = npc_body(b"Plain\0", 8, 1);

        let mut npc_records = vec![
            record(b"NPC_", 0x810, compressed_flag, &comp),
            old,
            record(b"NPC_", 0x812, compressed_flag, &bad_width),
            bad_dup_or_ext_legacy,
            record(b"NPC_", 0x814, compressed_flag, &same_six_comp),
            leg_same,
            leg_127,
        ];
        if !patch {
            npc_records.push(record(b"NPC_", 0x815, compressed_flag, &comp));
            npc_records.push(record(b"NPC_", 0x816, compressed_flag, &bad_ext));
            npc_records.push(record(b"NPC_", 0x817, compressed_flag, &bad_missing));
            npc_records.push(record(b"NPC_", 0x818, compressed_flag, &bad_order));
            npc_records.push(record(b"NPC_", 0x819, compressed_flag, &bad_framing));
            npc_records.push(record(b"NPC_", 0x81A, 0, &over_1m));
            npc_records.push(record(b"NPC_", 0x81B, compressed_flag, &trunc_opaque));
            npc_records.push(record(b"NPC_", 0x81C, 0, &plain));
        }
        bytes.extend(group(b"NPC_", &npc_records));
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
catalog type=NPC_ limit=4
next
next
next
inspect-typed Base.esm:81E
compare-typed-versions Base.esm:81D 0 1
compare-typed-versions Base.esm:81E 0 1
expect_err inspect-typed-version Base.esm:813 0
status",
        &[
            "line=2 cmd=typed_npc edid_present=true obnd_present=true acbs_present=true aidt_present=true data_present=true dnam_present=true",
            "line=3 cmd=typed_npc edid_present=true obnd_present=true acbs_present=true aidt_present=true data_present=true dnam_present=true",
            "tag=OBND index=1 space=decoded",
            "len=12 extended=false raw_hex=",
            "tag=ACBS index=2 space=decoded",
            "len=20 extended=false raw_hex=",
            "tag=AIDT index=4 space=decoded",
            "len=24 extended=false raw_hex=",
            "tag=DATA ",
            "len=0 extended=false raw_hex=",
            "tag=DNAM ",
            "len=8 extended=false raw_hex=",
            "line=4 cmd=typed_version_diff kind=npc_v131 any_known_field_different=true edid=different_value obnd=different_value acbs=different_value aidt=different_value data=same dnam=different_value left_opaque_fields=6 right_opaque_fields=7 opaque_fields_compared=false",
            "line=5 cmd=compare-typed-versions status=ok ",
            "full_record_equality_claimed=false coverage=known_fields_only",
            "line=5 cmd=typed_version_diff kind=npc_v131 any_known_field_different=false edid=same obnd=same acbs=same aidt=same data=same dnam=same left_opaque_fields=6 right_opaque_fields=9 opaque_fields_compared=false",
            "kind=unsupported_version type=NPC_ version=128 supported_versions=127,129,130,131 reason=typed_inspection_verified_only_for_npc_internal_versions_127_129_130_131",
            "kind=side_unavailable left_available=false right_available=true",
            "WrongFieldWidth",
            "DuplicateField",
            "line=9 expect_err=ok error=MalformedRecord type=NPC_ internal_version=131 ",
            "extended_size_not_supported",
            "detail=\"NPC_ v131 does not support XXXX extended size on selected OBND subrecord\"",
            "missing_required_field",
            "unexpected_subrecord_order",
            "MalformedSubrecordFraming",
            "ResultBudgetExceeded requested_bytes=1048577 budget_bytes=1048576",
            "line=14 cmd=typed_meta ",
            "opaque_fields=262 opaque_truncated=true",
            "line=15 cmd=inspect-typed status=ok ",
            "compressed=false",
            "line=15 cmd=typed_field tag=EDID index=0 space=file ",
            "kind=incompatible_record_types left_type=NPC_ right_type=FACT",
            "NotActiveOwnDefinition",
            "line=18 cmd=catalog status=ok",
            "has_more=true",
            "line=21 cmd=next status=ok",
            "has_more=false",
            "line=22 cmd=inspect-typed status=ok ",
            "internal_version=130",
            "line=23 cmd=typed_version_meta_diff same_version=false plugin_changed=true type_changed=false internal_version_changed=true",
            "line=23 cmd=typed_version_diff kind=npc_legacy any_known_field_different=false edid=same obnd=same acbs=same aidt=same data=same dnam=same left_opaque_fields=6 right_opaque_fields=9 opaque_fields_compared=false",
            "line=24 cmd=typed_version_meta_diff same_version=false plugin_changed=true type_changed=false internal_version_changed=true",
            "line=24 cmd=typed_version_diff kind=npc_legacy any_known_field_different=true edid=different_value obnd=different_value acbs=different_value aidt=different_value data=same dnam=different_value",
            "line=25 expect_err=ok error=MalformedRecord type=NPC_ internal_version=129 ",
            "detail=\"NPC_ v129 does not support XXXX extended size on selected OBND subrecord\"",
            "dirty=false changes=0",
        ],
    );
    assert_eq!(out.matches("cmd=typed_npc ").count(), 15, "{out}");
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
fn installed_npc_read_only() {
    let dir = ScratchDir::new("npc-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let fo4 = root.join("Fallout4.esm");
    let sim = root.join("SimSettlements.esm");

    let script = format!(
        "open \"{}\" \"{}\"\n\
         catalog ns=Fallout4.esm type=NPC_ local=24A381\n\
         catalog ns=Fallout4.esm type=NPC_ local=19A7F2\n\
         catalog type=NPC_ limit=4\n\
         next\n\
         inspect-typed Fallout4.esm:24A381\n\
         inspect-typed-version Fallout4.esm:24A381 0\n\
         compare-typed-versions Fallout4.esm:24A381 0 0\n\
         inspect-typed Fallout4.esm:02FB86\n\
         inspect-typed-version Fallout4.esm:02FB86 0\n\
         inspect-typed Fallout4.esm:239FB0\n\
         inspect-typed-version Fallout4.esm:239FB0 0\n\
         compare-typed-versions Fallout4.esm:239FB0 0 0\n\
         inspect-typed Fallout4.esm:240108\n\
         inspect-typed-version Fallout4.esm:240108 0\n\
         inspect-typed Fallout4.esm:19A7F2\n\
         inspect-typed-version Fallout4.esm:19A7F2 0\n\
         inspect-typed-version Fallout4.esm:19A7F2 1\n\
         compare-typed-versions Fallout4.esm:19A7F2 0 1\n\
         expect_err set-fact-data 1:0 Fallout4.esm:19A7F2 DEADBEEF\n\
         status",
        fo4.display(),
        sim.display()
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
            "VRWorkshopShared_WorkshopNPC",
            "line=6 cmd=typed_meta decoded_bytes=1009 ",
            "line=6 cmd=typed_field tag=DNAM index=42 space=decoded offset=913 len=8 extended=false raw_hex=6400320000000100",
            "line=7 cmd=inspect-typed-version status=ok",
            "plugin=fallout4.esm",
            "internal_version=131",
            "compressed=true",
            "payload_len=583",
            "line=7 cmd=typed_field tag=DNAM index=42 space=decoded offset=913 len=8 extended=false raw_hex=6400320000000100",
            "line=8 cmd=typed_version_diff kind=npc_v131 any_known_field_different=false edid=same obnd=same acbs=same aidt=same data=same dnam=same",
            "line=8 cmd=typed_field side=left tag=DNAM index=42 space=decoded offset=913 len=8 extended=false raw_hex=6400320000000100",
            "line=8 cmd=typed_field side=right tag=DNAM index=42 space=decoded offset=913 len=8 extended=false raw_hex=6400320000000100",
            "line=9 cmd=inspect-typed status=ok",
            "EncChildrenOfAtomFaceF01",
            "internal_version=127",
            "payload_len=1042",
            "line=9 cmd=typed_meta decoded_bytes=2173 total_subrecords=103 ",
            "line=9 cmd=typed_field tag=DNAM index=14 space=decoded offset=304 len=8 extended=false raw_hex=3200320000000100",
            "line=10 cmd=inspect-typed-version status=ok",
            "line=10 cmd=typed_field tag=DNAM index=14 space=decoded offset=304 len=8 extended=false raw_hex=3200320000000100",
            "line=11 cmd=inspect-typed status=ok",
            "LvlDeathclaw_LevelGated",
            "internal_version=129",
            "payload_len=553",
            "line=11 cmd=typed_meta decoded_bytes=929 ",
            "line=11 cmd=typed_field tag=DNAM index=24 space=decoded offset=803 len=8 extended=false raw_hex=6702640000000100",
            "line=12 cmd=inspect-typed-version status=ok",
            "line=12 cmd=typed_field tag=DNAM index=24 space=decoded offset=803 len=8 extended=false raw_hex=6702640000000100",
            "line=13 cmd=typed_version_meta_diff same_version=true plugin_changed=false type_changed=false internal_version_changed=false",
            "line=13 cmd=typed_version_diff kind=npc_legacy any_known_field_different=false edid=same obnd=same acbs=same aidt=same data=same dnam=same",
            "line=13 cmd=typed_field side=left tag=DNAM index=24 space=decoded offset=803 len=8 extended=false raw_hex=6702640000000100",
            "line=13 cmd=typed_field side=right tag=DNAM index=24 space=decoded offset=803 len=8 extended=false raw_hex=6702640000000100",
            "line=14 cmd=inspect-typed status=ok",
            "RECheckpoint_LvlBoSScribeField_Defender",
            "internal_version=130",
            "payload_len=383",
            "line=14 cmd=typed_meta decoded_bytes=622 ",
            "line=14 cmd=typed_field tag=DNAM index=20 space=decoded offset=516 len=8 extended=false raw_hex=5000320000000100",
            "line=15 cmd=inspect-typed-version status=ok",
            "line=15 cmd=typed_field tag=DNAM index=20 space=decoded offset=516 len=8 extended=false raw_hex=5000320000000100",
            "line=16 cmd=inspect-typed status=ok",
            "winner_plugin=simsettlements.esm",
            "WorkshopTurretLaser",
            "line=16 cmd=typed_meta decoded_bytes=843 ",
            "line=17 cmd=inspect-typed-version status=ok",
            "version_index=0 plugin=fallout4.esm",
            "winner_version=false",
            "line=17 cmd=typed_meta decoded_bytes=808 ",
            "line=18 cmd=inspect-typed-version status=ok",
            "version_index=1 plugin=simsettlements.esm",
            "winner_version=true",
            "line=18 cmd=typed_meta decoded_bytes=843 ",
            "line=19 cmd=compare-typed-versions status=ok",
            "full_record_equality_claimed=false coverage=known_fields_only",
            "line=19 cmd=typed_version_meta_diff same_version=false plugin_changed=true",
            "line=19 cmd=typed_version_diff kind=npc_v131 any_known_field_different=false edid=same obnd=same acbs=same aidt=same data=same dnam=same",
            "line=19 cmd=typed_version_side side=left version_index=0 plugin=fallout4.esm",
            "line=19 cmd=typed_meta side=left decoded_bytes=808 ",
            "line=19 cmd=typed_version_side side=right version_index=1 plugin=simsettlements.esm",
            "line=19 cmd=typed_meta side=right decoded_bytes=843 ",
            "NoActiveFile",
            "dirty=false changes=0",
        ],
    );

    let find_catalog_form = |line_prefix: &str| {
        out.lines()
            .find(|l| l.starts_with(line_prefix) && l.contains("cmd=catalog_row "))
            .and_then(|l| {
                l.split_whitespace()
                    .find_map(|tok| tok.strip_prefix("form="))
            })
    };
    let form_24a381 = find_catalog_form("line=2 ").expect("missing catalog row for 0024A381");
    assert!(matches_form_key(form_24a381, "Fallout4.esm", 0x0024_A381));
    let form_19a7f2 = find_catalog_form("line=3 ").expect("missing catalog row for 0019A7F2");
    assert!(matches_form_key(form_19a7f2, "Fallout4.esm", 0x0019_A7F2));
    assert!(
        out.lines().any(|l| l.starts_with("line=2 cmd=catalog status=ok ") && l.contains("has_more=false")),
        "{out}"
    );
    assert!(
        out.lines().any(|l| l.starts_with("line=3 cmd=catalog status=ok ") && l.contains("has_more=false")),
        "{out}"
    );
    assert!(
        out.lines()
            .any(|l| l.starts_with("line=4 cmd=catalog status=ok ") && l.contains("has_more=true")),
        "{out}"
    );
    assert!(
        out.lines().any(|l| {
            l.starts_with("line=6 cmd=inspect-typed status=ok ")
                && l.contains("payload_len=583")
                && l.contains("compressed=true")
                && l.contains("internal_version=131")
        }),
        "{out}"
    );
    assert!(
        out.lines().any(|l| {
            l.starts_with("line=19 cmd=typed_version_diff kind=npc_v131 ")
                && l.contains("any_known_field_different=false")
                && l.contains("edid=same obnd=same acbs=same aidt=same data=same dnam=same")
                && l.contains("opaque_fields_compared=false")
        }),
        "{out}"
    );
    assert_eq!(out.matches("cmd=typed_npc ").count(), 17, "{out}");
}
