use super::*;

#[test]
fn avif_scalar_cli() {
    let dir = ScratchDir::new("avif-edit");
    let path = dir.path().join("Mod.esp");
    let mut bytes = editable_mixed_plugin();
    let body = [
        sub(b"EDID", b"Actor\0"),
        sub(b"FULL", b"Text\0"),
        sub(b"DESC", b"\0"),
        sub(b"ANAM", b"Alias\0"),
        sub(b"NAM0", &[0; 4]),
        sub(b"AVFL", &[1; 4]),
        sub(b"NAM1", &[2; 4]),
    ]
    .concat();
    let without_nam1 = &body[..body.len() - 10];
    bytes.extend(group(
        b"AVIF",
        &[
            record(b"AVIF", 0x880, 0, &body),
            record(b"AVIF", 0x881, 0, without_nam1),
        ],
    ));
    fs::write(&path, &bytes).unwrap();
    let script = format!(
        r#"open Mod.esp active=Mod.esp
expect_err set-avif-nam0 1:0 Mod.esp:880 +1234567
expect_err set-avif-nam0 1:0 Mod.esp:880 0x000000
expect_err set-avif-nam0 1:0 Mod.esp:801 00000001
expect_err batch-set-scalars 1:0 Mod.esp:802:DATA=0000000B Mod.esp:881:NAM1=DEADBEEF
gmst-data 1:0 Mod.esp:802
set-avif-avfl 1:0 Mod.esp:880 80000000
expect_err set-avif-nam1 1:0 Mod.esp:880 00000000
expect_err batch-set-scalars 1:1 Mod.esp:880:NAM0=00000001 Mod.esp:880:NAM0=00000002
batch-set-scalars 1:1 Mod.esp:880:NAM0=FFFFFFFF Mod.esp:880:NAM1=7FC01234 Mod.esp:802:DATA=0000000B
changes-all 1:2 scope=avif limit=2
changes-all-next
undo 1:2
set-avif-avfl 1:3 Mod.esp:880 80000000
redo 1:3
revert-form 1:4 Mod.esp:880
avif-nam0 1:5 Mod.esp:880
undo 1:5
revert-all 1:6
undo 1:7
inspect-typed Mod.esp:880
inspect-typed-version Mod.esp:880 0
compare-typed-versions Mod.esp:880 0 0
save_as 1:8 "{0}" saved
save_as_reopen 1:8 "{0}" reopened
avif-nam1 2:0 Mod.esp:880"#,
        dir.path().display()
    );
    let out = run(
        &dir,
        "strict",
        &script,
        &[
            "original_u32=0000000A effective_u32=0000000A pending=false dirty=false changes=0",
            "total=4 matching=3",
            "kind=AVIF.NAM0",
            "kind=AVIF.AVFL",
            "kind=AVIF.NAM1",
            "pending=true dirty=true changes=1",
            "undo_depth=1 redo_depth=1",
            "original_u32=00000000 effective_u32=00000000 pending=false dirty=true changes=1",
            "changed_gmsts=1 changed_avifs=3",
            "original_u32=7FC01234 effective_u32=7FC01234 pending=false dirty=false",
        ],
    );
    assert_eq!(out.matches("raw_u32=7FC01234").count(), 4, "{out}");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let mut expected = bytes;
    for (tag, before, after) in [
        (b"NAM0", 0u32, u32::MAX),
        (b"AVFL", 0x01010101, 0x80000000),
        (b"NAM1", 0x02020202, 0x7fc01234),
        (b"DATA", 10, 11),
    ] {
        let at = expected
            .windows(10)
            .position(|v| v == sub(tag, &before.to_le_bytes()))
            .unwrap()
            + 6;
        expected[at..at + 4].copy_from_slice(&after.to_le_bytes());
    }
    for file in ["saved/Mod.esp", "reopened/Mod.esp"] {
        assert_eq!(fs::read(dir.path().join(file)).unwrap(), expected);
    }
}

#[test]
#[ignore = "requires CK_CLI_DATA with seven masters and SimSettlements.esm"]
fn installed_avif_sim() {
    let dir = ScratchDir::new("sim");
    let root = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let sim = "SimSettlements.esm";
    let original = root.join(sim);
    let copy = dir.path().join(sim);
    fs::copy(&original, &copy).unwrap();
    assert_eq!(fs::read(&original).unwrap(), fs::read(&copy).unwrap());
    let paths = ["Fallout4.esm", "SimSettlements.esm"]
        .map(|n| {
            format!(
                "\"{}\"",
                (if n == sim { copy.clone() } else { root.join(n) }).display()
            )
        })
        .join(" ");
    run(
        &dir,
        "full-ck-1.11.246",
        &format!(
            "open {paths}
inspect-typed SimSettlements.esm:3E1B
expect_err set-avif-avfl 1:0 SimSettlements.esm:3E1B DEADBEEF
status"
        ),
        &[
            "kgSIM_RandomizedClutter",
            "raw_u32=00000400",
            "NoActiveFile",
            "dirty=false changes=0",
        ],
    );

    let data = fs::read(&copy).unwrap();
    let at = 24820688;
    assert_eq!(&data[at - 24..at - 20], b"AVIF");
    let len = u32::from_le_bytes(data[at - 20..at - 16].try_into().unwrap()) as usize;
    let body = &data[at..at + len];
    assert_eq!(&body[len - 20..len - 10], b"AVFL\x04\0\0\x04\0\0");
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
        group(b"AVIF", &[record(b"AVIF", 0x801, 0, body)]),
    ]
    .concat();
    fs::write(dir.path().join("Actor.esp"), &expected).unwrap();
    run(
        &dir,
        "strict",
        &format!(
            r#"open Actor.esp active=Actor.esp
set-avif-avfl 1:0 Actor.esp:801 DEADBEEF
save_as_reopen 1:1 "{}" exported
avif-avfl 2:0 Actor.esp:801"#,
            dir.path().display()
        ),
        &[
            "changed_avifs=1",
            "original_u32=DEADBEEF effective_u32=DEADBEEF pending=false dirty=false",
        ],
    );
    let offset = expected.len() - 14;
    expected[offset..offset + 4].copy_from_slice(&0xdeadbeefu32.to_le_bytes());
    assert_eq!(
        fs::read(dir.path().join("exported/Actor.esp")).unwrap(),
        expected
    );
    assert_eq!(fs::read(original).unwrap(), data);
}
