use crate::catalog_tests::{base_esm_rich, group, light_esl_bytes, record, sub, tes4};
use crate::incoming_tests::collect_all_incoming;
use crate::pending_changes_tests::collect_all_pending_changes;
use crate::redo_tests::{exec_redo, exec_replace, exec_undo, slot_raws};
use crate::revert_form_tests::exec_revert_form;
use crate::swap_slots_tests::exec_swap;
use crate::{
    CancelControl, Command, CommandOutput, Document, DocumentConfig, DocumentRevision, Error,
    FormHandle, FormNamespaceClass, FourCc, IncomingQuery, InspectorProjection, OpenRequest,
    PendingChangesQuery, PluginInput, SlotRange, SlotTargetOrigin,
};

pub(crate) fn move_fixture_esp_bytes(include_light_master: bool) -> Vec<u8> {
    let mut masters: Vec<&[u8]> = vec![b"Base.esm\0"];
    let slot1_raw = if include_light_master {
        masters.push(b"Light.esl\0");
        0x01000801u32
    } else {
        0x00000802u32
    };
    let own_high = (masters.len() as u32) << 24;
    let override_k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"OverrideAlpha\0"));
    let own_kywd = record(
        b"KYWD",
        own_high | 0x00000809,
        0,
        &sub(b"EDID", b"OwnKywd\0"),
    );
    let flst_a = record(
        b"FLST",
        own_high | 0x00000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &slot1_raw.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &(own_high | 0x00000809).to_le_bytes()),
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
    let flst_dup = record(
        b"FLST",
        own_high | 0x00000803,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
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
    let empty_flst = record(b"FLST", own_high | 0x00000806, 0, &[]);
    let single_flst = record(
        b"FLST",
        own_high | 0x00000807,
        0,
        &sub(b"LNAM", &0x00000801u32.to_le_bytes()),
    );
    [
        tes4(0, 9, &masters),
        group(b"KYWD", &[override_k1, own_kywd]),
        group(
            b"FLST",
            &[
                flst_a,
                flst_b,
                flst_dup,
                named_flst,
                flagged_flst,
                empty_flst,
                single_flst,
            ],
        ),
    ]
    .concat()
}

