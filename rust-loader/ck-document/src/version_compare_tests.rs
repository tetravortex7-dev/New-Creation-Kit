use crate::catalog_tests::{base_esm_rich, group, record, sub, tes4};
use crate::*;
use EvidenceDifference::{Different, Same, Unknown};
use VersionSelector::{Handle, Index};

fn list(id: u32, values: &[u32]) -> Vec<u8> {
    record(
        b"FLST",
        id,
        0,
        &values
            .iter()
            .flat_map(|v| sub(b"LNAM", &v.to_le_bytes()))
            .collect::<Vec<_>>(),
    )
}
fn req() -> OpenRequest {
    let extra = [
        tes4(1, 1, &[]),
        group(b"KYWD", &[record(b"KYWD", 0x801, 0, &[])]),
    ]
    .concat();
    let mut overridden = list(0x01000820, &[0x801, 0x01000810, 0x801]);
    let mut body = sub(b"EDID", b"NotInSchema\0");
    body.extend_from_slice(&overridden[24..]);
    overridden = record(b"FLST", 0x01000820, 0, &body);
    let patch = [
        tes4(0, 2, &[b"Extra.esm\0", b"Base.esm\0"]),
        group(
            b"FLST",
            &[overridden, list(0x02000840, &[0x801, 0x01000810])],
        ),
    ]
    .concat();
    OpenRequest::new(vec![
        PluginInput::from_memory("Extra.esm", extra, false),
        PluginInput::from_memory("Base.esm", base_esm_rich(), false),
        PluginInput::from_memory("Patch.esp", patch, true),
    ])
}
fn opened(req: OpenRequest) -> Document {
    let mut d = Document::new(DocumentConfig::default());
    d.open(req, CancelControl::none()).unwrap();
    d
}
fn select(d: &Document, ns: &str, id: u32) -> FormSelection {
    d.resolve_selection_by_key(&d.revision(), ns, id).unwrap()
}
fn present(c: &ComparedCell) -> &ComparedLnam {
    match c {
        ComparedCell::Present(v) => v,
        _ => panic!("{c:?}"),
    }
}

#[test]
fn remapped_master_ordinals_and_unequal_opaque_field_positions() {
    let d = opened(req());
    let rev = d.revision();
    let src = select(&d, "Base.esm", 0x820);
    let limits = CompareLimits {
        rows: 1,
        fields_per_side: 1,
    };
    let query = |c: Option<&VersionCompareCursor>| {
        d.compare_form_versions(&rev, &src, [Index(0), Index(1)], limits, c)
            .unwrap()
    };
    let skipped = query(None);
    assert_eq!(skipped.total_versions, 2);
    assert_eq!(skipped.next_fields, [0, 1]);
    assert!(skipped.rows.is_empty());
    assert_eq!(skipped.sides[0].metadata.plugin_name, "base.esm");
    assert_eq!(skipped.sides[1].metadata.plugin_name, "patch.esp");
    assert!(!skipped.sides[0].metadata.is_winner && skipped.sides[1].metadata.is_winner);
    assert_eq!(
        skipped.sides[0].coverage,
        CompareCoverage::RetainedRootLnam { fields: 2 }
    );
    assert_eq!(
        skipped.sides[1].coverage,
        CompareCoverage::RetainedRootLnam { fields: 4 }
    );
    assert!(skipped.differences.contributing_plugin && skipped.differences.parse_state);
    assert_eq!(skipped.differences.first_editor_id, Unknown);
    let p = query(Some(skipped.next_cursor.as_ref().unwrap()));
    assert_eq!(p.rows.len(), 1);
    let r = &p.rows[0];
    assert_eq!(
        (r.occurrence, r.raw_difference, r.mapped_key_difference),
        (0, Same, Different)
    );
    let a = present(&r.cells[0]);
    let b = present(&r.cells[1]);
    assert_eq!(
        (a.field_index, a.raw, b.field_index, b.raw),
        (0, 0x801, 1, 0x801)
    );
    assert_eq!(a.mapped_key.as_ref().unwrap().0, "base.esm");
    assert_eq!(b.mapped_key.as_ref().unwrap().0, "extra.esm");
    assert!(a.bound_target.is_none());
    let Some(ck_session::Target::Physical(h)) = b.bound_target.as_ref().map(|b| b.target) else {
        panic!()
    };
    assert_eq!(
        d.view().unwrap().registry().version(h).unwrap().form_handle,
        select(&d, "extra.esm", 0x801).handle()
    );
    let p = query(Some(p.next_cursor.as_ref().unwrap()));
    let r = &p.rows[0];
    assert_eq!(
        (r.occurrence, r.raw_difference, r.mapped_key_difference),
        (1, Different, Same)
    );
    let p = query(Some(p.next_cursor.as_ref().unwrap()));
    assert_eq!(p.next_fields, [2, 4]);
    assert!(p.next_cursor.is_none());
    assert_eq!(p.rows[0].occurrence, 2);
    assert_eq!(p.rows[0].cells[0], ComparedCell::Absent);
    assert!(p.result_bytes <= MAX_RESULT_ALLOCATION_BYTES && !d.is_dirty());
}

