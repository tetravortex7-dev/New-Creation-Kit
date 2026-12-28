use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static CLI_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        let seq = CLI_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "history-steps-cli-{label}-{}-{seq}",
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

fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.iter().flat_map(|r| r.iter().copied()).collect();
    [
        b"GRUP".as_slice(),
        &((24 + body.len()) as u32).to_le_bytes(),
        tag.as_slice(),
        &[0; 12],
        body.as_slice(),
    ]
    .concat()
}

fn tes4(flags: u32, count: u32, masters: &[&[u8]]) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        count.to_le_bytes(),
        0x2000u32.to_le_bytes(),
    ]
    .concat();
    let mut body = sub(b"HEDR", &hedr);
    for m in masters {
        body.extend(sub(b"MAST", m));
        body.extend(sub(b"DATA", &[0; 8]));
    }
    record(b"TES4", 0, flags, &body)
}

fn base_esm() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    let g1 = record(b"GLOB", 0x00000810, 0, &sub(b"EDID", b"GlobOne\0"));
    let f1 = record(
        b"FLST",
        0x00000820,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0x1, 4, &[]),
        group(b"KYWD", &[k1, k2]),
        group(b"GLOB", &[g1]),
        group(b"FLST", &[f1]),
    ]
    .concat()
}

fn light_esl() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"LightAlpha\0"));
    [tes4(0x201, 1, &[]), group(b"KYWD", &[k1])].concat()
}

struct ModFixture {
    bytes: Vec<u8>,
    flst_a_offsets: [usize; 4],
    flst_b_offsets: [usize; 3],
}

