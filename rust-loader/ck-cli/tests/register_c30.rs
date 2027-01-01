use ck_document::{
    AllPendingChangesQuery, CancelControl, CatalogQuery, CatalogSearch, Document, DocumentConfig,
    EditorIdMatch, Error, KywdField, OpenRequest, PendingChange, PendingScope, Phase, PluginInput,
    ProvenEditorIdStatus, SaveAsRequest,
};
use ck_edit::CreateGlobError as Failure;
use std::{fs, path::PathBuf, process::Command};

const FILE: &str = "NckC30.esp";
const OLD: &str = "NckOld";
const C: &[u8] = b"CNAM\x04\0\x81\x99\xaa\xff";
const T: &[u8] = b"TNAM\x04\0\x01\0\0\0";
const BOTH: &[u8] = b"CNAM\x04\0\x81\x99\xaa\xffTNAM\x04\0\x01\0\0\0";

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nck-c30-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn save(&self, d: &mut Document, leaf: &str) -> Vec<u8> {
        let before = d.status();
        let report = d
            .save_as(&d.revision(), &SaveAsRequest::new(self.0.clone(), leaf))
            .unwrap();
        assert_eq!(before, d.status());
        assert_eq!(
            (report.changed_globs, report.changed_kywds),
            (0, usize::from(d.is_dirty()))
        );
        fs::read(report.output).unwrap()
    }
    fn run(&self, script: &str) -> String {
        fs::write(self.0.join("test.txt"), script).unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
            .current_dir(&self.0)
            .args(["--document-script", "test.txt"])
            .output()
            .unwrap();
        let out = String::from_utf8(r.stdout).unwrap();
        assert!(
            r.status.success() && r.stderr.is_empty(),
            "{out} {}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert!(out.contains("status=complete coverage=partial"));
        out
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn record(id: u32, name: &str, tail: &[u8]) -> Vec<u8> {
    let mut bytes = b"KYWD".to_vec();
    bytes.extend(((7 + name.len() + tail.len()) as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(id.to_le_bytes());
    bytes.extend([0, 0, 0, 0, 131, 0, 0, 0]);
    bytes.extend(b"EDID");
    bytes.extend((name.len() as u16 + 1).to_le_bytes());
    bytes.extend(name.as_bytes());
    bytes.push(0);
    bytes.extend(tail);
    bytes
}

fn plugin(rows: &[(&str, &[u8])]) -> Vec<u8> {
    let mut bytes =
        b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f".to_vec();
    bytes.extend((1 + rows.len() as u32).to_le_bytes());
    bytes.extend((0x800 + rows.len() as u32).to_le_bytes());
    let size = 24
        + rows
            .iter()
            .map(|(n, t)| 31 + n.len() + t.len())
            .sum::<usize>();
    bytes.extend(b"GRUP");
    bytes.extend((size as u32).to_le_bytes());
    bytes.extend(b"KYWD");
    bytes.extend([0; 12]);
    for (i, (name, tail)) in rows.iter().enumerate() {
        bytes.extend(record(0x800 + i as u32, name, tail));
    }
    bytes
}
fn image(name: &str, tail: &[u8]) -> Vec<u8> {
    plugin(&[("Before", C), (name, tail), ("After", T)])
}
fn open(bytes: Vec<u8>, config: DocumentConfig) -> Document {
    let mut d = Document::new(config);
    d.open(
        OpenRequest::new(vec![PluginInput::from_memory(FILE, bytes, true)]),
        CancelControl::none(),
    )
    .unwrap();
    d
}
fn search(d: &Document, name: &str) {
    let p = d
        .catalog_page_with_search(
            &d.revision(),
            &CatalogQuery::new().with_editor_id(name),
            &CatalogSearch {
                winner_plugin: Some(FILE.into()),
                editor_id_match: Some(EditorIdMatch::Exact),
            },
            None,
        )
        .unwrap();
    assert_eq!(p.rows.len(), 1);
    assert_eq!(p.rows[0].local_id, 0x801);
    assert!(p.rows[0].is_active_own);
    assert_eq!(
        p.rows[0].editor_id,
        ProvenEditorIdStatus::Proven(name.into())
    );
}

#[test]
fn independent_images_history_noop_pending_search_and_fresh_reopen() {
    let root = Scratch::new("oracle");
    for (j, tail) in [C, T, BOTH].into_iter().enumerate() {
        for (i, name) in ["Z", "NckNew", "nCKoLD", "NckLonger_9", &"A".repeat(255)]
            .into_iter()
            .enumerate()
        {
            let mut d = open(image(OLD, tail), Default::default());
            let r = d.revision();
            let h = d.select_form(&r, FILE, 0x801).unwrap().handle();
            let result = d.set_edid(&r, h, name, CancelControl::none()).unwrap();
            assert!(result.changed);
            assert_eq!(
                (result.raw_form_id, result.published_form_id),
                (0x801, 0x801)
            );
            assert_eq!(result.record_type, ck_fields::FOURCC_KYWD);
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
                d.set_edid(&r, h, OLD, CancelControl::none()),
                Err(Error::StaleRevision)
            ));
            assert!(matches!(
                d.set_edid(&d.revision(), h, OLD, CancelControl::none()),
                Err(Error::StaleHandle)
            ));
            assert!(matches!(
                d.set_edid(&d.revision(), result.form, OLD, CancelControl::none()),
                Err(Error::GlobEdid(Failure::DraftNotClean))
            ));
            for scope in [PendingScope::Kywd, PendingScope::All, PendingScope::Glob] {
                let p = d
                    .all_pending_changes(
                        &d.revision(),
                        &AllPendingChangesQuery {
                            scope,
                            ..Default::default()
                        },
                        None,
                    )
                    .unwrap();
                assert_eq!(p.total_changes, 1);
                if scope == PendingScope::Glob {
                    assert!(p.changes.is_empty());
                } else {
                    assert!(
                        matches!(p.changes.as_slice(),[PendingChange::KywdEdid{source}] if source.handle()==result.form)
                    );
                }
            }
            search(&d, name);
            let expected = image(name, tail);
            assert_eq!(root.save(&mut d, &format!("edit{j}{i}")), expected);
            d.undo_steps(&d.revision(), 1).unwrap();
            search(&d, OLD);
            assert_eq!(root.save(&mut d, &format!("undo{j}{i}")), image(OLD, tail));
            let current = d.select_form(&d.revision(), FILE, 0x801).unwrap().handle();
            let before = d.status();
            assert!(
                !d.set_edid(&d.revision(), current, OLD, CancelControl::none())
                    .unwrap()
                    .changed
            );
            assert_eq!(before, d.status());
            assert_eq!(d.current_selection().unwrap().unwrap().handle(), current);
            d.redo_steps(&d.revision(), 1).unwrap();
            let saved = root.save(&mut d, &format!("redo{j}{i}"));
            assert_eq!(saved, expected);
            let fresh = open(saved, Default::default());
            assert!(!fresh.is_dirty());
            assert_eq!(fresh.undo_depth(), 0);
            search(&fresh, name);
            let h = fresh.find_form(FILE, 0x801).unwrap();
            if tail != T {
                assert_eq!(
                    fresh
                        .projected_kywd_scalar(&fresh.revision(), h, KywdField::Cnam)
                        .unwrap(),
                    0xffaa9981
                );
            }
            if tail != C {
                assert_eq!(
                    fresh
                        .projected_kywd_scalar(&fresh.revision(), h, KywdField::Tnam)
                        .unwrap(),
                    1
                );
            }
        }
    }
}

#[test]
fn refusal_keeps_selection_revision_history_and_original() {
    let mut d = open(image(OLD, BOTH), Default::default());
    let r = d.revision();
    let h = d.select_form(&r, FILE, 0x801).unwrap().handle();
    let before = d.status();
    let foreign = open(image(OLD, BOTH), Default::default());
    assert!(matches!(
        d.set_edid(&foreign.revision(), h, "X", CancelControl::none()),
        Err(Error::StaleRevision)
    ));
    assert!(d.set_glob_edid(&r, h, "X", CancelControl::none()).is_err());
    for name in ["", "A-B", "A B", "A\0B", "Ä", &"B".repeat(256)] {
        assert!(matches!(
            d.set_edid(&r, h, name, CancelControl::none()),
            Err(Error::GlobEdid(Failure::Edid(
                ck_fields::GlobEdidError::InvalidReplacement
            )))
        ));
    }
    for name in ["Before", "after", "BEFORE", "After"] {
        assert!(matches!(
            d.set_edid(&r, h, name, CancelControl::none()),
            Err(Error::GlobEdid(Failure::EditorIdCollision))
        ));
    }
    for name in [OLD, "New"] {
        assert!(matches!(
            d.set_edid(&r, h, name, CancelControl::at_phase(Phase::Publish)),
            Err(Error::Cancelled {
                phase: Phase::Publish,
                ..
            })
        ));
    }
    let lease = d.reserve_own_form(&r).unwrap();
    assert!(matches!(
        d.set_edid(&r, h, "New", CancelControl::none()),
        Err(Error::GlobEdid(Failure::Reserved))
    ));
    d.cancel_own_form(lease).unwrap();
    assert_eq!(before, d.status());
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), h);
    assert_eq!(
        Scratch::new("original").save(&mut d, "clean"),
        image(OLD, BOTH)
    );
}

