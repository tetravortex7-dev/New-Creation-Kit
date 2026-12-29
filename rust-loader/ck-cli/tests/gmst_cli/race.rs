use super::*;

fn race_data(fill: u8) -> [u8; 200] {
    let mut out = [fill; 200];
    out[0] = 0xDE;
    out[199] = fill ^ 0x5A;
    out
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
        let mut big = [
            sub(b"EDID", b"BigRace\0"),
            sub(b"DATA", &data),
            sub(b"BOD2", &[0; 4]),
            sub(b"PNAM", &[0; 4]),
            sub(b"UNAM", &[0; 4]),
        ]
        .concat();
        big.extend(sub(b"MNAM", &[]).repeat(8_995));

        let mut race_records = vec![
            record(b"RACE", 0x810, 0, &body),
            old,
            record(b"RACE", 0x812, 0, &bad_width),
            record(b"RACE", 0x813, 0, &bad_dup),
        ];
        if !patch {
            race_records.push(record(b"RACE", 0x814, 0, &big));
            race_records.push(record(b"RACE", 0x815, 0, &body));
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
compare-typed-versions Base.esm:815 0 1
expect_err set-fact-data 1:0 Base.esm:810 00000001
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
            "line=9 cmd=typed_meta",
            "total_subrecords=9000 opaque_fields=8995 opaque_truncated=true",
            "kind=incompatible_record_types left_type=RACE right_type=FACT",
            "NotActiveOwnDefinition",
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
    let dir = ScratchDir::new("race-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let sim = "SimSettlements.esm";
    let copy = dir.path().join(sim);
    fs::copy(root.join(sim), &copy).unwrap();
    assert_eq!(fs::read(root.join(sim)).unwrap(), fs::read(&copy).unwrap());
    let discovery = run(
        &dir,
        "full-ck-1.11.246",
        &format!(
            r#"open "{}" SimSettlements.esm
catalog type=RACE limit=100"#,
            root.join("Fallout4.esm").display()
        ),
        &["cmd=catalog status=ok"],
    );
    let mut forms = Vec::new();
    let mut total_versions = 0usize;
    for line in discovery.lines() {
        if !line.contains("cmd=catalog_row ") {
            continue;
        }
        if let Some(form) = line
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("form="))
        {
            forms.push(form.to_owned());
        }
        if let Some(versions) = line
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("versions="))
            .and_then(|v| v.parse::<usize>().ok())
        {
            total_versions += versions;
        }
    }
    assert_eq!(total_versions, 49);
    let mut script = format!(
        "open \"{}\" SimSettlements.esm\n",
        root.join("Fallout4.esm").display()
    );
    for form in &forms {
        script.push_str(&format!("inspect-typed {form}\n"));
        script.push_str(&format!("inspect-typed-version {form} 0\n"));
        script.push_str(&format!("compare-typed-versions {form} 0 0\n"));
    }
    script.push_str(&format!(
        "expect_err set-fact-data 1:0 {} DEADBEEF\n",
        forms[0]
    ));
    script.push_str("status");
    let out = run(
        &dir,
        "full-ck-1.11.246",
        &script,
        &[
            "cmd=typed_race edid_present=true data_present=true bod2_present=true pnam_present=true unam_present=true",
            "len=200 extended=false raw_hex=",
            "kind=race_v131 any_known_field_different=false edid=same data=same bod2=same pnam=same unam=same",
            "opaque_truncated=true",
            "NoActiveFile",
            "dirty=false changes=0",
        ],
    );
    assert_eq!(out.matches("cmd=typed_race ").count(), forms.len() * 4);
}
