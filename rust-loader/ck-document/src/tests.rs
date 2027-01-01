use crate::{
    CancelControl, Command, CommandOutput, Document, DocumentConfig, Error, LoadProfile,
    OpenRequest, PluginInput, SaveAsRequest, UnsupportedFeature, FULL_COMPATIBLE_BATCH,
    FULL_COMPATIBLE_WORKERS, FULL_MAX_FORMS, FULL_REGISTRY_BYTES, FULL_SINGLE_GEN_SESSION_BUDGET,
    FULL_STRUCTURAL_BYTES, FULL_TWO_GEN_SESSION_BUDGET, MAX_EXPLICIT_SESSION_BUDGET,
    STRICT_SESSION_BUDGET,
};
use ck_session::Phase;
use ck_validate::Scope;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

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

fn master_bytes() -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        2u32.to_le_bytes(),
        0x802u32.to_le_bytes(),
    ]
    .concat();
    let tes4 = record(b"TES4", 0, 0x1, &sub(b"HEDR", &hedr));
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    [tes4, group(b"KYWD", &[k1, k2])].concat()
}

fn child_esp_bytes(slots: &[u32]) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        1u32.to_le_bytes(),
        0x802u32.to_le_bytes(),
    ]
    .concat();
    let tes4 = record(
        b"TES4",
        0,
        0,
        &[
            sub(b"HEDR", &hedr),
            sub(b"MAST", b"Base.esm\0"),
            sub(b"DATA", &[0; 8]),
        ]
        .concat(),
    );
    let body: Vec<u8> = slots
        .iter()
        .flat_map(|id| sub(b"LNAM", &id.to_le_bytes()))
        .collect();
    let flst = record(b"FLST", 0x01000801, 0, &body);
    [tes4, group(b"FLST", &[flst])].concat()
}

fn scratch_dir(label: &str) -> PathBuf {
    let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("doc-test-{label}-{}-{seq}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn open_edit_stale_revision_and_dirty_lifecycle() {
    let mut doc = Document::new(DocumentConfig::default());
    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", master_bytes(), false),
        PluginInput::from_memory("Mod.esp", child_esp_bytes(&[0x801, 0x802]), true),
    ]);
    let opened = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(opened.generation, 1);
    assert_eq!(opened.active_plugin.as_deref(), Some("Mod.esp"));
    assert_eq!(opened.plugins.len(), 2);
    assert_eq!(opened.plugins[0].canonical_name, "base.esm");
    assert_eq!(opened.plugins[1].canonical_name, "mod.esp");
    assert!(!doc.is_dirty());

    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    let native_kywd = doc.find_form("base.esm", 0x801).unwrap();
    let forms = doc.forms();
    assert!(forms
        .iter()
        .any(|f| f.handle == native_kywd && matches!(f.scope, Scope::NativeOnly { .. })));

    let rev0 = opened.revision;
    let err = doc
        .execute(Command::ReplaceListSlot {
            revision: rev0.clone(),
            form: native_kywd,
            index: 0,
            original_value_from: 0,
        })
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Edit(ck_edit::Error::NotActiveOwnDefinition)
    ));
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert!(!doc.is_dirty());

    let out1 = doc
        .execute(Command::ReplaceListSlot {
            revision: rev0.clone(),
            form: flst,
            index: 0,
            original_value_from: 1,
        })
        .unwrap();
    let CommandOutput::Edited {
        revision: rev1,
        is_dirty,
        change_count,
    } = out1
    else {
        panic!("expected edited");
    };
    assert!(is_dirty && change_count == 1);
    assert_eq!(rev1.generation(), 1);
    assert_eq!(rev1.edit_sequence(), 1);

    assert!(matches!(
        doc.execute(Command::ReplaceListSlot {
            revision: rev0.clone(),
            form: flst,
            index: 1,
            original_value_from: 0,
        }),
        Err(Error::StaleRevision)
    ));

    let other_doc = Document::new(DocumentConfig::default());
    let foreign_rev = other_doc.revision_for_coordinates(1, 1);
    assert!(matches!(
        doc.execute(Command::Undo {
            revision: foreign_rev,
        }),
        Err(Error::StaleRevision)
    ));

    assert!(matches!(doc.close(false), Err(Error::UnsavedChanges)));

    let out2 = doc.execute(Command::Undo { revision: rev1 }).unwrap();
    let CommandOutput::Edited {
        revision: rev2,
        is_dirty,
        change_count,
    } = out2
    else {
        panic!("expected edited");
    };
    assert!(!is_dirty && change_count == 0);
    assert_eq!(rev2.edit_sequence(), 2);
}

