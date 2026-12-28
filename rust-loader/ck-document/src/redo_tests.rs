use crate::incoming_tests::collect_all_incoming;
use crate::{
    CancelControl, CatalogQuery, Command, CommandOutput, Document, DocumentConfig,
    DocumentRevision, Error, FormHandle, FourCc, IncomingQuery, InspectorProjection, OpenRequest,
    PluginInput, SlotRange,
};

pub(crate) fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

pub(crate) fn record(tag: &[u8; 4], id: u32, flags: u32, body: &[u8]) -> Vec<u8> {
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

pub(crate) fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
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

pub(crate) fn base_esm_bytes() -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        4u32.to_le_bytes(),
        0x821u32.to_le_bytes(),
    ]
    .concat();
    let tes4 = record(b"TES4", 0, 0x1, &sub(b"HEDR", &hedr));
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    let g1 = record(b"GLOB", 0x00000810, 0, &sub(b"EDID", b"GlobOne\0"));
    let f1 = record(
        b"FLST",
        0x00000820,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        tes4,
        group(b"KYWD", &[k1, k2]),
        group(b"GLOB", &[g1]),
        group(b"FLST", &[f1]),
    ]
    .concat()
}

pub(crate) fn child_esp_bytes(slots: &[u32], include_named_list: bool) -> Vec<u8> {
    let mut records = Vec::new();
    let body: Vec<u8> = slots
        .iter()
        .flat_map(|id| sub(b"LNAM", &id.to_le_bytes()))
        .collect();
    records.push(record(b"FLST", 0x01000801, 0, &body));
    if include_named_list {
        let named = [
            sub(b"EDID", b"NamedList\0"),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000802u32.to_le_bytes()),
        ]
        .concat();
        records.push(record(b"FLST", 0x01000802, 0, &named));
    }
    let hedr = [
        0.95f32.to_le_bytes(),
        (records.len() as u32).to_le_bytes(),
        0x805u32.to_le_bytes(),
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
    [tes4, group(b"FLST", &records)].concat()
}

pub(crate) fn open_default_doc(
    config: DocumentConfig,
    include_named_list: bool,
) -> (Document, DocumentRevision) {
    let mut doc = Document::new(config);
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_bytes(), false),
                PluginInput::from_memory(
                    "Mod.esp",
                    child_esp_bytes(&[0x801, 0x802, 0x810], include_named_list),
                    true,
                ),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    (doc, opened.revision)
}

pub(crate) fn slot_raws(doc: &mut Document, form: FormHandle) -> Vec<u32> {
    doc.projected_slots(form)
        .unwrap()
        .into_iter()
        .map(|s| s.raw)
        .collect()
}

pub(crate) fn exec_replace(
    doc: &mut Document,
    revision: &DocumentRevision,
    form: FormHandle,
    index: usize,
    original_value_from: usize,
) -> (DocumentRevision, bool, usize) {
    let CommandOutput::Edited {
        revision,
        is_dirty,
        change_count,
    } = doc
        .execute(Command::ReplaceListSlot {
            revision: revision.clone(),
            form,
            index,
            original_value_from,
        })
        .unwrap()
    else {
        panic!("expected edited");
    };
    (revision, is_dirty, change_count)
}

pub(crate) fn exec_undo(
    doc: &mut Document,
    revision: &DocumentRevision,
) -> (DocumentRevision, bool, usize) {
    let CommandOutput::Edited {
        revision,
        is_dirty,
        change_count,
    } = doc
        .execute(Command::Undo {
            revision: revision.clone(),
        })
        .unwrap()
    else {
        panic!("expected undo");
    };
    (revision, is_dirty, change_count)
}

pub(crate) fn exec_redo(
    doc: &mut Document,
    revision: &DocumentRevision,
) -> (DocumentRevision, bool, usize) {
    let CommandOutput::Edited {
        revision,
        is_dirty,
        change_count,
    } = doc
        .execute(Command::Redo {
            revision: revision.clone(),
        })
        .unwrap()
    else {
        panic!("expected redo");
    };
    (revision, is_dirty, change_count)
}

