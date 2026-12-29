#[path = "gmst_cli/avif_edit.rs"]
mod avif_edit;
#[path = "gmst_cli/clas.rs"]
mod clas;
#[path = "gmst_cli/fact.rs"]
mod fact;
#[path = "gmst_cli/misc.rs"]
mod misc;
#[path = "gmst_cli/npc.rs"]
mod npc;
#[path = "gmst_cli/race.rs"]
mod race;
#[path = "gmst_cli/stat.rs"]
mod stat;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "gmst_cli/scratch.rs"]
mod scratch;
use scratch::ScratchDir;

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn record(tag: &[u8; 4], id: u32, flags: u32, body: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

fn group(label: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.iter().flat_map(|r| r.iter().copied()).collect();
    [
        b"GRUP".as_slice(),
        &((24 + body.len()) as u32).to_le_bytes(),
        label.as_slice(),
        &[0; 12],
        &body,
    ]
    .concat()
}

fn plugin(patch: bool) -> Vec<u8> {
    let mut header = sub(
        b"HEDR",
        &[
            0.95f32.to_le_bytes(),
            4u32.to_le_bytes(),
            0x900u32.to_le_bytes(),
        ]
        .concat(),
    );
    if patch {
        header.extend(sub(b"MAST", b"Base.esm\0"));
        header.extend(sub(b"DATA", &[0; 8]));
    }
    let setting = |id, name: &[u8], value: &[u8]| {
        record(
            b"GMST",
            id,
            0,
            &[
                sub(b"EDID", name),
                sub(b"DATA", value),
                sub(b"ZZZZ", &[patch as u8]),
            ]
            .concat(),
        )
    };
    let records = [
        setting(0x801, b"fZero\0", &[0, 0, 0, if patch { 128 } else { 0 }]),
        setting(
            0x802,
            if patch { b"iTest\0" } else { b"uTest\0" },
            &[255; 4],
        ),
        setting(0x803, b"sText\0", if patch { b"ab\0" } else { b"ac\0" }),
        setting(0x804, b"fBad\0", &[0; 3]),
    ];
    [
        record(b"TES4", 0, u32::from(!patch), &header),
        group(b"GMST", &records),
    ]
    .concat()
}

fn line<'a>(out: &'a str, start: &str) -> &'a str {
    let mut lines = out.lines().filter(|l| l.starts_with(start));
    let value = lines
        .next()
        .unwrap_or_else(|| panic!("missing {start} in {out}"));
    assert!(lines.next().is_none(), "duplicate {start}");
    value
}

fn run(dir: &ScratchDir, profile: &str, script: &str, expected: &[&str]) -> String {
    fs::write(dir.path().join("read.txt"), script).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir.path())
        .args(["--profile", profile, "--document-script", "read.txt"])
        .output()
        .unwrap();
    let out = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{out}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for marker in expected {
        assert!(out.contains(marker), "missing {marker} in {out}");
    }
    out
}