#[test]
fn failed_and_cancelled_open_retains_prior_valid_dirty_session() {
    let mut doc = Document::new(DocumentConfig::default());
    let valid_req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", master_bytes(), false),
        PluginInput::from_memory("Mod.esp", child_esp_bytes(&[0x801, 0x802]), true),
    ]);
    let opened = doc.open(valid_req, CancelControl::none()).unwrap();
    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    let CommandOutput::Edited {
        revision: dirty_rev,
        ..
    } = doc
        .execute(Command::ReplaceListSlot {
            revision: opened.revision,
            form: flst,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };

    let blocked = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", master_bytes(), false),
        PluginInput::from_memory("Bad.esp", child_esp_bytes(&[0x999, 0x802]), true),
    ])
    .with_discard_unsaved(true);
    let err = doc.open(blocked, CancelControl::none()).unwrap_err();
    assert!(matches!(
        err,
        Error::OpenFailed {
            phase: Phase::Validate,
            ..
        }
    ));
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.revision().edit_sequence(), dirty_rev.edit_sequence());
    assert!(doc.is_dirty());
    assert_eq!(doc.active_plugin(), Some("Mod.esp"));

    let cancel_req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", master_bytes(), false),
        PluginInput::from_memory("Mod2.esp", child_esp_bytes(&[0x802, 0x801]), true),
    ])
    .with_discard_unsaved(true);
    let cancel_err = doc
        .open(cancel_req, CancelControl::at_phase(Phase::Publish))
        .unwrap_err();
    assert!(matches!(
        cancel_err,
        Error::Cancelled {
            phase: Phase::Publish,
            ..
        }
    ));
    assert_eq!(doc.generation(), 1);
    assert!(doc.is_dirty());
    assert_eq!(doc.active_plugin(), Some("Mod.esp"));
    assert_eq!(doc.projected_slots(flst).unwrap()[0].raw, 0x802);

    assert!(matches!(
        doc.execute(Command::Unsupported(UnsupportedFeature::VersionControl)),
        Err(Error::Unsupported(UnsupportedFeature::VersionControl))
    ));
}

#[test]
fn save_as_failure_retains_valid_dirty_session() {
    let dir = scratch_dir("save-fail");
    let mut doc = Document::new(DocumentConfig::default());
    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", master_bytes(), false),
        PluginInput::from_memory("Mod.esp", child_esp_bytes(&[0x801, 0x802]), true),
    ]);
    let opened = doc.open(req, CancelControl::none()).unwrap();
    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    let CommandOutput::Edited { revision, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: opened.revision,
            form: flst,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    let existing = dir.join("already-exists");
    fs::create_dir(&existing).unwrap();
    let err = doc
        .save_as(
            &revision,
            &SaveAsRequest::new(dir.clone(), "already-exists"),
        )
        .unwrap_err();
    assert!(matches!(err, Error::Save(ck_save::Error::Io(_))));
    assert!(doc.is_dirty());
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.revision().edit_sequence(), 1);
    fs::remove_dir(existing).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn close_unpublishes_previously_obtained_reader_and_reopen_advances_generation() {
    let mut doc = Document::new(DocumentConfig::default());
    let reader = doc.reader();
    assert!(reader.current().is_none());

    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", master_bytes(), false),
        PluginInput::from_memory("Mod.esp", child_esp_bytes(&[0x801, 0x802]), true),
    ]);
    let opened1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    assert_eq!(opened1.generation, 1);
    let held_v1 = reader.current().unwrap();
    assert_eq!(held_v1.generation(), 1);

    let flst1 = doc.find_form("mod.esp", 0x801).unwrap();
    let CommandOutput::Edited {
        revision: dirty_rev,
        ..
    } = doc
        .execute(Command::ReplaceListSlot {
            revision: opened1.revision,
            form: flst1,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };

    assert!(matches!(doc.close(false), Err(Error::UnsavedChanges)));
    assert_eq!(reader.current().unwrap().generation(), 1);

    let closed_rev = doc.close(true).unwrap();
    assert_eq!(closed_rev.generation(), 0);
    assert_eq!(closed_rev.edit_sequence(), 1);
    assert!(reader.current().is_none());
    assert_eq!(held_v1.generation(), 1);
    assert_eq!(held_v1.forms().len(), 3);

    assert!(matches!(
        doc.execute(Command::Undo {
            revision: dirty_rev.clone(),
        }),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        doc.execute(Command::Undo {
            revision: closed_rev.clone(),
        }),
        Err(Error::NoDocument)
    ));

    let opened2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(opened2.generation, 2);
    assert_eq!(reader.current().unwrap().generation(), 2);
    assert_eq!(held_v1.generation(), 1);
    drop(held_v1);

    assert!(matches!(
        doc.execute(Command::Undo {
            revision: dirty_rev,
        }),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.execute(Command::Undo {
            revision: closed_rev,
        }),
        Err(Error::StaleRevision)
    ));
}