#[test]
fn multiple_undo_redo_lifo_same_slot_via_source_index_and_dirty_toggles() {
    let (mut doc, rev0) = open_default_doc(DocumentConfig::default(), false);
    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    assert_eq!(doc.undo_depth(), 0);
    assert_eq!(doc.redo_depth(), 0);
    assert_eq!(doc.status().redo_depth, 0);
    assert_eq!(slot_raws(&mut doc, flst), vec![0x801, 0x802, 0x810]);

    let (rev1, dirty1, cnt1) = exec_replace(&mut doc, &rev0, flst, 0, 1);
    assert!(dirty1 && cnt1 == 1);
    assert_eq!(rev1.edit_sequence(), 1);
    assert_eq!(slot_raws(&mut doc, flst), vec![0x802, 0x802, 0x810]);

    let (rev2, dirty2, cnt2) = exec_replace(&mut doc, &rev1, flst, 0, 2);
    assert!(dirty2 && cnt2 == 1);
    assert_eq!(rev2.edit_sequence(), 2);
    assert_eq!(slot_raws(&mut doc, flst), vec![0x810, 0x802, 0x810]);

    let (rev3, dirty3, cnt3) = exec_replace(&mut doc, &rev2, flst, 1, 0);
    assert!(dirty3 && cnt3 == 2);
    assert_eq!(rev3.edit_sequence(), 3);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (3, 0));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x810, 0x801, 0x810]);

    let (rev4, dirty4, cnt4) = exec_undo(&mut doc, &rev3);
    assert!(dirty4 && cnt4 == 1);
    assert_eq!(rev4.edit_sequence(), 4);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x810, 0x802, 0x810]);

    let (rev5, dirty5, cnt5) = exec_undo(&mut doc, &rev4);
    assert!(dirty5 && cnt5 == 1);
    assert_eq!(rev5.edit_sequence(), 5);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 2));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x802, 0x802, 0x810]);

    let (rev6, dirty6, cnt6) = exec_undo(&mut doc, &rev5);
    assert!(!dirty6 && cnt6 == 0);
    assert!(!doc.is_dirty());
    assert_eq!(rev6.edit_sequence(), 6);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 3));
    assert_eq!(doc.status().undo_depth, 0);
    assert_eq!(doc.status().redo_depth, 3);
    assert_eq!(slot_raws(&mut doc, flst), vec![0x801, 0x802, 0x810]);

    let (rev7, dirty7, cnt7) = exec_redo(&mut doc, &rev6);
    assert!(dirty7 && cnt7 == 1);
    assert_eq!(rev7.edit_sequence(), 7);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (1, 2));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x802, 0x802, 0x810]);

    let (rev8, dirty8, cnt8) = exec_redo(&mut doc, &rev7);
    assert!(dirty8 && cnt8 == 1);
    assert_eq!(rev8.edit_sequence(), 8);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (2, 1));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x810, 0x802, 0x810]);

    let (rev9, dirty9, cnt9) = exec_redo(&mut doc, &rev8);
    assert!(dirty9 && cnt9 == 2);
    assert_eq!(rev9.edit_sequence(), 9);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (3, 0));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x810, 0x801, 0x810]);

    let (rev10, dirty10, cnt10) = exec_replace(&mut doc, &rev9, flst, 0, 0);
    assert!(dirty10 && cnt10 == 1);
    let (rev11, dirty11, cnt11) = exec_replace(&mut doc, &rev10, flst, 1, 1);
    assert!(!dirty11 && cnt11 == 0);
    assert!(!doc.is_dirty());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (5, 0));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x801, 0x802, 0x810]);

    let (rev12, dirty12, cnt12) = exec_undo(&mut doc, &rev11);
    assert!(dirty12 && cnt12 == 1);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (4, 1));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x801, 0x801, 0x810]);

    let (rev13, dirty13, cnt13) = exec_redo(&mut doc, &rev12);
    assert!(!dirty13 && cnt13 == 0);
    assert!(!doc.is_dirty());
    assert_eq!(rev13.edit_sequence(), 13);
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (5, 0));
    assert_eq!(slot_raws(&mut doc, flst), vec![0x801, 0x802, 0x810]);

    doc.close(false).unwrap();
    assert!(!doc.is_open());
    assert_eq!((doc.undo_depth(), doc.redo_depth()), (0, 0));
}