#[test]
fn gmst_cli() {
    let dir = ScratchDir::new("synthetic");
    fs::write(dir.path().join("Base.esm"), plugin(false)).unwrap();
    fs::write(dir.path().join("Patch.esp"), plugin(true)).unwrap();
    let script = "open active=Patch.esp Base.esm Patch.esp
select Base.esm:801
inspect-typed
inspect-typed-version 1:0 Base.esm:801 0
compare-typed-versions Base.esm:801 0 1
compare-typed-versions Base.esm:802 0 1
compare-typed-versions Base.esm:803 0 1
expect_err inspect-typed Base.esm:804
expect_err inspect-typed-version Base.esm:801 2
expect_err compare-typed-versions 9:9 Base.esm:801 0 1
status";
    let expected = [
        "cmd=typed_gmst edid_present=true data_present=true",
        "line=3 cmd=typed_field tag=DATA index=1 space=file",
        "kind=gmst_v131 any_known_field_different=true edid=same data=different_value",
        "left_opaque_fields=1 right_opaque_fields=1 opaque_fields_compared=false",
        "kind=gmst_v131 any_known_field_different=true edid=different_value data=different_value",
        "kind=integer_i raw_u32=FFFFFFFF",
        "kind=integer_u raw_u32=FFFFFFFF",
        "kind=unsupported raw_hex=616200",
        "kind=unsupported raw_hex=616300",
        "error=MalformedRecord",
        "error=InvalidSelection",
        "error=StaleRevision",
        "retained_edit_sequence=0 retained_dirty=false",
    ];
    let out = run(&dir, "strict", script, &expected);
    for (line, value) in [(3, "80000000"), (4, "00000000")] {
        assert!(
            out.lines().any(|row| row
                .starts_with(&format!("line={line} cmd=typed_field tag=DATA "))
                && row.contains(&format!("kind=float raw_bits={value}"))),
            "{out}"
        );
    }
    assert_eq!(out.matches("edid=same data=different_value").count(), 2);
}

#[test]
#[ignore = "requires installed Fallout4.esm via CK_CLI_DATA"]
fn installed_gmst_read_only() {
    let path = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let dir = ScratchDir::new("installed");
    run(
        &dir,
        "full-ck-1.11.246",
        &format!(
            r#"open "{}"
inspect-typed Fallout4.esm:249F4B
inspect-typed-version Fallout4.esm:249F4B 0
compare-typed-versions Fallout4.esm:249F4B 0 0
inspect-typed Fallout4.esm:24A4D1
inspect-typed Fallout4.esm:23FC9D
compare-typed-versions Fallout4.esm:23FC9D 0 0"#,
            path.display()
        ),
        &[
            "fDiffMultLegendaryChance_TSV",
            "kind=float raw_bits=3FC00000 f32_view=1.5",
            "kind=gmst_v131 any_known_field_different=false edid=same data=same",
            "kind=unsupported raw_hex=D56C0300",
            "kind=unsupported_version type=GMST version=130 supported_version=131",
            "kind=side_unavailable left_available=false right_available=false",
        ],
    );
}