pub(crate) fn open_move_doc(
    config: DocumentConfig,
    include_light_master: bool,
) -> (Document, DocumentRevision, Vec<u8>) {
    let mod_bytes = move_fixture_esp_bytes(include_light_master);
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

pub(crate) fn exec_move(
    doc: &mut Document,
    revision: &DocumentRevision,
    form: FormHandle,
    from_index: usize,
    to_index: usize,
) -> (DocumentRevision, bool, usize) {
    let CommandOutput::Edited {
        revision,
        is_dirty,
        change_count,
    } = doc
        .execute(Command::MoveListSlot {
            revision: revision.clone(),
            form,
            from_index,
            to_index,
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
fn move_both_directions_adjacent_endpoints_overlays_pending_incoming_and_inspector_exact() {
    let (mut doc, rev0, original_mod_bytes) = open_move_doc(DocumentConfig::default(), true);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let base_k1 = doc.find_form("base.esm", 0x00000801).unwrap();
    let base_g1 = doc.find_form("base.esm", 0x00000810).unwrap();
    let base_f1 = doc.find_form("base.esm", 0x00000820).unwrap();
    let light_k1 = doc.find_form("light.esl", 0x00000801).unwrap();
    let own_kywd = doc.find_form("mod.esp", 0x00000809).unwrap();
    let targets = [base_k1, base_g1, base_f1, light_k1, own_kywd];

    let orig_slots_a = doc.projected_slots(flst_a).unwrap();
    let orig_slots_b = doc.projected_slots(flst_b).unwrap();
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x01000801, 0x810, 0x02000809]
    );
    assert_incoming_matches_oracle(&mut doc, &targets);

    let (rev1, dirty1, cnt1) = exec_replace(&mut doc, &rev0, flst_a, 0, 2);
    assert!(dirty1 && cnt1 == 1);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x810, 0x01000801, 0x810, 0x02000809]
    );

    let (rev2, dirty2, cnt2) = exec_move(&mut doc, &rev1, flst_a, 0, 3);
    assert!(dirty2 && cnt2 == 4);
    assert_eq!(rev2.edit_sequence(), 2);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 0));
    assert_eq!(
        doc.projected_slots(flst_a).unwrap(),
        vec![
            orig_slots_a[1],
            orig_slots_a[2],
            orig_slots_a[3],
            orig_slots_a[2],
        ]
    );
    assert_eq!(doc.projected_slots(flst_b).unwrap(), orig_slots_b);

    let (rev3, dirty3, cnt3) = exec_move(&mut doc, &rev2, flst_a, 2, 0);
    assert!(dirty3 && cnt3 == 2);
    assert_eq!(rev3.edit_sequence(), 3);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (3, 0));
    assert_eq!(
        doc.projected_slots(flst_a).unwrap(),
        vec![
            orig_slots_a[3],
            orig_slots_a[1],
            orig_slots_a[2],
            orig_slots_a[2],
        ]
    );

    let (rev4, dirty4, cnt4) = exec_move(&mut doc, &rev3, flst_a, 1, 2);
    assert!(dirty4 && cnt4 == 4);
    assert_eq!(rev4.edit_sequence(), 4);
    assert_eq!(
        doc.projected_slots(flst_a).unwrap(),
        vec![
            orig_slots_a[3],
            orig_slots_a[2],
            orig_slots_a[1],
            orig_slots_a[2],
        ]
    );
    assert_eq!(doc.projected_slots(flst_b).unwrap(), orig_slots_b);

    let (pending4, _, page4) =
        collect_all_pending_changes(&doc, &PendingChangesQuery::new().with_page_size(2));
    assert_eq!(page4.total_changed_forms, 1);
    assert_eq!(page4.total_changed_slots, 4);
    assert_eq!(
        pending4
            .iter()
            .map(|c| {
                (
                    c.source_handle,
                    c.slot_index,
                    c.before.raw,
                    c.after.raw,
                    c.after.origin,
                    c.after.handle,
                    c.after.namespace_class,
                    c.after.record_type,
                )
            })
            .collect::<Vec<_>>(),
        vec![
            (
                flst_a,
                0,
                0x801,
                0x02000809,
                SlotTargetOrigin::Physical,
                Some(own_kywd),
                FormNamespaceClass::Regular,
                FourCc(*b"KYWD"),
            ),
            (
                flst_a,
                1,
                0x01000801,
                0x810,
                SlotTargetOrigin::Physical,
                Some(base_g1),
                FormNamespaceClass::Regular,
                FourCc(*b"GLOB"),
            ),
            (
                flst_a,
                2,
                0x810,
                0x01000801,
                SlotTargetOrigin::Physical,
                Some(light_k1),
                FormNamespaceClass::Light,
                FourCc(*b"KYWD"),
            ),
            (
                flst_a,
                3,
                0x02000809,
                0x810,
                SlotTargetOrigin::Physical,
                Some(base_g1),
                FormNamespaceClass::Regular,
                FourCc(*b"GLOB"),
            ),
        ]
    );

    let mut patched = original_mod_bytes.clone();
    for c in doc.changes() {
        let off = usize::try_from(c.file_offset).unwrap();
        assert_eq!(&patched[off..off + 4], &c.before.raw.to_le_bytes());
        patched[off..off + 4].copy_from_slice(&c.after.raw.to_le_bytes());
    }
    let diff_bytes = original_mod_bytes
        .iter()
        .zip(&patched)
        .filter(|(a, b)| a != b)
        .count();
    assert!(diff_bytes > 0 && diff_bytes <= 16);

    let insp4 = doc
        .inspect_form(&rev4, flst_a, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(flst_page4) = insp4.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(flst_page4.total_slots, 4);
    assert_eq!(flst_page4.modified_slot_count, 4);
    assert!(flst_page4.slots[0].is_modified);
    assert_eq!(flst_page4.slots[0].original_raw, 0x801);
    assert_eq!(flst_page4.slots[0].effective_raw, 0x02000809);
    assert_eq!(flst_page4.slots[0].target_handle, Some(own_kywd));
    assert_eq!(flst_page4.slots[0].target_namespace, "mod.esp");
    assert_eq!(flst_page4.slots[0].target_type, FourCc(*b"KYWD"));
    assert!(flst_page4.slots[2].is_modified);
    assert_eq!(flst_page4.slots[2].original_raw, 0x810);
    assert_eq!(flst_page4.slots[2].effective_raw, 0x01000801);
    assert_eq!(flst_page4.slots[2].target_handle, Some(light_k1));
    assert_eq!(flst_page4.slots[2].target_namespace, "light.esl");

    assert_incoming_matches_oracle(&mut doc, &targets);
    let (light_refs, _, _) = collect_all_incoming(&doc, light_k1, &IncomingQuery::default());
    assert_eq!(
        light_refs
            .iter()
            .map(|r| (
                r.source_handle,
                r.slot_index,
                r.original_raw,
                r.effective_raw,
                r.is_modified
            ))
            .collect::<Vec<_>>(),
        vec![(flst_a, 2, 0x810, 0x01000801, true)]
    );
    let (own_refs, _, _) = collect_all_incoming(&doc, own_kywd, &IncomingQuery::default());
    assert_eq!(
        own_refs
            .iter()
            .map(|r| (
                r.source_handle,
                r.slot_index,
                r.original_raw,
                r.effective_raw,
                r.is_modified
            ))
            .collect::<Vec<_>>(),
        vec![(flst_a, 0, 0x801, 0x02000809, true)]
    );

    let (rev5, dirty5, cnt5) = exec_move(&mut doc, &rev4, flst_a, 2, 1);
    assert!(dirty5 && cnt5 == 2);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x02000809, 0x01000801, 0x810, 0x810]
    );

    let (rev6, dirty6, cnt6) = exec_undo(&mut doc, &rev5);
    assert!(dirty6 && cnt6 == 4);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (4, 1));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x02000809, 0x810, 0x01000801, 0x810]
    );
    let (rev7, dirty7, cnt7) = exec_undo(&mut doc, &rev6);
    assert!(dirty7 && cnt7 == 2);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x02000809, 0x01000801, 0x810, 0x810]
    );
    let (rev8, dirty8, cnt8) = exec_undo(&mut doc, &rev7);
    assert!(dirty8 && cnt8 == 4);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x01000801, 0x810, 0x02000809, 0x810]
    );
    let (rev9, dirty9, cnt9) = exec_undo(&mut doc, &rev8);
    assert!(dirty9 && cnt9 == 1);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x810, 0x01000801, 0x810, 0x02000809]
    );
    assert_incoming_matches_oracle(&mut doc, &targets);

    let (rev10, dirty10, cnt10) = exec_redo(&mut doc, &rev9);
    assert!(dirty10 && cnt10 == 4);
    let (rev11, dirty11, cnt11) = exec_redo(&mut doc, &rev10);
    assert!(dirty11 && cnt11 == 2);
    let (rev12, dirty12, cnt12) = exec_redo(&mut doc, &rev11);
    assert!(dirty12 && cnt12 == 4);
    assert_eq!(rev12.edit_sequence(), 12);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (4, 1));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x02000809, 0x810, 0x01000801, 0x810]
    );
    assert_incoming_matches_oracle(&mut doc, &targets);
}