#[test]
fn exact_redo_projected_incoming_and_inspector_before_after() {
    let (mut doc, rev0) = open_default_doc(DocumentConfig::default(), false);
    let k1 = doc.find_form("base.esm", 0x801).unwrap();
    let k2 = doc.find_form("base.esm", 0x802).unwrap();
    let g1 = doc.find_form("base.esm", 0x810).unwrap();
    let base_flst = doc.find_form("base.esm", 0x820).unwrap();
    let mod_flst = doc.find_form("mod.esp", 0x801).unwrap();

    assert_eq!(
        doc.projected_incoming(k1).unwrap(),
        vec![(base_flst, 0), (mod_flst, 0)]
    );
    assert_eq!(doc.projected_incoming(k2).unwrap(), vec![(mod_flst, 1)]);
    assert_eq!(
        doc.projected_incoming(g1).unwrap(),
        vec![(base_flst, 1), (mod_flst, 2)]
    );

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, mod_flst, 0, 2);
    let (rev2, _, _) = exec_replace(&mut doc, &rev1, mod_flst, 1, 0);
    let (rev3, _, _) = exec_undo(&mut doc, &rev2);

    assert_eq!(doc.projected_incoming(k1).unwrap(), vec![(base_flst, 0)]);
    assert_eq!(doc.projected_incoming(k2).unwrap(), vec![(mod_flst, 1)]);
    assert_eq!(
        doc.projected_incoming(g1).unwrap(),
        vec![(base_flst, 1), (mod_flst, 0), (mod_flst, 2)]
    );
    let before_redo_info = doc
        .inspect_form(&rev3, mod_flst, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(before_page) = before_redo_info.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(before_page.modified_slot_count, 1);
    assert!(before_page.slots[0].is_modified);
    assert_eq!(before_page.slots[0].original_raw, 0x801);
    assert_eq!(before_page.slots[0].effective_raw, 0x810);
    assert_eq!(before_page.slots[0].target_type, FourCc(*b"GLOB"));
    assert!(!before_page.slots[1].is_modified);
    assert_eq!(before_page.slots[1].effective_raw, 0x802);

    let (rev4, _, _) = exec_redo(&mut doc, &rev3);

    assert_eq!(
        doc.projected_incoming(k1).unwrap(),
        vec![(base_flst, 0), (mod_flst, 1)]
    );
    assert_eq!(doc.projected_incoming(k2).unwrap(), vec![]);
    assert_eq!(
        doc.projected_incoming(g1).unwrap(),
        vec![(base_flst, 1), (mod_flst, 0), (mod_flst, 2)]
    );

    let (k1_refs, _, _) = collect_all_incoming(&doc, k1, &IncomingQuery::new().with_page_size(1));
    assert_eq!(
        k1_refs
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
        vec![
            (base_flst, 0, 0x801, 0x801, false),
            (mod_flst, 1, 0x802, 0x801, true),
        ]
    );
    let (k2_refs, _, _) = collect_all_incoming(&doc, k2, &IncomingQuery::default());
    assert!(k2_refs.is_empty());
    let (g1_refs, _, _) = collect_all_incoming(&doc, g1, &IncomingQuery::default());
    assert_eq!(
        g1_refs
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
        vec![
            (base_flst, 1, 0x810, 0x810, false),
            (mod_flst, 0, 0x801, 0x810, true),
            (mod_flst, 2, 0x810, 0x810, false),
        ]
    );

    let after_redo_info = doc
        .inspect_form(&rev4, mod_flst, SlotRange::default())
        .unwrap();
    let InspectorProjection::PartialFormList(after_page) = after_redo_info.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(after_page.modified_slot_count, 2);
    assert!(after_page.slots[0].is_modified);
    assert_eq!(after_page.slots[0].original_raw, 0x801);
    assert_eq!(after_page.slots[0].effective_raw, 0x810);
    assert_eq!(after_page.slots[0].target_type, FourCc(*b"GLOB"));
    assert!(after_page.slots[1].is_modified);
    assert_eq!(after_page.slots[1].original_raw, 0x802);
    assert_eq!(after_page.slots[1].effective_raw, 0x801);
    assert_eq!(after_page.slots[1].target_type, FourCc(*b"KYWD"));
    assert!(!after_page.slots[2].is_modified);
    assert_eq!(after_page.slots[2].effective_raw, 0x810);
}

