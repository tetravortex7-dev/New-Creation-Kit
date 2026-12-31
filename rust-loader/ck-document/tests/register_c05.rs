use ck_document::*;
use ck_edit::CreateGlobError;
use std::fs;
use std::path::PathBuf;

const NAME: &str = "Draft.esp";
const VALUE: f32 = -0.0;

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nck-c05-{}-{label}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn request(&self, name: &str) -> SaveAsRequest {
        SaveAsRequest::new(self.0.clone(), name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn one() -> Vec<u8> {
    ck_fields::build_single_glob_esp(NAME, "C02_Probe", -13.25, 116)
        .unwrap()
        .bytes
}

fn two() -> Vec<u8> {
    let mut bytes = one();
    let mut child = bytes[66..].to_vec();
    child[12..16].copy_from_slice(&0x801u32.to_le_bytes());
    child[30..39].copy_from_slice(b"C05_Probe");
    child[46..50].copy_from_slice(&VALUE.to_le_bytes());
    bytes.extend(child);
    bytes[34..38].copy_from_slice(&3u32.to_le_bytes());
    bytes[38..42].copy_from_slice(&0x802u32.to_le_bytes());
    bytes[46..50].copy_from_slice(&124u32.to_le_bytes());
    bytes
}

fn memory(bytes: Vec<u8>, config: DocumentConfig) -> Document {
    let mut doc = Document::new(config);
    doc.open(
        OpenRequest::new(vec![PluginInput::from_memory(NAME, bytes, true)]),
        CancelControl::none(),
    )
    .unwrap();
    doc
}

fn disk(path: PathBuf) -> Result<Document, Error> {
    let mut doc = Document::new(Default::default());
    doc.open(
        OpenRequest::new(vec![PluginInput::from_file(path, true).unwrap()]),
        CancelControl::none(),
    )?;
    Ok(doc)
}

fn check(doc: &Document, created: bool, dirty: bool) {
    let n = 1 + usize::from(created);
    let view = doc.view().unwrap();
    let p = &view.registry().plugins()[0];
    assert_eq!(
        doc.reader().current().unwrap().generation(),
        view.generation()
    );
    assert_eq!(p.hedr.next_form_id, 0x800 + n as u32);
    assert_eq!(p.hedr.num_records, n as u32 + 1);
    assert_eq!(p.all_groups.len(), 1);
    let group = view.registry().group(p.root_groups[0]).unwrap();
    assert_eq!(group.header.label, *b"GLOB");
    assert_eq!(group.header.group_type_raw, 0);
    assert_eq!(group.children.len(), n);
    assert_eq!(doc.forms().len(), n);
    assert_eq!(doc.load_order()[0].version_count, n);
    for (i, v) in [-13.25, VALUE].into_iter().take(n).enumerate() {
        let h = doc.find_form(NAME, 0x800 + i as u32).unwrap();
        assert_eq!(
            doc.projected_glob_fltv(&doc.revision(), h).unwrap(),
            v.to_bits()
        );
    }
    assert_eq!(doc.find_form(NAME, 0x801).is_some(), created);
    assert_eq!(doc.is_dirty(), dirty);
    assert_eq!(doc.status().change_count, usize::from(dirty));
    let page = doc
        .all_pending_changes(&doc.revision(), &Default::default(), None)
        .unwrap();
    assert_eq!(page.total_changes, usize::from(dirty));
    if dirty {
        assert!(
            matches!(&page.changes[..],[PendingChange::CreatedGlob{source,bits}] if source.local_id()==0x801 && *bits==VALUE.to_bits())
        );
    }
}

fn cycle(doc: &mut Document) {
    let initial = doc.revision();
    doc.select_form(&initial, NAME, 0x800).unwrap();
    let h = doc.create_glob(&initial, "C05_Probe", VALUE).unwrap();
    assert_eq!(doc.find_form(NAME, 0x801), Some(h));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.check_revision(&initial),
        Err(Error::StaleRevision)
    ));
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 0));
    check(doc, true, true);
    let revision = doc.revision();
    doc.execute(Command::Undo { revision }).unwrap();
    check(doc, false, false);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 1));
    let revision = doc.revision();
    doc.execute(Command::Redo { revision }).unwrap();
    check(doc, true, true);
    assert_ne!(doc.find_form(NAME, 0x801), Some(h));
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 0));
    assert_eq!(doc.revision().edit_sequence(), 3);
}

#[test]
fn exact_history_save_and_independent_memory_control() {
    let root = Scratch::new("exact");
    let mut doc = memory(
        one(),
        DocumentConfig {
            source_budget: 282,
            ..Default::default()
        },
    );
    cycle(&mut doc);
    let status = doc.status();
    let report = doc.save_as(&doc.revision(), &root.request("copy")).unwrap();
    assert_eq!(
        (report.changed_globs, report.bytes, report.edit_sequence),
        (1, 166, 3)
    );
    assert_eq!(fs::read(report.output).unwrap(), two());
    assert_eq!(status, doc.status());
    check(&memory(two(), Default::default()), true, false);
    assert_eq!(doc.undo_steps(&doc.revision(), 1).unwrap().redo_depth, 1);
    let original = doc.save_as(&doc.revision(), &root.request("base")).unwrap();
    assert_eq!(fs::read(original.output).unwrap(), one());
    assert_eq!(doc.redo_steps(&doc.revision(), 1).unwrap().undo_depth, 1);
    check(&doc, true, true);
}

