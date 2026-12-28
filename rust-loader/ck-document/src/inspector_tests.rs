use crate::catalog_tests::{
    base_esm_rich, collect_all_pages, group, patch_esp_bytes, record, sub, tes4,
};
use crate::{
    ActiveWinnerKind, AmbiguityReason, CancelControl, CatalogQuery, Command, CommandOutput,
    Document, DocumentConfig, EditorIdAvailability, Error, FormTypeSummary, FourCc,
    InspectorProjection, OpenRequest, Phase, PluginInput, ProvenEditorIdStatus,
    SemanticActionStatus, SemanticUnsupportedReason, SlotRange, SlotTargetOrigin, WinnerOutcome,
    WinnerSummary,
};
use ck_validate::Scope;

fn multipage_flst_esp(slot_count: usize) -> Vec<u8> {
    let mut body = Vec::with_capacity(slot_count * 10);
    for i in 0..slot_count {
        let target = if i % 3 == 0 {
            0x00000801u32
        } else if i % 3 == 1 {
            0x00000810u32
        } else {
            0x00001000u32
        };
        body.extend(sub(b"LNAM", &target.to_le_bytes()));
    }
    let flst = record(b"FLST", 0x01000801, 0, &body);
    [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst])].concat()
}

#[test]
fn override_deleted_ambiguous_winners_and_unavailable_edid() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;

    let ovr = doc.select_form(&rev, "base.esm", 0x00000801).unwrap();
    let ovr_info = doc
        .inspect_selection(&rev, &ovr, SlotRange::default())
        .unwrap();
    assert_eq!(ovr_info.winner_source_plugin.as_deref(), Some("patch.esp"));
    assert_eq!(ovr_info.total_versions, 2);
    assert!(!ovr_info.versions[0].is_winner);
    assert!(ovr_info.versions[1].is_winner);
    assert_eq!(
        ovr_info.editor_id,
        ProvenEditorIdStatus::UnavailableOpaqueRecord
    );
    assert!(matches!(
        ovr_info.projection,
        InspectorProjection::NativeOnlyOpaque {
            record_type,
            internal_version: 131,
            ..
        } if record_type == FourCc(*b"KYWD")
    ));
    assert_eq!(
        ovr_info.capabilities.inspect_projection,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::NativeOnlyOpaqueRecord)
    );
    assert_eq!(
        ovr_info.capabilities.replace_list_slot,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::NativeOnlyOpaqueRecord)
    );
    assert_eq!(
        ovr_info.capabilities.duplicate_form,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::UnsupportedRemap)
    );
    assert_eq!(
        ovr_info.capabilities.delete_form,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::IncompleteDependencies)
    );
    assert_eq!(
        ovr_info.capabilities.remove_override,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::IncompleteDependencies)
    );

    let del = doc.select_form(&rev, "base.esm", 0x00000802).unwrap();
    let del_info = doc
        .inspect_selection(&rev, &del, SlotRange::default())
        .unwrap();
    assert_eq!(del_info.scope, Scope::Inactive);
    assert!(matches!(del_info.winner, WinnerOutcome::Deleted { .. }));
    assert_eq!(del_info.winner_source_plugin.as_deref(), Some("patch.esp"));
    assert!(del_info.winner_flags.unwrap().deleted);
    assert!(del_info.versions[1].is_tombstone);
    assert_eq!(
        del_info.editor_id,
        ProvenEditorIdStatus::UnavailableNoActiveWinner
    );
    assert!(matches!(
        del_info.projection,
        InspectorProjection::Inactive { .. }
    ));

    let conflict = doc.select_form(&rev, "base.esm", 0x00000803).unwrap();
    let conflict_info = doc
        .inspect_selection(&rev, &conflict, SlotRange::default())
        .unwrap();
    assert_eq!(conflict_info.scope, Scope::Inactive);
    assert!(matches!(
        conflict_info.winner,
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::ConflictingRecordTypes,
            ..
        }
    ));
    assert!(matches!(
        conflict_info.form_type,
        FormTypeSummary::Conflicting { .. }
    ));
    assert_eq!(
        conflict_info.editor_id,
        ProvenEditorIdStatus::UnavailableNoActiveWinner
    );

    let ignored = doc.select_form(&rev, "base.esm", 0x00000804).unwrap();
    let ignored_info = doc
        .inspect_selection(&rev, &ignored, SlotRange::default())
        .unwrap();
    assert!(matches!(
        ignored_info.winner,
        WinnerOutcome::AllVersionsIgnored { .. }
    ));
    assert!(ignored_info.versions[0].flags.ignored);

    let dup = doc.select_form(&rev, "patch.esp", 0x00000805).unwrap();
    let dup_info = doc
        .inspect_selection(&rev, &dup, SlotRange::default())
        .unwrap();
    assert!(matches!(
        dup_info.winner,
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::DuplicateInSamePlugin,
            ..
        }
    ));

    let named_flst = doc.select_form(&rev, "patch.esp", 0x00000806).unwrap();
    let named_info = doc
        .inspect_selection(&rev, &named_flst, SlotRange::default())
        .unwrap();
    assert_eq!(named_info.scope, Scope::PartialFormList);
    assert_eq!(
        named_info.editor_id,
        ProvenEditorIdStatus::UnavailableNotInSchema
    );
    assert_eq!(
        named_info.capabilities.replace_list_slot,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::IncompleteSchemaOrFlags)
    );

    let edid_page = doc
        .catalog_page(&rev, &CatalogQuery::new().with_editor_id("Alpha"), None)
        .unwrap();
    assert!(edid_page.rows.is_empty());
    assert!(edid_page.exhausted);
    assert_eq!(
        edid_page.edid_availability,
        EditorIdAvailability::UnavailableNoProvenEditorIds
    );

    let (all_rows, _, _) = collect_all_pages(&doc, &CatalogQuery::new());
    let ovr_row = all_rows
        .iter()
        .find(|r| r.namespace == "base.esm" && r.local_id == 0x801)
        .unwrap();
    assert!(matches!(
        ovr_row.winner,
        WinnerSummary::Active {
            kind: ActiveWinnerKind::OverrideOfOwnDefinition,
            is_active_plugin: true,
            ..
        }
    ));
}

