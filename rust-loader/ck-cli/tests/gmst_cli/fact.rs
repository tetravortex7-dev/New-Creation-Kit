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
            old[20] = 124;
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
    let out=run(&dir,"strict","open Base.esm Patch.esp active=Patch.esp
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
        "kind=unsupported_version type=FACT version=124 supported_version=131 reason=fact_internal_version_not_observed",
        "kind=side_unavailable left_available=false right_available=true",
        "WrongFieldWidth",
        "dirty=false changes=0",
    ]);
    for line in out
        .lines()
        .filter(|l| l.starts_with("line=4 ") || l.starts_with("line=5 "))
    {
        assert_eq!(
            line.split_whitespace()
                .filter(|v| matches!(*v, "side=left" | "side=right" | "side=both"))
                .count(),
            1,
            "{line}"
        );
    }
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
            "raw_id=0023766F record_type=FACT internal_version=129",
            "tag=DATA index=1 space=file offset=778305 len=4 extended=false raw_u32=00008000",
            "kind=fact_v131 any_known_field_different=false edid=same data=same",
            "dirty=false changes=0",
        ],
    );
}

#[test]
fn fact_cross_version_cli() {
    let dir = ScratchDir::new("fact-legacy");
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        let mut records = Vec::new();
        for (id, a, b) in [
            (0x810, 40, 130),
            (0x811, 111, 112),
            (0x812, 126, 129),
            (0x813, 129, 131),
            (0x814, 40, 40),
        ] {
            let mut body = [
                sub(b"EDID", b"F\0"),
                sub(b"DATA", &[patch as u8; 4]),
                sub(b"RNAM", &[1; 8]),
            ]
            .concat();
            if patch && (id == 0x811 || id == 0x814) {
                body.extend(sub(b"VEND", &[0; 4]));
            }
            let mut r = record(b"FACT", id, 0, &body);
            r[20] = if patch { b } else { a };
            records.push(r);
        }
        bytes.extend(group(b"FACT", &records));
        fs::write(
            dir.path()
                .join(if patch { "Patch.esp" } else { "Base.esm" }),
            bytes,
        )
        .unwrap();
    }
    let out=run(&dir,"strict","open Base.esm Patch.esp active=Patch.esp
inspect-typed Base.esm:810
compare-typed-versions Base.esm:810 0 1
compare-typed-versions Base.esm:811 0 1
compare-typed-versions Base.esm:812 0 1
compare-typed-versions Base.esm:813 0 1
expect_err inspect-typed-version Base.esm:814 1
status",&[
"internal_version=130","internal_version=40","internal_version_changed=true",
"line=3 cmd=typed_version_diff kind=fact_legacy any_known_field_different=true edid=same data=different_value",
"line=3 cmd=typed_opaque side=right tag=RNAM","vend=added_on_right",
"kind=incompatible_fact_layouts left_version=126 right_version=129 reason=fact_verified_field_sets_differ",
"kind=incompatible_fact_layouts left_version=129 right_version=131",
"UnsupportedFactLayout","dirty=false changes=0"]);
    assert!(!out.contains("kind=fact_v131"));
}
