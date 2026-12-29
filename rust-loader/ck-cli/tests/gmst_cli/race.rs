use super::*;

fn race_data(fill: u8) -> [u8; 200] {
    let mut out = [fill; 200];
    out[0] = 0xDE;
    out[199] = fill ^ 0x5A;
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

fn matches_form_key(form: &str, namespace: &str, local_id: u32) -> bool {
    let Some((ns, hex)) = form.rsplit_once(':') else {
        return false;
    };
    ns.eq_ignore_ascii_case(namespace)
        && hex.len() == 6
        && u32::from_str_radix(hex, 16).ok() == Some(local_id)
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
fn race_cli() {
    let dir = ScratchDir::new("race");
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        let data = race_data(if patch { 2 } else { 1 });
        let mut body = sub(b"EDID", if patch { b"R" } else { b"R\0" });
        body.extend(sub(b"DATA", &data));
        body.extend(sub(b"BOD2", &[0x11, 0x22, 0x33, 0x44]));
        body.extend(sub(if patch { b"UNAM" } else { b"PNAM" }, &[0x01; 4]));
        body.extend(sub(b"ATKD", &[0; 44]).repeat(2));

        let mut old = record(b"RACE", 0x811, 0, &body);
        if !patch {
            old[20] = 130;
        }
        let bad_width = if patch {
            sub(b"DATA", &[0; 199])
        } else {
            body.clone()
        };
        let bad_dup = if patch {
            [sub(b"BOD2", &[0; 4]), sub(b"BOD2", &[1; 4])].concat()
        } else {
            body.clone()
        };
        let mut observed = [
            sub(b"EDID", b"HumanRaceSubGraphData\0"),
            sub(b"DATA", &data),
            sub(b"BOD2", &[0; 4]),
            sub(b"PNAM", &[0; 4]),
            sub(b"UNAM", &[0; 4]),
        ]
        .concat();
        let pad = sub(b"MNAM", &[0u8; 29]);
        for _ in 0..31_233 {
            observed.extend_from_slice(&pad);
        }
        observed.extend_from_slice(&sub(b"ATKD", &vec![0u8; 10_752]));
        assert_eq!(observed.len(), 1_104_177);
        let over_2m = xxxx_sub(b"ATKD", &vec![0u8; (2 << 20) - 15]);

        let mut race_records = vec![
            record(b"RACE", 0x810, 0, &body),
            old,
            record(b"RACE", 0x812, 0, &bad_width),
            record(b"RACE", 0x813, 0, &bad_dup),
        ];
        if !patch {
            race_records.push(record(b"RACE", 0x814, 0, &observed));
            race_records.push(record(b"RACE", 0x815, 0, &body));
            race_records.push(record(b"RACE", 0x816, 0, &over_2m));
        }
        bytes.extend(group(b"RACE", &race_records));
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
compare-typed-versions Base.esm:811 0 1
expect_err compare-typed-versions Base.esm:812 0 1
expect_err inspect-typed Base.esm:813
inspect-typed Base.esm:814
compare-typed-versions Base.esm:814 0 0
compare-typed-versions Base.esm:815 0 1
expect_err inspect-typed Base.esm:816
expect_err set-fact-data 1:0 Base.esm:810 00000001
catalog type=RACE limit=3
next
next
status",
        &[
            "line=2 cmd=typed_race edid_present=true data_present=true bod2_present=true pnam_present=false unam_present=true",
            "line=3 cmd=typed_race edid_present=true data_present=true bod2_present=true pnam_present=true unam_present=false",
            "tag=DATA index=1 space=file",
            "len=200 extended=false raw_hex=DE",
            "tag=BOD2 index=2 space=file",
            "raw_u32=44332211",
            "kind=race_v131 any_known_field_different=true edid=different_value data=different_value bod2=same pnam=removed_on_right unam=added_on_right left_opaque_fields=2 right_opaque_fields=2 opaque_fields_compared=false",
            "kind=race_v131 any_known_field_different=false edid=same data=same bod2=same pnam=same unam=both_absent",
            "kind=unsupported_version type=RACE version=130 supported_version=131 reason=typed_inspection_verified_only_for_internal_version_131",
            "kind=side_unavailable left_available=false right_available=true",
            "WrongFieldWidth",
            "DuplicateField",
            "line=9 cmd=typed_meta decoded_bytes=1104177 total_subrecords=31239 opaque_fields=31234 opaque_truncated=true",
            "line=10 cmd=typed_version_diff kind=race_v131 any_known_field_different=false",
            "kind=incompatible_record_types left_type=RACE right_type=FACT",
            "ResultBudgetExceeded requested_bytes=2097153 budget_bytes=2097152",
            "NotActiveOwnDefinition",
            "line=14 cmd=catalog status=ok",
            "has_more=true",
            "line=16 cmd=next status=ok",
            "has_more=false",
            "dirty=false changes=0",
        ],
    );
    assert_eq!(
        out.lines()
            .filter(|l| l.starts_with("line=9 cmd=typed_opaque "))
            .count(),
        256,
        "{out}"
    );
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm and SimSettlements.esm"]
fn installed_race_read_only() {
    const MAX_DISCOVERY_PAGES: usize = 512;
    let dir = ScratchDir::new("race-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let sim = "SimSettlements.esm";
    let copy = dir.path().join(sim);
    fs::copy(root.join(sim), &copy).unwrap();
    assert_eq!(fs::read(root.join(sim)).unwrap(), fs::read(&copy).unwrap());

    let mut next_calls = 0usize;
    let (forms, exhausted) = loop {
        let mut discovery_script = format!(
            "open \"{}\" SimSettlements.esm\ncatalog type=RACE limit=256 candidates=8192\n",
            root.join("Fallout4.esm").display()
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
        "RACE catalog did not reach has_more=false within {MAX_DISCOVERY_PAGES} next pages"
    );
    let total_versions: usize = forms.iter().map(|(_, v)| *v).sum();
    assert_eq!(total_versions, 49);
    assert!(
        forms
            .iter()
            .any(|(f, _)| matches_form_key(f, "Fallout4.esm", 0x0016_6729)),
        "missing Fallout4.esm:166729 in discovered RACE catalog"
    );
    assert!(
        forms
            .iter()
            .any(|(f, v)| matches_form_key(f, "Fallout4.esm", 0x0003_59F4) && *v >= 2),
        "missing multi-version override Fallout4.esm:0359F4 in discovered RACE catalog"
    );

    let mut script = format!(
        "open \"{}\" SimSettlements.esm\n\
         inspect-typed Fallout4.esm:166729\n\
         inspect-typed-version Fallout4.esm:166729 0\n\
         compare-typed-versions Fallout4.esm:166729 0 0\n\
         inspect-typed Fallout4.esm:0359F4\n\
         inspect-typed-version Fallout4.esm:0359F4 0\n\
         inspect-typed-version Fallout4.esm:0359F4 1\n\
         compare-typed-versions Fallout4.esm:0359F4 0 1\n",
        root.join("Fallout4.esm").display()
    );
    let mut expected_race_lines = 9usize;
    for (form, versions) in &forms {
        script.push_str(&format!("inspect-typed {form}\n"));
        expected_race_lines += 1;
        for idx in 0..*versions {
            script.push_str(&format!("inspect-typed-version {form} {idx}\n"));
            expected_race_lines += 1;
        }
        script.push_str(&format!("compare-typed-versions {form} 0 0\n"));
        expected_race_lines += 2;
        if *versions > 1 {
            script.push_str(&format!(
                "compare-typed-versions {form} 0 {}\n",
                versions - 1
            ));
            expected_race_lines += 2;
        }
    }
    script.push_str("expect_err set-fact-data 1:0 Fallout4.esm:0359F4 DEADBEEF\nstatus");
    let out = run(
        &dir,
        "full-ck-1.11.246",
        &script,
        &[
            "line=2 cmd=inspect-typed status=ok",
            "line=2 cmd=typed_meta decoded_bytes=1104177 total_subrecords=31239",
            "HumanRaceSubGraphData",
            "line=4 cmd=typed_version_diff kind=race_v131 any_known_field_different=false",
            "line=5 cmd=inspect-typed status=ok",
            "form=fallout4.esm:0359F4",
            "winner_plugin=simsettlements.esm",
            "HandyRace",
            "line=6 cmd=inspect-typed-version status=ok",
            "version_index=0 plugin=fallout4.esm",
            "winner_version=false",
            "line=7 cmd=inspect-typed-version status=ok",
            "version_index=1 plugin=simsettlements.esm",
            "winner_version=true",
            "line=8 cmd=compare-typed-versions status=ok",
            "full_record_equality_claimed=false coverage=known_fields_only",
            "line=8 cmd=typed_version_meta_diff same_version=false plugin_changed=true",
            "line=8 cmd=typed_version_diff kind=race_v131 any_known_field_different=false edid=same data=same bod2=same pnam=same unam=same",
            "line=8 cmd=typed_version_side side=left version_index=0 plugin=fallout4.esm",
            "line=8 cmd=typed_version_side side=right version_index=1 plugin=simsettlements.esm",
            "cmd=typed_race edid_present=true data_present=true bod2_present=true pnam_present=true unam_present=true",
            "len=200 extended=false raw_hex=",
            "opaque_truncated=true",
            "NoActiveFile",
            "dirty=false changes=0",
        ],
    );
    assert!(
        out.lines().any(|l| {
            l.starts_with("line=8 cmd=compare-typed-versions status=ok ")
                && l.contains("form=fallout4.esm:0359F4")
                && l.contains("full_record_equality_claimed=false")
                && l.contains("coverage=known_fields_only")
        }),
        "{out}"
    );
    assert!(
        out.lines().any(|l| {
            l.starts_with("line=8 cmd=typed_version_diff kind=race_v131 ")
                && l.contains("any_known_field_different=false")
                && l.contains("edid=same data=same bod2=same pnam=same unam=same")
                && l.contains("opaque_fields_compared=false")
        }),
        "{out}"
    );
    assert!(
        out.lines().any(
            |l| l.starts_with("line=8 cmd=typed_version_side side=left ")
                && l.contains("plugin=fallout4.esm")
                && l.contains("winner_version=false")
        ),
        "{out}"
    );
    assert!(
        out.lines().any(
            |l| l.starts_with("line=8 cmd=typed_version_side side=right ")
                && l.contains("plugin=simsettlements.esm")
                && l.contains("winner_version=true")
        ),
        "{out}"
    );
    assert_eq!(out.matches("cmd=typed_race ").count(), expected_race_lines);
}
