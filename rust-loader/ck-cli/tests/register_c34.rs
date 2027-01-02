use ck_document::{
    AllPendingChangesQuery, CancelControl, Document, DocumentConfig, Error, OpenRequest,
    PendingChange, PendingScope, Phase, PluginInput, SaveAsRequest, TypedInspectionPayload,
};
use ck_edit::CreateGlobError as Failure;
use ck_fields::GlobEdidError;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const FILE: &str = "NckC33Native.esp";
const NATIVE_ORIGINAL_ESP: &[u8; 185] = b"\
    TES4\x2a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x83\x00\x00\x00\
    HEDR\x0c\x00\x00\x00\x80\x3f\x02\x00\x00\x00\x01\x08\x00\x00\
    CNAM\x08\x00DEFAULT\x00\
    INTV\x04\x00\x01\x00\x00\x00\
    GRUP\x77\x00\x00\x00MISC\x00\x00\x00\x00\x22\x36\x00\x00\x00\x00\x00\x00\
    MISC\x47\x00\x00\x00\x00\x00\x00\x00\x00\x08\x00\x00\x22\x36\x00\x00\x83\x00\x00\x00\
    EDID\x0f\x00NckC33Original\x00\
    OBND\x0c\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\
    FULL\x0c\x00NCK Control\x00\
    DATA\x08\x00\x11\x00\x00\x00\x00\x00\xa0\x3f";

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nck-c34-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn open(bytes: &[u8], config: DocumentConfig) -> Document {
    let mut d = Document::new(config);
    d.open(
        OpenRequest::new(vec![PluginInput::from_memory(FILE, bytes.to_vec(), true)]),
        CancelControl::none(),
    )
    .unwrap();
    d
}

fn save(d: &mut Document, root: &Path, leaf: &str, expected: &[u8]) {
    let before = d.status();
    let report = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.to_owned(), leaf))
        .unwrap();
    assert_eq!(before, d.status());
    assert_eq!(
        (
            report.changed_miscs,
            report.changed_globs,
            report.changed_slots,
            report.changed_kywds
        ),
        (usize::from(d.is_dirty()), 0, 0, 0)
    );
    assert_eq!(fs::read(report.output).unwrap(), expected);
}

fn inspect(d: &Document, expected: &[u8]) {
    let h = d.find_form(FILE, 0x800).unwrap();
    let info = d.inspect_typed_form(&d.revision(), h).unwrap();
    assert_eq!(info.winner_raw_form_id, Some(0x800));
    assert_eq!(info.winner_internal_version, Some(131));
    let TypedInspectionPayload::MiscV131 { fields, .. } = info.payload else {
        panic!("expected MISC v131")
    };
    assert_eq!(fields.edid().raw_bytes(), b"NckC33Original\0");
    assert_eq!(fields.data().raw_bytes(), &expected[177..185]);
}

fn oracle(source: &[u8], value: i32) -> Vec<u8> {
    assert_eq!(source, NATIVE_ORIGINAL_ESP);
    assert_eq!(
        &source[171..],
        b"DATA\x08\x00\x11\x00\x00\x00\x00\x00\xa0\x3f"
    );
    let mut expected = source.to_vec();
    expected[177..181].copy_from_slice(&value.to_le_bytes());
    expected
}