fn mod_esp() -> ModFixture {
    let header = tes4(0, 4, &[b"Base.esm\0", b"Light.esl\0"]);
    let own_kywd = record(b"KYWD", 0x02000809, 0, &sub(b"EDID", b"OwnKywd\0"));
    let kywd_group = group(b"KYWD", &[own_kywd]);
    let flst_a = record(
        b"FLST",
        0x02000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x01000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x02000809u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_b = record(
        b"FLST",
        0x02000802,
        0,
        &[
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_dup = record(
        b"FLST",
        0x02000803,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_a_payload = header.len() + kywd_group.len() + 24 + 24;
    let flst_a_offsets = [
        flst_a_payload + 6,
        flst_a_payload + 16,
        flst_a_payload + 26,
        flst_a_payload + 36,
    ];
    let flst_b_payload = header.len() + kywd_group.len() + 24 + flst_a.len() + 24;
    let flst_b_offsets = [flst_b_payload + 6, flst_b_payload + 16, flst_b_payload + 26];
    let flst_group = group(b"FLST", &[flst_a, flst_b, flst_dup]);
    let bytes = [header, kywd_group, flst_group].concat();
    ModFixture {
        bytes,
        flst_a_offsets,
        flst_b_offsets,
    }
}

fn run_doc_script_with_args(script_path: &Path, extra_args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .args(extra_args)
        .arg("--document-script")
        .arg(script_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ck-cli failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn run_doc_script(script_path: &Path) -> String {
    run_doc_script_with_args(script_path, &[])
}

fn line_payloads(lines: &[&str], line_no: usize) -> Vec<String> {
    let prefix = format!("line={line_no} ");
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(&prefix).map(ToOwned::to_owned))
        .collect()
}

#[test]
fn cli_multi_step_undo_redo_mixed_grouped_save_as_reopen_and_legacy_compat() {
    let dir = ScratchDir::new("e2e");
    let base_path = dir.path().join("Base.esm");
    let light_path = dir.path().join("Light.esl");
    let mod_path = dir.path().join("Mod.esp");
    let fixture = mod_esp();
    fs::write(&base_path, base_esm()).unwrap();
    fs::write(&light_path, light_esl()).unwrap();
    fs::write(&mod_path, &fixture.bytes).unwrap();

    let script_path = dir.path().join("history-steps.script");
    let script = format!(
        "\
open \"{base}\" \"{light}\" \"{modp}\" active=Mod.esp
replace 1:0 mod.esp:801 0 2
move-slot 1:1 mod.esp:801 0 3
swap-slots 1:2 mod.esp:802 0 2
move-slot 1:3 mod.esp:803 0 2
revert-form 1:4 mod.esp:803
revert-all 1:5
expect_err undo
expect_err undo 1:6 abc
expect_err undo 1:6 -1
expect_err undo 1:6 1 2
expect_err redo
expect_err redo 1:6 abc
expect_err redo 1:6 1 2
expect_err undo 1:6 0
expect_err undo 1:6 7
expect_err redo 1:6 0
expect_err redo 1:6 1
expect_err undo 1:5 1
undo 1:6
redo 1:7
select 1:8 mod.esp:801
catalog 1:8 limit=2
expect_err undo 1:8 0
expect_err undo 1:8 99
next 1:8
inspect 1:8
undo 1:8 1
expect_err next 1:9
expect_err inspect 1:9
undo 1:9 2
slots mod.esp:801
slots mod.esp:802
slots mod.esp:803
save_as 1:10 \"{ws}\" copy-step3
undo 1:10 3
status
redo 1:11 2
redo 1:12 1
slots mod.esp:801
slots mod.esp:802
save_as_reopen 1:13 \"{ws}\" copy-reopen
status
slots mod.esp:801
slots mod.esp:802
",
        base = base_path.display(),
        light = light_path.display(),
        modp = mod_path.display(),
        ws = dir.path().display(),
    );
    fs::write(&script_path, script).unwrap();

    let stdout = run_doc_script(&script_path);
    let lines: Vec<&str> = stdout.lines().collect();

    assert!(line_payloads(&lines, 8)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(&lines, 9)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(&lines, 10)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(&lines, 11)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(&lines, 12)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(&lines, 13)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(&lines, 14)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(&lines, 15)[0].starts_with(
        "expect_err=ok error=Edit reason=InvalidStepCount { requested: 0 } retained_open=true retained_generation=1 retained_edit_sequence=6 retained_dirty=false retained_changes=0 retained_active=Some(\"Mod.esp\") retained_undo_depth=6 retained_redo_depth=0"
    ));
    assert!(line_payloads(&lines, 16)[0].starts_with(
        "expect_err=ok error=Edit reason=InsufficientHistory { requested: 7, available: 6 } retained_open=true retained_generation=1 retained_edit_sequence=6 retained_dirty=false retained_changes=0 retained_active=Some(\"Mod.esp\") retained_undo_depth=6 retained_redo_depth=0"
    ));
    assert!(line_payloads(&lines, 17)[0].starts_with(
        "expect_err=ok error=Edit reason=InvalidStepCount { requested: 0 } retained_open=true retained_generation=1 retained_edit_sequence=6"
    ));
    assert!(line_payloads(&lines, 18)[0].starts_with(
        "expect_err=ok error=Edit reason=InsufficientHistory { requested: 1, available: 0 } retained_open=true retained_generation=1 retained_edit_sequence=6"
    ));
    assert!(line_payloads(&lines, 19)[0].starts_with(
        "expect_err=ok error=StaleRevision retained_open=true retained_generation=1 retained_edit_sequence=6"
    ));

    assert_eq!(
        line_payloads(&lines, 20),
        vec!["cmd=undo status=ok generation=1 edit_sequence=7 dirty=true changes=6"]
    );
    assert_eq!(
        line_payloads(&lines, 21),
        vec![
            "cmd=redo status=ok generation=1 edit_sequence=8 dirty=false changes=0 undo_depth=6 redo_depth=0"
        ]
    );
    assert!(line_payloads(&lines, 26)[0]
        .starts_with("cmd=next status=ok generation=1 edit_sequence=8 "));
    assert!(line_payloads(&lines, 27)[0]
        .starts_with("cmd=inspect status=ok generation=1 edit_sequence=8 "));

    assert_eq!(
        line_payloads(&lines, 28),
        vec![
            "cmd=undo status=ok generation=1 edit_sequence=9 steps=1 dirty=true changes=6 undo_depth=5 redo_depth=1"
        ]
    );
    assert!(line_payloads(&lines, 29)[0].starts_with("expect_err=ok error=StaleCursor "));
    assert!(line_payloads(&lines, 30)[0].starts_with("expect_err=ok error=StaleHandle "));

    assert_eq!(
        line_payloads(&lines, 31),
        vec![
            "cmd=undo status=ok generation=1 edit_sequence=10 steps=2 dirty=true changes=6 undo_depth=3 redo_depth=3"
        ]
    );
    assert_eq!(
        line_payloads(&lines, 32),
        vec!["cmd=slots form=mod.esp:801 count=4 raw=[01000801,00000810,02000809,00000810]"]
    );
    assert_eq!(
        line_payloads(&lines, 33),
        vec!["cmd=slots form=mod.esp:802 count=3 raw=[00000810,00000801,00000820]"]
    );
    assert_eq!(
        line_payloads(&lines, 34),
        vec!["cmd=slots form=mod.esp:803 count=3 raw=[00000801,00000801,00000810]"]
    );

    assert_eq!(
        line_payloads(&lines, 36),
        vec![
            "cmd=undo status=ok generation=1 edit_sequence=11 steps=3 dirty=false changes=0 undo_depth=0 redo_depth=6"
        ]
    );
    let status_clean = &line_payloads(&lines, 37)[0];
    assert!(
        status_clean.starts_with(
            "cmd=status open=true generation=1 edit_sequence=11 dirty=false changes=0 undo_depth=0 active=Some(\"Mod.esp\")"
        ) && status_clean.ends_with(" redo_depth=6")
    );
    assert_eq!(
        line_payloads(&lines, 38),
        vec![
            "cmd=redo status=ok generation=1 edit_sequence=12 steps=2 dirty=true changes=4 undo_depth=2 redo_depth=4"
        ]
    );
    assert_eq!(
        line_payloads(&lines, 39),
        vec![
            "cmd=redo status=ok generation=1 edit_sequence=13 steps=1 dirty=true changes=6 undo_depth=3 redo_depth=3"
        ]
    );
    assert_eq!(
        line_payloads(&lines, 40),
        vec!["cmd=slots form=mod.esp:801 count=4 raw=[01000801,00000810,02000809,00000810]"]
    );
    assert_eq!(
        line_payloads(&lines, 41),
        vec!["cmd=slots form=mod.esp:802 count=3 raw=[00000810,00000801,00000820]"]
    );
    let status_reopened = &line_payloads(&lines, 43)[0];
    assert!(
        status_reopened.starts_with(
            "cmd=status open=true generation=2 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=Some(\"Mod.esp\")"
        ) && status_reopened.ends_with(" redo_depth=0")
    );
    assert_eq!(
        line_payloads(&lines, 44),
        vec!["cmd=slots form=mod.esp:801 count=4 raw=[01000801,00000810,02000809,00000810]"]
    );
    assert_eq!(
        line_payloads(&lines, 45),
        vec!["cmd=slots form=mod.esp:802 count=3 raw=[00000810,00000801,00000820]"]
    );

    assert_eq!(fs::read(&mod_path).unwrap(), fixture.bytes);
    let mut expected_step3 = fixture.bytes.clone();
    expected_step3[fixture.flst_a_offsets[0]..fixture.flst_a_offsets[0] + 4]
        .copy_from_slice(&0x01000801u32.to_le_bytes());
    expected_step3[fixture.flst_a_offsets[1]..fixture.flst_a_offsets[1] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());
    expected_step3[fixture.flst_a_offsets[2]..fixture.flst_a_offsets[2] + 4]
        .copy_from_slice(&0x02000809u32.to_le_bytes());
    expected_step3[fixture.flst_a_offsets[3]..fixture.flst_a_offsets[3] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());
    expected_step3[fixture.flst_b_offsets[0]..fixture.flst_b_offsets[0] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());
    expected_step3[fixture.flst_b_offsets[2]..fixture.flst_b_offsets[2] + 4]
        .copy_from_slice(&0x00000820u32.to_le_bytes());

    let copy_step3 = fs::read(dir.path().join("copy-step3").join("Mod.esp")).unwrap();
    let copy_reopen = fs::read(dir.path().join("copy-reopen").join("Mod.esp")).unwrap();
    assert_eq!(copy_step3, expected_step3);
    assert_eq!(copy_reopen, expected_step3);
}

#[test]
fn cli_multi_step_closed_and_readonly_rejected() {
    let dir = ScratchDir::new("ro");
    let base_path = dir.path().join("Base.esm");
    let light_path = dir.path().join("Light.esl");
    let mod_path = dir.path().join("Mod.esp");
    let fixture = mod_esp();
    fs::write(&base_path, base_esm()).unwrap();
    fs::write(&light_path, light_esl()).unwrap();
    fs::write(&mod_path, &fixture.bytes).unwrap();

    let script_path = dir.path().join("ro.script");
    let script = format!(
        "\
expect_err undo 0:0 0
expect_err undo 0:0 1
expect_err redo 0:0 1
open \"{base}\" \"{light}\" \"{modp}\"
expect_err undo 1:0 0
expect_err undo 1:0 1
expect_err redo 1:0 1
status
close
expect_err undo 0:1 1
expect_err redo 0:1 1
",
        base = base_path.display(),
        light = light_path.display(),
        modp = mod_path.display(),
    );
    fs::write(&script_path, script).unwrap();

    let stdout = run_doc_script(&script_path);
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(line_payloads(&lines, 1)[0].starts_with("expect_err=ok error=NoDocument "));
    assert!(line_payloads(&lines, 2)[0].starts_with("expect_err=ok error=NoDocument "));
    assert!(line_payloads(&lines, 3)[0].starts_with("expect_err=ok error=NoDocument "));
    assert!(
        line_payloads(&lines, 5)[0].starts_with("expect_err=ok error=Edit reason=NoActiveFile ")
    );
    assert!(
        line_payloads(&lines, 6)[0].starts_with("expect_err=ok error=Edit reason=NoActiveFile ")
    );
    assert!(
        line_payloads(&lines, 7)[0].starts_with("expect_err=ok error=Edit reason=NoActiveFile ")
    );
    assert!(line_payloads(&lines, 10)[0].starts_with("expect_err=ok error=NoDocument "));
    assert!(line_payloads(&lines, 11)[0].starts_with("expect_err=ok error=NoDocument "));
    assert_eq!(fs::read(&mod_path).unwrap(), fixture.bytes);
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_fallout4_readonly_multi_step_no_active_refused() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let base = data.join("Fallout4.esm");
    let meta_before = fs::metadata(&base).unwrap();
    let len_before = meta_before.len();
    let mtime_before = meta_before.modified().unwrap();

    let dir = ScratchDir::new("f4-ro");
    let script_path = dir.path().join("f4-ro.script");
    let script = format!(
        "\
open \"{base}\"
expect_err undo 1:0 2
expect_err redo 1:0 2
status
close
",
        base = base.display(),
    );
    fs::write(&script_path, script).unwrap();

    let stdout = run_doc_script_with_args(
        &script_path,
        &["--profile", "full-ck-1.11.246", "--max-generations", "1"],
    );
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        line_payloads(&lines, 2)[0].starts_with("expect_err=ok error=Edit reason=NoActiveFile ")
    );
    assert!(
        line_payloads(&lines, 3)[0].starts_with("expect_err=ok error=Edit reason=NoActiveFile ")
    );

    let meta_after = fs::metadata(&base).unwrap();
    assert_eq!(meta_after.len(), len_before);
    assert_eq!(meta_after.modified().unwrap(), mtime_before);
}

#[test]
fn glob_exact_cli() {
    let dir = ScratchDir::new("glob");
    let path = dir.path().join("Mod.esp");
    let script = dir.path().join("test.txt");
    let bytes = [
        tes4(0, 1, &[]),
        group(
            b"GLOB",
            &[record(
                b"GLOB",
                0x801,
                0,
                &[sub(b"EDID", b"Scalar\0"), sub(b"FLTV", &[0; 4])].concat(),
            )],
        ),
    ]
    .concat();
    fs::write(&path, &bytes).unwrap();
    let commands = format!(
        r#"open Mod.esp active=Mod.esp
expect_err set-glob-fltv 1:0 Mod.esp:801 +0000001
expect_err set-glob-fltv 1:0 Mod.esp:801 0x00000001
expect_err set-glob-fltv 1:0 Mod.esp:801 1234567
expect_err glob-fltv 1:0 Mod.esp:801 extra
set-glob-fltv 1:0 Mod.esp:801 7fc01234
glob-fltv 1:1 Mod.esp:801
save_as_reopen 1:1 "{}" out
glob-fltv 2:0 Mod.esp:801"#,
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
    let lines: Vec<&str> = out.lines().collect();
    for line_no in 2..=5 {
        let payload = &line_payloads(&lines, line_no)[0];
        assert!(
            payload.starts_with("expect_err=ok error=InvalidSelection ")
                && payload.contains(
                    "retained_open=true retained_generation=1 retained_edit_sequence=0 retained_dirty=false retained_changes=0 retained_active=Some(\"Mod.esp\") retained_undo_depth=0 retained_redo_depth=0"
                ),
            "unexpected line {line_no}: {payload}"
        );
    }
    let line = out.lines().find(|s| s.starts_with("line=6 ")).unwrap();
    assert_eq!(line,"line=6 cmd=set-glob-fltv status=ok generation=1 edit_sequence=1 form=mod.esp:000801 original_bits=00000000 effective_bits=7FC01234 pending=true dirty=true changes=1 changed_slots=0 changed_globs=1 undo_depth=1 redo_depth=0");
    assert_eq!(
        out.lines().find(|s| s.starts_with("line=7 ")).unwrap(),
        line.replace("line=6 cmd=set-", "line=7 cmd=")
    );
    assert!(out
        .lines()
        .any(|s| s.starts_with("line=8 ") && s.ends_with(" changed_globs=1")));
    assert!(
        out.contains("original_bits=7FC01234 effective_bits=7FC01234 pending=false dirty=false"),
        "{out}"
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
}