fn editable_mixed_plugin() -> Vec<u8> {
    let hedr = sub(
        b"HEDR",
        &[
            1.0f32.to_le_bytes(),
            8u32.to_le_bytes(),
            0x900u32.to_le_bytes(),
        ]
        .concat(),
    );
    let gmst = |id, name: &[u8], raw: u32| {
        record(
            b"GMST",
            id,
            0,
            &[sub(b"EDID", name), sub(b"DATA", &raw.to_le_bytes())].concat(),
        )
    };
    [
        record(b"TES4", 0, 0, &hedr),
        group(
            b"GMST",
            &[
                gmst(0x801, b"fRate\0", 0x3f80_0000),
                gmst(0x802, b"iLimit\0", 0x0000_000a),
                gmst(0x803, b"uMask\0", 0x0000_00ff),
                gmst(0x804, b"sText\0", 0x0000_0001),
                record(
                    b"GMST",
                    0x805,
                    0,
                    &[
                        sub(b"EDID", b"fOpaque\0"),
                        sub(b"DATA", &0u32.to_le_bytes()),
                        sub(b"ZZZZ", &[1]),
                    ]
                    .concat(),
                ),
            ],
        ),
        group(
            b"GLOB",
            &[record(
                b"GLOB",
                0x806,
                0,
                &[sub(b"EDID", b"gVal\0"), sub(b"FLTV", &[0; 4])].concat(),
            )],
        ),
        group(
            b"KYWD",
            &[record(
                b"KYWD",
                0x807,
                0,
                &[
                    sub(b"EDID", b"kVal\0"),
                    sub(b"CNAM", &0x0011_2233u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
        group(
            b"FLST",
            &[record(
                b"FLST",
                0x808,
                0,
                &[
                    sub(b"LNAM", &0x806u32.to_le_bytes()),
                    sub(b"LNAM", &0x807u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
    ]
    .concat()
}

#[test]
fn gmst_only_restore_original_and_save_as_reopen() {
    let dir = ScratchDir::new("gmst-only");
    let path = dir.path().join("Mod.esp");
    let bytes = editable_mixed_plugin();
    fs::write(&path, &bytes).unwrap();
    let script = format!(
        r#"open Mod.esp active=Mod.esp
set-gmst-data 1:0 Mod.esp:802 FFFFFFFE
set-gmst-data 1:1 Mod.esp:802 0000000A
set-gmst-data 1:2 Mod.esp:802 0000000A
undo 1:2
save_as 1:3 "{0}" saved
save_as_reopen 1:3 "{0}" reopened
gmst-data 2:0 Mod.esp:802"#,
        dir.path().display()
    );
    run(
        &dir,
        "strict",
        &script,
        &[
            "line=3 cmd=set-gmst-data status=ok generation=1 edit_sequence=2 form=mod.esp:000802 kind=integer_i original_u32=0000000A effective_u32=0000000A pending=false dirty=false changes=0 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=0 undo_depth=2 redo_depth=0",
            "line=4 cmd=set-gmst-data status=ok generation=1 edit_sequence=2 form=mod.esp:000802 kind=integer_i original_u32=0000000A effective_u32=0000000A pending=false dirty=false",
            "line=6 cmd=save_as status=ok",
            "changed_slots=0 edit_sequence=3 changed_gmsts=1",
            "line=7 cmd=save_as_reopen status=ok",
            "line=8 cmd=gmst-data status=ok generation=2 edit_sequence=0 form=mod.esp:000802 kind=integer_i original_u32=FFFFFFFE effective_u32=FFFFFFFE pending=false dirty=false changes=0 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=0 undo_depth=0 redo_depth=0",
        ],
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
    let mut expected = bytes;
    let field = b"iLimit\0DATA\x04\0";
    let offset = expected
        .windows(field.len())
        .position(|w| w == field)
        .unwrap()
        + field.len();
    expected[offset..offset + 4].copy_from_slice(&0xffff_fffeu32.to_le_bytes());
    for copy in ["saved/Mod.esp", "reopened/Mod.esp"] {
        assert_eq!(fs::read(dir.path().join(copy)).unwrap(), expected);
    }
}

#[test]
fn gmst_scalar_cli_exact_mixed_batch_and_save_as_reopen() {
    let dir = ScratchDir::new("scalar-e2e");
    let path = dir.path().join("Mod.esp");
    let bytes = editable_mixed_plugin();
    fs::write(&path, &bytes).unwrap();
    let script = format!(
        r#"open Mod.esp active=Mod.esp
expect_err set-gmst-data 1:0 Mod.esp:801 +0000001
expect_err set-gmst-data 1:0 Mod.esp:801 0x00000001
expect_err set-gmst-data 1:0 Mod.esp:801 1234567
expect_err set-gmst-data 1:0 Mod.esp:801 1234567g
expect_err gmst-data 1:0 Mod.esp:801 extra
expect_err set-gmst-data 1:0 Mod.esp:804 00000002
expect_err set-gmst-data 1:0 Mod.esp:805 00000002
set-gmst-data 1:0 Mod.esp:801 80000000
gmst-data 1:1 Mod.esp:801
set-gmst-data 1:1 Mod.esp:802 ffffffff
set-gmst-data 1:2 Mod.esp:803 80000001
set-gmst-data 1:3 Mod.esp:803 80000001
expect_err batch-set-scalars 1:3 Mod.esp:801:DATA=7fc01234 Mod.esp:804:DATA=00000002
expect_err batch-set-scalars 1:3 Mod.esp:801:DATA=7fc01234 mod.esp:0801:DATA=7fc01234
batch-set-scalars 1:3 Mod.esp:801:DATA=7fc01234 Mod.esp:806:FLTV=80000000 Mod.esp:807:CNAM=deadbeef
copy-current-slot 1:4 Mod.esp:808 0 1
changes-all 1:5 scope=gmst limit=2
changes-all-next
changes-all 1:5
undo 1:5 2
redo 1:6 2
revert-form 1:7 Mod.esp:802
undo 1:8
revert-all 1:9
undo 1:10
save_as 1:11 "{0}" saved
save_as_reopen 1:11 "{0}" reopened
expect_err gmst-data 1:11 Mod.esp:801
gmst-data 2:0 Mod.esp:801
gmst-data 2:0 Mod.esp:802
gmst-data 2:0 Mod.esp:803
inspect-typed 2:0 Mod.esp:801"#,
        dir.path().display()
    );
    let out = run(
        &dir,
        "strict",
        &script,
        &[
            "line=9 cmd=set-gmst-data status=ok generation=1 edit_sequence=1 form=mod.esp:000801 kind=float original_u32=3F800000 effective_u32=80000000 pending=true dirty=true changes=1 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=1 undo_depth=1 redo_depth=0",
            "line=10 cmd=gmst-data status=ok generation=1 edit_sequence=1 form=mod.esp:000801 kind=float original_u32=3F800000 effective_u32=80000000 pending=true dirty=true changes=1 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=1 undo_depth=1 redo_depth=0",
            "line=11 cmd=set-gmst-data status=ok generation=1 edit_sequence=2 form=mod.esp:000802 kind=integer_i original_u32=0000000A effective_u32=FFFFFFFF pending=true dirty=true changes=2 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=2 undo_depth=2 redo_depth=0",
            "line=12 cmd=set-gmst-data status=ok generation=1 edit_sequence=3 form=mod.esp:000803 kind=integer_u original_u32=000000FF effective_u32=80000001 pending=true dirty=true changes=3 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=3 undo_depth=3 redo_depth=0",
            "line=13 cmd=set-gmst-data status=ok generation=1 edit_sequence=3 form=mod.esp:000803 kind=integer_u original_u32=000000FF effective_u32=80000001 pending=true dirty=true changes=3 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=3 undo_depth=3 redo_depth=0",
            "line=14 expect_err=ok error=Edit reason=IncompleteSchema",
            "line=15 expect_err=ok error=Edit reason=DuplicateScalar { index: 1 }",
            "line=16 cmd=batch-set-scalars status=ok generation=1 edit_sequence=4 changed_destinations=3 dirty=true changes=5 undo_depth=4 redo_depth=0",
            "line=18 cmd=changes-all status=ok generation=1 edit_sequence=5 dirty=true total=6 matching=3 start=0 next=2 returned=2 has_more=true",
            "line=19 cmd=change_all_row kind=GMST.DATA source_row=2 source=mod.esp:000803",
            "line=27 cmd=save_as status=ok",
            "changed_slots=1 edit_sequence=11 changed_globs=1 changed_kywds=1 changed_gmsts=3",
            "line=28 cmd=save_as_reopen status=ok",
            "line=29 expect_err=ok error=StaleRevision",
            "line=30 cmd=gmst-data status=ok generation=2 edit_sequence=0 form=mod.esp:000801 kind=float original_u32=7FC01234 effective_u32=7FC01234 pending=false dirty=false changes=0 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=0 undo_depth=0 redo_depth=0",
            "line=31 cmd=gmst-data status=ok generation=2 edit_sequence=0 form=mod.esp:000802 kind=integer_i original_u32=FFFFFFFF effective_u32=FFFFFFFF pending=false dirty=false changes=0 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=0 undo_depth=0 redo_depth=0",
            "line=32 cmd=gmst-data status=ok generation=2 edit_sequence=0 form=mod.esp:000803 kind=integer_u original_u32=80000001 effective_u32=80000001 pending=false dirty=false changes=0 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=0 undo_depth=0 redo_depth=0",
            "kind=float raw_bits=7FC01234",
        ],
    );
    for line_no in 2..=6 {
        let prefix = format!("line={line_no} expect_err=ok error=InvalidSelection ");
        assert!(out.lines().any(|l| l.starts_with(&prefix)), "{out}");
    }
    for line_no in [7, 8] {
        let prefix = format!("line={line_no} expect_err=ok error=Edit reason=IncompleteSchema ");
        assert!(out.lines().any(|l| l.starts_with(&prefix)), "{out}");
    }
    let mut expected = bytes.clone();
    let patch_after = |buf: &mut [u8], needle: &[u8], tag: &[u8; 4], val: u32| {
        let pos = buf.windows(needle.len()).position(|w| w == needle).unwrap();
        let tail = &buf[pos + needle.len()..];
        let tag_pos = pos + needle.len() + tail.windows(4).position(|w| w == tag).unwrap() + 6;
        buf[tag_pos..tag_pos + 4].copy_from_slice(&val.to_le_bytes());
    };
    patch_after(&mut expected, b"fRate\0", b"DATA", 0x7fc0_1234);
    patch_after(&mut expected, b"iLimit\0", b"DATA", 0xffff_ffff);
    patch_after(&mut expected, b"uMask\0", b"DATA", 0x8000_0001);
    patch_after(&mut expected, b"gVal\0", b"FLTV", 0x8000_0000);
    patch_after(&mut expected, b"kVal\0", b"CNAM", 0xdead_beef);
    let last = expected.len() - 4;
    expected[last..].copy_from_slice(&0x806u32.to_le_bytes());
    assert_eq!(
        fs::read(dir.path().join("saved/Mod.esp")).unwrap(),
        expected
    );
    assert_eq!(
        fs::read(dir.path().join("reopened/Mod.esp")).unwrap(),
        expected
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
#[ignore = "requires installed Fallout4.esm via CK_CLI_DATA"]
fn installed_gmst_edit_refusal_read_only() {
    let path = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let dir = ScratchDir::new("installed-refuse");
    let mut header = sub(
        b"HEDR",
        &[
            1.0f32.to_le_bytes(),
            1u32.to_le_bytes(),
            0x900u32.to_le_bytes(),
        ]
        .concat(),
    );
    header.extend(sub(b"MAST", b"Fallout4.esm\0"));
    header.extend(sub(b"DATA", &[0; 8]));
    let own = [
        record(b"TES4", 0, 0, &header),
        group(
            b"GMST",
            &[record(
                b"GMST",
                0x0100_0801,
                0,
                &[
                    sub(b"EDID", b"fOwn\0"),
                    sub(b"DATA", &0x3f80_0000u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
    ]
    .concat();
    fs::write(dir.path().join("Own.esp"), own).unwrap();
    run(
        &dir,
        "full-ck-1.11.246",
        &format!(
            r#"open active=Own.esp "{}" Own.esp
expect_err set-gmst-data 1:0 Fallout4.esm:249F4B 00000000
expect_err set-gmst-data 1:0 Fallout4.esm:24A4D1 00000000
expect_err set-gmst-data 1:0 Fallout4.esm:23FC9D 00000000
set-gmst-data 1:0 Own.esp:801 80000000
gmst-data 1:1 Own.esp:801
expect_err save_as 1:1 "{}" out-loc
status"#,
            path.display(),
            dir.path().display()
        ),
        &[
            "line=2 expect_err=ok error=Edit reason=NotActiveOwnDefinition",
            "line=3 expect_err=ok error=Edit reason=NotActiveOwnDefinition",
            "line=4 expect_err=ok error=Edit reason=NotActiveOwnDefinition",
            "line=5 cmd=set-gmst-data status=ok generation=1 edit_sequence=1 form=own.esp:000801 kind=float original_u32=3F800000 effective_u32=80000000 pending=true dirty=true changes=1 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=1 undo_depth=1 redo_depth=0",
            "line=6 cmd=gmst-data status=ok generation=1 edit_sequence=1 form=own.esp:000801 kind=float original_u32=3F800000 effective_u32=80000000 pending=true dirty=true changes=1 changed_slots=0 changed_globs=0 changed_kywds=0 changed_gmsts=1 undo_depth=1 redo_depth=0",
            "line=7 expect_err=ok error=Save reason=Unsupported",
            "line=8 cmd=status open=true generation=1 edit_sequence=1 dirty=true changes=1",
        ],
    );
}

#[test]
fn dobj_cli() {
    let dir = ScratchDir::new("dobj");
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        let mut old = record(b"DOBJ", 0x812, 0, &sub(b"DNAM", &[0; 1]));
        old[20] = 130;
        let mut pairs = [*b"ABCD\0\0\0\0", *b"ABCD\x01\0\0\0"];
        if patch {
            pairs.reverse();
        }
        bytes.extend(group(
            b"DOBJ",
            &[
                record(b"DOBJ", 0x810, 0, &sub(b"DNAM", &pairs.concat())),
                record(b"DOBJ", 0x811, 0, &sub(b"DNAM", &[0; 9])),
                old,
                record(
                    b"DOBJ",
                    0x813,
                    0,
                    &if patch {
                        sub(b"DNAM", &[])
                    } else {
                        sub(b"ZZZZ", &[])
                    },
                ),
            ],
        ));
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
        "open active=Patch.esp Base.esm Patch.esp
select Base.esm:810
inspect-typed
inspect-typed-version 1:0 Base.esm:810 0
compare-typed-versions Base.esm:810 0 1
expect_err inspect-typed Base.esm:811
expect_err compare-typed-versions Base.esm:811 0 1
inspect-typed-version Base.esm:812 0
compare-typed-versions Base.esm:813 0 1
status",
        &[
            "kind=dobj_v131 any_known_field_different=true dnam=different_value",
            "dnam=added_on_right",
            "error=MalformedRecord",
            "kind=unsupported_version type=DOBJ version=130",
            "retained_edit_sequence=0 retained_dirty=false",
        ],
    );
    for (line, plugin) in [(6, "patch.esp"), (7, "base.esm")] {
        assert!(
            out.lines().any(|row| row.starts_with(&format!(
                "line={line} expect_err=ok error=MalformedRecord type=DOBJ internal_version=131 plugin={plugin} "
            ))
                && row.contains("kind=WrongFieldWidth")
                && row.contains("expected: 8, actual: 1,")),
            "{out}"
        );
    }
    for (line, entries) in [
        (3, "41424344:00000001,41424344:00000000"),
        (4, "41424344:00000000,41424344:00000001"),
    ] {
        assert!(
            out.lines().any(|row| row
                .starts_with(&format!("line={line} cmd=typed_field tag=DNAM "))
                && row.ends_with(entries)),
            "{out}"
        );
    }
}

#[test]
#[ignore = "requires installed Fallout4.esm via CK_CLI_DATA"]
fn installed_dobj_read_only() {
    let dir = ScratchDir::new("dobj-installed");
    let path = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let out = run(
        &dir,
        "full-ck-1.11.246",
        &format!(
            r#"open "{}"
inspect-typed Fallout4.esm:800
inspect-typed-version Fallout4.esm:800 0
compare-typed-versions Fallout4.esm:800 0 0"#,
            path.display()
        ),
        &[
            "kind=dobj_v131 any_known_field_different=false dnam=same",
            "offset=326385133 len=3168 extended=false count=396 entries=57575350:00000000",
            "474F4C44:0000000F,4C4B504B:0000000A",
            "434C494B:0004A0A8,4244454B:0024A4C2",
        ],
    );
    assert_eq!(out.matches("tag=DNAM ").count(), 4);
}

#[path = "gmst/lookup.rs"]
mod lookup;

#[test]
fn gmst_string_cli() {
    let dir = ScratchDir::new("string");
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        if !patch {
            bytes[8] |= 0x80;
        }
        let body = [sub(b"EDID", b"sTest\0"), sub(b"DATA", &[1, 2, 3, 4])].concat();
        bytes.extend(group(b"GMST", &[record(b"GMST", 0x810, 0, &body)]));
        bytes.extend(group(
            b"FLST",
            &[record(b"FLST", 0x811, 0, &sub(b"EDID", b"List\0"))],
        ));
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
        "open active=Patch.esp Base.esm Patch.esp
inspect-typed Base.esm:810
inspect-typed-version Base.esm:810 0
compare-typed-versions Base.esm:810 0 1
inspect-typed Base.esm:811
inspect-typed-version Base.esm:811 0
inspect-typed-version Base.esm:803 0",
        &[
            "winner_localized=false",
            "localized=true winner_version=false",
            "kind=gmst_v131 any_known_field_different=true edid=same data=different_value",
            "kind=unsupported raw_hex=616300",
        ],
    );
    let markers = [
        "kind=unsupported raw_hex=01020304 representation=localized_string_id raw_u32=04030201",
        "kind=unsupported raw_hex=01020304",
        "kind=unsupported_record_type type=FLST version=131 reason=typed_inspection_supports_only_glob_kywd_gmst_dobj_avif_and_fact_v131",
    ];
    for (n, side, i) in [
        (2, "", 1),
        (3, "", 0),
        (4, "side=left ", 0),
        (4, "side=right ", 1),
    ] {
        lookup::assert_data(&out, n, side, markers[i]);
    }
    lookup::assert_other_fields(&out, markers[2]);
    for marker in markers {
        assert_eq!(
            out.lines().filter(|row| row.ends_with(marker)).count(),
            2,
            "{out}"
        );
    }
    assert_eq!(out.matches("representation=localized_string_id").count(), 2);
}

#[test]
#[ignore = "requires installed Fallout4.esm and DLCRobot.esm via CK_CLI_DATA"]
fn installed_gmst_string_cli() {
    let dir = ScratchDir::new("string-installed");
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let script = format!(
        r#"open "{}" "{}"
inspect-typed Fallout4.esm:24A4D1
inspect-typed-version Fallout4.esm:24A4D1 0
compare-typed-versions Fallout4.esm:24A4D1 0 0
inspect-typed DLCRobot.esm:2EAF
inspect-typed-version DLCRobot.esm:2EAF 0
compare-typed-versions DLCRobot.esm:2EAF 0 0
lookup-gmst-string 1:0 Fallout4.esm:24A4D1 0 en "{}" 4096
lookup-gmst-string 1:0 DLCRobot.esm:2EAF 0 en "{}" 4096"#,
        data.join("Fallout4.esm").display(),
        data.join("DLCRobot.esm").display(),
        data.join("Fallout4 - Interface.ba2").display(),
        data.join("DLCRobot - Main.ba2").display()
    );
    let out = run(
        &dir,
        "full-ck-1.11.246",
        &script,
        &[
            "line=8 cmd=lookup-gmst-string status=ok",
            "table=STRINGS raw_u32=00036CD5 id_status=Unique rows=1 len=",
            "line=9 cmd=lookup-gmst-string status=ok",
            "table=STRINGS raw_u32=00001F8F id_status=Unique rows=1 len=12 raw_hex=436172727920576569676874",
            "winner_localized=true",
            "localized=true winner_version=true",
        ],
    );
    for marker in [
        "offset=18035 len=4 extended=false kind=unsupported raw_hex=D56C0300 representation=localized_string_id raw_u32=00036CD5",
        "offset=1752 len=4 extended=false kind=unsupported raw_hex=8F1F0000 representation=localized_string_id raw_u32=00001F8F",
    ] {
        let n = if marker.contains("D56C0300") { 2 } else { 5 };
        lookup::assert_data(&out, n, "", marker);
        lookup::assert_data(&out, n + 1, "", marker);
        lookup::assert_data(&out, n + 2, "side=left ", marker);
        lookup::assert_data(&out, n + 2, "side=right ", marker);
        assert_eq!(out.matches(marker).count(), 4, "{out}");
    }
    assert_eq!(
        out.matches("kind=gmst_v131 any_known_field_different=false edid=same data=same")
            .count(),
        2,
        "{out}"
    );
}

#[test]
fn avif_cli() {
    let dir = ScratchDir::new("avif");
    for patch in [false, true] {
        let mut bytes = plugin(patch);
        let mut old = record(b"AVIF", 0x823, 0, &sub(b"AVFL", &[0]));
        old[20] = 130;
        let mut body = sub(b"EDID", b"AV\0");
        body.extend(sub(b"AVFL", &[1, 2, 3, 4]));
        if patch {
            body.extend(sub(b"NAM1", &[0; 4]));
        }
        bytes.extend(group(
            b"AVIF",
            &[
                record(b"AVIF", 0x820, 0, &body),
                record(b"AVIF", 0x821, 0, &sub(b"NAM0", &[1; 5])),
                record(b"AVIF", 0x822, 0, &sub(b"AVFL", &[0; 4]).repeat(2)),
                old,
            ],
        ));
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
        "open active=Patch.esp Base.esm Patch.esp
select Base.esm:820
inspect-typed
inspect-typed-version Base.esm:820 0
compare-typed-versions Base.esm:820 0 1
expect_err inspect-typed Base.esm:821
expect_err compare-typed-versions Base.esm:822 0 1
inspect-typed-version Base.esm:823 0
inspect-typed",
        &["kind=unsupported_version type=AVIF version=130"],
    );
    let expected = [
        (3, "cmd=typed_avif edid_present=true nam0_present=false avfl_present=true nam1_present=true"),
        (4, "nam1_present=false"),
        (5, "kind=avif_v131 any_known_field_different=true edid=same nam0=both_absent avfl=same nam1=added_on_right"),
        (5, "side=right tag=NAM1 index=2"),
        (6, "kind=WrongFieldWidth"),
        (6, "expected: 4, actual: 5"),
        (7, "kind=DuplicateField"),
        (9, "raw_u32=04030201"),
    ];
    for (n, part) in expected {
        let prefix = format!("line={n} ");
        assert!(
            out.lines()
                .any(|row| row.starts_with(&prefix) && row.contains(part)),
            "{out}"
        );
    }
}

#[test]
#[ignore = "requires installed Fallout4.esm and DLCRobot.esm via CK_CLI_DATA"]
fn installed_avif_read_only() {
    let dir = ScratchDir::new("avif-installed");
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let script = format!(
        r#"open "{}" "{}"
inspect-typed Fallout4.esm:24A03A
inspect-typed-version Fallout4.esm:24A03A 0
compare-typed-versions Fallout4.esm:24A03A 0 0
inspect-typed DLCRobot.esm:26B8
inspect-typed-version DLCRobot.esm:26B8 0
compare-typed-versions DLCRobot.esm:26B8 0 0"#,
        data.join("Fallout4.esm").display(),
        data.join("DLCRobot.esm").display()
    );
    let expected = [
        "kind=avif_v131 any_known_field_different=false edid=same nam0=same avfl=same nam1=both_absent",
        "nam1=same",
        "tag=DESC index=1",
    ];
    let out = run(&dir, "full-ck-1.11.246", &script, &expected);
    for marker in [
        "WorkshopCanBePoweredAV",
        "offset=325113866 len=4 extended=false raw_u32=80000400",
        "DLC01Bot_BurnDamage_AV",
        "raw_u32=00000400",
        "raw_u32=00000008",
    ] {
        assert_eq!(out.matches(marker).count(), 4, "{out}");
    }
}

#[path = "gmst_cli/door.rs"]
mod door;