fn lifecycle(source: &[u8], root: &Path, value: i32) {
    let expected = oracle(source, value);
    let mut d = open(source, Default::default());
    let r = d.revision();
    let h = d.select_form(&r, FILE, 0x800).unwrap().handle();
    let result = d
        .set_misc_value(&r, h, value, CancelControl::none())
        .unwrap();
    assert!(result.changed);
    assert_eq!(
        (result.raw_form_id, result.published_form_id, result.value),
        (0x800, 0x800, value)
    );
    assert_eq!(
        (
            d.revision().generation(),
            d.revision().edit_sequence(),
            d.undo_depth(),
            d.redo_depth()
        ),
        (2, 1, 1, 0)
    );
    assert!(d.current_selection().unwrap().is_none());
    assert!(matches!(
        d.set_misc_value(&r, h, 17, CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.set_misc_value(&d.revision(), h, 17, CancelControl::none()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        d.set_misc_value(&d.revision(), result.form, 17, CancelControl::none()),
        Err(Error::GlobEdid(Failure::DraftNotClean))
    ));
    for scope in [
        PendingScope::All,
        PendingScope::Misc,
        PendingScope::Glob,
        PendingScope::Kywd,
    ] {
        let page = d
            .all_pending_changes(
                &d.revision(),
                &AllPendingChangesQuery {
                    scope,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(page.total_changes, 1);
        if matches!(scope, PendingScope::All | PendingScope::Misc) {
            assert!(
                matches!(page.changes.as_slice(),[PendingChange::MiscValue{source}] if source.handle()==result.form)
            );
        } else {
            assert!(page.changes.is_empty());
        }
    }
    inspect(&d, &expected);
    save(&mut d, root, "edited", &expected);
    d.undo_steps(&d.revision(), 1).unwrap();
    inspect(&d, source);
    save(&mut d, root, "undo", source);
    let current = d.select_form(&d.revision(), FILE, 0x800).unwrap().handle();
    let before = d.status();
    assert_eq!(d.redo_depth(), 1);
    assert!(
        !d.set_misc_value(&d.revision(), current, 17, CancelControl::none())
            .unwrap()
            .changed
    );
    for n in [17, 0] {
        assert!(matches!(
            d.set_misc_value(
                &d.revision(),
                current,
                n,
                CancelControl::at_phase(Phase::Publish)
            ),
            Err(Error::Cancelled {
                phase: Phase::Publish,
                ..
            })
        ));
    }
    assert_eq!(before, d.status());
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), current);
    d.redo_steps(&d.revision(), 1).unwrap();
    save(&mut d, root, "redo", &expected);
    let fresh = open(
        &fs::read(root.join("redo").join(FILE)).unwrap(),
        Default::default(),
    );
    assert!(!fresh.is_dirty());
    inspect(&fresh, &expected);
}

#[test]
fn zero_multibyte_and_upper_bound_history_save() {
    for n in [0, 1, 256, 0x12345678, i32::MAX] {
        let root = Scratch::new("bounds");
        lifecycle(NATIVE_ORIGINAL_ESP, &root.0, n);
    }
}

#[test]
#[ignore = "requires NCK_C34_SOURCE_ESP pointing to the original CK image"]
fn verified_native_source_memory_save() {
    let path = PathBuf::from(std::env::var_os("NCK_C34_SOURCE_ESP").unwrap());
    let source = fs::read(&path).unwrap();
    let root = Scratch::new("native");
    lifecycle(&source, &root.0, 42);
    assert_eq!(fs::read(path).unwrap(), source);
}

#[test]
fn foreign_negative_and_budget_controls() {
    let other = open(NATIVE_ORIGINAL_ESP, Default::default());
    for source_budget in [369, 370] {
        let mut d = open(
            NATIVE_ORIGINAL_ESP,
            DocumentConfig {
                source_budget,
                ..Default::default()
            },
        );
        let r = d.revision();
        let h = d.select_form(&r, FILE, 0x800).unwrap().handle();
        let before = d.status();
        assert!(matches!(
            d.set_misc_value(&other.revision(), h, 0, CancelControl::none()),
            Err(Error::StaleRevision)
        ));
        assert!(matches!(
            d.set_misc_value(
                &r,
                other.find_form(FILE, 0x800).unwrap(),
                0,
                CancelControl::none()
            ),
            Err(Error::StaleHandle)
        ));
        for value in [-1, i32::MIN] {
            assert!(matches!(
                d.set_misc_value(&r, h, value, CancelControl::none()),
                Err(Error::GlobEdid(Failure::Edid(
                    GlobEdidError::InvalidReplacement
                )))
            ));
        }
        assert_eq!(d.status(), before);
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), h);
        let result = d.set_misc_value(&r, h, 42, CancelControl::none());
        if source_budget == 369 {
            assert!(matches!(result, Err(Error::GlobEdid(Failure::Limit))));
            assert_eq!(d.status(), before);
        } else {
            assert!(result.unwrap().changed);
        }
    }
}

fn refused(bytes: &[u8], reason: Failure) {
    let mut d = open(bytes, Default::default());
    let r = d.revision();
    let h = d.select_form(&r, FILE, 0x800).unwrap().handle();
    let before = d.status();
    for n in [17, 42] {
        let err = d
            .set_misc_value(&r, h, n, CancelControl::none())
            .unwrap_err();
        assert!(matches!(&err,Error::GlobEdid(e) if *e==reason), "{err:?}");
        assert_eq!(before, d.status());
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), h);
    }
}

#[test]
fn refuse_unverified_layout_even_for_noop() {
    for (offset, byte, reason) in [
        (8, 0x80, Failure::UnsupportedPlugin),
        (9, 2, Failure::UnsupportedPlugin),
        (34, 3, Failure::UnsupportedLayout),
        (38, 9, Failure::UnsupportedLayout),
        (78, 1, Failure::UnsupportedLayout),
        (98, 1, Failure::Edid(GlobEdidError::UnsupportedHeader)),
        (110, 130, Failure::Edid(GlobEdidError::UnsupportedHeader)),
        (159, 0, Failure::Edid(GlobEdidError::InvalidLayout)),
        (171, b'X', Failure::Edid(GlobEdidError::InvalidLayout)),
        (180, 128, Failure::UnsupportedLayout),
    ] {
        let mut bytes = *NATIVE_ORIGINAL_ESP;
        bytes[offset] = byte;
        refused(&bytes, reason);
    }
    let mut short = NATIVE_ORIGINAL_ESP[..181].to_vec();
    short[70] -= 4;
    short[94] -= 4;
    short[175] = 4;
    refused(&short, Failure::Edid(GlobEdidError::InvalidLayout));
}