#[test]
fn dirty_cycles_duplicates_coalescing_and_swap_revert_interplay() {
    let (mut doc, rev0, _) = open_move_doc(DocumentConfig::default(), false);
    let flst_a = doc.find_form("mod.esp", 0x00000801).unwrap();
    let flst_b = doc.find_form("mod.esp", 0x00000802).unwrap();
    let flst_dup = doc.find_form("mod.esp", 0x00000803).unwrap();

    let (r1, d1, c1) = exec_move(&mut doc, &rev0, flst_a, 0, 3);
    assert!(d1 && c1 == 4);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x802, 0x810, 0x01000809, 0x801]
    );
    let (r2, d2, c2) = exec_move(&mut doc, &r1, flst_a, 3, 0);
    assert!(!d2 && c2 == 0);
    assert!(!doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 0));
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x802, 0x810, 0x01000809]
    );

    let (r3, d3, c3) = exec_undo(&mut doc, &r2);
    assert!(d3 && c3 == 4);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 1));
    let (r4, d4, c4) = exec_redo(&mut doc, &r3);
    assert!(!d4 && c4 == 0);
    assert!(!doc.is_dirty());

    let (r5, d5, c5) = exec_swap(&mut doc, &r4, flst_b, 0, 2);
    assert!(d5 && c5 == 2);
    let (r6, d6, c6) = exec_move(&mut doc, &r5, flst_a, 1, 3);
    assert!(d6 && c6 == 5);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x810, 0x01000809, 0x802]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x810, 0x801, 0x820]);

    let (r7, d7, c7) = exec_revert_form(&mut doc, &r6, flst_a);
    assert!(d7 && c7 == 2);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x802, 0x810, 0x01000809]
    );
    assert_eq!(slot_raws(&mut doc, flst_b), vec![0x810, 0x801, 0x820]);
    let (r8, d8, c8) = exec_undo(&mut doc, &r7);
    assert!(d8 && c8 == 5);
    assert_eq!(
        slot_raws(&mut doc, flst_a),
        vec![0x801, 0x810, 0x01000809, 0x802]
    );
    let (r9, d9, c9) = exec_redo(&mut doc, &r8);
    assert!(d9 && c9 == 2);
    let (r10, d10, c10) = exec_revert_form(&mut doc, &r9, flst_b);
    assert!(!d10 && c10 == 0);
    assert!(!doc.is_dirty());

    let (r11, d11, c11) = exec_move(&mut doc, &r10, flst_dup, 0, 2);
    assert!(d11 && c11 == 2);
    assert_eq!(
        slot_raws(&mut doc, flst_dup),
        vec![0x801, 0x810, 0x801, 0x801]
    );
    let (r12, d12, c12) = exec_move(&mut doc, &r11, flst_dup, 3, 1);
    assert!(!d12 && c12 == 0);
    assert!(!doc.is_dirty());
    let (r13, d13, c13) = exec_undo(&mut doc, &r12);
    assert!(d13 && c13 == 2);
    let (r14, d14, c14) = exec_undo(&mut doc, &r13);
    assert!(!d14 && c14 == 0);
    assert_eq!(r14.edit_sequence(), 14);

    doc.close(false).unwrap();
    assert!(!doc.is_open());
}

