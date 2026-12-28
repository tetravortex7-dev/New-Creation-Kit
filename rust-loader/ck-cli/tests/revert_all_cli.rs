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
                "revert-all-cli-{label}-{}-{seq}",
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
    flst_dup_offsets: [usize; 3],
}

fn mod_esp() -> ModFixture {
    let header = tes4(0, 5, &[b"Base.esm\0", b"Light.esl\0"]);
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
    let named = record(
        b"FLST",
        0x02000804,
        0,
        &[
            sub(b"EDID", b"NamedList\0"),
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
    let flst_dup_payload = header.len() + kywd_group.len() + 24 + flst_a.len() + flst_b.len() + 24;
    let flst_dup_offsets = [
        flst_dup_payload + 6,
        flst_dup_payload + 16,
        flst_dup_payload + 26,
    ];
    let flst_group = group(b"FLST", &[flst_a, flst_b, flst_dup, named]);
    let bytes = [header, kywd_group, flst_group].concat();

    assert_eq!(
        &bytes[flst_a_offsets[0]..flst_a_offsets[0] + 4],
        &0x00000801u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_a_offsets[1]..flst_a_offsets[1] + 4],
        &0x01000801u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_a_offsets[2]..flst_a_offsets[2] + 4],
        &0x00000810u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_a_offsets[3]..flst_a_offsets[3] + 4],
        &0x02000809u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_b_offsets[0]..flst_b_offsets[0] + 4],
        &0x00000820u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_b_offsets[1]..flst_b_offsets[1] + 4],
        &0x00000801u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_b_offsets[2]..flst_b_offsets[2] + 4],
        &0x00000810u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_dup_offsets[0]..flst_dup_offsets[0] + 4],
        &0x00000801u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_dup_offsets[1]..flst_dup_offsets[1] + 4],
        &0x00000801u32.to_le_bytes()
    );
    assert_eq!(
        &bytes[flst_dup_offsets[2]..flst_dup_offsets[2] + 4],
        &0x00000810u32.to_le_bytes()
    );

    ModFixture {
        bytes,
        flst_a_offsets,
        flst_b_offsets,
        flst_dup_offsets,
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

fn line_payloads(segment: &[&str], line_no: usize) -> Vec<String> {
    let prefix = format!("line={line_no} ");
    segment
        .iter()
        .filter_map(|line| line.strip_prefix(&prefix).map(ToOwned::to_owned))
        .collect()
}

#[test]
fn cli_revert_all_multi_form_preview_undo_redo_save_as_reopen_segmented() {
    let dir = ScratchDir::new("e2e");
    let base_path = dir.path().join("Base.esm");
    let light_path = dir.path().join("Light.esl");
    let mod_path = dir.path().join("Mod.esp");
    let fixture = mod_esp();
    fs::write(&base_path, base_esm()).unwrap();
    fs::write(&light_path, light_esl()).unwrap();
    fs::write(&mod_path, &fixture.bytes).unwrap();

    let script_path = dir.path().join("revert-all.script");
    let script = format!(
        "\
open \"{base}\" \"{light}\" \"{modp}\" active=Mod.esp
revert-all 1:0
replace 1:0 mod.esp:801 0 2
move-slot 1:1 mod.esp:801 0 3
swap-slots 1:2 mod.esp:802 0 2
move-slot 1:3 mod.esp:803 0 2
revert-form 1:4 mod.esp:803
swap-slots 1:5 mod.esp:803 1 2
changes 1:6
save_as 1:6 \"{ws}\" copy-dirty
expect_err revert-all
expect_err revert-all 1:6 mod.esp:801
expect_err revert-all 1:5
revert-all 1:6
revert-all 1:7
changes 1:7
save_as 1:7 \"{ws}\" copy-reverted
undo 1:7
changes 1:8
save_as 1:8 \"{ws}\" copy-undone
redo 1:8
save_as_reopen 1:9 \"{ws}\" copy-reopen
status
slots mod.esp:801
slots mod.esp:802
slots mod.esp:803
changes 2:0
inspect 2:0 mod.esp:801
incoming 2:0 light.esl:801
",
        base = base_path.display(),
        light = light_path.display(),
        modp = mod_path.display(),
        ws = dir.path().display(),
    );
    fs::write(&script_path, script).unwrap();

    let stdout = run_doc_script(&script_path);
    let lines: Vec<&str> = stdout.lines().collect();
    let reopen_idx = lines
        .iter()
        .position(|l| l.contains("cmd=save_as_reopen status=ok"))
        .expect("missing save_as_reopen line");
    let pre_reopen = &lines[..reopen_idx];
    let reopen_line = lines[reopen_idx];
    let post_reopen = &lines[reopen_idx + 1..];

    assert_eq!(
        line_payloads(pre_reopen, 2),
        vec![
            "cmd=revert-all status=ok generation=1 edit_sequence=0 reverted_slots=0 dirty=false changes=0 undo_depth=0 redo_depth=0"
        ]
    );
    let preview_dirty = line_payloads(pre_reopen, 9);
    assert_eq!(preview_dirty.len(), 9);
    assert!(preview_dirty[0].starts_with(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=6 dirty=true active_plugin=mod.esp changed_forms=3 changed_slots=8 "
    ));
    let save_dirty_lines = line_payloads(pre_reopen, 10);
    assert_eq!(save_dirty_lines.len(), 1);
    assert!(
        save_dirty_lines[0].contains("cmd=save_as status=ok")
            && save_dirty_lines[0].contains("changed_slots=8 edit_sequence=6")
    );
    assert!(line_payloads(pre_reopen, 11)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(pre_reopen, 12)[0].starts_with("expect_err=ok error=InvalidSelection"));
    assert!(line_payloads(pre_reopen, 13)[0].starts_with(
        "expect_err=ok error=StaleRevision retained_open=true retained_generation=1 retained_edit_sequence=6 retained_dirty=true retained_changes=8"
    ));

    assert_eq!(
        line_payloads(pre_reopen, 14),
        vec![
            "cmd=revert-all status=ok generation=1 edit_sequence=7 reverted_slots=8 dirty=false changes=0 undo_depth=7 redo_depth=0"
        ]
    );
    assert_eq!(
        line_payloads(pre_reopen, 15),
        vec![
            "cmd=revert-all status=ok generation=1 edit_sequence=7 reverted_slots=0 dirty=false changes=0 undo_depth=7 redo_depth=0"
        ]
    );
    let preview_reverted = line_payloads(pre_reopen, 16);
    assert_eq!(preview_reverted.len(), 1);
    assert!(preview_reverted[0].starts_with(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=7 dirty=false active_plugin=mod.esp changed_forms=0 changed_slots=0 "
    ));
    let save_reverted_lines = line_payloads(pre_reopen, 17);
    assert_eq!(save_reverted_lines.len(), 1);
    assert!(
        save_reverted_lines[0].contains("cmd=save_as status=ok")
            && save_reverted_lines[0].contains("changed_slots=0 edit_sequence=7")
    );
    assert_eq!(
        line_payloads(pre_reopen, 18),
        vec!["cmd=undo status=ok generation=1 edit_sequence=8 dirty=true changes=8"]
    );
    let preview_undone = line_payloads(pre_reopen, 19);
    assert_eq!(preview_undone.len(), 9);
    assert!(preview_undone[0].starts_with(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=1 edit_sequence=8 dirty=true active_plugin=mod.esp changed_forms=3 changed_slots=8 "
    ));
    assert_eq!(preview_undone[1..], preview_dirty[1..]);
    let save_undone_lines = line_payloads(pre_reopen, 20);
    assert_eq!(save_undone_lines.len(), 1);
    assert!(
        save_undone_lines[0].contains("cmd=save_as status=ok")
            && save_undone_lines[0].contains("changed_slots=8 edit_sequence=8")
    );
    assert_eq!(
        line_payloads(pre_reopen, 21),
        vec![
            "cmd=redo status=ok generation=1 edit_sequence=9 dirty=false changes=0 undo_depth=7 redo_depth=0"
        ]
    );

    assert!(
        reopen_line.starts_with("line=22 cmd=save_as_reopen status=ok ")
            && reopen_line.contains("changed_slots=0 generation=2 edit_sequence=0 dirty=false")
    );

    let post_status = line_payloads(post_reopen, 23);
    assert_eq!(post_status.len(), 1);
    assert!(
        post_status[0].starts_with(
            "cmd=status open=true generation=2 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=Some(\"Mod.esp\")"
        ) && post_status[0].ends_with(" redo_depth=0")
    );
    assert_eq!(
        line_payloads(post_reopen, 24),
        vec!["cmd=slots form=mod.esp:801 count=4 raw=[00000801,01000801,00000810,02000809]"]
    );
    assert_eq!(
        line_payloads(post_reopen, 25),
        vec!["cmd=slots form=mod.esp:802 count=3 raw=[00000820,00000801,00000810]"]
    );
    assert_eq!(
        line_payloads(post_reopen, 26),
        vec!["cmd=slots form=mod.esp:803 count=3 raw=[00000801,00000801,00000810]"]
    );
    let post_changes = line_payloads(post_reopen, 27);
    assert_eq!(post_changes.len(), 1);
    assert!(post_changes[0].starts_with(
        "cmd=changes status=ok coverage=partial_active_own_flst_lnam generation=2 edit_sequence=0 dirty=false active_plugin=mod.esp changed_forms=0 changed_slots=0 "
    ));
    let post_inspect = line_payloads(post_reopen, 28);
    assert!(post_inspect[0].starts_with("cmd=inspect status=ok generation=2 edit_sequence=0 "));
    assert!(post_inspect
        .iter()
        .any(|l| l == "cmd=inspect_slots total=4 offset=0 returned=4 has_more=false modified=0"));
    let post_incoming = line_payloads(post_reopen, 29);
    assert!(post_incoming[0].starts_with(
        "cmd=incoming status=ok coverage=partial_physical_flst scan_status=complete generation=2 edit_sequence=0 "
    ));
    assert_eq!(post_incoming.len(), 2);
    assert!(
        post_incoming[1].contains("cmd=incoming_ref ")
            && post_incoming[1].contains("source=mod.esp:000801 ")
            && post_incoming[1]
                .contains("slot=1 raw=01000801 original_raw=01000801 modified=false")
    );

    assert_eq!(fs::read(&mod_path).unwrap(), fixture.bytes);

    let mut expected_dirty = fixture.bytes.clone();
    expected_dirty[fixture.flst_a_offsets[0]..fixture.flst_a_offsets[0] + 4]
        .copy_from_slice(&0x01000801u32.to_le_bytes());
    expected_dirty[fixture.flst_a_offsets[1]..fixture.flst_a_offsets[1] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());
    expected_dirty[fixture.flst_a_offsets[2]..fixture.flst_a_offsets[2] + 4]
        .copy_from_slice(&0x02000809u32.to_le_bytes());
    expected_dirty[fixture.flst_a_offsets[3]..fixture.flst_a_offsets[3] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());
    expected_dirty[fixture.flst_b_offsets[0]..fixture.flst_b_offsets[0] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());
    expected_dirty[fixture.flst_b_offsets[2]..fixture.flst_b_offsets[2] + 4]
        .copy_from_slice(&0x00000820u32.to_le_bytes());
    expected_dirty[fixture.flst_dup_offsets[1]..fixture.flst_dup_offsets[1] + 4]
        .copy_from_slice(&0x00000810u32.to_le_bytes());
    expected_dirty[fixture.flst_dup_offsets[2]..fixture.flst_dup_offsets[2] + 4]
        .copy_from_slice(&0x00000801u32.to_le_bytes());

    let copy_dirty_bytes = fs::read(dir.path().join("copy-dirty").join("Mod.esp")).unwrap();
    let copy_reverted_bytes = fs::read(dir.path().join("copy-reverted").join("Mod.esp")).unwrap();
    let copy_undone_bytes = fs::read(dir.path().join("copy-undone").join("Mod.esp")).unwrap();
    let copy_reopen_bytes = fs::read(dir.path().join("copy-reopen").join("Mod.esp")).unwrap();

    assert_eq!(copy_dirty_bytes, expected_dirty);
    assert_ne!(copy_dirty_bytes, fixture.bytes);
    assert_eq!(copy_reverted_bytes, fixture.bytes);
    assert_ne!(copy_reverted_bytes, copy_dirty_bytes);
    assert_eq!(copy_undone_bytes, copy_dirty_bytes);
    assert_ne!(copy_undone_bytes, copy_reverted_bytes);
    assert_eq!(copy_reopen_bytes, fixture.bytes);

    let modified_offsets = [
        fixture.flst_a_offsets[0],
        fixture.flst_a_offsets[1],
        fixture.flst_a_offsets[2],
        fixture.flst_a_offsets[3],
        fixture.flst_b_offsets[0],
        fixture.flst_b_offsets[2],
        fixture.flst_dup_offsets[1],
        fixture.flst_dup_offsets[2],
    ];
    let diff_positions: Vec<usize> = fixture
        .bytes
        .iter()
        .zip(&copy_dirty_bytes)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    assert!(!diff_positions.is_empty());
    for pos in &diff_positions {
        assert!(modified_offsets
            .iter()
            .any(|&off| *pos >= off && *pos < off + 4));
    }
}

#[test]
fn cli_revert_all_closed_and_readonly_rejected() {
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
expect_err revert-all 0:0
open \"{base}\" \"{light}\" \"{modp}\"
expect_err revert-all 1:0
status
close
expect_err revert-all 0:1
",
        base = base_path.display(),
        light = light_path.display(),
        modp = mod_path.display(),
    );
    fs::write(&script_path, script).unwrap();

    let stdout = run_doc_script(&script_path);
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(line_payloads(&lines, 1)[0].starts_with("expect_err=ok error=NoDocument "));
    assert!(line_payloads(&lines, 3)[0].starts_with(
        "expect_err=ok error=Edit reason=NoActiveFile retained_open=true retained_generation=1 retained_edit_sequence=0 retained_dirty=false retained_changes=0 retained_active=None retained_undo_depth=0 retained_redo_depth=0"
    ));
    let status_line = &line_payloads(&lines, 4)[0];
    assert!(
        status_line.starts_with(
            "cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=None "
        ) && status_line.ends_with(" redo_depth=0")
    );
    assert_eq!(
        line_payloads(&lines, 5),
        vec!["cmd=close status=ok generation=0 edit_sequence=1"]
    );
    assert!(line_payloads(&lines, 6)[0].starts_with("expect_err=ok error=NoDocument "));
    assert_eq!(fs::read(&mod_path).unwrap(), fixture.bytes);
}

#[test]
#[ignore = "requires installed Fallout4.esm fixture via CK_CLI_DATA"]
fn installed_fallout4_readonly_revert_all_no_active_refused() {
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
expect_err revert-all 1:0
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
    assert!(line_payloads(&lines, 1)[0]
        .starts_with("cmd=open status=ok generation=1 edit_sequence=0 active=None "));
    assert!(line_payloads(&lines, 2)[0].starts_with(
        "expect_err=ok error=Edit reason=NoActiveFile retained_open=true retained_generation=1 retained_edit_sequence=0 retained_dirty=false retained_changes=0 retained_active=None retained_undo_depth=0 retained_redo_depth=0"
    ));
    let status_line = &line_payloads(&lines, 3)[0];
    assert!(
        status_line.starts_with(
            "cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0 active=None "
        ) && status_line.ends_with(" redo_depth=0")
    );
    assert_eq!(
        line_payloads(&lines, 4),
        vec!["cmd=close status=ok generation=0 edit_sequence=1"]
    );

    let meta_after = fs::metadata(&base).unwrap();
    assert_eq!(meta_after.len(), len_before);
    assert_eq!(meta_after.modified().unwrap(), mtime_before);
}
