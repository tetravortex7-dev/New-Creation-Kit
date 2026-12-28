use crate::catalog_tests::{base_esm_rich, group, light_esl_bytes, record, sub, tes4};
use crate::incoming_tests::collect_all_incoming;
use crate::pending_changes_tests::collect_all_pending_changes;
use crate::redo_tests::{exec_redo, exec_replace, exec_undo, slot_raws};
use crate::{
    CancelControl, CatalogQuery, Command, CommandOutput, Document, DocumentConfig,
    DocumentRevision, Error, FormHandle, IncomingQuery, InspectorProjection, OpenRequest,
    PendingChangesQuery, PluginInput, SlotRange,
};

pub(crate) fn two_form_esp_bytes(include_light_master: bool) -> Vec<u8> {
    let mut masters: Vec<&[u8]> = vec![b"Base.esm\0"];
    let slot2_raw = if include_light_master {
        masters.push(b"Light.esl\0");
        0x01000801u32
    } else {
        0x00000802u32
    };
    let own_high = (masters.len() as u32) << 24;
    let override_k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"OverrideAlpha\0"));
    let own_kywd = record(
        b"KYWD",
        own_high | 0x00000806,
        0,
        &sub(b"EDID", b"OwnKywd\0"),
    );
    let flst_a = record(
        b"FLST",
        own_high | 0x00000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &slot2_raw.to_le_bytes()),
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flst_b = record(
        b"FLST",
        own_high | 0x00000802,
        0,
        &[
            sub(b"LNAM", &0x00000820u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let clean_flst = record(
        b"FLST",
        own_high | 0x00000803,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let named_flst = record(
        b"FLST",
        own_high | 0x00000804,
        0,
        &[
            sub(b"EDID", b"NamedList\0"),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    let flagged_flst = record(
        b"FLST",
        own_high | 0x00000805,
        0x00000800,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4(0, 7, &masters),
        group(b"KYWD", &[override_k1, own_kywd]),
        group(
            b"FLST",
            &[flst_a, flst_b, clean_flst, named_flst, flagged_flst],
        ),
    ]
    .concat()
}

pub(crate) fn open_two_form_doc(
    config: DocumentConfig,
    include_light_master: bool,
) -> (Document, DocumentRevision, Vec<u8>) {
    let mod_bytes = two_form_esp_bytes(include_light_master);
    let mut plugins = vec![PluginInput::from_memory("Base.esm", base_esm_rich(), false)];
    if include_light_master {
        plugins.push(PluginInput::from_memory(
            "Light.esl",
            light_esl_bytes(),
            false,
        ));
    }
    plugins.push(PluginInput::from_memory("Mod.esp", mod_bytes.clone(), true));
    let mut doc = Document::new(config);
    let opened = doc
        .open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    (doc, opened.revision, mod_bytes)
}

pub(crate) fn exec_revert_form(
    doc: &mut Document,
    revision: &DocumentRevision,
    form: FormHandle,
) -> (DocumentRevision, bool, usize) {
    let CommandOutput::Edited {
        revision,
        is_dirty,
        change_count,
    } = doc
        .execute(Command::RevertFormChanges {
            revision: revision.clone(),
            form,
        })
        .unwrap()
    else {
        panic!("expected edited");
    };
    (revision, is_dirty, change_count)
}

fn assert_incoming_matches_oracle(doc: &mut Document, targets: &[FormHandle]) {
    for &target in targets {
        let oracle = doc.projected_incoming(target).unwrap();
        let (refs, _, _) =
            collect_all_incoming(doc, target, &IncomingQuery::new().with_page_size(2));
        let paged: Vec<(FormHandle, usize)> = refs
            .iter()
            .map(|r| (r.source_handle, r.slot_index))
            .collect();
        assert_eq!(paged, oracle);
    }
}

#[test]
fn selective_revert_two_forms_coalesced_slots_exact_views_undo_redo_single_step() {
    let (mut doc, rev0, original_mod_bytes) = open_two_form_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();
    let base_g1 = doc.find_form("base.esm", 0x00000810).unwrap();
    let base_f1 = doc.find_form("base.esm", 0x00000820).unwrap();
    let light_k1 = doc.find_form("light.esl", 0x00000801).unwrap();
    let targets = [base_k1, base_g1, base_f1, light_k1];

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst_a, 0, 2);
    let (rev3, _, _) = exec_replace(&mut doc, &rev2, flst_a, 1, 3);
    let (rev4, _, _) = exec_replace(&mut doc, &rev3, flst_a, 2, 0);
    let (rev5, _, _) = exec_replace(&mut doc, &rev4, flst_a, 2, 1);
    let (rev6, _, _) = exec_replace(&mut doc, &rev5, flst_a, 3, 0);
    let (rev7, _, _) = exec_replace(&mut doc, &rev6, flst_a, 3, 3);
    let (rev8, _, _) = exec_replace(&mut doc, &rev7, flst_b, 0, 1);
    let (rev9, dirty9, cnt9) = exec_replace(&mut doc, &rev8, flst_b, 2, 0);

    assert!(dirty9 && cnt9 == 5);
    assert_eq!(rev9.edit_sequence(), 9);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (9, 0));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x01000801, 0x820, 0x810, 0x820]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x801, 0x820]);
    assert_incoming_matches_oracle(&mut doc, &targets);

    let sel9 = doc.select_form(&rev9, "mod.esp", 0x00000801).unwrap();
    let cat_cursor9 = doc
        .catalog_page(&rev9, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor9 = doc
        .incoming_references(
            &rev9,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    let chg_cursor9 = doc
        .pending_changes(&rev9, &PendingChangesQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();

    let (rev10, dirty10, cnt10) = exec_revert_form(&mut doc, &rev9, flst_a);
    assert!(dirty10 && cnt10 == 2);
    assert_eq!(rev10.edit_sequence(), 10);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (10, 0));
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(
            &rev10,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor9),
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.incoming_references(
            &rev10,
            base_k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor9),
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.pending_changes(
            &rev10,
            &PendingChangesQuery::new().with_page_size(2),
            Some(&chg_cursor9),
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.inspect_selection(&rev10, &sel9, SlotRange::default()),
        Err(Error::StaleHandle)
    ));

    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x810, 0x01000801, 0x820]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x801, 0x820]);

    let (preview10, _, page10) =
        collect_all_pending_changes(&doc, &PendingChangesQuery::new().with_page_size(1));
    assert_eq!(page10.total_changed_forms, 1);
    assert_eq!(page10.total_changed_slots, 2);
    assert_eq!(
        preview10
            .iter()
            .map(|c| (c.source_handle, c.slot_index, c.before.raw, c.after.raw))
            .collect::<Vec<_>>(),
        vec![(flst_b, 0, 0x820, 0x801), (flst_b, 2, 0x810, 0x820)]
    );

    let mut patched_bytes = original_mod_bytes.clone();
    for c in doc.changes() {
        let off = usize::try_from(c.file_offset).unwrap();
        assert_eq!(&patched_bytes[off..off + 4], &c.before.raw.to_le_bytes());
        patched_bytes[off..off + 4].copy_from_slice(&c.after.raw.to_le_bytes());
    }
    let diff_count = original_mod_bytes
        .iter()
        .zip(&patched_bytes)
        .filter(|(a, b)| a != b)
        .count();
    assert!(diff_count > 0 && diff_count <= 8);

    let insp_a10 = doc
        .inspect_form(&rev10, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page_a10) = insp_a10.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page_a10.modified_slot_count, 0);
    assert!(page_a10
        .slots
        .iter()
        .all(|s| !s.is_modified && s.effective_raw == s.original_raw));
    let insp_b10 = doc
        .inspect_form(&rev10, flst_b, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page_b10) = insp_b10.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page_b10.modified_slot_count, 2);
    assert!(page_b10.slots[0].is_modified && page_b10.slots[0].effective_raw == 0x801);
    assert!(!page_b10.slots[1].is_modified && page_b10.slots[1].effective_raw == 0x801);
    assert!(page_b10.slots[2].is_modified && page_b10.slots[2].effective_raw == 0x820);

    assert_incoming_matches_oracle(&mut doc, &targets);
    let (light_refs10, _, _) = collect_all_incoming(&doc, light_k1, &IncomingQuery::default());
    assert_eq!(
        light_refs10
            .iter()
            .map(|r| {
                (
                    r.source_handle,
                    r.slot_index,
                    r.original_raw,
                    r.effective_raw,
                    r.is_modified,
                )
            })
            .collect::<Vec<_>>(),
        vec![(flst_a, 2, 0x01000801, 0x01000801, false)]
    );

    let (rev11, dirty11, cnt11) = exec_undo(&mut doc, &rev10);
    assert!(dirty11 && cnt11 == 5);
    assert_eq!(rev11.edit_sequence(), 11);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (9, 1));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x01000801, 0x820, 0x810, 0x820]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x801, 0x820]);
    let (preview11, _, page11) = collect_all_pending_changes(&doc, &PendingChangesQuery::default());
    assert_eq!(page11.total_changed_forms, 2);
    assert_eq!(page11.total_changed_slots, 5);
    assert_eq!(
        preview11
            .iter()
            .map(|c| (c.source_handle, c.slot_index, c.before.raw, c.after.raw))
            .collect::<Vec<_>>(),
        vec![
            (flst_a, 0, 0x801, 0x01000801),
            (flst_a, 1, 0x810, 0x820),
            (flst_a, 2, 0x01000801, 0x810),
            (flst_b, 0, 0x820, 0x801),
            (flst_b, 2, 0x810, 0x820),
        ]
    );
    let insp_a11 = doc
        .inspect_form(&rev11, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(page_a11) = insp_a11.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page_a11.modified_slot_count, 3);
    assert!(page_a11.slots[0].is_modified && page_a11.slots[0].effective_raw == 0x01000801);
    assert!(page_a11.slots[1].is_modified && page_a11.slots[1].effective_raw == 0x820);
    assert!(page_a11.slots[2].is_modified && page_a11.slots[2].effective_raw == 0x810);
    assert!(!page_a11.slots[3].is_modified && page_a11.slots[3].effective_raw == 0x820);
    assert_incoming_matches_oracle(&mut doc, &targets);

    let (rev12, dirty12, cnt12) = exec_redo(&mut doc, &rev11);
    assert!(dirty12 && cnt12 == 2);
    assert_eq!(rev12.edit_sequence(), 12);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (10, 0));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x810, 0x01000801, 0x820]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x801, 0x820]);
    let (preview12, _, page12) = collect_all_pending_changes(&doc, &PendingChangesQuery::default());
    assert_eq!(page12.total_changed_forms, 1);
    assert_eq!(page12.total_changed_slots, 2);
    assert_eq!(preview12.len(), 2);
    assert_incoming_matches_oracle(&mut doc, &targets);
}