#[test]
fn stale_foreign_reload_close_cancel_edit_undo_lifecycle() {
    let cfg = DocumentConfig::default().with_max_generations(2).unwrap();
    let mut doc = Document::new(cfg);
    assert!(matches!(
        doc.catalog_page(&doc.revision(), &CatalogQuery::new(), None),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        doc.select_form(&doc.revision(), "base.esm", 0x801),
        Err(Error::NoDocument)
    ));
    assert!(matches!(doc.current_selection(), Err(Error::NoDocument)));

    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_rich(), false),
        PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
    ]);
    let open1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    let rev0 = open1.revision.clone();
    let page0 = doc
        .catalog_page(&rev0, &CatalogQuery::new().with_page_size(2), None)
        .unwrap();
    let cursor0 = page0.next_cursor.clone().unwrap();
    let sel0 = doc.select_form(&rev0, "patch.esp", 0x00000801).unwrap();
    let handle0 = sel0.handle();

    assert!(!doc.is_dirty());
    assert!(doc.changes().is_empty());
    assert_eq!(doc.undo_depth(), 0);
    assert_eq!(doc.revision().edit_sequence(), 0);

    let mut other = Document::new(DocumentConfig::default());
    let other_open = other.open(req.clone(), CancelControl::none()).unwrap();
    let other_sel = other
        .select_form(&other_open.revision, "patch.esp", 0x00000801)
        .unwrap();
    let other_cursor = other
        .catalog_page(
            &other_open.revision,
            &CatalogQuery::new().with_page_size(2),
            None,
        )
        .unwrap()
        .next_cursor
        .unwrap();
    assert!(matches!(
        doc.catalog_page(&other_open.revision, &CatalogQuery::new(), None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.catalog_page(
            &rev0,
            &CatalogQuery::new().with_page_size(2),
            Some(&other_cursor)
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.select_handle(&rev0, other_sel.handle()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_form(&rev0, other_sel.handle(), SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_selection(&rev0, &other_sel, SlotRange::default()),
        Err(Error::StaleHandle)
    ));

    let cancel_err = doc
        .open(
            req.clone().with_discard_unsaved(true),
            CancelControl::at_phase(Phase::Publish),
        )
        .unwrap_err();
    assert!(matches!(
        cancel_err,
        Error::Cancelled {
            phase: Phase::Publish,
            ..
        }
    ));
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), handle0);
    assert!(doc.inspect_selected(&rev0, SlotRange::default()).is_ok());
    assert!(doc
        .inspect_selection(&rev0, &sel0, SlotRange::default())
        .is_ok());
    assert!(doc
        .catalog_page(
            &rev0,
            &CatalogQuery::new().with_page_size(2),
            Some(&cursor0)
        )
        .is_ok());

    let bad_err = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Corrupt.esp",
                b"BAD".to_vec(),
                false,
            )])
            .with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(matches!(
        bad_err,
        Error::OpenFailed {
            phase: Phase::Sources,
            ..
        }
    ));
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), handle0);
    assert!(doc.inspect_selected(&rev0, SlotRange::default()).is_ok());
    assert!(doc
        .catalog_page(
            &rev0,
            &CatalogQuery::new().with_page_size(2),
            Some(&cursor0)
        )
        .is_ok());

    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: rev0.clone(),
            form: handle0,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(&rev0, &CatalogQuery::new(), None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.catalog_page(
            &rev1,
            &CatalogQuery::new().with_page_size(2),
            Some(&cursor0)
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.inspect_selection(&rev1, &sel0, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_selected(&rev1, SlotRange::default()),
        Err(Error::NoSelection)
    ));
    let raw_handle_after_edit = doc
        .inspect_form(&rev1, handle0, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(edited_via_raw) = raw_handle_after_edit.projection
    else {
        panic!("expected PartialFormList");
    };
    assert_eq!(edited_via_raw.modified_slot_count, 1);
    assert_eq!(doc.select_handle(&rev1, handle0).unwrap().handle(), handle0);

    let sel1 = doc.select_form(&rev1, "patch.esp", 0x00000801).unwrap();
    let cursor1 = doc
        .catalog_page(&rev1, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let CommandOutput::Edited { revision: rev2, .. } = doc
        .execute(Command::Undo {
            revision: rev1.clone(),
        })
        .unwrap()
    else {
        panic!("expected undo");
    };
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(&rev1, &CatalogQuery::new(), None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.catalog_page(
            &rev2,
            &CatalogQuery::new().with_page_size(2),
            Some(&cursor1)
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.inspect_selection(&rev2, &sel1, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    let raw_handle_after_undo = doc
        .inspect_form(&rev2, handle0, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(undone_via_raw) = raw_handle_after_undo.projection
    else {
        panic!("expected PartialFormList");
    };
    assert_eq!(undone_via_raw.modified_slot_count, 0);

    let sel2 = doc.select_form(&rev2, "patch.esp", 0x00000801).unwrap();
    let cursor2 = doc
        .catalog_page(&rev2, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let open2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert_eq!(open2.revision.edit_sequence(), 0);
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(&rev2, &CatalogQuery::new(), None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.catalog_page(
            &open2.revision,
            &CatalogQuery::new().with_page_size(2),
            Some(&cursor0)
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.catalog_page(
            &open2.revision,
            &CatalogQuery::new().with_page_size(2),
            Some(&cursor2)
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.inspect_form(&open2.revision, handle0, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_selection(&open2.revision, &sel0, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_selection(&open2.revision, &sel2, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    let fresh_sel = doc
        .select_form(&open2.revision, "patch.esp", 0x00000801)
        .unwrap();
    assert_eq!(fresh_sel.generation(), 2);
    assert!(doc
        .inspect_selected(&open2.revision, SlotRange::default())
        .is_ok());

    doc.close(false).unwrap();
    assert!(matches!(
        doc.catalog_page(&open2.revision, &CatalogQuery::new(), None),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        doc.inspect_selection(&open2.revision, &fresh_sel, SlotRange::default()),
        Err(Error::NoDocument)
    ));
    assert!(matches!(doc.current_selection(), Err(Error::NoDocument)));
}

#[test]
fn single_generation_budget_refusal_and_no_held_view_on_cursor_or_selection() {
    let cfg = DocumentConfig::default().with_max_generations(1).unwrap();
    let mut doc = Document::new(cfg);
    let req = OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_rich(), false),
        PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
    ]);
    let open1 = doc.open(req.clone(), CancelControl::none()).unwrap();
    let rev0 = open1.revision.clone();
    let cursor0 = doc
        .catalog_page(&rev0, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let sel0 = doc.select_form(&rev0, "patch.esp", 0x00000801).unwrap();
    let handle0 = sel0.handle();

    let budget_err = doc
        .open(
            req.clone().with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap_err();
    assert!(matches!(
        budget_err,
        Error::OpenFailed {
            phase: Phase::Admission,
            ..
        }
    ));
    assert_eq!(doc.generation(), 1);
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), handle0);
    assert!(doc.inspect_selected(&rev0, SlotRange::default()).is_ok());
    assert!(doc
        .inspect_selection(&rev0, &sel0, SlotRange::default())
        .is_ok());
    assert!(doc
        .catalog_page(
            &rev0,
            &CatalogQuery::new().with_page_size(2),
            Some(&cursor0)
        )
        .is_ok());

    doc.close(false).unwrap();
    assert!(matches!(
        doc.catalog_page(&rev0, &CatalogQuery::new(), None),
        Err(Error::NoDocument)
    ));
    assert!(matches!(
        doc.inspect_selection(&rev0, &sel0, SlotRange::default()),
        Err(Error::NoDocument)
    ));
    assert!(matches!(doc.current_selection(), Err(Error::NoDocument)));

    let open2 = doc.open(req, CancelControl::none()).unwrap();
    assert_eq!(open2.generation, 2);
    assert_eq!(open2.revision.edit_sequence(), 0);
    assert!(matches!(
        doc.catalog_page(&rev0, &CatalogQuery::new(), None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.catalog_page(
            &open2.revision,
            &CatalogQuery::new().with_page_size(2),
            Some(&cursor0)
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.inspect_form(&open2.revision, handle0, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_selection(&open2.revision, &sel0, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
}

#[test]
fn projected_flst_empty_repeated_multipage_and_edit_overlay() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev0 = opened.revision;

    let empty_sel = doc.select_form(&rev0, "patch.esp", 0x00000807).unwrap();
    let empty_info = doc
        .inspect_selection(&rev0, &empty_sel, SlotRange::default())
        .unwrap();
    assert_eq!(
        empty_info.capabilities.replace_list_slot,
        SemanticActionStatus::Unsupported(SemanticUnsupportedReason::NoSlotsToReplace)
    );
    let empty_edit_err = doc
        .execute(Command::ReplaceListSlot {
            revision: rev0.clone(),
            form: empty_sel.handle(),
            index: 0,
            original_value_from: 0,
        })
        .unwrap_err();
    assert!(matches!(
        empty_edit_err,
        Error::Edit(ck_edit::Error::NoSlot)
    ));
    assert_eq!(doc.revision().edit_sequence(), 0);
    assert!(!doc.is_dirty());
    let InspectorProjection::PartialFormList(empty_flst) = empty_info.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(empty_flst.total_slots, 0);
    assert!(empty_flst.slots.is_empty());
    assert!(!empty_flst.has_more);
    assert_eq!(empty_flst.next_offset, None);
    assert!(matches!(
        doc.inspect_selection(&rev0, &empty_sel, SlotRange::new(1, 10)),
        Err(Error::InvalidQuery(_))
    ));

    let rep_sel = doc.select_form(&rev0, "patch.esp", 0x00000801).unwrap();
    let rep_info = doc
        .inspect_selection(&rev0, &rep_sel, SlotRange::default())
        .unwrap();
    assert_eq!(
        rep_info.capabilities.replace_list_slot,
        SemanticActionStatus::Supported
    );
    let InspectorProjection::PartialFormList(rep_flst) = rep_info.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(rep_flst.total_slots, 3);
    assert_eq!(
        rep_flst
            .slots
            .iter()
            .map(|s| (s.index, s.effective_raw, s.target_local_id, s.target_origin))
            .collect::<Vec<_>>(),
        vec![
            (0, 0x00000801, 0x00000801, SlotTargetOrigin::Physical),
            (1, 0x00000810, 0x00000810, SlotTargetOrigin::Physical),
            (2, 0x00000801, 0x00000801, SlotTargetOrigin::Physical),
        ]
    );
    assert_eq!(rep_flst.modified_slot_count, 0);

    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: rev0,
            form: rep_sel.handle(),
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    let edited_sel = doc.select_form(&rev1, "patch.esp", 0x00000801).unwrap();
    let edited_info = doc
        .inspect_selection(&rev1, &edited_sel, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(edited_flst) = edited_info.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(edited_flst.modified_slot_count, 1);
    assert!(edited_flst.slots[0].is_modified);
    assert_eq!(edited_flst.slots[0].original_raw, 0x00000801);
    assert_eq!(edited_flst.slots[0].effective_raw, 0x00000810);
    assert_eq!(edited_flst.slots[0].target_type, FourCc(*b"GLOB"));
    assert!(!edited_flst.slots[1].is_modified);
    assert!(!edited_flst.slots[2].is_modified);

    let CommandOutput::Edited { revision: rev2, .. } =
        doc.execute(Command::Undo { revision: rev1 }).unwrap()
    else {
        panic!("expected undo");
    };
    let undone_sel = doc.select_form(&rev2, "patch.esp", 0x00000801).unwrap();
    let undone_info = doc
        .inspect_selection(&rev2, &undone_sel, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(undone_flst) = undone_info.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(undone_flst.modified_slot_count, 0);
    assert!(!undone_flst.slots[0].is_modified);
    assert_eq!(undone_flst.slots[0].effective_raw, 0x00000801);

    let big_open = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Big.esp", multipage_flst_esp(300), true),
            ])
            .with_discard_unsaved(true),
            CancelControl::none(),
        )
        .unwrap();
    let big_rev = big_open.revision;
    let big_sel = doc.select_form(&big_rev, "big.esp", 0x00000801).unwrap();
    let p1 = doc
        .inspect_selection(&big_rev, &big_sel, SlotRange::new(0, 256))
        .unwrap();
    let InspectorProjection::PartialFormList(f1) = p1.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(f1.total_slots, 300);
    assert_eq!(f1.slots.len(), 256);
    assert!(f1.has_more);
    assert_eq!(f1.next_offset, Some(256));
    let p2 = doc
        .inspect_selection(&big_rev, &big_sel, SlotRange::new(256, 256))
        .unwrap();
    let InspectorProjection::PartialFormList(f2) = p2.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(f2.total_slots, 300);
    assert_eq!(f2.slots.len(), 44);
    assert!(!f2.has_more);
    assert_eq!(f2.next_offset, None);
    let mut combined = f1.slots;
    combined.extend(f2.slots);
    assert_eq!(combined.len(), 300);
    for (idx, slot) in combined.iter().enumerate() {
        assert_eq!(slot.index, idx);
        let expected_raw = if idx % 3 == 0 {
            0x00000801
        } else if idx % 3 == 1 {
            0x00000810
        } else {
            0x00001000
        };
        assert_eq!(slot.effective_raw, expected_raw);
    }
}
