use crate::catalog_tests::{base_esm_rich, group, patch_esp_bytes, record, tes4};
use crate::*;

fn request() -> OpenRequest {
    OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_rich(), false),
        PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
    ])
}
fn doc() -> Document {
    let mut d = Document::new(DocumentConfig::default());
    d.open(request(), CancelControl::none()).unwrap();
    d
}
fn key(local_id: u32) -> OutgoingSource<'static> {
    OutgoingSource::Key {
        namespace: "patch.esp",
        local_id,
    }
}

#[test]
fn mixed_opaque_fields_have_exact_indices_offsets_and_empty_continuations() {
    let d = doc();
    let rev = d.revision();
    let mut q = OutgoingQuery {
        max_fields_scanned: 1,
        ..Default::default()
    };
    q.filter.target_namespace = Some("Base.esm".into());
    let first = d.outgoing_references(&rev, key(0x806), &q, None).unwrap();
    assert_eq!(first.total_projected_slots, Some(1));
    assert_eq!(first.scan_status, OutgoingScanStatus::Incomplete);
    assert_eq!(
        (
            first.start_field,
            first.next_field,
            first.start_slot,
            first.next_slot
        ),
        (0, 1, 0, 0)
    );
    assert!(first.references.is_empty());
    q.filter.target_namespace = Some("BASE.ESM".into());
    let p = d
        .outgoing_references(&rev, key(0x806), &q, first.next_cursor.as_ref())
        .unwrap();
    assert_eq!(p.scan_status, OutgoingScanStatus::CompleteProjectedLnam);
    assert!(p.next_cursor.is_none());
    assert_eq!(p.references.len(), 1);
    let r = &p.references[0];
    assert_eq!(
        (r.field_index, r.slot_index, r.original_raw, r.target.raw),
        (1, 0, 0x801, 0x801)
    );
    let bytes = patch_esp_bytes();
    let name = bytes.windows(10).position(|w| w == b"NamedList\0").unwrap();
    assert_eq!(
        r.offset,
        ReferenceOffset::SourceFile((name + 10 + 6) as u64)
    );
    assert!(!r.is_modified);
    assert_eq!(r.target.origin, SlotTargetOrigin::Physical);
    let reg = d.view().unwrap();
    let vh = r.target.version.unwrap();
    let v = reg.registry().version(vh).unwrap();
    assert_eq!(Some(v.form_handle), r.target.handle);
    assert_eq!(
        r.target.handle,
        Some(d.find_form("base.esm", 0x801).unwrap())
    );
    assert_eq!(r.target.record_type, FourCc(*b"KYWD"));
    assert_eq!(p.winner_plugin.as_deref(), Some("patch.esp"));
    assert!(p.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    let empty = d.outgoing_references(&rev, key(0x807), &q, None).unwrap();
    assert_eq!(empty.total_projected_slots, Some(0));
    assert_eq!(empty.scan_status, OutgoingScanStatus::CompleteProjectedLnam);
    for id in [0x801, 0x802, 0x803] {
        let p = d
            .outgoing_references(
                &rev,
                OutgoingSource::Key {
                    namespace: "base.esm",
                    local_id: id,
                },
                &q,
                None,
            )
            .unwrap();
        assert!(matches!(
            p.coverage,
            Scope::NativeOnly { .. } | Scope::Inactive
        ));
        assert_eq!(p.scan_status, OutgoingScanStatus::Unavailable);
        assert!(
            p.total_projected_slots.is_none() && p.next_cursor.is_none() && p.references.is_empty()
        );
    }
}

#[test]
fn cursors_bind_owner_revision_source_filters_but_not_limits_or_selection() {
    let mut d = doc();
    let r = d.revision();
    let mut q = OutgoingQuery {
        page_size: 1,
        ..Default::default()
    };
    assert!(matches!(
        d.outgoing_references(&r, OutgoingSource::Selected, &q, None),
        Err(Error::NoSelection)
    ));
    let sel = d.select_form(&r, "patch.esp", 0x801).unwrap();
    let p = d
        .outgoing_references(&r, OutgoingSource::Selected, &q, None)
        .unwrap();
    assert_eq!(p.references[0].target.raw, 0x801);
    let c = p.next_cursor.as_ref().unwrap();
    let other = doc();
    assert!(matches!(
        other.outgoing_references(&other.revision(), key(0x801), &q, Some(c)),
        Err(Error::StaleCursor)
    ));
    assert!(matches!(
        other.outgoing_references(&other.revision(), OutgoingSource::Selection(&sel), &q, None),
        Err(Error::StaleHandle)
    ));
    assert!(matches!(
        other.outgoing_references(
            &other.revision(),
            OutgoingSource::Handle(sel.handle()),
            &q,
            None
        ),
        Err(Error::StaleHandle)
    ));
    d.select_form(&r, "patch.esp", 0x806).unwrap();
    assert!(matches!(
        d.outgoing_references(&r, OutgoingSource::Selected, &q, Some(c)),
        Err(Error::CursorFilterMismatch)
    ));
    for filter in [
        OutgoingFilter {
            target_type: Some(FourCc(*b"KYWD")),
            ..Default::default()
        },
        OutgoingFilter {
            target_origin: Some(SlotTargetOrigin::Physical),
            ..Default::default()
        },
        OutgoingFilter {
            target_namespace: Some("base.esm".into()),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            d.outgoing_references(
                &r,
                key(0x801),
                &OutgoingQuery {
                    filter,
                    ..q.clone()
                },
                Some(c)
            ),
            Err(Error::CursorFilterMismatch)
        ));
    }
    q.max_fields_scanned = 2;
    q.page_size = 256;
    let last = d
        .outgoing_references(&r, OutgoingSource::Selection(&sel), &q, Some(c))
        .unwrap();
    assert_eq!(
        last.references
            .iter()
            .map(|e| e.target.raw)
            .collect::<Vec<_>>(),
        [0x810, 0x801]
    );
    assert_eq!(last.cumulative_returned, 3);
    assert!(last.next_cursor.is_none());
    d.execute(Command::ReplaceListSlot {
        revision: r.clone(),
        form: sel.handle(),
        index: 0,
        original_value_from: 1,
    })
    .unwrap();
    assert!(matches!(
        d.outgoing_references(&r, key(0x801), &q, None),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.outgoing_references(&d.revision(), key(0x801), &q, Some(c)),
        Err(Error::StaleCursor)
    ));
    let after = d
        .outgoing_references(
            &d.revision(),
            OutgoingSource::Handle(sel.handle()),
            &q,
            None,
        )
        .unwrap();
    assert_eq!(
        (
            after.references[0].original_raw,
            after.references[0].target.raw,
            after.references[0].is_modified
        ),
        (0x801, 0x810, true)
    );
    assert!(!after.references[1].is_modified);
    assert_eq!(after.references[0].target.record_type, FourCc(*b"GLOB"));
    assert_eq!(
        after.references[0].target.handle,
        Some(d.find_form("base.esm", 0x810).unwrap())
    );
    assert_eq!(
        after.references[0].target.version,
        after.references[1].target.version
    );
    let filtered_q = OutgoingQuery {
        filter: OutgoingFilter {
            target_type: Some(FourCc(*b"GLOB")),
            ..Default::default()
        },
        page_size: 1,
        ..Default::default()
    };
    let filtered = d
        .outgoing_references(&d.revision(), key(0x801), &filtered_q, None)
        .unwrap();
    assert_eq!(filtered.references.len(), 1);
    assert_eq!(filtered.references[0].slot_index, 0);
    assert!(filtered.references[0].is_modified);
    assert_eq!(
        filtered.references[0].target.version,
        after.references[0].target.version
    );
    let next = d
        .outgoing_references(
            &d.revision(),
            key(0x801),
            &filtered_q,
            filtered.next_cursor.as_ref(),
        )
        .unwrap();
    assert_eq!(next.references.len(), 1);
    assert_eq!(next.references[0].slot_index, 1);
    assert!(!next.references[0].is_modified);
    assert_eq!(
        next.references[0].target.version,
        filtered.references[0].target.version
    );
    assert_eq!(d.changes().len(), 1);
    d.close(true).unwrap();
    d.open(request(), CancelControl::none()).unwrap();
    assert!(matches!(
        d.outgoing_references(&d.revision(), key(0x801), &q, Some(c)),
        Err(Error::StaleCursor)
    ));
}

