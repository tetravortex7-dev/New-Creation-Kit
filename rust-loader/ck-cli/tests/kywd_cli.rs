use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/kywd-cli-{label}-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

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

fn tes4(flags: u32, records: u32) -> Vec<u8> {
    let mut hedr = Vec::with_capacity(12);
    hedr.extend_from_slice(&1.0f32.to_le_bytes());
    hedr.extend_from_slice(&records.to_le_bytes());
    hedr.extend_from_slice(&0x800u32.to_le_bytes());
    let body = sub(b"HEDR", &hedr);
    record(b"TES4", 0, flags, &body)
}

fn mixed_bytes() -> Vec<u8> {
    [
        tes4(0, 4),
        group(
            b"KYWD",
            &[
                record(
                    b"KYWD",
                    0x801,
                    0,
                    &[
                        sub(b"EDID", b"KwDual\0"),
                        sub(b"CNAM", &0x00ff_ffffu32.to_le_bytes()),
                        sub(b"TNAM", &0x0000_0000u32.to_le_bytes()),
                    ]
                    .concat(),
                ),
                record(
                    b"KYWD",
                    0x802,
                    0,
                    &[
                        sub(b"EDID", b"KwCnamOnly\0"),
                        sub(b"CNAM", &0x0011_2233u32.to_le_bytes()),
                    ]
                    .concat(),
                ),
            ],
        ),
        group(
            b"GLOB",
            &[record(
                b"GLOB",
                0x803,
                0,
                &[sub(b"EDID", b"Scalar\0"), sub(b"FLTV", &[0; 4])].concat(),
            )],
        ),
        group(
            b"FLST",
            &[record(
                b"FLST",
                0x804,
                0,
                &[
                    sub(b"LNAM", &0x801u32.to_le_bytes()),
                    sub(b"LNAM", &0x802u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
    ]
    .concat()
}

#[test]
fn kywd_scalar_cli_exact_mixed_history_and_save_as_reopen() {
    let dir = ScratchDir::new("exact");
    let path = dir.path().join("Mod.esp");
    let script = dir.path().join("test.txt");
    let bytes = mixed_bytes();
    fs::write(&path, &bytes).unwrap();
    let commands = format!(
        r#"open Mod.esp active=Mod.esp
expect_err set-kywd-cnam 1:0 Mod.esp:801 +0000001
expect_err set-kywd-cnam 1:0 Mod.esp:801 0x00000001
expect_err set-kywd-tnam 1:0 Mod.esp:801 1234567
expect_err set-kywd-tnam 1:0 Mod.esp:801 1234567g
expect_err kywd-cnam 1:0 Mod.esp:801 extra
expect_err set-kywd-tnam 1:0 Mod.esp:802 00000001
set-kywd-cnam 1:0 Mod.esp:801 deadbeef
kywd-cnam 1:1 Mod.esp:801
kywd-tnam 1:1 Mod.esp:801
set-kywd-tnam 1:1 Mod.esp:801 ffffffff
set-glob-fltv 1:2 Mod.esp:803 7fc01234
copy-current-slot 1:3 Mod.esp:804 0 1
expect_err set-kywd-cnam 1:0 Mod.esp:801 00000001
undo 1:4 2
redo 1:5 2
revert-form 1:6 Mod.esp:801
undo 1:7
save_as 1:8 "{0}" saved
save_as_reopen 1:8 "{0}" reopened
kywd-cnam 2:0 Mod.esp:801
kywd-tnam 2:0 Mod.esp:801"#,
        dir.path().display()
    );
    fs::write(&script, commands).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir.path())
        .arg("--document-script")
        .arg(&script)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ck-cli failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let out = String::from_utf8(output.stdout).unwrap();
    for line_no in 2..=6 {
        let prefix = format!("line={line_no} expect_err=ok error=InvalidSelection ");
        assert!(
            out.lines().any(|l| l.starts_with(&prefix)
                && l.contains("retained_edit_sequence=0 retained_dirty=false retained_changes=0")),
            "unexpected line {line_no} in:\n{out}"
        );
    }
    assert!(
        out.lines().any(|l| l
            .starts_with("line=7 expect_err=ok error=Edit reason=IncompleteSchema ")
            && l.contains("retained_edit_sequence=0 retained_dirty=false retained_changes=0")),
        "{out}"
    );
    assert!(
        out.lines().any(|l| l == "line=8 cmd=set-kywd-cnam status=ok generation=1 edit_sequence=1 form=mod.esp:000801 field=CNAM original_u32=00FFFFFF effective_u32=DEADBEEF pending=true dirty=true changes=1 changed_slots=0 changed_globs=0 changed_kywds=1 undo_depth=1 redo_depth=0"),
        "{out}"
    );
    assert!(
        out.lines().any(|l| l == "line=9 cmd=kywd-cnam status=ok generation=1 edit_sequence=1 form=mod.esp:000801 field=CNAM original_u32=00FFFFFF effective_u32=DEADBEEF pending=true dirty=true changes=1 changed_slots=0 changed_globs=0 changed_kywds=1 undo_depth=1 redo_depth=0"),
        "{out}"
    );
    assert!(
        out.lines().any(|l| l == "line=10 cmd=kywd-tnam status=ok generation=1 edit_sequence=1 form=mod.esp:000801 field=TNAM original_u32=00000000 effective_u32=00000000 pending=false dirty=true changes=1 changed_slots=0 changed_globs=0 changed_kywds=1 undo_depth=1 redo_depth=0"),
        "{out}"
    );
    assert!(
        out.lines().any(|l| l == "line=11 cmd=set-kywd-tnam status=ok generation=1 edit_sequence=2 form=mod.esp:000801 field=TNAM original_u32=00000000 effective_u32=FFFFFFFF pending=true dirty=true changes=2 changed_slots=0 changed_globs=0 changed_kywds=2 undo_depth=2 redo_depth=0"),
        "{out}"
    );
    assert!(
        out.lines().any(|l| l.starts_with("line=17 cmd=revert-form status=ok generation=1 edit_sequence=7 form=mod.esp:000801 reverted_slots=0 dirty=true changes=2 undo_depth=5 redo_depth=0")),
        "{out}"
    );
    assert!(
        out.lines()
            .any(|l| l.starts_with("line=19 cmd=save_as status=ok ")
                && l.contains("changed_slots=1 edit_sequence=8 changed_globs=1 changed_kywds=2")),
        "{out}"
    );
    assert!(
        out.lines()
            .any(|l| l.starts_with("line=20 cmd=save_as_reopen status=ok ")
                && l.ends_with(" changed_globs=1 changed_kywds=2")),
        "{out}"
    );
    assert!(
        out.lines().any(|l| l == "line=21 cmd=kywd-cnam status=ok generation=2 edit_sequence=0 form=mod.esp:000801 field=CNAM original_u32=DEADBEEF effective_u32=DEADBEEF pending=false dirty=false changes=0 changed_slots=0 changed_globs=0 changed_kywds=0 undo_depth=0 redo_depth=0"),
        "{out}"
    );
    assert!(
        out.lines().any(|l| l == "line=22 cmd=kywd-tnam status=ok generation=2 edit_sequence=0 form=mod.esp:000801 field=TNAM original_u32=FFFFFFFF effective_u32=FFFFFFFF pending=false dirty=false changes=0 changed_slots=0 changed_globs=0 changed_kywds=0 undo_depth=0 redo_depth=0"),
        "{out}"
    );

    let mut expected = bytes.clone();
    let cnam_off = bytes.windows(4).position(|b| b == b"CNAM").unwrap() + 6;
    expected[cnam_off..cnam_off + 4].copy_from_slice(&0xdead_beefu32.to_le_bytes());
    let tnam_off = bytes.windows(4).position(|b| b == b"TNAM").unwrap() + 6;
    expected[tnam_off..tnam_off + 4].copy_from_slice(&0xffff_ffffu32.to_le_bytes());
    let fltv_off = bytes.windows(4).position(|b| b == b"FLTV").unwrap() + 6;
    expected[fltv_off..fltv_off + 4].copy_from_slice(&0x7fc0_1234u32.to_le_bytes());
    let last = expected.len() - 4;
    expected[last..].copy_from_slice(&0x801u32.to_le_bytes());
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
fn changes_all_mixed_script() {
    let dir = ScratchDir::new("pending");
    fs::write(dir.path().join("Mod.esp"), mixed_bytes()).unwrap();
    let script = dir.path().join("pending.txt");
    fs::write(
        &script,
        r#"open Mod.esp active=Mod.esp
set-kywd-tnam 1:0 Mod.esp:801 ffffffff
set-kywd-cnam 1:1 Mod.esp:801 deadbeef
set-glob-fltv 1:2 Mod.esp:803 7fc01234
copy-current-slot 1:3 Mod.esp:804 0 1
changes-all 1:4 ns=MOD.esp limit=1
changes
expect_err changes-all-next scope=unknown
expect_err changes-all-next scope=kywd
expect_err changes-all-next limit=257
changes-all-next ns=mod.esp
changes-all-next limit=2
expect_err changes-all-next
changes-all scope=kywd limit=1
set-kywd-cnam 1:4 Mod.esp:801 deadbeef
save_as 1:4 . saved
changes-all-next
changes-all limit=1
revert-form 1:4 Mod.esp:801
expect_err changes-all-next
expect_err changes-all 1:4
changes-all
undo 1:5
changes-all
redo 1:6
changes-all
revert-all 1:7
changes-all
undo 1:8
changes-all limit=1
save_as_reopen 1:9 . reopened
expect_err changes-all-next
expect_err changes-all 1:9
changes-all
expect_err changes-all 1:0
expect_err changes-all 2:1
changes-all scope=glob"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir.path())
        .arg("--document-script")
        .arg(script)
        .output()
        .unwrap();
    let out = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{out} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (n, expected) in [
        (6, "kind=FLST.LNAM"),
        (6, "slot=1"),
        (6, "before_target=mod.esp:000802"),
        (6, "after_target=mod.esp:000801"),
        (7, "changed_forms=1 changed_slots=1"),
        (8, "error=InvalidQuery"),
        (9, "error=CursorFilterMismatch"),
        (10, "error=InvalidQuery"),
        (11, "kind=GLOB.FLTV"),
        (11, "source=mod.esp:000803"),
        (11, "before_raw=00000000 after_raw=7FC01234"),
        (12, "kind=KYWD.CNAM"),
        (12, "before_raw=00FFFFFF after_raw=DEADBEEF"),
        (12, "kind=KYWD.TNAM"),
        (13, "error=InvalidSelection"),
        (14, "total=4 matching=2"),
        (17, "kind=KYWD.TNAM"),
        (17, "before_raw=00000000 after_raw=FFFFFFFF"),
        (20, "error=StaleCursor"),
        (21, "error=StaleRevision"),
        (22, "total=2 matching=2"),
        (24, "total=4 matching=4"),
        (26, "total=2 matching=2"),
        (28, "dirty=false total=0 matching=0"),
        (30, "total=2 matching=2"),
        (32, "error=StaleCursor"),
        (33, "error=StaleRevision"),
        (34, "generation=2 edit_sequence=0 dirty=false total=0"),
        (35, "error=StaleRevision"),
        (36, "error=StaleRevision"),
        (37, "total=0 matching=0"),
    ] {
        assert!(
            out.lines()
                .any(|l| l.starts_with(&format!("line={n} ")) && l.contains(expected)),
            "{n}: {expected} in {out}"
        );
    }
}

#[test]
fn batch_scalars_atomic_history_independent_cursors_and_exact_exports() {
    let dir = ScratchDir::new("scalar");
    let path = dir.path().join("Mod.esp");
    let bytes = mixed_bytes();
    fs::write(&path, &bytes).unwrap();
    let script = dir.path().join("batch.txt");
    fs::write(
        &script,
        r#"open Mod.esp active=Mod.esp
swap-slots 1:0 Mod.esp:804 0 1
batch-set-scalars 1:1 Mod.esp:801:TNAM=FFFFFFFF Mod.esp:803:FLTV=7fc01234 Mod.esp:801:CNAM=deadbeef
batch-set-scalars 1:2 Mod.esp:801:CNAM=00FFFFFF Mod.esp:803:FLTV=80000000
changes-all
undo 1:3
changes limit=1
changes-all limit=1
expect_err changes-all limit=0 limit=1
expect_err changes-all-next ns= ns=Mod.esp
expect_err changes-all-next scope=all scope=all
expect_err changes-all ns=Mod.esp ns=Mod.esp
expect_err batch-set-scalars 1:4 Mod.esp:801:CNAM=00000000 mod.esp:0801:CNAM=00000000
expect_err batch-set-scalars 1:4 Mod.esp:801:TNAM=00000000 Mod.esp:802:TNAM=00000000
expect_err batch-set-scalars 1:4 Mod.esp:801:CNAM=+0000001
expect_err batch-set-scalars 1:4 Mod.esp:801:FNAM=00000000
expect_err batch-set-scalars 1:4
batch-set-scalars 1:4 Mod.esp:801:CNAM=DEADBEEF
changes-all-next limit=4
changes-next
redo 1:4
revert-form 1:5 Mod.esp:801
revert-all 1:6
undo 1:7 3
changes-all
redo 1:8 3
changes-all
undo 1:9 3
save_as 1:10 . saved
save_as_reopen 1:10 . reopened
changes-all
glob-fltv 2:0 Mod.esp:803
expect_err batch-set-scalars 2:0 Mod.esp:+803:FLTV=00000000"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir.path())
        .arg("--document-script")
        .arg(script)
        .output()
        .unwrap();
    let out = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{out} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let check = |n: usize, part: &str| {
        assert!(
            out.lines()
                .any(|l| l.starts_with(&format!("line={n} ")) && l.contains(part)),
            "{n} {part} in {out}"
        )
    };
    check(
        3,
        "edit_sequence=2 changed_destinations=3 dirty=true changes=5 undo_depth=2 redo_depth=0",
    );
    check(
        4,
        "edit_sequence=3 changed_destinations=2 dirty=true changes=4 undo_depth=3",
    );
    check(5, "before_raw=00000000 after_raw=80000000");
    for n in 9..=12 {
        check(n, "error=InvalidQuery");
    }
    check(13, "reason=DuplicateScalar { index: 1 }");
    check(14, "reason=IncompleteSchema");
    for n in 15..=16 {
        check(n, "error=InvalidSelection");
    }
    check(17, "reason=InvalidBatchCount");
    check(
        18,
        "edit_sequence=4 changed_destinations=0 dirty=true changes=5 undo_depth=2 redo_depth=1",
    );
    check(19, "start=1 next=5 returned=4 has_more=false");
    check(20, "start=1 next=2 returned=1");
    check(25, "total=5 matching=5");
    check(27, "dirty=false total=0");
    check(33, "error=InvalidSelection");
    check(31, "generation=2 edit_sequence=0 dirty=false total=0");
    check(
        32,
        "original_bits=7FC01234 effective_bits=7FC01234 pending=false",
    );
    let mut expected = bytes.clone();
    for (n, count) in [(19, 4), (25, 5)] {
        let prefix = format!("line={n} cmd=change_all_row ");
        assert_eq!(
            out.lines().filter(|line| line.starts_with(&prefix)).count(),
            count,
            "{out}"
        );
    }
    for (tag, kind, source, before, after) in [
        (
            b"CNAM",
            "KYWD.CNAM",
            "mod.esp:000801",
            0xffffffu32,
            0xdeadbeefu32,
        ),
        (b"TNAM", "KYWD.TNAM", "mod.esp:000801", 0, u32::MAX),
        (b"FLTV", "GLOB.FLTV", "mod.esp:000803", 0, 0x7fc01234),
    ] {
        let off = bytes.windows(4).position(|w| w == tag).unwrap() + 6;
        for n in [19, 25] {
            let prefix = format!("line={n} cmd=change_all_row kind={kind} ");
            let key = format!(" source={source} ");
            let values = format!(" offset={off} before_raw={before:08X} after_raw={after:08X}");
            assert_eq!(
                out.lines()
                    .filter(|line| line.starts_with(&prefix)
                        && line.contains(&key)
                        && line.ends_with(&values))
                    .count(),
                1,
                "{out}"
            );
        }
        expected[off..off + 4].copy_from_slice(&after.to_le_bytes());
    }
    let end = bytes.len();
    for (slot, off, before, after) in [
        (0, end - 14, 0x801u32, 0x802u32),
        (1, end - 4, 0x802, 0x801),
    ] {
        assert!(
            out.lines().any(
                |line| line.starts_with("line=25 cmd=change_all_row kind=FLST.LNAM ")
                    && line.contains(" source=mod.esp:000804 ")
                    && line.contains(&format!("slot={slot} offset={off} before_raw={before:08X}"))
                    && line.contains(&format!("after_raw={after:08X}"))
            ),
            "{out}"
        );
        expected[off..off + 4].copy_from_slice(&after.to_le_bytes());
    }
    for leaf in ["saved", "reopened"] {
        assert_eq!(
            fs::read(dir.path().join(leaf).join("Mod.esp")).unwrap(),
            expected
        );
    }
    assert_eq!(fs::read(path).unwrap(), bytes);
}