#[test]
fn move_by_key_and_selection_exact_namespaces_spaces_equals_and_4096() {
    let mut doc_space = Document::new(DocumentConfig::default());
    let opened = doc_space
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Mod.esp", move_fixture_esp_bytes(false), false),
                PluginInput::from_memory(" Mod.esp", move_fixture_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    assert!(matches!(
        doc_space
            .move_list_slot_by_key(&opened.revision, "Mod.esp", 0x00000801, 0, 2)
            .unwrap_err(),
        Error::Edit(ck_edit::Error::NotActiveOwnDefinition)
    ));
    let CommandOutput::Edited {
        revision: r1,
        is_dirty,
        change_count,
    } = doc_space
        .move_list_slot_by_key(&opened.revision, " MOD.ESP", 0x00000801, 0, 2)
        .unwrap()
    else {
        panic!("expected edited");
    };
    assert!(is_dirty && change_count == 3);
    assert_eq!(r1.edit_sequence(), 1);

    let mut doc_eq = Document::new(DocumentConfig::default());
    let open_eq = doc_eq
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("A=B.esp", move_fixture_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let sel_eq = doc_eq
        .select_form(&open_eq.revision, "a=b.esp", 0x00000801)
        .unwrap();
    let CommandOutput::Edited {
        revision: eq1,
        is_dirty,
        change_count,
    } = doc_eq
        .move_list_slot_for_selection(&open_eq.revision, &sel_eq, 3, 0)
        .unwrap()
    else {
        panic!("expected edited");
    };
    assert!(is_dirty && change_count == 4);
    assert_eq!(eq1.edit_sequence(), 1);
    assert!(matches!(
        doc_eq
            .move_list_slot_for_selection(&eq1, &sel_eq, 0, 2)
            .unwrap_err(),
        Error::StaleHandle
    ));

    let long_name = format!("{}.esp", "m".repeat(4092));
    assert_eq!(long_name.len(), 4096);
    let mut long_doc = Document::new(DocumentConfig::default());
    let open_long = long_doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory(long_name.clone(), move_fixture_esp_bytes(false), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let CommandOutput::Edited {
        revision: l1,
        is_dirty,
        change_count,
    } = long_doc
        .move_list_slot_by_key(&open_long.revision, &long_name, 0x00000801, 0, 2)
        .unwrap()
    else {
        panic!("expected edited");
    };
    assert!(is_dirty && change_count == 3);
    assert_eq!(l1.edit_sequence(), 1);
}
