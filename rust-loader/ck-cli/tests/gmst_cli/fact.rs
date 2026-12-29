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
expect_err set-fact-data 1:0 SimSettlements.esm:F050 DEADBEEF
status"#,
            root.join("Fallout4.esm").display()
        ),
        &[
            "NoActiveFile",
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

#[test]
fn fact_data_edit() {
    let dir = ScratchDir::new("fact-edit");
    let path = dir.path().join("Mod.esp");
    let mut bytes = editable_mixed_plugin();
    let body = [
        sub(b"EDID", b"TestFaction\0"),
        sub(b"FULL", b"Test\0"),
        sub(b"XNAM", &[0xaa; 12]).repeat(42),
        sub(b"DATA", &[0x56; 4]),
        sub(b"CRGR", &[1; 4]),
        sub(b"CRVA", &[2; 20]),
        sub(b"VEND", &[3; 4]),
        sub(b"VENC", &[4; 4]),
        sub(b"VENV", &[5; 12]),
        sub(b"PLVD", &[6; 16]),
    ]
    .concat();
    let mut legacy = record(b"FACT", 0x881, 0, &body);
    legacy[20] = 129;
    bytes.extend(group(b"FACT", &[record(b"FACT", 0x880, 0, &body), legacy]));
    fs::write(&path, &bytes).unwrap();
    let script = format!(
        r#"open Mod.esp active=Mod.esp
expect_err set-fact-data 1:0 Mod.esp:880 +1234567
expect_err set-fact-data 1:0 Mod.esp:880 0x123456
expect_err set-fact-data 1:0 Mod.esp:802 FFFFFFFF
expect_err set-fact-data 1:0 Mod.esp:881 FFFFFFFF
expect_err batch-set-scalars 1:0 Mod.esp:880:DATA=00000001
expect_err batch-set-scalars 1:0 Mod.esp:880:FACT.DATA=00000001 Mod.esp:880:FACT.DATA=00000001
expect_err batch-set-scalars 1:0 Mod.esp:880:FACT.DATA=00000001 Mod.esp:881:FACT.DATA=00000001
fact-data 1:0 Mod.esp:880
set-fact-data 1:0 Mod.esp:880 FFFFFFFF
expect_err set-fact-data 1:0 Mod.esp:880 00000000
batch-set-scalars 1:1 Mod.esp:880:FACT.DATA=FEDCBA98 Mod.esp:802:DATA=0000000B
changes-all 1:2 limit=1
changes-all-next
changes-all 1:2 scope=fact
undo 1:2
set-fact-data 1:3 Mod.esp:880 FFFFFFFF
redo 1:3
revert-form 1:4 Mod.esp:880
fact-data 1:5 Mod.esp:880
undo 1:5
revert-all 1:6
undo 1:7
undo 1:8 2
redo 1:9 2
inspect-typed Mod.esp:880
inspect-typed-version Mod.esp:880 0
compare-typed-versions Mod.esp:880 0 0
save_as 1:10 "{0}" saved
save_as_reopen 1:10 "{0}" reopened
fact-data 2:0 Mod.esp:880"#,
        dir.path().display()
    );
    let out = run(
        &dir,
        "strict",
        &script,
        &[
            "DuplicateScalar",
            "edit_sequence=9 steps=2 dirty=false changes=0 undo_depth=0 redo_depth=3",
            "edit_sequence=10 steps=2 dirty=true changes=2 undo_depth=2 redo_depth=1",
            "original_u32=56565656 effective_u32=56565656 pending=false dirty=false changes=0",
            "total=2 matching=1",
            "kind=FACT.DATA",
            "undo_depth=1 redo_depth=1",
            "original_u32=56565656 effective_u32=56565656 pending=false dirty=true changes=1",
            "changed_gmsts=1 changed_facts=1",
            "original_u32=FEDCBA98 effective_u32=FEDCBA98 pending=false dirty=false",
        ],
    );
    assert_eq!(out.matches("raw_u32=FEDCBA98").count(), 4, "{out}");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    for (before, after) in [(0x56565656u32, 0xfedcba98u32), (10, 11)] {
        let field = sub(b"DATA", &before.to_le_bytes());
        let at = bytes.windows(10).position(|v| v == field).unwrap() + 6;
        bytes[at..at + 4].copy_from_slice(&after.to_le_bytes());
    }
    for file in ["saved/Mod.esp", "reopened/Mod.esp"] {
        assert_eq!(fs::read(dir.path().join(file)).unwrap(), bytes);
    }
}

#[test]
#[ignore = "requires CK_CLI_DATA with SimSettlements.esm"]
fn installed_fact_body_in_temporary_esp() {
    let dir = ScratchDir::new("fact-copy");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let original = root.join("SimSettlements.esm");
    let data = fs::read(&original).unwrap();
    let at = 94427;
    assert_eq!(&data[at - 24..at - 16], b"FACT\xb7\0\0\0");
    assert_eq!(&data[at - 4..at - 2], &131u16.to_le_bytes());
    let body = &data[at..at + 183];
    assert_eq!(&body[87..97], b"DATA\x04\0\0\x40\0\0");
    let header = sub(
        b"HEDR",
        &[
            1.0f32.to_le_bytes(),
            1u32.to_le_bytes(),
            0x900u32.to_le_bytes(),
        ]
        .concat(),
    );
    let mut expected = [
        record(b"TES4", 0, 0, &header),
        group(b"FACT", &[record(b"FACT", 0x801, 0, body)]),
    ]
    .concat();
    let path = dir.path().join("Faction.esp");
    fs::write(&path, &expected).unwrap();
    run(
        &dir,
        "strict",
        &format!(
            r#"open Faction.esp active=Faction.esp
set-fact-data 1:0 Faction.esp:801 DEADBEEF
save_as_reopen 1:1 "{}" exported
fact-data 2:0 Faction.esp:801"#,
            dir.path().display()
        ),
        &[
            "original_u32=00004000 effective_u32=DEADBEEF",
            "changed_facts=1",
            "original_u32=DEADBEEF effective_u32=DEADBEEF pending=false dirty=false",
        ],
    );
    assert_eq!(fs::read(path).unwrap(), expected);
    let offset = expected.len() - body.len() + 93;
    expected[offset..offset + 4].copy_from_slice(&0xdeadbeefu32.to_le_bytes());
    assert_eq!(
        fs::read(dir.path().join("exported/Faction.esp")).unwrap(),
        expected
    );
    assert_eq!(fs::read(original).unwrap(), data);
}