#[test]
fn foreign_and_wrong_form_handles_limits_and_stale_revisions() {
    let mut d = opened(req());
    let other = opened(req());
    let rev = d.revision();
    let src = select(&d, "base.esm", 0x820);
    let foreign = select(&other, "base.esm", 0x820);
    let get = |d: &Document, s: &FormSelection| {
        d.inspect_selection(&d.revision(), s, SlotRange::default())
            .unwrap()
            .versions[0]
            .handle
    };
    let foreign_version = get(&other, &foreign);
    let wrong = get(&d, &select(&d, "base.esm", 0x801));
    let query = |s: &FormSelection, pair, limits, c: Option<&VersionCompareCursor>| {
        d.compare_form_versions(&rev, s, pair, limits, c)
    };
    let pair = [Index(0), Index(1)];
    let q = CompareLimits {
        rows: 1,
        fields_per_side: 1,
    };
    assert!(matches!(
        query(&src, [Index(2), Index(0)], q, None),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        query(&src, [Index(0), Handle(wrong)], q, None),
        Err(Error::InvalidSelection(_))
    ));
    assert!(matches!(
        query(&src, [Handle(foreign_version), Index(0)], q, None),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        query(&foreign, pair, q, None),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        d.compare_form_versions(&other.revision(), &src, pair, q, None),
        Err(Error::StaleRevision)
    ));
    for (rows, fields_per_side) in [(0, 1), (257, 1), (1, 0), (1, 8193)] {
        assert!(matches!(
            query(
                &src,
                pair,
                CompareLimits {
                    rows,
                    fields_per_side
                },
                None
            ),
            Err(Error::InvalidQuery(_))
        ));
    }
    let cursor = query(&src, pair, q, None).unwrap().next_cursor.unwrap();
    assert!(matches!(
        query(&src, [Index(1), Index(0)], q, Some(&cursor)),
        Err(Error::CursorFilterMismatch)
    ));
    let own = select(&d, "patch.esp", 0x840);
    d.execute(Command::ReplaceListSlot {
        revision: rev.clone(),
        form: own.handle(),
        index: 0,
        original_value_from: 1,
    })
    .unwrap();
    assert!(matches!(
        d.compare_form_versions(&rev, &src, pair, q, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.compare_form_versions(&d.revision(), &src, pair, q, Some(&cursor)),
        Err(Error::StaleCursor)
    ));
    let own = select(&d, "patch.esp", 0x840);
    let h = get(&d, &own);
    let p = d
        .compare_form_versions(&d.revision(), &own, [Handle(h), Index(0)], q, None)
        .unwrap();
    assert_eq!(present(&p.rows[0].cells[0]).raw, 0x801);
    assert_eq!(p.rows[0].mapped_key_difference, Same);
    assert_eq!(p.sides[0], p.sides[1]);
    assert_eq!(
        d.inspect_selection(&d.revision(), &own, SlotRange::default())
            .unwrap()
            .versions[0],
        p.sides[0].metadata
    );
    let InspectorProjection::PartialFormList(projected) = d
        .inspect_selection(&d.revision(), &own, SlotRange::default())
        .unwrap()
        .projection
    else {
        panic!()
    };
    assert_eq!(projected.slots[0].effective_raw, 0x01000810);
}

#[test]
fn compressed_historical_version_and_unknown_override_are_not_empty_or_equal() {
    let data = [
        10, 0, 0, 0, 120, 156, 243, 241, 115, 244, 101, 97, 96, 228, 96, 96, 0, 0, 10, 23, 1, 54,
    ];
    let base = [
        tes4(1, 2, &[]),
        group(b"KYWD", &[record(b"KYWD", 0x801, 0, &[])]),
        group(b"FLST", &[record(b"FLST", 0x820, 0x40000, &data)]),
    ]
    .concat();
    let mut unsupported = list(0x820, &[0x801]);
    unsupported[20..22].copy_from_slice(&132u16.to_le_bytes());
    let patch = [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[unsupported])].concat();
    let d = opened(OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, false),
    ]));
    let rev = d.revision();
    let src = select(&d, "base.esm", 0x820);
    let p = d
        .compare_form_versions(&rev, &src, [Index(0), Index(1)], Default::default(), None)
        .unwrap();
    assert!(p.sides[0].metadata.is_compressed && !p.sides[1].metadata.is_compressed);
    assert!(p.differences.flags && p.differences.internal_version);
    assert_eq!(
        p.sides[1].coverage,
        CompareCoverage::UnsupportedTypeOrVersion
    );
    assert_eq!(p.rows.len(), 1);
    assert_eq!(present(&p.rows[0].cells[0]).raw, 0x801);
    assert_eq!(p.rows[0].cells[1], ComparedCell::Unavailable);
    assert_eq!(p.rows[0].raw_difference, Unknown);
    assert_eq!(p.differences.first_editor_id, Unknown);
    let opaque = select(&d, "base.esm", 0x801);
    let p = d
        .compare_form_versions(&rev, &opaque, [Index(0); 2], Default::default(), None)
        .unwrap();
    assert!(p.rows.is_empty() && p.next_cursor.is_none());
    assert_eq!(
        p.sides[0].metadata.editor_id,
        ProvenEditorIdStatus::UnavailableOpaqueRecord
    );
    assert_eq!(p.differences.first_editor_id, Unknown);
}