#[test]
fn sibling_uniqueness_and_shifted_target() {
    let mut bytes = NATIVE_ORIGINAL_ESP.to_vec();
    bytes.extend_from_slice(&NATIVE_ORIGINAL_ESP[90..]);
    bytes[34] = 3;
    bytes[38] = 2;
    bytes[70] += 95;
    bytes[197] = 1;
    refused(&bytes, Failure::EditorIdCollision);
    bytes[215] = b'B';
    bytes[181..185].copy_from_slice(&[0xff; 4]);
    bytes[276..280].copy_from_slice(&[1, 2, 3, 4]);
    let mut d = open(&bytes, Default::default());
    let h = d.find_form(FILE, 0x801).unwrap();
    assert!(
        d.set_misc_value(&d.revision(), h, 0x12345678, CancelControl::none())
            .unwrap()
            .changed
    );
    let root = Scratch::new("siblings");
    bytes[272..276].copy_from_slice(&[0x78, 0x56, 0x34, 0x12]);
    save(&mut d, &root.0, "out", &bytes);
    bytes[110] = 130;
    let mut bad = open(&bytes, Default::default());
    let h = bad.find_form(FILE, 0x801).unwrap();
    assert!(matches!(
        bad.set_misc_value(&bad.revision(), h, 1, CancelControl::none()),
        Err(Error::GlobEdid(Failure::Edid(
            GlobEdidError::UnsupportedHeader
        )))
    ));
}
fn run_cli(dir: &Path, script: &str, code: i32) -> String {
    fs::write(dir.join("commands.txt"), script).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(code), "{stdout}\n{stderr}");
    assert_eq!(
        stdout.contains("status=complete coverage=partial"),
        code == 0
    );
    assert_eq!(stderr.is_empty(), code == 0);
    format!("{stdout}{stderr}")
}

#[test]
fn cli_decimal_grammar_and_wrong_record() {
    let root = Scratch::new("grammar");
    let mut script = String::from("new-esp Probe.esp Old 80000000\n");
    for value in ["-1", "+1", "1.0", "0x12", "2147483648", "4294967296", "1e2"] {
        script.push_str(&format!(
            "expect_err set-misc-value 1:0 Probe.esp:800 {value}\n"
        ));
    }
    script.push_str("expect_err set-misc-value 1:0 Probe.esp:800 42\nvalidate-glob 1:0 Probe.esp:800 Old 80000000");
    let out = run_cli(&root.0, &script, 0);
    assert_eq!(
        out.matches("expected decimal MISC value").count(),
        7,
        "{out}"
    );
    assert!(out.contains("UnsupportedLayout"), "{out}");
}

#[cfg(not(windows))]
#[test]
fn linux_strict_source_refusal() {
    let root = Scratch::new("refusal");
    let path = root.0.join(FILE);
    fs::write(&path, NATIVE_ORIGINAL_ESP).unwrap();
    let out=run_cli(&root.0,"open active=NckC33Native.esp NckC33Native.esp\nset-misc-value 1:0 NckC33Native.esp:800 42\nsave_as 2:1 . edited",1);
    assert!(out.contains("line=1 error=SourceLoad") && out.contains("NonLocalOrUnknownStorage"));
    assert_eq!(fs::read(path).unwrap(), NATIVE_ORIGINAL_ESP);
    assert!(!root.0.join("edited").exists());
}

