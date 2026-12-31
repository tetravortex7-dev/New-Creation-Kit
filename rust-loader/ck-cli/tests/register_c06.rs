use std::{fs, path::PathBuf, process::Command};

const CREATE: &str = include_str!("../examples/c06/create.txt");
const EDIT: &str = include_str!("../examples/c06/edit.txt");
const VERIFY: &str = include_str!("../examples/c06/verify.txt");
const REJECT: &str = include_str!("../examples/c06/reject.txt");
const SEED: &str = "new-esp Probe.esp C06_Probe C1540000";
const SEED_BYTES: &[u8; 116] = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0\
HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0\
GRUP\x4a\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0\
GLOB\x1a\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0\
EDID\x0a\0C06_Probe\0FLTV\x04\0\0\0\x54\xc1";

struct Workspace(PathBuf);

impl Workspace {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nck-c06-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn run(&self, script: &str, code: i32) -> (String, String) {
        fs::write(self.0.join("commands.txt"), script).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
            .current_dir(&self.0)
            .args(["--document-script", "commands.txt"])
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{script}\n{stdout}\n{stderr}"
        );
        assert_eq!(
            stdout.contains("status=complete coverage=partial"),
            code == 0
        );
        if code == 0 {
            assert!(stderr.is_empty(), "{stderr}");
        } else {
            assert!(stderr.contains("phase=DocumentScript"), "{stderr}");
            assert!(!stdout.contains("cmd=save_as status=ok"), "{stdout}");
        }
        (stdout, stderr)
    }
    fn create(&self) {
        let (out, _) = self.run(CREATE, 0);
        assert!(out.contains("cmd=new-esp status=ok generation=1 edit_sequence=0 active=\"Probe.esp\" bytes=42 forms=0 source=memory"));
        assert!(out.contains("cmd=create-glob status=ok generation=2 edit_sequence=1 form=probe.esp:000800 edid=\"C06_Probe\" effective_bits=C1540000 dirty=true changes=1"));
        assert!(out.contains("raw_bits=C1540000 f32_view=-13.25"));
        assert!(out.contains(
            "effective_bits=C1540000 groups=1 hedr_count=2 next_form_id=00000801 coverage=target"
        ));
        assert!(out.contains("bytes=116 changed_slots=0 edit_sequence=1 changed_globs=1"));
        self.original();
    }
    fn original(&self) {
        assert_eq!(fs::read(self.0.join("seed/Probe.esp")).unwrap(), SEED_BYTES);
    }
    fn edited(&self, script: &str) {
        let (out, _) = self.run(script, 0);
        assert!(
            out.contains("original_bits=C1540000 effective_bits=422A0000 pending=true dirty=true")
        );
        assert!(out.contains("cmd=validate-glob status=ok generation=1 edit_sequence=1 form=probe.esp:000800 edid=\"C06_Probe\" effective_bits=422A0000 groups=1 hedr_count=2 next_form_id=00000801"));
        let mut expected = *SEED_BYTES;
        expected[112..].copy_from_slice(&42.5f32.to_le_bytes());
        assert_eq!(fs::read(self.0.join("final/Probe.esp")).unwrap(), expected);
        self.original();
    }
    fn no_output(&self) {
        assert_eq!(fs::read_dir(&self.0).unwrap().count(), 1);
        assert!(self.0.join("commands.txt").is_file());
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn exact_creation_and_independent_synthetic_scalar_control() {
    let w = Workspace::new("memory");
    w.create();
    w.edited(&EDIT.replacen("open active=Probe.esp seed/Probe.esp", SEED, 1));
    let (out, _) = w.run(
        &VERIFY.replacen(
            "open active=Probe.esp final/Probe.esp",
            "new-esp Probe.esp C06_Probe 422A0000",
            1,
        ),
        0,
    );
    assert!(out.contains("raw_bits=422A0000 f32_view=42.5"));
    assert!(out.contains("dirty=false changes=0 undo_depth=0"));
}

#[test]
fn failed_mutations_exit_one_before_save() {
    let w = Workspace::new("reject");
    let (_, err) = w.run(REJECT, 1);
    assert!(
        err.contains("line=2 error=Creation reason=EditorIdCollision"),
        "{err}"
    );
    w.no_output();
    for (mutation, reason) in [
        ("create-glob 1:0 Bad-Name 422A0000", "InvalidEdid"),
        ("create-glob 1:0 New 7FC00000", "NonFiniteFltv"),
        ("create-glob 1:1 New 422A0000", "StaleRevision"),
        (
            "create-glob 1:0 New 12",
            "expected eight hexadecimal digits",
        ),
        ("set-glob-fltv 1:0 Probe.esp:801 422A0000", "FormNotFound"),
        (
            "set-glob-fltv 1:0 Probe.esp:800 +22A0000",
            "expected eight hexadecimal digits",
        ),
    ] {
        let (_, err) = w.run(&format!("{SEED}\n{mutation}\nsave_as 1:0 . rejected"), 1);
        assert!(err.contains("line=2") && err.contains(reason), "{err}");
        w.no_output();
    }
}

#[test]
fn validation_fails_closed_before_save() {
    let w = Workspace::new("validate");
    for (target, reason) in [
        ("Other.esp:800 C06_Probe C1540000", "FormNotFound"),
        ("Probe.esp:801 C06_Probe C1540000", "FormNotFound"),
        ("Probe.esp:800 c06_probe C1540000", "EDID mismatch"),
        ("Probe.esp:800 C06_Probe C1540001", "FLTV mismatch"),
        ("Probe.esp:800 C06_Probe 7F800000", "nonfinite FLTV"),
    ] {
        let (_, err) = w.run(
            &format!("{SEED}\nvalidate-glob 1:0 {target}\nsave_as 1:0 . rejected"),
            1,
        );
        assert!(err.contains(reason), "{err}");
        w.no_output();
    }
}

#[test]
fn creation_history_and_exclusive_destination() {
    let w = Workspace::new("history");
    w.create();
    let (out,err)=w.run(&format!("{SEED}\ncreate-glob 1:0 Second 80000000\nexpect_err new-esp Lost.esp\nundo 2:1\nredo 3:2\nvalidate-glob 4:3 Probe.esp:801 Second 80000000\nsave_as 4:3 . seed"),1);
    assert!(out.contains("error=UnsavedChanges retained_open=true retained_generation=2 retained_edit_sequence=1 retained_dirty=true"));
    assert!(out.contains("effective_bits=80000000 groups=1 hedr_count=3 next_form_id=00000802"));
    assert!(err.contains("line=7 error=Save reason=Io"), "{err}");
    w.original();
    assert_eq!(fs::read_dir(w.0.join("seed")).unwrap().count(), 1);
}

#[test]
fn invalid_seed_and_unsupported_extension_are_refused() {
    let w = Workspace::new("badseed");
    for seed in [
        "new-esp Probe.esm",
        "new-esp ../Probe.esp",
        "new-esp Probe.esp X 7F800000",
        "new-esp Probe.esp X",
        "new-esp Probe.esp X 00000000 extra",
    ] {
        let (_, err) = w.run(&format!("{seed}\nsave_as 1:0 . rejected"), 1);
        assert!(err.contains("line=1 error=InvalidSelection"), "{err}");
        w.no_output();
    }
}

#[cfg(target_os = "linux")]
#[test]
fn strict_file_open_refuses_before_mutation() {
    let w = Workspace::new("strict");
    w.create();
    let (out, err) = w.run(EDIT, 1);
    assert!(
        err.contains("line=1 error=SourceLoad")
            && err.contains("ImmutabilityUnproven")
            && err.contains("NonLocalOrUnknownStorage"),
        "{err}"
    );
    assert!(!out.contains("cmd=set-glob-fltv"));
    assert!(!w.0.join("final").exists());
    w.original();
}

#[cfg(windows)]
#[test]
fn real_file_open_edit_save_and_fresh_process_reopen() {
    let w = Workspace::new("windows");
    w.create();
    w.edited(EDIT);
    let path = w.0.join("final/Probe.esp");
    let before = fs::read(&path).unwrap();
    let (out, _) = w.run(VERIFY, 0);
    assert!(out.contains("cmd=open status=ok generation=1 edit_sequence=0"));
    assert!(out.contains("winner_plugin=probe.esp winner_localized=false raw_id=00000800"));
    assert!(out.contains("text=\"C06_Probe\""));
    assert!(out.contains("raw_bits=422A0000 f32_view=42.5"));
    assert!(out.contains("dirty=false changes=0 undo_depth=0"));
    let (_,err)=w.run("open active=Probe.esp final/Probe.esp\ncreate-glob 1:0 c06_probe 00000000\nsave_as 2:1 . rejected",1);
    assert!(err.contains("EditorIdCollision"));
    assert!(!w.0.join("rejected").exists());
    assert_eq!(fs::read(path).unwrap(), before);
    w.original();
}

#[cfg(windows)]
#[test]
fn disk_creation_preserves_opaque_header_and_rejects_wrong_cursor() {
    let w = Workspace::new("opaque");
    let mut header = SEED_BYTES[..42].to_vec();
    header.extend_from_slice(b"CNAM\x04\0NCK\0");
    header[4] = 28;
    header[34] = 0;
    header[38] = 0;
    let path = w.0.join("Probe.esp");
    fs::write(&path, &header).unwrap();
    w.run(
        &CREATE.replacen("new-esp Probe.esp", "open active=Probe.esp Probe.esp", 1),
        0,
    );
    assert_eq!(fs::read(&path).unwrap(), header);
    let mut expected = header;
    expected[34] = 2;
    expected[38] = 1;
    expected.extend_from_slice(&SEED_BYTES[42..]);
    assert_eq!(fs::read(w.0.join("seed/Probe.esp")).unwrap(), expected);
    expected[38] = 2;
    fs::write(&path, &expected).unwrap();
    let (_,err)=w.run("open active=Probe.esp Probe.esp\nvalidate-glob 1:0 Probe.esp:800 C06_Probe C1540000\nsave_as 1:0 . rejected",1);
    assert!(err.contains("unexpected GLOB layout or HEDR"), "{err}");
    assert!(!w.0.join("rejected").exists());
    assert_eq!(fs::read(path).unwrap(), expected);
}

#[test]
fn maximum_edid_and_signed_zero_are_exact() {
    let w = Workspace::new("limit");
    let name = "X".repeat(255);
    let (out,_)=w.run(&format!("new-esp Probe.esp\ncreate-glob 1:0 {name} 80000000\nexpect_err validate-glob 2:1 Probe.esp:800 {name} 00000000\nvalidate-glob 2:1 Probe.esp:800 {name} 80000000\nsave_as 2:1 . limit"),0);
    assert!(out.contains("effective FLTV mismatch"));
    assert!(out.contains("retained_generation=2 retained_edit_sequence=1 retained_dirty=true"));
    let bytes = fs::read(w.0.join("limit/Probe.esp")).unwrap();
    assert_eq!(bytes.len(), 362);
    assert_eq!(&bytes[96..351], name.as_bytes());
    assert_eq!(&bytes[358..], &0x80000000u32.to_le_bytes());
    let (_, err) = w.run(
        &format!("new-esp Probe.esp\ncreate-glob 1:0 {name}X 80000000\nsave_as 2:1 . rejected"),
        1,
    );
    assert!(err.contains("InvalidEdid"));
    assert!(!w.0.join("rejected").exists());
}
