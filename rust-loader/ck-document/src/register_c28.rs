use super::{child_esp_bytes, master_bytes};
use crate::{
    catalog_tests::{base_esm_rich, patch_esp_bytes},
    CancelControl, Document, Error, OpenRequest, Phase, PluginInput,
    ProjectionValidation::*,
    Scope, MAX_OUTGOING_PAGE_SIZE,
};

fn request(slots: &[u32]) -> OpenRequest {
    OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", master_bytes(), false),
        PluginInput::from_memory("Mod.esp", child_esp_bytes(slots), true),
    ])
}

fn open(slots: &[u32]) -> Document {
    let mut d = Document::new(Default::default());
    d.open(request(slots), CancelControl::none()).unwrap();
    d
}

fn check(d: &mut Document, expected: [u32; 2]) {
    let rev = d.revision();
    let selected = d.select_form(&rev, "Base.esm", 0x801).unwrap();
    let s = d.resolve_selection_by_key(&rev, "Mod.esp", 0x801).unwrap();
    let status = d.status();
    let changes = d.changes().to_vec();
    let a = d.validate_projection(&rev, &s).unwrap();
    let b = d.validate_projection(&rev, &s).unwrap();
    assert_eq!(a.current, b.current);
    assert_eq!(a.source, b.source);
    assert_eq!(a.loaded_scope, Scope::PartialFormList);
    let file = a.source.unwrap();
    assert_eq!(file.file.as_str(), "mod.esp");
    assert_eq!(file.raw_id, 0x01000801);
    assert_eq!(file.internal_version, 131);
    let CheckedLnam(rows) = a.current else {
        panic!()
    };
    assert_eq!(rows.len(), 2);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row.loaded.raw, 0x801 + i as u32);
        assert_eq!(row.current.raw, expected[i]);
        assert_eq!(row.current.local_id, expected[i]);
        assert_eq!(row.current.owner.as_str(), "base.esm");
        assert_eq!(row.current.physical.as_ref().unwrap().raw_id, expected[i]);
    }
    assert_eq!(d.status(), status);
    assert_eq!(d.changes(), changes);
    assert_eq!(
        d.current_selection().unwrap().unwrap().handle(),
        selected.handle()
    );
    d.check_revision(&rev).unwrap();
    let pinned = &d.state.as_ref().unwrap().pinned;
    assert_eq!(pinned[0].source.as_slice(), master_bytes());
    assert_eq!(
        pinned[1].source.as_slice(),
        child_esp_bytes(&[0x801, 0x802])
    );
}

#[test]
fn loaded_and_draft_across_history() {
    let ids = [0x801, 0x802];
    let mut d = open(&ids);
    check(&mut d, ids);
    let old = d.revision();
    let s = d.resolve_selection_by_key(&old, "Mod.esp", 0x801).unwrap();
    d.swap_list_slots(&old, s.handle(), 0, 1).unwrap();
    assert!(matches!(
        d.validate_projection(&old, &s),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.validate_projection(&d.revision(), &s),
        Err(Error::StaleHandle)
    ));
    check(&mut d, [0x802, 0x801]);
    d.undo_steps(&d.revision(), 1).unwrap();
    check(&mut d, ids);
    d.redo_steps(&d.revision(), 1).unwrap();
    check(&mut d, [0x802, 0x801]);
}

#[test]
fn foreign_selection_revision_and_close() {
    let mut d = open(&[]);
    let other = open(&[]);
    let r = d.revision();
    let s = other
        .resolve_selection_by_key(&other.revision(), "Mod.esp", 0x801)
        .unwrap();
    assert!(matches!(
        d.validate_projection(&other.revision(), &s),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.validate_projection(&r, &s),
        Err(Error::StaleHandle)
    ));
    let local = d.resolve_selection_by_key(&r, "Mod.esp", 0x801).unwrap();
    assert_eq!(
        d.validate_projection(&r, &local).unwrap().current,
        CheckedLnam(vec![])
    );
    d.close(false).unwrap();
    assert!(matches!(
        d.validate_projection(&r, &local),
        Err(Error::NoDocument)
    ));
}

#[test]
fn native_override_and_inactive_tombstone() {
    let mut d = Document::new(Default::default());
    let r = d
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap()
        .revision;
    for (id, expected) in [(0x801, NativeOnly), (0x802, Inactive)] {
        let s = d.resolve_selection_by_key(&r, "Base.esm", id).unwrap();
        let a = d.validate_projection(&r, &s).unwrap();
        assert_eq!(a.selection.namespace(), "base.esm");
        assert_eq!(a.source.unwrap().file.as_str(), "patch.esp");
        assert_eq!(a.current, expected);
    }
}

#[test]
fn no_partial_success() {
    for n in [MAX_OUTGOING_PAGE_SIZE, MAX_OUTGOING_PAGE_SIZE + 1] {
        let d = open(&vec![0x801; n]);
        let r = d.revision();
        let s = d.resolve_selection_by_key(&r, "Mod.esp", 0x801).unwrap();
        match d.validate_projection(&r, &s).unwrap().current {
            CheckedLnam(rows) => assert_eq!(
                (n, rows.len()),
                (MAX_OUTGOING_PAGE_SIZE, MAX_OUTGOING_PAGE_SIZE)
            ),
            LimitExceeded { slots, .. } => assert_eq!((n, slots), (MAX_OUTGOING_PAGE_SIZE + 1, n)),
            _ => panic!(),
        }
    }
}

#[test]
fn unbound_diagnostics_prevent_publication() {
    let mut d = open(&[0x801, 0x802]);
    let rev = d.revision();
    let Error::OpenFailed {
        phase: Phase::Validate,
        diagnostics,
        ..
    } = d
        .open(request(&[0x999, 0x999]), CancelControl::none())
        .unwrap_err()
    else {
        panic!()
    };
    let counts = diagnostics.scope_counts.unwrap();
    assert!(counts.blocked > 0);
    let sample = &diagnostics.validation_samples[0];
    assert_eq!(sample.file, "mod.esp");
    assert_eq!(sample.raw_form_id, 0x01000801);
    assert!(sample.count >= 2);
    assert!(sample.first.contains("Unbound") && sample.first.contains("00000999"));
    d.check_revision(&rev).unwrap();
    check(&mut d, [0x801, 0x802]);
}