#[test]
fn dirty_clean_cycles_with_selective_revert_and_undo_redo() {
    let (mut doc, rev0, _) = open_two_form_doc(DocumentConfig::default(), false);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst_a, 0, 1);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, flst_a, 1, 2);
    let (rev3, _, _) = exec_replace(&mut doc, &rev2, flst_b, 0, 1);
    let (rev4, dirty4, cnt4) = exec_replace(&mut doc, &rev3, flst_b, 2, 0);
    assert!(dirty4 && cnt4 == 4);

    let (rev5, dirty5, cnt5) = exec_revert_form(&mut doc, &rev4, flst_a);
    assert!(dirty5 && cnt5 == 2);
    assert!(doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (5, 0));

    let (rev6, dirty6, cnt6) = exec_revert_form(&mut doc, &rev5, flst_b);
    assert!(!dirty6 && cnt6 == 0);
    assert!(!doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (6, 0));
    let clean_preview = doc
        .pending_changes(&rev6, &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(!clean_preview.is_dirty);
    assert_eq!(clean_preview.total_changed_forms, 0);
    assert_eq!(clean_preview.total_changed_slots, 0);

    let (rev7, dirty7, cnt7) = exec_undo(&mut doc, &rev6);
    assert!(dirty7 && cnt7 == 2);
    assert!(doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (5, 1));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x810, 0x802, 0x820]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x801, 0x820]);

    let (rev8, dirty8, cnt8) = exec_undo(&mut doc, &rev7);
    assert!(dirty8 && cnt8 == 4);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (4, 2));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x810, 0x802, 0x802, 0x820]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x801, 0x801, 0x820]);

    let (rev9, dirty9, cnt9) = exec_redo(&mut doc, &rev8);
    assert!(dirty9 && cnt9 == 2);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (5, 1));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x810, 0x802, 0x820]
    );

    let (rev10, dirty10, cnt10) = exec_redo(&mut doc, &rev9);
    assert!(!dirty10 && cnt10 == 0);
    assert!(!doc.is_dirty());
    assert_eq!(rev10.edit_sequence(), 10);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (6, 0));
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x820, 0x801, 0x810]);

    doc.close(false).unwrap();
    assert!(!doc.is_open());
}