#[test]
fn bounds_and_filter_exhaustion_are_explicit() {
    let d = doc();
    let r = d.revision();
    for (size, scan) in [(0, 1), (257, 1), (1, 0), (1, 8193)] {
        assert!(matches!(
            d.outgoing_references(
                &r,
                key(0x801),
                &OutgoingQuery {
                    page_size: size,
                    max_fields_scanned: scan,
                    ..Default::default()
                },
                None
            ),
            Err(Error::InvalidQuery(_))
        ));
    }
    for filter in [
        OutgoingFilter {
            target_namespace: Some("".into()),
            ..Default::default()
        },
        OutgoingFilter {
            target_namespace: Some("x".repeat(257)),
            ..Default::default()
        },
        OutgoingFilter {
            target_type: Some(FourCc(*b"A\0BC")),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            d.outgoing_references(
                &r,
                key(0x801),
                &OutgoingQuery {
                    filter,
                    ..Default::default()
                },
                None
            ),
            Err(Error::InvalidQuery(_))
        ));
    }
    let q = OutgoingQuery {
        filter: OutgoingFilter {
            target_namespace: Some("not-loaded.esm".into()),
            ..Default::default()
        },
        max_fields_scanned: 2,
        ..Default::default()
    };
    let p = d.outgoing_references(&r, key(0x801), &q, None).unwrap();
    assert!(p.references.is_empty());
    assert_eq!(p.scan_status, OutgoingScanStatus::Incomplete);
    let last = d
        .outgoing_references(&r, key(0x801), &q, p.next_cursor.as_ref())
        .unwrap();
    assert_eq!(last.scan_status, OutgoingScanStatus::CompleteProjectedLnam);
    assert_eq!((last.cumulative_returned, last.next_slot), (0, 3));
}

