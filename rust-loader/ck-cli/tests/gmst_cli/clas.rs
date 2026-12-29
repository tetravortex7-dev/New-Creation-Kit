use super::*;

fn clas_prps(len: usize, seed: u8) -> Vec<u8> {
    let mut out = vec![seed; len];
    out[0] = 0xAB;
    out[len - 1] = seed ^ 0x3C;
    out
}

fn clas_data(seed: u8) -> [u8; 8] {
    let mut out = [seed; 8];
    out[0] = 0xCD;
    out[7] = seed ^ 0x55;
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

fn parse_catalog_discovery(out: &str) -> (Vec<(String, usize)>, usize, usize, bool) {
    let mut forms = Vec::new();
    let mut total_forms = 0usize;
    let mut next_pos = 0usize;
    let mut exhausted = None;
    for line in out.lines() {
        if line.contains("cmd=catalog ") || line.contains("cmd=next ") {
            for tok in line.split_whitespace() {
                if let Some(val) = tok.strip_prefix("total_forms=") {
                    if let Ok(n) = val.parse::<usize>() {
                        total_forms = n;
                    }
                } else if let Some(val) = tok.strip_prefix("next=") {
                    if let Ok(n) = val.parse::<usize>() {
                        next_pos = n;
                    }
                } else if let Some(val) = tok.strip_prefix("has_more=") {
                    exhausted = Some(val == "false");
                }
            }
        }
        if !line.contains("cmd=catalog_row ") {
            continue;
        }
        let form = line
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("form="));
        let versions = line
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("versions="))
            .and_then(|v| v.parse::<usize>().ok());
        if let (Some(form), Some(versions)) = (form, versions) {
            forms.push((form.to_owned(), versions));
        }
    }
    (forms, total_forms, next_pos, exhausted.unwrap_or(false))
}