#[test]
fn revert_by_key_and_selection_exact_namespaces_spaces_equals_and_4096() {
    let mut doc_space = Document::new(DocumentConfig::default());
    let opened = doc_space
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", two_form_esp_bytes(false), false),
                PluginInput::from_memory(" Mod.esp", two_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let space_flst = doc_space.find_form(" Mod.esp", 0x00000801).unwrap();
    let (r1, _, _) = exec_replace(&mut doc_space, &opened.revision, space_flst, 0, 1);
    let (r2, _, _) = exec_replace(&mut doc_space, &r1, space_flst, 1, 2);

    assert!(matches!(
        doc_space.revert_form_changes_by_key(&r2, "Mod.esp", 0x00000801),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    let CommandOutput::Edited {
        revision: r3,
        is_dirty,
        change_count,
    } = doc_space
        .revert_form_changes_by_key(&r2, " MOD.ESP", 0x00000801)
        .unwrap()
    else {
        panic!("expected edited");
    };
    assert!(!is_dirty && change_count == 0);
    assert_eq!(r3.edit_sequence(), 3);

    let mut doc_eq = Document::new(DocumentConfig::default());
    let open_eq = doc_eq
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("A=B.esp", two_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let eq_flst = doc_eq.find_form("A=B.esp", 0x00000801).unwrap();
    let (eq1, _, _) = exec_replace(&mut doc_eq, &open_eq.revision, eq_flst, 0, 1);
    let sel_eq = doc_eq.select_form(&eq1, "a=b.esp", 0x00000801).unwrap();
    let CommandOutput::Edited {
        revision: eq2,
        is_dirty,
        change_count,
    } = doc_eq
        .revert_form_changes_for_selection(&eq1, &sel_eq)
        .unwrap()
    else {
        panic!("expected edited");
    };
    assert!(!is_dirty && change_count == 0);
    assert_eq!(eq2.edit_sequence(), 2);
    assert!(matches!(
        doc_eq.revert_form_changes_for_selection(&eq2, &sel_eq),
        Err(Error::StaleHandle)
    ));

    let long_name = format!("{}.esp", "r".repeat(4092));
    assert_eq!(long_name.len(), 4096);
    let mut long_doc = Document::new(DocumentConfig::default());
    let open_long = long_doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory(long_name.clone(), two_form_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let long_flst = long_doc.find_form(&long_name, 0x00000801).unwrap();
    let (l1, _, _) = exec_replace(&mut long_doc, &open_long.revision, long_flst, 0, 1);
    let CommandOutput::Edited {
        revision: l2,
        is_dirty,
        change_count,
    } = long_doc
        .revert_form_changes_by_key(&l1, &long_name, 0x00000801)
        .unwrap()
    else {
        panic!("expected edited");
    };
    assert!(!is_dirty && change_count == 0);
    assert_eq!(l2.edit_sequence(), 2);
}
