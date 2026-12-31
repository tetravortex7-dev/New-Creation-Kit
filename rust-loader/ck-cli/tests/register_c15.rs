use ck_document::{
    CancelControl, Command, Document, DocumentConfig, Error, OpenRequest, Phase, PluginInput,
    UnsupportedFeature,
};
use std::{fs, path::Path, process::Command as Process};

const Z: &str = "NckC15ZParent.esm";
const A: &str = "NckC15AParent.esm";
const X: &str = "NckC15Active.esp";
const ACTIVE_LINE: &str = "cmd=active-masters selected=[\"NckC15ZParent.esm\", \"NckC15AParent.esm\", \"NckC15Active.esp\"] active=Some(\"NckC15Active.esp\") masters=[\"NckC15ZParent.esm\", \"NckC15AParent.esm\"]";

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn rec(tag: &[u8; 4], flags: u32, id: u32, data: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(data.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        data,
    ]
    .concat()
}

fn fixture(flags: u32, masters: &[&str], edid: &str, value: f32) -> Vec<u8> {
    let mut header = sub(
        b"HEDR",
        &[
            0.95f32.to_le_bytes(),
            1u32.to_le_bytes(),
            0x801u32.to_le_bytes(),
        ]
        .concat(),
    );
    for m in masters {
        header.extend(sub(b"MAST", &[m.as_bytes(), &[0]].concat()));
        header.extend(sub(b"DATA", &[0; 8]));
    }
    let glob = rec(
        b"GLOB",
        0,
        ((masters.len() as u32) << 24) | 0x800,
        &[
            sub(b"EDID", &[edid.as_bytes(), &[0]].concat()),
            sub(b"FLTV", &value.to_le_bytes()),
        ]
        .concat(),
    );
    [
        rec(b"TES4", flags, 0, &header),
        [
            b"GRUP".as_slice(),
            &(24u32 + glob.len() as u32).to_le_bytes(),
            b"GLOB",
            &[0; 12],
        ]
        .concat(),
        glob,
    ]
    .concat()
}

fn inputs() -> Vec<PluginInput> {
    vec![
        PluginInput::from_memory(Z, fixture(1, &[], "NckC15ZGlobal", 11.25), false),
        PluginInput::from_memory(A, fixture(1, &[], "NckC15AGlobal", 22.5), false),
        PluginInput::from_memory(X, fixture(0, &[Z, A], "NckC15ActiveGlobal", 33.75), true),
    ]
}

fn direct() -> Document {
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(OpenRequest::new(inputs()), CancelControl::none())
        .unwrap();
    doc
}

#[test]
fn selected_roles_declared_order_and_non_mutation() {
    let mut doc = direct();
    let rev = doc.revision();
    let listing = doc.active_master_list(&rev).unwrap();
    assert_eq!(
        listing
            .selected
            .iter()
            .map(|p| (&*p.raw_name, p.is_active, p.is_effective_master))
            .collect::<Vec<_>>(),
        [(Z, false, true), (A, false, true), (X, true, false)]
    );
    assert_eq!(listing.active.unwrap().plan_index, 2);
    assert_eq!(listing.declared_masters, [Z, A]);
    assert_eq!(
        doc.forms()
            .iter()
            .filter(|f| f.is_active_own)
            .map(|f| (&*f.namespace, f.local_id))
            .collect::<Vec<_>>(),
        [("nckc15active.esp", 0x800)]
    );
    assert_eq!(
        doc.projected_glob_fltv(&rev, doc.find_form(X, 0x800).unwrap())
            .unwrap(),
        33.75f32.to_bits()
    );
    assert_eq!(
        (doc.is_dirty(), doc.undo_depth(), doc.redo_depth()),
        (false, 0, 0)
    );
    assert!(doc.check_revision(&rev).is_ok());
    for (name, bits) in [(Z, 11.25f32), (A, 22.5), (X, 33.75)] {
        let info = doc.inspect_typed_by_key(&rev, name, 0x800).unwrap();
        let ck_document::TypedInspectionPayload::GlobV131 { fields, .. } = info.payload else {
            panic!("missing typed GLOB for {name}");
        };
        assert_eq!(fields.fltv.unwrap().raw_bits(), bits.to_bits());
    }
    let mut reordered = inputs();
    reordered.swap(0, 1);
    reordered[2] = PluginInput::from_memory(
        X,
        fixture(0, &["NCKC15ZPARENT.ESM", A], "NckC15ActiveGlobal", 33.75),
        true,
    );
    doc.reload(&rev, OpenRequest::new(reordered), CancelControl::none())
        .unwrap();
    let listing = doc.active_master_list(&doc.revision()).unwrap();
    assert_eq!(
        listing
            .selected
            .iter()
            .map(|p| &*p.raw_name)
            .collect::<Vec<_>>(),
        [A, Z, X]
    );
    assert_eq!(listing.declared_masters, ["NCKC15ZPARENT.ESM", A]);
    assert!(matches!(
        doc.active_master_list(&rev),
        Err(Error::StaleRevision)
    ));
}