#[test]
fn first_group_is_reversible() {
    let root = Scratch::new("empty");
    let mut empty = one()[..42].to_vec();
    empty[34..38].fill(0);
    empty[38..42].copy_from_slice(&0x800u32.to_le_bytes());
    let mut doc = memory(empty, Default::default());
    doc.create_glob(&doc.revision(), "C02_Probe", -13.25)
        .unwrap();
    doc.undo_steps(&doc.revision(), 1).unwrap();
    assert_eq!(doc.load_order()[0].group_count, 0);
    assert!(doc.forms().is_empty());
    doc.redo_steps(&doc.revision(), 1).unwrap();
    assert_eq!(
        fs::read(
            doc.save_as(&doc.revision(), &root.request("first"))
                .unwrap()
                .output
        )
        .unwrap(),
        one()
    );
}

#[test]
fn cancel_budget_and_occupied_output_preserve_selection_and_pending() {
    let root = Scratch::new("cancel");
    let mut doc = memory(one(), Default::default());
    cycle(&mut doc);
    let rev = doc.revision();
    let selected = doc.select_form(&rev, NAME, 0x801).unwrap();
    let before = doc.status();
    let prior = root.0.join("prior");
    fs::create_dir(&prior).unwrap();
    fs::write(prior.join(NAME), b"untouched").unwrap();
    assert!(matches!(
        doc.save_as(&rev, &root.request("prior")),
        Err(Error::Save(ck_save::Error::Io(_)))
    ));
    assert!(matches!(
        doc.save_as(&rev, &root.request("small").with_byte_limit(165)),
        Err(Error::Save(ck_save::Error::Budget))
    ));
    assert!(matches!(
        doc.save_as_cancellable(
            &rev,
            &root.request("cancel"),
            CancelControl::at_phase(Phase::Publish)
        ),
        Err(Error::Save(ck_save::Error::Cancelled))
    ));
    assert_eq!(fs::read(prior.join(NAME)).unwrap(), b"untouched");
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
    assert_eq!(doc.status(), before);
    assert_eq!(
        doc.current_selection().unwrap().unwrap().handle(),
        selected.handle()
    );
    check(&doc, true, true);
    assert!(matches!(doc.close(false), Err(Error::UnsavedChanges)));
    assert!(matches!(
        doc.undo_steps(&rev, 2),
        Err(Error::Edit(ck_edit::Error::InsufficientHistory { .. }))
    ));
    assert!(matches!(
        doc.execute(Command::SetGlobFltv {
            revision: rev.clone(),
            form: selected.handle(),
            bits: 0
        }),
        Err(Error::Creation(CreateGlobError::DraftNotClean))
    ));
    assert_eq!(doc.status(), before);
    assert_eq!(
        fs::read(doc.save_as(&rev, &root.request("retry")).unwrap().output).unwrap(),
        two()
    );
}

#[test]
fn bounds_and_validation_fail_without_history() {
    for config in [
        DocumentConfig {
            source_budget: 281,
            ..Default::default()
        },
        DocumentConfig {
            history_limit: 0,
            ..Default::default()
        },
        DocumentConfig {
            max_generations: 1,
            ..Default::default()
        },
    ] {
        let mut doc = memory(one(), config);
        let before = doc.status();
        let err = doc
            .create_glob(&doc.revision(), "C05_Probe", VALUE)
            .unwrap_err();
        match (config.history_limit, config.max_generations) {
            (0, _) => assert!(matches!(err, Error::Edit(ck_edit::Error::HistoryLimit))),
            (_, 1) => assert!(matches!(err, Error::Creation(CreateGlobError::Session(_)))),
            _ => assert!(matches!(err, Error::SourceBudgetExceeded { .. })),
        }
        assert_eq!(before, doc.status());
        check(&doc, false, false);
    }
    let mut doc = memory(one(), Default::default());
    let rev = doc.revision();
    assert!(matches!(
        doc.create_glob(&rev, "c02_probe", 1.),
        Err(Error::Creation(CreateGlobError::EditorIdCollision))
    ));
    assert!(matches!(
        doc.create_glob(&rev, "Float", f32::NAN),
        Err(Error::Creation(CreateGlobError::Candidate(_)))
    ));
    check(&doc, false, false);
}