#[test]
fn stale_refs_cursors_selections_and_raw_handle_semantics_across_redo() {
    let (mut doc, rev0) = open_default_doc(DocumentConfig::default(), false);
    let flst = doc.find_form("mod.esp", 0x801).unwrap();
    let k1 = doc.find_form("base.esm", 0x801).unwrap();

    let (rev1, _, _) = exec_replace(&mut doc, &rev0, flst, 0, 1);
    let (rev2, _, _) = exec_undo(&mut doc, &rev1);

    let sel2 = doc.select_form(&rev2, "mod.esp", 0x801).unwrap();
    let cat_cursor2 = doc
        .catalog_page(&rev2, &CatalogQuery::new().with_page_size(2), None)
        .unwrap()
        .next_cursor
        .unwrap();
    let inc_cursor2 = doc
        .incoming_references(&rev2, k1, &IncomingQuery::new().with_page_size(1), None)
        .unwrap()
        .next_cursor
        .unwrap();

    assert!(matches!(
        doc.execute(Command::Redo {
            revision: rev1.clone(),
        }),
        Err(Error::StaleRevision)
    ));
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), flst);
    assert!(doc
        .catalog_page(
            &rev2,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor2),
        )
        .is_ok());
    assert!(doc
        .incoming_references(
            &rev2,
            k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor2),
        )
        .is_ok());
    assert!(doc
        .inspect_selection(&rev2, &sel2, SlotRange::default())
        .is_ok());

    let (rev3, _, _) = exec_redo(&mut doc, &rev2);
    assert!(doc.current_selection().unwrap().is_none());
    assert!(matches!(
        doc.catalog_page(&rev2, &CatalogQuery::new(), None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        doc.catalog_page(
            &rev3,
            &CatalogQuery::new().with_page_size(2),
            Some(&cat_cursor2),
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.incoming_references(
            &rev3,
            k1,
            &IncomingQuery::new().with_page_size(1),
            Some(&inc_cursor2),
        ),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        doc.inspect_selection(&rev3, &sel2, SlotRange::default()),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        doc.inspect_selected(&rev3, SlotRange::default()),
        Err(Error::NoSelection)
    ));

    let raw_inspect = doc.inspect_form(&rev3, flst, SlotRange::default()).unwrap();
    let InspectorProjection::PartialFormList(page) = raw_inspect.projection else {
        panic!("expected PartialFormList");
    };
    assert_eq!(page.modified_slot_count, 1);
    assert_eq!(page.slots[0].effective_raw, 0x802);
    assert_eq!(doc.select_handle(&rev3, flst).unwrap().handle(), flst);
    let raw_inc = doc
        .incoming_references(&rev3, k1, &IncomingQuery::default(), None)
        .unwrap();
    assert_eq!(raw_inc.references.len(), 1);
}