#[test]
fn no_active_is_not_a_masterless_active_and_closed_is_not_empty() {
    let mut doc = Document::new(DocumentConfig::default());
    assert!(matches!(
        doc.active_master_list(&doc.revision()),
        Err(Error::NoDocument)
    ));
    let mut read_only = inputs();
    read_only[2].active = false;
    doc.open(OpenRequest::new(read_only), CancelControl::none())
        .unwrap();
    let list = doc.active_master_list(&doc.revision()).unwrap();
    assert_eq!(list.selected.len(), 3);
    assert!(list.selected.iter().all(|p| !p.is_active));
    assert!(list.active.is_none());
    assert!(list.declared_masters.is_empty());
    assert!(doc.forms().iter().all(|f| !f.is_active_own));
}

#[test]
fn rejected_reload_preserves_dirty_history_and_the_published_selection() {
    let mut doc = direct();
    let form = doc.find_form(X, 0x800).unwrap();
    doc.execute(Command::SetGlobFltv {
        revision: doc.revision(),
        form,
        bits: 65f32.to_bits(),
    })
    .unwrap();
    let rev = doc.revision();
    let reader = doc.reader();
    let mut bad_order = inputs();
    bad_order.swap(1, 2);
    let mut missing = inputs();
    missing.remove(0);
    let mut cycle = inputs();
    cycle[0] = PluginInput::from_memory(Z, fixture(1, &[A], "Z", 1.), false);
    cycle[1] = PluginInput::from_memory(A, fixture(1, &[Z], "A", 1.), false);
    let mut invalid = inputs();
    invalid[2] = PluginInput::from_memory(X, fixture(0, &["bad/name.esm"], "X", 1.), true);
    let mut base_active = inputs();
    base_active[0].name = "Fallout4.esm".into();
    base_active[0].active = true;
    base_active.truncate(1);
    for (bad, cause) in [
        (bad_order, "requested order differs"),
        (missing, "MissingMaster"),
        (cycle, "DependencyCycle"),
        (invalid, "InvalidMasterName"),
        (base_active, "BaseMasterCannotBeActive"),
    ] {
        let request = OpenRequest::new(bad).with_discard_unsaved(true);
        let err = doc
            .reload(&rev, request, CancelControl::none())
            .unwrap_err();
        assert!(
            matches!(&err, Error::OpenFailed { phase: Phase::Masters, detail, .. } if detail.contains(cause)),
            "{cause}: {err:?}"
        );
        assert!(doc.check_revision(&rev).is_ok());
        assert_eq!(reader.current().unwrap().generation(), rev.generation());
        assert_eq!(
            doc.projected_glob_fltv(&rev, form).unwrap(),
            65f32.to_bits()
        );
        assert_eq!(
            (doc.is_dirty(), doc.undo_depth(), doc.redo_depth()),
            (true, 1, 0)
        );
        assert_eq!(
            doc.active_master_list(&rev).unwrap().declared_masters,
            [Z, A]
        );
    }
}

#[test]
fn compact_active_never_reported_as_ordinary() {
    let mut doc = Document::new(DocumentConfig::default());
    let inputs = vec![PluginInput::from_memory(
        "Light.esp",
        fixture(0x200, &[], "LightGlobal", 1.),
        true,
    )];
    doc.open(OpenRequest::new(inputs), CancelControl::none())
        .unwrap();
    assert!(matches!(
        doc.active_master_list(&doc.revision()),
        Err(Error::Unsupported(UnsupportedFeature::ActiveMasterListRole))
    ));
    assert!(!doc.is_dirty());
}

fn cli(dir: &Path, script: &str, label: &str) -> String {
    let script_path =
        std::env::temp_dir().join(format!("nck-c15-{label}-{}.txt", std::process::id()));
    fs::write(&script_path, script).unwrap();
    let output = Process::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir)
        .args(["--profile", "strict", "--document-script"])
        .arg(&script_path)
        .output()
        .unwrap();
    fs::remove_file(script_path).unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(text.contains("status=complete coverage=partial"));
    text
}

#[test]
fn actual_cli_closed_masterless_active_stale_revision_and_bad_syntax() {
    let text = cli(&std::env::temp_dir(),
        "expect_err active-masters 0:0\nnew-esp Case.esp\nactive-masters 1:0\nexpect_err active-masters 3:0\nexpect_err active-masters\nstatus", "inline");
    for fragment in ["line=1 expect_err=ok error=NoDocument",
        "line=3 cmd=active-masters selected=[\"Case.esp\"] active=Some(\"Case.esp\") masters=[]",
        "line=4 expect_err=ok error=StaleRevision", "line=5 expect_err=ok error=InvalidSelection",
        "line=6 cmd=status open=true generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0"] {
        assert!(text.contains(fragment), "{text}");
    }
}