#[test]
fn clas_cli() {
    let dir = ScratchDir::new("clas");
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        let prps = clas_prps(if patch { 64 } else { 56 }, if patch { 2 } else { 1 });
        let data = clas_data(if patch { 2 } else { 1 });
        let mut body = sub(b"EDID", if patch { b"ClassA" } else { b"ClassA\0" });
        if !patch {
            body.extend(sub(b"FULL", &[0x11, 0x22, 0x33, 0x44]));
        }
        body.extend(sub(b"DESC", &[0x55, 0x66, 0x77, 0x88]));
        body.extend(sub(b"PRPS", &prps));
        body.extend(sub(b"DATA", &data));

        let no_full = [
            sub(b"EDID", b"NoFull\0"),
            sub(b"DESC", &[0x01, 0x00, 0x00, 0x00]),
            sub(b"PRPS", &clas_prps(56, 3)),
            sub(b"DATA", &clas_data(3)),
        ]
        .concat();

        let mut old = record(b"CLAS", 0x811, 0, &body);
        if !patch {
            old[20] = 130;
        }
        let bad_width = if patch {
            [
                sub(b"EDID", b"BadW\0"),
                sub(b"DESC", &[0; 4]),
                sub(b"PRPS", &[0; 60]),
                sub(b"DATA", &data),
            ]
            .concat()
        } else {
            body.clone()
        };
        let bad_dup = if patch {
            [
                sub(b"EDID", b"BadD\0"),
                sub(b"DESC", &[0; 4]),
                sub(b"DESC", &[1; 4]),
                sub(b"PRPS", &prps),
                sub(b"DATA", &data),
            ]
            .concat()
        } else {
            body.clone()
        };
        let bad_ext = [
            sub(b"EDID", b"BadX\0"),
            sub(b"DESC", &[0; 4]),
            xxxx_sub(b"PRPS", &clas_prps(56, 1)),
            sub(b"DATA", &data),
        ]
        .concat();
        let bad_missing = [
            sub(b"EDID", b"BadM\0"),
            sub(b"DESC", &[0; 4]),
            sub(b"PRPS", &clas_prps(56, 1)),
        ]
        .concat();
        let bad_order = [
            sub(b"EDID", b"BadO\0"),
            sub(b"DESC", &[0; 4]),
            sub(b"FULL", &[1; 4]),
            sub(b"PRPS", &clas_prps(56, 1)),
            sub(b"DATA", &data),
        ]
        .concat();
        let bad_tag = [no_full.clone(), sub(b"ZZZZ", &[0; 4])].concat();
        let over_1m = xxxx_sub(b"DATA", &vec![0u8; (1 << 20) - 15]);

        let mut clas_records = vec![
            record(b"CLAS", 0x810, 0, &body),
            old,
            record(b"CLAS", 0x812, 0, &bad_width),
            record(b"CLAS", 0x813, 0, &bad_dup),
        ];
        if !patch {
            clas_records.push(record(b"CLAS", 0x814, 0, &no_full));
            clas_records.push(record(b"CLAS", 0x815, 0, &body));
            clas_records.push(record(b"CLAS", 0x816, 0, &bad_ext));
            clas_records.push(record(b"CLAS", 0x817, 0, &bad_missing));
            clas_records.push(record(b"CLAS", 0x818, 0, &bad_order));
            clas_records.push(record(b"CLAS", 0x819, 0, &bad_tag));
            clas_records.push(record(b"CLAS", 0x81A, 0, &over_1m));
        }
        bytes.extend(group(b"CLAS", &clas_records));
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
compare-typed-versions Base.esm:810 0 0
compare-typed-versions Base.esm:814 0 0
compare-typed-versions Base.esm:811 0 1
expect_err compare-typed-versions Base.esm:812 0 1
expect_err inspect-typed Base.esm:813
expect_err inspect-typed Base.esm:816
expect_err inspect-typed Base.esm:817
expect_err inspect-typed Base.esm:818
expect_err inspect-typed Base.esm:819
expect_err inspect-typed Base.esm:81A
compare-typed-versions Base.esm:815 0 1
expect_err set-fact-data 1:0 Base.esm:810 00000001
catalog type=CLAS limit=4
next
next
status",
        &[
            "line=2 cmd=typed_clas edid_present=true full_present=false desc_present=true prps_present=true data_present=true",
            "line=3 cmd=typed_clas edid_present=true full_present=true desc_present=true prps_present=true data_present=true",
            "tag=FULL index=1 space=file",
            "raw_u32=44332211",
            "tag=DESC index=1 space=file",
            "raw_u32=88776655",
            "tag=PRPS index=2 space=file",
            "len=64 extended=false raw_hex=AB",
            "tag=DATA index=3 space=file",
            "len=8 extended=false raw_hex=CD",
            "line=4 cmd=typed_version_diff kind=clas_v131 any_known_field_different=true edid=different_value full=removed_on_right desc=same prps=different_value data=different_value left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false",
            "line=5 cmd=typed_version_diff kind=clas_v131 any_known_field_different=false edid=same full=same desc=same prps=same data=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false",
            "line=6 cmd=typed_version_diff kind=clas_v131 any_known_field_different=false edid=same full=both_absent desc=same prps=same data=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false",
            "kind=unsupported_version type=CLAS version=130 supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131",
            "kind=side_unavailable left_available=false right_available=true",
            "WrongFieldWidth",
            "DuplicateField",
            "extended_size_not_supported",
            "missing_required_field",
            "unexpected_subrecord_order",
            "unexpected_subrecord_tag",
            "ResultBudgetExceeded requested_bytes=1048577 budget_bytes=1048576",
            "kind=incompatible_record_types left_type=CLAS right_type=FACT",
            "NotActiveOwnDefinition",
            "line=17 cmd=catalog status=ok",
            "has_more=true",
            "line=19 cmd=next status=ok",
            "has_more=false",
            "dirty=false changes=0",
        ],
    );
    assert_eq!(out.matches("cmd=typed_clas ").count(), 10, "{out}");
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm and DLCNukaWorld.esm"]
fn installed_clas_read_only() {
    const MAX_DISCOVERY_PAGES: usize = 512;
    let dir = ScratchDir::new("clas-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let fo4 = root.join("Fallout4.esm");
    let nuka = root.join("DLCNukaWorld.esm");

    let mut next_calls = 0usize;
    let (forms, exhausted) = loop {
        let mut discovery_script = format!(
            "open \"{}\" \"{}\"\ncatalog type=CLAS limit=256 candidates=8192\n",
            fo4.display(),
            nuka.display()
        );
        for _ in 0..next_calls {
            discovery_script.push_str("next\n");
        }
        let discovery = run(
            &dir,
            "full-ck-1.11.246",
            &discovery_script,
            &["cmd=catalog status=ok"],
        );
        let (rows, total_forms, next_pos, done) = parse_catalog_discovery(&discovery);
        if done || next_calls >= MAX_DISCOVERY_PAGES {
            break (rows, done);
        }
        let step = total_forms.saturating_sub(next_pos).div_ceil(8_192).max(1);
        next_calls = next_calls.saturating_add(step).min(MAX_DISCOVERY_PAGES);
    };
    assert!(
        exhausted,
        "CLAS catalog did not reach has_more=false within {MAX_DISCOVERY_PAGES} next pages"
    );
    let total_versions: usize = forms.iter().map(|(_, v)| *v).sum();
    assert_eq!(total_versions, 32);
    for (form, _) in &forms {
        let (ns, hex) = form.rsplit_once(':').unwrap();
        assert!(
            ns.eq_ignore_ascii_case("Fallout4.esm") || ns.eq_ignore_ascii_case("DLCNukaWorld.esm"),
            "{form}"
        );
        assert_eq!(hex.len(), 6, "{form}");
    }

    let mut script = format!("open \"{}\" \"{}\"\n", fo4.display(), nuka.display());
    let mut version_lines = Vec::new();
    let mut compare_lines = Vec::new();
    let mut line_no = 2usize;
    let mut expected_clas_lines = 0usize;
    for (form, versions) in &forms {
        script.push_str(&format!("inspect-typed {form}\n"));
        line_no += 1;
        expected_clas_lines += 1;
        for idx in 0..*versions {
            script.push_str(&format!("inspect-typed-version {form} {idx}\n"));
            version_lines.push(line_no);
            line_no += 1;
            expected_clas_lines += 1;
        }
        script.push_str(&format!("compare-typed-versions {form} 0 0\n"));
        compare_lines.push(line_no);
        line_no += 1;
        expected_clas_lines += 2;
        if *versions > 1 {
            script.push_str(&format!(
                "compare-typed-versions {form} 0 {}\n",
                versions - 1
            ));
            line_no += 1;
            expected_clas_lines += 2;
        }
    }
    let first_form = &forms[0].0;
    script.push_str(&format!(
        "expect_err set-fact-data 1:0 {first_form} DEADBEEF\nstatus"
    ));
    let out = run(
        &dir,
        "full-ck-1.11.246",
        &script,
        &["NoActiveFile", "dirty=false changes=0"],
    );

    assert_eq!(out.matches("cmd=typed_clas ").count(), expected_clas_lines);
    let mut fo4_versions = 0usize;
    let mut nuka_versions = 0usize;
    let mut with_full = 0usize;
    let mut without_full = 0usize;
    let mut prps_56 = 0usize;
    let mut prps_64 = 0usize;
    let mut desc_4 = 0usize;
    let mut data_8 = 0usize;
    let mut meta_zero_opaque = 0usize;
    for line in out.lines() {
        let Some(num) = line
            .strip_prefix("line=")
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse::<usize>().ok())
        else {
            continue;
        };
        if version_lines.contains(&num) {
            assert!(!line.contains("extended=true"), "{line}");
            if line.contains("cmd=inspect-typed-version status=ok ") {
                assert!(
                    line.contains("record_type=CLAS internal_version=131 ")
                        && line.contains("compressed=false "),
                    "{line}"
                );
                if line.contains("plugin=fallout4.esm ") {
                    fo4_versions += 1;
                } else if line.contains("plugin=dlcnukaworld.esm ") {
                    nuka_versions += 1;
                }
            } else if line.contains("cmd=typed_clas ") {
                if line.contains("full_present=true") {
                    with_full += 1;
                } else if line.contains("full_present=false") {
                    without_full += 1;
                }
            } else if line.contains("cmd=typed_meta ")
                && line.contains("opaque_fields=0 opaque_truncated=false")
            {
                meta_zero_opaque += 1;
            } else if line.contains("cmd=typed_field tag=PRPS ") {
                if line.contains("len=56 ") {
                    prps_56 += 1;
                } else if line.contains("len=64 ") {
                    prps_64 += 1;
                }
            } else if line.contains("cmd=typed_field tag=DESC ") && line.contains("len=4 ") {
                desc_4 += 1;
            } else if line.contains("cmd=typed_field tag=DATA ") && line.contains("len=8 ") {
                data_8 += 1;
            }
        }
    }
    assert_eq!(fo4_versions, 31);
    assert_eq!(nuka_versions, 1);
    assert_eq!(with_full, 31);
    assert_eq!(without_full, 1);
    assert_eq!(prps_56, 30);
    assert_eq!(prps_64, 2);
    assert_eq!(desc_4, 32);
    assert_eq!(data_8, 32);
    assert_eq!(meta_zero_opaque, 32);

    let mut cmp_same_full = 0usize;
    let mut cmp_absent_full = 0usize;
    let mut cmp_header_ok = 0usize;
    for line in out.lines() {
        let Some(num) = line
            .strip_prefix("line=")
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse::<usize>().ok())
        else {
            continue;
        };
        if compare_lines.contains(&num) {
            if line.contains("cmd=compare-typed-versions status=ok ")
                && line.contains("full_record_equality_claimed=false coverage=known_fields_only")
            {
                cmp_header_ok += 1;
            } else if line.contains(
                "cmd=typed_version_diff kind=clas_v131 any_known_field_different=false edid=same ",
            ) && line.contains("desc=same prps=same data=same left_opaque_fields=0 right_opaque_fields=0 opaque_fields_compared=false")
            {
                if line.contains("full=same ") {
                    cmp_same_full += 1;
                } else if line.contains("full=both_absent ") {
                    cmp_absent_full += 1;
                }
            }
        }
    }
    assert_eq!(cmp_header_ok, forms.len());
    assert_eq!(cmp_same_full + cmp_absent_full, forms.len());
    if forms.len() == 32 {
        assert_eq!(cmp_same_full, 31);
        assert_eq!(cmp_absent_full, 1);
    }
}