#[test]
fn no_negative_collision_claim_for_unverified_siblings() {
    for (other, tail) in [
        ("nCKoLD", T),
        ("Bad-Name", T),
        (
            "Opaque",
            b"XXXX\x04\0\x04\0\0\0TNAM\0\0\x01\0\0\0".as_slice(),
        ),
        ("Extra", b"FULL\x04\0test"),
        ("None", b""),
        ("Doubled", b"CNAM\x04\0testCNAM\x04\0test"),
    ] {
        let mut d = open(plugin(&[(OLD, C), (other, tail)]), Default::default());
        let before = d.status();
        for name in [OLD, "Unique"] {
            assert!(matches!(
                d.set_edid(
                    &d.revision(),
                    d.find_form(FILE, 0x800).unwrap(),
                    name,
                    CancelControl::none()
                ),
                Err(Error::GlobEdid(_))
            ));
        }
        assert_eq!(before, d.status());
    }
}

#[test]
fn exact_budget_and_image_limit() {
    let total = (image(OLD, C).len() + image("Longer_1", C).len()) as u64;
    for source_budget in [total - 1, total] {
        let mut d = open(
            image(OLD, C),
            DocumentConfig {
                source_budget,
                ..Default::default()
            },
        );
        let before = d.status();
        let result = d.set_edid(
            &d.revision(),
            d.find_form(FILE, 0x801).unwrap(),
            "Longer_1",
            CancelControl::none(),
        );
        if source_budget == total {
            assert!(result.unwrap().changed);
        } else {
            assert!(matches!(result, Err(Error::GlobEdid(Failure::Limit))));
            assert_eq!(d.status(), before);
        }
    }
    let build = |n| {
        plugin(&[
            (&"A".repeat(n), C),
            (&"B".repeat(200), T),
            (&"C".repeat(200), C),
            (&"D".repeat(139), T),
        ])
    };
    assert_eq!(build(255).len(), 1024);
    let mut d = open(build(1), Default::default());
    d.set_edid(
        &d.revision(),
        d.find_form(FILE, 0x800).unwrap(),
        &"A".repeat(255),
        CancelControl::none(),
    )
    .unwrap();
    assert_eq!(Scratch::new("cap").save(&mut d, "exact"), build(255));
    let mut d = open(build(255), Default::default());
    let before = d.status();
    assert!(matches!(
        d.set_edid(
            &d.revision(),
            d.find_form(FILE, 0x801).unwrap(),
            &"B".repeat(201),
            CancelControl::none()
        ),
        Err(Error::GlobEdid(Failure::Limit))
    ));
    assert_eq!(before, d.status());
}