#[test]
#[ignore = "requires NCK_C15_FIXTURES with the three exact disposable stock-observed files"]
fn windows_stock_observed_selection_cli() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("NCK_C15_FIXTURES").expect("NCK_C15_FIXTURES is required"),
    );
    let verify = || {
        for input in inputs() {
            let ck_document::PluginSource::Memory(bytes) = input.source else {
                unreachable!()
            };
            assert_eq!(fs::read(dir.join(input.name)).unwrap(), bytes);
        }
    };
    verify();
    let text = cli(&dir, &format!("open active={X} {Z} {A} {X}\nactive-masters 1:0\nforms\nstatus\nexpect_err reload 1:0 {X} {Z} {A} active={X}\nactive-masters 1:0\nreload 1:0 {Z} {A} {X}\nactive-masters 2:0\ninspect-typed {Z}:800\ninspect-typed {A}:800\ninspect-typed {X}:800"), "stock");
    assert_eq!(text.matches(ACTIVE_LINE).count(), 2, "{text}");
    for name in ["nckc15zparent.esm", "nckc15aparent.esm", "nckc15active.esp"] {
        assert!(
            text.lines().any(
                |l| l.starts_with(&format!("line=3 cmd=forms form={name}:000800 "))
                    && l.ends_with(if name == "nckc15active.esp" {
                        "active_own=true"
                    } else {
                        "active_own=false"
                    })
            ),
            "{text}"
        );
    }
    assert!(
        text.contains("line=4 cmd=status open=true generation=1 edit_sequence=0 dirty=false"),
        "{text}"
    );
    assert!(
        text.lines().any(
            |l| l.starts_with("line=5 expect_err=ok error=OpenFailed phase=Masters")
                && l.contains("requested order differs")
        ),
        "{text}"
    );
    assert!(text.contains("line=8 cmd=active-masters selected=[\"NckC15ZParent.esm\", \"NckC15AParent.esm\", \"NckC15Active.esp\"] active=None masters=[]"), "{text}");
    for (line, value) in [(9, 11.25f32), (10, 22.5), (11, 33.75)] {
        assert!(
            text.lines().any(
                |l| l.starts_with(&format!("line={line} cmd=typed_field tag=FLTV "))
                    && l.contains(&format!("raw_bits={:08X} ", value.to_bits()))
            ),
            "{text}"
        );
    }
    verify();
}

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "positive strict file-backed selection requires verified Windows storage"
)]
fn windows_cli_invalid_reloads_retain_active_and_history() {
    let dir = std::env::temp_dir().join(format!("nck-c15-invalid-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let scratch = Scratch(dir);
    let mut files = vec![];
    for input in inputs() {
        let ck_document::PluginSource::Memory(data) = input.source else {
            unreachable!()
        };
        files.push((input.name, data));
    }
    for (name, flags, deps) in [
        ("Bad.esp", 0, vec!["bad/name.esm"]),
        ("Cycle1.esm", 1, vec!["Cycle2.esm"]),
        ("Cycle2.esm", 1, vec!["Cycle1.esm"]),
        ("Fallout4.esm", 1, vec![]),
        ("Compact.esp", 0x200, vec![]),
    ] {
        files.push((name.to_string(), fixture(flags, &deps, "Probe", 1.)));
    }
    for (name, bytes) in &files {
        fs::write(scratch.0.join(name), bytes).unwrap();
    }
    let mut script = format!("open {Z} {A} {X} active={X}\nset-glob-fltv 1:0 {X}:800 42820000\n");
    let invalid = [
        (format!("{A} {X} active={X}"), "MissingMaster"),
        (format!("{X} {Z} {A} active={X}"), "requested order differs"),
        ("Cycle1.esm Cycle2.esm".into(), "DependencyCycle"),
        ("Bad.esp active=Bad.esp".into(), "InvalidMasterName"),
        (
            "Fallout4.esm active=Fallout4.esm".into(),
            "BaseMasterCannotBeActive",
        ),
    ];
    for (args, _) in &invalid {
        script.push_str(&format!(
            "expect_err reload 1:1 discard {args}\nactive-masters 1:1\n"
        ));
    }
    script.push_str(&format!("glob-fltv 1:1 {X}:800\nreload 1:1 discard Compact.esp active=Compact.esp\nexpect_err active-masters 2:0\nstatus"));
    let text = cli(&scratch.0, &script, "negative");
    for (i, (_, reason)) in invalid.iter().enumerate() {
        let line = 3 + 2 * i;
        assert!(text.lines().any(|l| l.starts_with(&format!("line={line} expect_err=ok error=OpenFailed phase=Masters")) && l.contains(reason) && l.contains("retained_generation=1 retained_edit_sequence=1 retained_dirty=true retained_changes=1") && l.contains("retained_undo_depth=1 retained_redo_depth=0")), "{text}");
        assert!(
            text.lines()
                .any(|l| l == format!("line={} {ACTIVE_LINE}", line + 1)),
            "{text}"
        );
    }
    assert!(
        text.contains("effective_bits=42820000 pending=true dirty=true"),
        "{text}"
    );
    assert!(
        text.contains("error=Unsupported feature=ActiveMasterListRole"),
        "{text}"
    );
    for (name, bytes) in files {
        assert_eq!(fs::read(scratch.0.join(name)).unwrap(), bytes);
    }
}