#[test]
fn large_opaque_prefix_stops_at_maximum_scan_without_losing_held_left_cell() {
    let mut body = sub(b"ZZZZ", &[]).repeat(8193);
    body.extend(sub(b"LNAM", &0x801u32.to_le_bytes()).repeat(257));
    let plugin = [
        tes4(0, 1, &[b"Base.esm\0"]),
        group(b"FLST", &[record(b"FLST", 0x820, 0, &body)]),
    ]
    .concat();
    let d = opened(OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_rich(), false),
        PluginInput::from_memory("Patch.esp", plugin, false),
    ]));
    let src = select(&d, "base.esm", 0x820);
    let rev = d.revision();
    let limits = CompareLimits {
        rows: 256,
        fields_per_side: 8192,
    };
    let query = |c: Option<&VersionCompareCursor>| {
        d.compare_form_versions(&rev, &src, [Index(0), Index(1)], limits, c)
            .unwrap()
    };
    let a = query(None);
    assert!(a.rows.is_empty());
    assert_eq!(a.next_fields, [0, 8192]);
    let b = query(Some(a.next_cursor.as_ref().unwrap()));
    assert_eq!(b.start_fields, a.next_fields);
    assert_eq!(b.rows.len(), 256);
    assert_eq!(b.rows[0].occurrence, 0);
    assert_eq!(present(&b.rows[0].cells[1]).field_index, 8193);
    assert_eq!(b.rows[255].occurrence, 255);
    assert_eq!(
        b.rows.iter().map(|r| r.occurrence).collect::<Vec<_>>(),
        (0..256).collect::<Vec<_>>()
    );
    let c = query(Some(b.next_cursor.as_ref().unwrap()));
    assert_eq!(c.rows.len(), 1);
    assert_eq!(c.rows[0].occurrence, 256);
    assert!(c.next_cursor.is_none());
    assert_eq!(c.next_fields, [2, 8450]);
}