#[test]
fn wrong_source_or_revision_cannot_authorize_a_patch() {
    use ck_io::{MemorySource, SourceGeneration};
    use ck_masters::SourceRevision;
    use ck_session::{Plugin, Session};
    let src = MemorySource::from_vec(image(OLD, BOTH), SourceGeneration::new(1));
    let other = MemorySource::from_vec(image("Cloned", BOTH), SourceGeneration::new(1));
    let rev = SourceRevision(1);
    let view = Session::new(1, 32 << 20)
        .load(&[Plugin {
            name: FILE.as_bytes(),
            revision: Some(rev),
            active: true,
            source: &src,
        }])
        .unwrap();
    let h = view.forms()[1].handle;
    for pins in [(&src, SourceRevision(2)), (&other, rev)] {
        assert!(matches!(
            ck_edit::build_kywd_edid_edit(&view, &[pins], h, "New", 1024),
            Err(Failure::Binding)
        ));
    }
    assert_eq!(
        ck_edit::build_kywd_edid_edit(&view, &[(&src, rev)], h, "New", 1024)
            .unwrap()
            .bytes
            .unwrap(),
        image("New", BOTH)
    );
}

#[test]
fn malformed_record_size_encoding_and_framing() {
    use ck_fields::{build_kywd_v131_edid_candidate as build, GlobEdidError};
    let mut raw = record(0x800, "A", BOTH);
    let name = "X".repeat(255);
    assert_eq!(build(&raw, &name, 305), Err(GlobEdidError::OutputLimit));
    assert_eq!(build(&raw, &name, 306).unwrap(), record(0x800, &name, BOTH));
    for (offset, value) in [
        (8, 1),
        (10, 4),
        (20, 130),
        (24, b'X'),
        (28, 255),
        (30, 255),
        (31, 1),
        (36, 3),
        (42, b'C'),
    ] {
        let mut b = raw.clone();
        b[offset] = value;
        assert!(build(&b, "A", 306).is_err(), "offset {offset}");
    }
    raw[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(build(&raw, "A", 306), Err(GlobEdidError::InvalidLayout));
}

#[test]
fn header_count_cursor_ownership_and_layout_are_required() {
    for (offset, value) in [(34, 2), (38, 9), (54, 1), (78, 7), (86, 129), (74, 1)] {
        let mut b = image(OLD, BOTH);
        b[offset] = value;
        let mut d = open(b, Default::default());
        let prior = d.status();
        let h = d.find_form(FILE, 0x801).unwrap();
        assert!(
            d.set_edid(&d.revision(), h, OLD, CancelControl::none())
                .is_err(),
            "offset {offset}"
        );
        assert_eq!(prior, d.status());
    }
    let mut d = Document::new(Default::default());
    let mut parent = image(OLD, BOTH);
    parent[8] = 1;
    d.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Parent.esm", parent, false),
            PluginInput::from_memory(FILE, image(OLD, BOTH), true),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    let prior = d.status();
    for ns in ["Parent.esm", FILE] {
        let h = d.find_form(ns, 0x801).unwrap();
        assert!(matches!(
            d.set_edid(&d.revision(), h, "New", CancelControl::none()),
            Err(Error::GlobEdid(Failure::Binding))
        ));
    }
    assert_eq!(prior, d.status());
}

#[test]
fn common_command_glob_memory_and_legacy() {
    let root = Scratch::new("glob");
    let out=root.run("new-esp Probe.esp Old 80000000\nset-edid 1:0 Probe.esp:800 Updated\nundo 2:1\nset-glob-edid 3:2 Probe.esp:800 Again\nvalidate-glob 4:3 Probe.esp:800 Again 80000000");
    assert!(out.contains("type=GLOB"));
    assert!(out.contains("changed=true"));
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows physical pin")]
fn windows_cli_fresh_process() {
    let root = Scratch::new("windows");
    let path = root.0.join(FILE);
    fs::write(&path, image(OLD, BOTH)).unwrap();
    let out=root.run("open active=NckC30.esp NckC30.esp\nexpect_err set-glob-edid 1:0 NckC30.esp:801 Wrong\nexpect_err set-edid 1:0 NckC30.esp:801 AFTER\nexpect_err set-edid 1:0 NckC30.esp:801 Other cancel=Publish\nset-edid 1:0 NckC30.esp:801 NckNewKeyword\nundo 2:1\nredo 3:2\nchanges-all 4:3 scope=kywd\nsave_as_reopen 4:3 . out");
    for token in [
        "type=KYWD",
        "kind=KYWD.EDID",
        "changed_kywds=1",
        "EditorIdCollision",
    ] {
        assert!(out.contains(token), "{out}");
    }
    assert_eq!(
        fs::read(root.0.join("out").join(FILE)).unwrap(),
        image("NckNewKeyword", BOTH)
    );
    let fresh=root.run("open active=NckC30.esp out/NckC30.esp\ncatalog type=KYWD edid=NckNewKeyword mode=exact\ninspect-typed NckC30.esp:801");
    assert!(fresh.contains("edid=proven(\"NckNewKeyword\")"), "{fresh}");
    assert_eq!(fs::read(path).unwrap(), image(OLD, BOTH));
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows physical pin")]
fn windows_pin_replacement_before_edit_or_save() {
    for staged in [false, true] {
        let root = Scratch::new("pin");
        let path = root.0.join(FILE);
        fs::write(&path, image(OLD, BOTH)).unwrap();
        let mut d = Document::new(Default::default());
        d.open(
            OpenRequest::new(vec![PluginInput::from_file(path.clone(), true).unwrap()]),
            CancelControl::none(),
        )
        .unwrap();
        let h = d.find_form(FILE, 0x801).unwrap();
        if staged {
            d.set_edid(&d.revision(), h, "Updated", CancelControl::none())
                .unwrap();
        }
        let prior = d.status();
        fs::write(&path, image("Edited", BOTH)).unwrap();
        let error = if staged {
            d.save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "out"))
                .unwrap_err()
        } else {
            d.set_edid(&d.revision(), h, "Updated", CancelControl::none())
                .unwrap_err()
        };
        assert!(matches!(error, Error::Save(ck_save::Error::Binding)));
        assert_eq!(prior, d.status());
        assert!(!root.0.join("out").exists());
        assert_eq!(fs::read(path).unwrap(), image("Edited", BOTH));
    }
}