#[test]
fn compressed_offsets_are_in_decoded_space() {
    let mut d = Document::new(DocumentConfig::default());
    let data = [
        10, 0, 0, 0, 120, 156, 243, 241, 115, 244, 101, 97, 96, 228, 96, 96, 0, 0, 10, 23, 1, 54,
    ];
    let list = record(b"FLST", 0x01000801, 0x40000, &data);
    let plugin = [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[list])].concat();
    let r = d
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Patch.esp", plugin, false),
            ]),
            CancelControl::none(),
        )
        .unwrap()
        .revision;
    let p = d
        .outgoing_references(&r, key(0x801), &OutgoingQuery::default(), None)
        .unwrap();
    assert_eq!(p.references.len(), 1);
    assert_eq!(p.references[0].offset, ReferenceOffset::DecodedBody(6));
    assert_eq!(p.references[0].target.local_id, 0x801);
}

#[test]
fn large_list_stops_at_scan_and_result_caps_without_losing_occurrences() {
    let mut d = Document::new(DocumentConfig::default());
    let n = 8193usize;
    let body = crate::catalog_tests::sub(b"LNAM", &0x801u32.to_le_bytes()).repeat(n);
    let plugin = [
        tes4(0, 1, &[b"Base.esm\0"]),
        group(b"FLST", &[record(b"FLST", 0x01000801, 0, &body)]),
    ]
    .concat();
    let r = d
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Patch.esp", plugin, false),
            ]),
            CancelControl::none(),
        )
        .unwrap()
        .revision;
    let q = OutgoingQuery {
        filter: OutgoingFilter {
            target_type: Some(FourCc(*b"GLOB")),
            ..Default::default()
        },
        page_size: 256,
        ..Default::default()
    };
    let p = d.outgoing_references(&r, key(0x801), &q, None).unwrap();
    assert_eq!(
        (p.next_field, p.next_slot, p.references.len()),
        (8192, 8192, 0)
    );
    assert_eq!(p.total_projected_slots, Some(n));
    assert_eq!(p.scan_status, OutgoingScanStatus::Incomplete);
    let end = d
        .outgoing_references(&r, key(0x801), &q, p.next_cursor.as_ref())
        .unwrap();
    assert_eq!(
        (end.next_field, end.next_slot, end.references.len()),
        (n, n, 0)
    );
    assert_eq!(end.scan_status, OutgoingScanStatus::CompleteProjectedLnam);
    let q = OutgoingQuery {
        page_size: 256,
        ..Default::default()
    };
    let mut cursor = None;
    let mut count = 0;
    loop {
        let p = d
            .outgoing_references(&r, key(0x801), &q, cursor.as_ref())
            .unwrap();
        assert_eq!(p.references.len(), 256.min(n - count));
        for s in p.references {
            assert_eq!(
                (s.field_index, s.slot_index, s.target.local_id),
                (count, count, 0x801)
            );
            count += 1;
        }
        assert_eq!(p.cumulative_returned, count);
        cursor = p.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(count, n);
}