#[test]
fn retained_view_blocks_undo_atomically_then_releases() {
    let mut doc = memory(one(), Default::default());
    let held = doc.reader().current().unwrap();
    doc.create_glob(&doc.revision(), "C05_Probe", VALUE)
        .unwrap();
    let before = doc.status();
    assert!(matches!(
        doc.undo_steps(&doc.revision(), 1),
        Err(Error::Creation(CreateGlobError::Session(_)))
    ));
    assert_eq!(doc.status(), before);
    assert_eq!(held.forms().len(), 1);
    drop(held);
    doc.undo_steps(&doc.revision(), 1).unwrap();
    check(&doc, false, false);
    let rev = doc.revision();
    let form = doc.find_form(NAME, 0x800).unwrap();
    doc.execute(Command::SetGlobFltv {
        revision: rev,
        form,
        bits: 0,
    })
    .unwrap();
    assert_eq!(doc.redo_depth(), 0);
    assert!(matches!(
        doc.create_glob(&doc.revision(), "New", 0.),
        Err(Error::Creation(CreateGlobError::DraftNotClean))
    ));
}

#[cfg(target_os = "linux")]
#[test]
fn strict_disk_refusal_preserves_saved_copy_and_pending() {
    let root = Scratch::new("linux");
    let mut doc = memory(one(), Default::default());
    cycle(&mut doc);
    let before = doc.status();
    let err = doc
        .save_as_and_reopen(
            &doc.revision(),
            &root.request("saved"),
            CancelControl::none(),
        )
        .unwrap_err();
    let Error::ReopenFailedAfterSave { saved, source } = err else {
        panic!("{err:?}")
    };
    assert!(
        matches!(*source,Error::SourceLoad{detail,..} if detail.contains("ImmutabilityUnproven"))
    );
    assert_eq!(fs::read(&saved.output).unwrap(), two());
    assert!(
        matches!(disk(saved.output),Err(Error::SourceLoad{detail,..}) if detail.contains("ImmutabilityUnproven"))
    );
    assert_eq!(doc.status(), before);
    check(&doc, true, true);
}

#[cfg(windows)]
#[test]
fn disk_original_fresh_reopen_and_clean_generation() {
    let root = Scratch::new("windows");
    let path = root.0.join(NAME);
    fs::write(&path, one()).unwrap();
    let mut doc = disk(path.clone()).unwrap();
    cycle(&mut doc);
    let rev = doc.revision();
    let saved = doc.save_as(&rev, &root.request("saved")).unwrap();
    assert_eq!(fs::read(&saved.output).unwrap(), two());
    let fresh = disk(saved.output.clone()).unwrap();
    check(&fresh, true, false);
    assert_eq!((fresh.undo_depth(), fresh.redo_depth()), (0, 0));
    let err = doc
        .save_as_and_reopen(
            &rev,
            &root.request("cancel"),
            CancelControl::at_phase(Phase::Publish),
        )
        .unwrap_err();
    assert!(
        matches!(err,Error::ReopenFailedAfterSave{source,..} if matches!(*source,Error::Cancelled{..}))
    );
    check(&doc, true, true);
    doc.save_as_and_reopen(&rev, &root.request("reopen"), CancelControl::none())
        .unwrap();
    check(&doc, true, false);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 0));
    assert_eq!(fs::read(path).unwrap(), one());
    assert_eq!(fs::read(saved.output).unwrap(), two());
}

#[cfg(windows)]
#[test]
fn replaced_original_blocks_publication() {
    let root = Scratch::new("replacement");
    let path = root.0.join(NAME);
    fs::write(&path, one()).unwrap();
    let mut doc = disk(path.clone()).unwrap();
    cycle(&mut doc);
    fs::rename(&path, root.0.join("old.esp")).unwrap();
    fs::write(&path, one()).unwrap();
    assert!(matches!(
        doc.save_as(&doc.revision(), &root.request("fail")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    check(&doc, true, true);
    assert!(!root.0.join("fail").exists());
    assert_eq!(fs::read(path).unwrap(), one());
}

#[test]
fn branch_reserves_fresh_source_counters_and_discards_redo_only_on_success() {
    let mut doc = memory(one(), Default::default());
    cycle(&mut doc);
    let first = doc.view().unwrap().registry().plugins()[0]
        .source_identity
        .generation();
    let revision = doc.load_order()[0].revision.unwrap();
    doc.undo_steps(&doc.revision(), 1).unwrap();
    let rev = doc.revision();
    assert!(matches!(
        doc.create_glob(&rev, "C02_Probe", VALUE),
        Err(Error::Creation(CreateGlobError::EditorIdCollision))
    ));
    assert_eq!(doc.redo_depth(), 1);
    let h = doc.create_glob(&rev, "NewBranch", 42.5).unwrap();
    assert_eq!(doc.redo_depth(), 0);
    assert_eq!(doc.undo_depth(), 1);
    assert_eq!(doc.find_form(NAME, 0x801), Some(h));
    assert_eq!(
        doc.projected_glob_fltv(&doc.revision(), h).unwrap(),
        42.5f32.to_bits()
    );
    assert!(
        doc.view().unwrap().registry().plugins()[0]
            .source_identity
            .generation()
            > first
    );
    assert!(doc.load_order()[0].revision.unwrap().0 > revision.0);
}