#[test]
fn explicit_profiles_preserve_strict_default_and_enforce_bounds() {
    let strict = DocumentConfig::default();
    assert_eq!(strict.profile, LoadProfile::StrictDefault);
    assert_eq!(strict.session_budget, STRICT_SESSION_BUDGET);
    assert_eq!(strict.max_generations, 2);
    assert!(!strict.stage_limits.compact_opaque_records);
    assert!(!strict.stage_limits.ck_1_11_246);
    assert_eq!(strict.stage_limits.prep_workers, 1);
    assert_eq!(strict.stage_limits.prep_batch_size, 1);

    let full = DocumentConfig::from_profile(LoadProfile::FullStandalone);
    assert_eq!(full.profile, LoadProfile::FullStandalone);
    assert_eq!(full.session_budget, FULL_TWO_GEN_SESSION_BUDGET);
    assert_eq!(
        full.save_verifier_session_budget(),
        FULL_SINGLE_GEN_SESSION_BUDGET
    );
    assert_eq!(full.stage_limits.registry_bytes, FULL_REGISTRY_BYTES);
    assert_eq!(full.stage_limits.structural_bytes, FULL_STRUCTURAL_BYTES);
    assert_eq!(full.stage_limits.forms, FULL_MAX_FORMS);
    assert!(full.stage_limits.compact_opaque_records);
    assert!(!full.stage_limits.ck_1_11_246);
    assert_eq!(full.stage_limits.prep_workers, 1);
    assert_eq!(full.stage_limits.prep_batch_size, 1);

    let compat = DocumentConfig::from_profile(LoadProfile::FullCompatibleCk111246);
    assert_eq!(compat.profile, LoadProfile::FullCompatibleCk111246);
    assert_eq!(compat.session_budget, FULL_TWO_GEN_SESSION_BUDGET);
    assert_eq!(
        compat.save_verifier_session_budget(),
        FULL_SINGLE_GEN_SESSION_BUDGET
    );
    assert_eq!(compat.stage_limits.registry_bytes, FULL_REGISTRY_BYTES);
    assert_eq!(compat.stage_limits.structural_bytes, FULL_STRUCTURAL_BYTES);
    assert_eq!(compat.stage_limits.forms, FULL_MAX_FORMS);
    assert!(compat.stage_limits.compact_opaque_records);
    assert!(compat.stage_limits.ck_1_11_246);
    assert_eq!(compat.stage_limits.prep_workers, FULL_COMPATIBLE_WORKERS);
    assert_eq!(compat.stage_limits.prep_batch_size, FULL_COMPATIBLE_BATCH);

    assert!(full.with_stage_overrides(None, Some(3), None).is_err());
    assert!(full.with_stage_overrides(None, None, Some(10)).is_err());
    assert!(full.with_session_budget(0).is_err());
    let over = MAX_EXPLICIT_SESSION_BUDGET + 1;
    assert!(full.with_session_budget(over).is_err());
    assert!(full.with_max_generations(0).is_err());
    assert!(full.with_max_generations(5).is_err());

    let chained = full
        .with_stage_overrides(Some(true), None, None)
        .unwrap()
        .with_stage_overrides(None, Some(4), Some(128))
        .unwrap();
    assert!(chained.stage_limits.ck_1_11_246);
    assert_eq!(chained.stage_limits.prep_workers, 4);
    assert_eq!(chained.stage_limits.prep_batch_size, 128);
}

#[test]
fn tight_budget_refuses_gen2_retains_gen1_and_close_reclaims() {
    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", master_bytes(), false),
        PluginInput::from_memory("Mod.esp", child_esp_bytes(&[0x801, 0x802]), true),
    ]);
    let mut probe = Document::new(DocumentConfig::default());
    let sample = probe.open(req.clone(), CancelControl::none()).unwrap();
    let single_budget = sample.retained_bytes + 4096;

    let mut cfg = DocumentConfig::default();
    cfg.session_budget = single_budget;
    cfg.max_generations = 2;
    let mut doc = Document::new(cfg);
    let reader = doc.reader();
    let open1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    assert_eq!(open1.generation, 1);
    assert_eq!(reader.current().unwrap().generation(), 1);

    let err = doc
        .open(
            req.clone().with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(matches!(err, Error::OpenFailed { .. }));
    assert_eq!(doc.generation(), 1);
    assert_eq!(reader.current().unwrap().generation(), 1);

    doc.close(false).unwrap();
    assert!(reader.current().is_none());

    let open2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert_eq!(reader.current().unwrap().generation(), 2);
}

#[test]
fn remap_revision_overflow_keeps_redo_and_selection() {
    let mut d = Document::new(Default::default());
    d.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Base.esm", master_bytes(), false),
            PluginInput::from_memory("Mod.esp", child_esp_bytes(&[0x801]), true),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    let list = d.find_form("Mod.esp", 0x801).unwrap();
    let old = d.find_form("Base.esm", 0x801).unwrap();
    let new = d.find_form("Base.esm", 0x802).unwrap();
    d.remap_list_slot(&d.revision(), list, 0, new, CancelControl::none())
        .unwrap();
    d.undo_steps(&d.revision(), 1).unwrap();
    d.set_edit_sequence_for_test(u64::MAX);
    d.select_handle(&d.revision(), list).unwrap();
    let prior = d.status();
    assert_eq!(prior.redo_depth, 1);
    assert!(matches!(
        d.remap_list_slot(&d.revision(), list, 0, new, CancelControl::none()),
        Err(Error::RevisionExhausted)
    ));
    d.remap_list_slot(&d.revision(), list, 0, old, CancelControl::none())
        .unwrap();
    assert_eq!(prior, d.status());
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), list);
    assert_eq!(d.projected_slots(list).unwrap()[0].raw, 0x801);
}

#[path = "register_c28.rs"]
mod register_c28;
