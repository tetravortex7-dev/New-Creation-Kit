use super::*;

#[test]
fn fact_cli() {
    let dir = ScratchDir::new("fact");
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        let mut body = sub(b"EDID", if patch { b"F" } else { b"F\0" });
        body.extend(sub(b"DATA", &[patch as u8; 4]));
        body.extend(sub(b"CRGR", &[255; 4]));
        body.extend(sub(if patch { b"VENC" } else { b"VEND" }, &[0; 4]));
        body.extend(sub(b"XNAM", &[0; 12]).repeat(2));
        let mut old = record(b"FACT", 0x811, 0, &body);
        if !patch {
            old[20] = 130;
        }
        let bad = if patch {
            sub(b"VEND", &[0; 3])
        } else {
            body.clone()
        };
        bytes.extend(group(
            b"FACT",
            &[
                record(b"FACT", 0x810, 0, &body),
                old,
                record(b"FACT", 0x812, 0, &bad),
            ],
        ));
        fs::write(
            dir.path()
                .join(if patch { "Patch.esp" } else { "Base.esm" }),
            bytes,
        )
        .unwrap();
    }
    run(&dir,"strict","open Base.esm Patch.esp active=Patch.esp
inspect-typed Base.esm:810
inspect-typed-version Base.esm:810 0
compare-typed-versions Base.esm:810 0 1
compare-typed-versions Base.esm:811 0 1
expect_err compare-typed-versions Base.esm:812 0 1
expect_err set-gmst-data 1:0 Base.esm:810 00000001
status",&[
        "line=2 cmd=typed_fact edid_present=true data_present=true crgr_present=true vend_present=false venc_present=true",
        "line=3 cmd=typed_fact edid_present=true data_present=true crgr_present=true vend_present=true venc_present=false",
        "kind=fact_v131 any_known_field_different=true edid=different_value data=different_value crgr=same vend=removed_on_right venc=added_on_right left_opaque_fields=2 right_opaque_fields=2 opaque_fields_compared=false",
        "side=left version_index=0 plugin=base.esm",
        "side=right version_index=1 plugin=patch.esp",
        "kind=unsupported_version type=FACT version=130 supported_version=131",
        "kind=side_unavailable left_available=false right_available=true",
        "WrongFieldWidth",
        "dirty=false changes=0",
    ]);
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm and SimSettlements.esm"]
fn installed_fact_read_only() {
    let dir = ScratchDir::new("fact-installed");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let sim = "SimSettlements.esm";
    let copy = dir.path().join(sim);
    fs::copy(root.join(sim), &copy).unwrap();
    assert_eq!(fs::read(root.join(sim)).unwrap(), fs::read(&copy).unwrap());
    run(
        &dir,
        "full-ck-1.11.246",
        &format!(
            r#"open "{}" SimSettlements.esm
inspect-typed SimSettlements.esm:F050
inspect-typed-version Fallout4.esm:23766F 0
compare-typed-versions Fallout4.esm:24A3E8 0 0
status"#,
            root.join("Fallout4.esm").display()
        ),
        &[
            "kgSIM_VendorFaction_EchoLake_COAWeapons",
            "tag=VENC index=5 space=file offset=94566 len=4 extended=false raw_u32=0100F04D",
            "cmd=typed_opaque tag=FULL index=1 space=file offset=94479 len=35",
            "kind=unsupported_version type=FACT version=129 supported_version=131",
            "kind=fact_v131 any_known_field_different=false edid=same data=same",
            "dirty=false changes=0",
        ],
    );
}