fn file_workflow(dir: &Path, source: &[u8]) {
    let expected = oracle(source, 42);
    fs::write(dir.join(FILE), source).unwrap();
    let out = run_cli(
        dir,
        "open active=NckC33Native.esp NckC33Native.esp
expect_err set-misc-value 1:0 NckC33Native.esp:800 42 cancel=Publish
set-misc-value 1:0 NckC33Native.esp:800 17
set-misc-value 1:0 NckC33Native.esp:800 42
undo 2:1
redo 3:2
changes-all 4:3 scope=misc
save_as_reopen 4:3 . edited
inspect-typed NckC33Native.esp:800",
        0,
    );
    for token in [
        "Cancelled phase=Publish",
        "value=17 changed=false",
        "value=42 changed=true",
        "raw=00000800 published=00000800",
        "kind=MISC.VALUE",
        "changed_miscs=1",
        "raw_hex=2A0000000000A03F",
    ] {
        assert!(out.contains(token), "{token}: {out}");
    }
    let fresh=run_cli(dir,"open active=NckC33Native.esp edited/NckC33Native.esp\ninspect-typed NckC33Native.esp:800\nstatus",0);
    for token in [
        "NckC33Original",
        "raw_hex=2A0000000000A03F",
        "dirty=false changes=0",
    ] {
        assert!(fresh.contains(token), "{token}: {fresh}");
    }
    assert_eq!(fs::read(dir.join("edited").join(FILE)).unwrap(), expected);
    assert_eq!(fs::read(dir.join(FILE)).unwrap(), source);
    fs::remove_file(dir.join("commands.txt")).unwrap();
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows physical pin")]
fn windows_cli_fresh_process() {
    let root = Scratch::new("windows");
    file_workflow(&root.0, NATIVE_ORIGINAL_ESP);
}

#[test]
#[ignore = "requires Windows NCK_C34_SOURCE_ESP and new NCK_C34_NATIVE_DIR"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let path = PathBuf::from(std::env::var_os("NCK_C34_SOURCE_ESP").unwrap());
    let dir = PathBuf::from(std::env::var_os("NCK_C34_NATIVE_DIR").unwrap());
    assert!(dir.is_absolute());
    let source = fs::read(&path).unwrap();
    fs::create_dir(&dir).unwrap();
    file_workflow(&dir, &source);
    assert_eq!(fs::read(path).unwrap(), source);
}
fn zlib_stored_payload(raw: &[u8]) -> Vec<u8> {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in raw {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    let len = u16::try_from(raw.len()).unwrap();
    let mut out = Vec::with_capacity(4 + 2 + 1 + 4 + raw.len() + 4);
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0x78, 0x01, 0x01]);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(raw);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

#[test]
fn compressed_and_extended_data_refused() {
    let mut compressed = NATIVE_ORIGINAL_ESP[..114].to_vec();
    compressed[100] = 4;
    compressed.extend_from_slice(&zlib_stored_payload(&NATIVE_ORIGINAL_ESP[114..]));
    compressed[70] += 15;
    compressed[94] += 15;
    refused(&compressed, Failure::Edid(GlobEdidError::UnsupportedHeader));
    let mut extended = NATIVE_ORIGINAL_ESP[..171].to_vec();
    extended.extend_from_slice(b"XXXX\x04\0\x08\0\0\0DATA\0\0");
    extended.extend_from_slice(&NATIVE_ORIGINAL_ESP[177..]);
    extended[70] += 10;
    extended[94] += 10;
    refused(&extended, Failure::Edid(GlobEdidError::InvalidLayout));
}

#[test]
fn ambiguous_owner_is_not_published() {
    let mut d = Document::new(Default::default());
    let before = d.status();
    let result = d.open(
        OpenRequest::new(vec![
            PluginInput::from_memory(FILE, NATIVE_ORIGINAL_ESP.to_vec(), false),
            PluginInput::from_memory("NCKC33NATIVE.ESP", NATIVE_ORIGINAL_ESP.to_vec(), true),
        ]),
        CancelControl::none(),
    );
    assert!(
        matches!(
            result,
            Err(Error::OpenFailed {
                phase: Phase::Masters,
                ..
            })
        ),
        "{result:?}"
    );
    assert_eq!(before, d.status());
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows physical pin")]
fn windows_pin_replacement_refused() {
    for staged in [false, true] {
        let root = Scratch::new("pins");
        let path = root.0.join(FILE);
        fs::write(&path, NATIVE_ORIGINAL_ESP).unwrap();
        let mut d = Document::new(Default::default());
        d.open(
            OpenRequest::new(vec![PluginInput::from_file(path.clone(), true).unwrap()]),
            CancelControl::none(),
        )
        .unwrap();
        let h = d.find_form(FILE, 0x800).unwrap();
        if staged {
            d.set_misc_value(&d.revision(), h, 42, CancelControl::none())
                .unwrap();
        }
        let prior = d.status();
        let foreign = oracle(NATIVE_ORIGINAL_ESP, 99);
        fs::write(&path, &foreign).unwrap();
        let err = if staged {
            d.save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "out"))
                .unwrap_err()
        } else {
            d.set_misc_value(&d.revision(), h, 42, CancelControl::none())
                .unwrap_err()
        };
        assert!(matches!(err, Error::Save(ck_save::Error::Binding)));
        assert_eq!(prior, d.status());
        assert!(!root.0.join("out").exists());
        assert_eq!(fs::read(path).unwrap(), foreign);
    }
}
