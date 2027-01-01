use crate::catalog_tests::{base_esm_rich, group, patch_esp_bytes, record, sub, tes4};
use crate::{
    CancelControl, CatalogPage, CatalogQuery, CatalogScopeFilter, CatalogSearch, Document,
    EditorIdAvailability,
    EditorIdMatch::{self, *},
    Error, FourCc, OpenRequest, PluginInput, SlotRange, WinnerSummary,
};

fn glob(raw: u32, id: &str) -> Vec<u8> {
    record(
        b"GLOB",
        raw,
        0,
        &[
            sub(b"EDID", format!("{id}\0").as_bytes()),
            sub(b"FLTV", &1f32.to_le_bytes()),
        ]
        .concat(),
    )
}

fn file(masters: &[&[u8]], next: u32, rows: Vec<Vec<u8>>) -> Vec<u8> {
    let mut header = tes4(
        u32::from(masters.is_empty() && rows.len() == 1),
        1 + rows.len() as u32,
        masters,
    );
    header[30..34].copy_from_slice(&1f32.to_le_bytes());
    header[38..42].copy_from_slice(&next.to_le_bytes());
    [header, group(b"GLOB", &rows)].concat()
}

fn request() -> OpenRequest {
    OpenRequest::new(vec![
        PluginInput::from_memory(
            "Z.esm",
            file(&[], 0x801, vec![glob(0x800, "OlderZ")]),
            false,
        ),
        PluginInput::from_memory(
            "A.esm",
            file(&[], 0x801, vec![glob(0x800, "OlderA")]),
            false,
        ),
        PluginInput::from_memory(
            "M.esp",
            file(
                &[b"Z.esm\0", b"A.esm\0"],
                0x802,
                vec![
                    glob(0x800, "Twin"),
                    glob(0x01000800, "Twin"),
                    glob(0x02000800, "TwinLong"),
                    glob(0x02000801, "XTwin"),
                ],
            ),
            true,
        ),
    ])
}
fn open(req: OpenRequest) -> Document {
    let mut d = Document::new(Default::default());
    d.open(req, CancelControl::none()).unwrap();
    d
}
fn search(winner: &str, mode: EditorIdMatch) -> CatalogSearch {
    CatalogSearch {
        winner_plugin: Some(winner.into()),
        editor_id_match: Some(mode),
    }
}
fn page(d: &Document, q: &CatalogQuery, s: &CatalogSearch) -> CatalogPage {
    let before = d.status();
    let result = d
        .catalog_page_with_search(&d.revision(), q, s, None)
        .unwrap();
    assert_eq!(before, d.status());
    result
}

#[test]
fn physical_winners_conjunction_and_distinct_owners() {
    let mut d = open(request());
    let rev = d.revision();
    let q = CatalogQuery::new().with_editor_id(" tWiN ");
    assert_eq!(
        d.catalog_page(&rev, &q, None).unwrap().edid_availability,
        EditorIdAvailability::UnavailableNoProvenEditorIds
    );
    for (mode, expected) in [
        (Contains, vec![0, 1, 2, 3]),
        (Prefix, vec![0, 1, 3]),
        (Exact, vec![0, 3]),
    ] {
        let result = page(&d, &q, &search("M.esp", mode));
        assert_eq!(
            result
                .rows
                .iter()
                .map(|r| r.canonical_row)
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            result.edid_availability,
            EditorIdAvailability::ProvenSchemaOnly
        );
        assert!(result
            .rows
            .iter()
            .all(|r| r.winner_plugin.as_deref() == Some("m.esp")));
    }
    let exact = search("M.esp", Exact);
    let rows = page(&d, &q, &exact).rows;
    assert_ne!(rows[0].handle, rows[1].handle);
    for (row, owner) in rows.iter().zip(["a.esm", "z.esm"]) {
        assert_eq!(row.namespace.as_str(), owner);
        assert_eq!(row.local_id, 0x800);
        assert_eq!(row.editor_id.as_proven_text(), Some("Twin"));
        assert_eq!(row.version_count, 2);
        let selection = d.select_form(&rev, owner, 0x800).unwrap();
        assert_eq!(selection.handle(), row.handle);
        let combined = q
            .clone()
            .with_namespace(owner)
            .with_record_type(FourCc(*b"GLOB"))
            .with_local_id(0x800)
            .with_scope(CatalogScopeFilter::NativeOnly);
        assert_eq!(page(&d, &combined, &exact).rows, [row.clone()]);
        assert!(page(&d, &combined, &search(owner, Exact)).rows.is_empty());
        for negative in [
            combined.clone().with_local_id(0x801),
            combined.clone().with_record_type(FourCc(*b"KYWD")),
            combined.with_scope(CatalogScopeFilter::Inactive),
        ] {
            assert!(page(&d, &negative, &exact).rows.is_empty());
        }
        assert_eq!(d.current_selection().unwrap().unwrap().handle(), row.handle);
    }
    assert!(
        page(&d, &q.with_editor_id("Older"), &search("m.esp", Prefix))
            .rows
            .is_empty()
    );
}

#[test]
fn sparse_normalization_and_byte_limits() {
    let d = open(request());
    let r = d.revision();
    let q = CatalogQuery::new()
        .with_editor_id("Twin")
        .with_max_candidates(1);
    let s = search("M.esp", Exact);
    let p = page(&d, &q, &s);
    assert_eq!(
        (p.rows.len(), p.candidates_scanned, p.next_position),
        (1, 1, 1)
    );
    let c = p.next_cursor.unwrap();
    for bad in [
        search("A.esm", Exact),
        search("M.esp", Prefix),
        search(" M.esp", Exact),
    ] {
        assert!(matches!(
            d.catalog_page_with_search(&r, &q, &bad, Some(&c)),
            Err(Error::CursorFilterMismatch)
        ));
    }
    let q2 = q
        .clone()
        .with_editor_id(" TWIN ")
        .with_max_candidates(2)
        .with_page_size(1);
    let empty = d
        .catalog_page_with_search(&r, &q2, &search("m.ESP", Exact), Some(&c))
        .unwrap();
    assert_eq!(
        (
            empty.rows.len(),
            empty.candidates_scanned,
            empty.cumulative_returned
        ),
        (0, 2, 1)
    );
    let last = d
        .catalog_page_with_search(&r, &q, &s, empty.next_cursor.as_ref())
        .unwrap();
    assert!(last.exhausted);
    assert_eq!(
        (last.rows[0].canonical_row, last.cumulative_returned),
        (3, 2)
    );
    let bytes = p.result_bytes;
    assert_eq!(
        d.search_catalog_with_budget(&r, &q, &s, None, bytes)
            .unwrap()
            .result_bytes,
        bytes
    );
    assert!(matches!(
        d.search_catalog_with_budget(&r, &q, &s, None, bytes - 1),
        Err(Error::ResultBudgetExceeded { .. })
    ));
    for name in ["", "bad\0", "\n", "é", &"a".repeat(257)] {
        assert!(matches!(
            d.catalog_page_with_search(&r, &q, &search(name, Exact), None),
            Err(Error::InvalidQuery(_))
        ));
    }
    for bad in [
        CatalogQuery::new(),
        q.clone().with_page_size(0),
        q.clone().with_page_size(257),
        q.clone().with_max_candidates(0),
        q.with_max_candidates(8193),
    ] {
        assert!(matches!(
            d.catalog_page_with_search(&r, &bad, &s, None),
            Err(Error::InvalidQuery(_))
        ));
    }
}

#[test]
fn inactive_deleted_and_unread_names() {
    let d = open(OpenRequest::new(vec![
        PluginInput::from_memory("Base.esm", base_esm_rich(), false),
        PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
    ]));
    let q = CatalogQuery::new();
    for plugin in ["Base.esm", "Patch.esp"] {
        let s = CatalogSearch {
            winner_plugin: Some(plugin.into()),
            editor_id_match: None,
        };
        let rows = page(&d, &q, &s).rows;
        assert!(!rows.is_empty());
        assert!(rows
            .iter()
            .all(|r| matches!(r.winner, WinnerSummary::Active { .. })
                && !matches!(r.local_id, 0x802 | 0x804 | 0x805)));
    }
    let p = page(
        &d,
        &q.clone()
            .with_editor_id("NamedList")
            .with_record_type(FourCc(*b"FLST")),
        &search("Patch.esp", Exact),
    );
    assert!(p.rows.is_empty());
    assert_eq!(p.edid_unavailable_skipped, 3);
    assert_eq!(
        p.edid_availability,
        EditorIdAvailability::UnavailableNoProvenEditorIds
    );
    let p = page(
        &d,
        &q.with_editor_id("AlphaPatch"),
        &search("Patch.esp", Exact),
    );
    assert_eq!(p.rows.len(), 1);
    assert_eq!(p.rows[0].namespace.as_str(), "base.esm");
}

fn editable() -> OpenRequest {
    OpenRequest::new(vec![PluginInput::from_memory(
        "Live.esp",
        file(
            &[],
            0x802,
            vec![glob(0x800, "LiveOld"), glob(0x801, "LiveOther")],
        ),
        true,
    )])
}

#[test]
fn foreign_rename_undo_reload() {
    let mut d = open(editable());
    let other = open(editable());
    let s = search("Live.esp", Prefix);
    let q = CatalogQuery::new().with_editor_id("live").with_page_size(1);
    for step in 0..4 {
        let rev = d.revision();
        let sel = d.select_form(&rev, "Live.esp", 0x800).unwrap();
        let p = page(&d, &q, &s);
        let c = p.next_cursor.unwrap();
        assert_eq!(
            p.rows[0].editor_id.as_proven_text(),
            Some(if step == 2 { "LiveNew" } else { "LiveOld" })
        );
        let target = match step {
            0 => &other,
            1 => {
                d.set_glob_edid(&rev, sel.handle(), "LiveNew", CancelControl::none())
                    .unwrap();
                &d
            }
            2 => {
                d.undo_steps(&rev, 1).unwrap();
                &d
            }
            _ => {
                d.reload(&rev, editable(), CancelControl::none()).unwrap();
                &d
            }
        };
        let now = target.revision();
        assert!(matches!(
            target.catalog_page_with_search(&rev, &q, &s, None),
            Err(Error::StaleRevision)
        ));
        assert!(matches!(
            target.catalog_page_with_search(&now, &q, &s, Some(&c)),
            Err(Error::StaleCursor)
        ));
        assert!(matches!(
            target.inspect_selection(&now, &sel, SlotRange::default()),
            Err(Error::StaleHandle)
        ));
        let name = if step == 1 { "LiveNew" } else { "LiveOld" };
        let current = page(
            target,
            &CatalogQuery::new().with_editor_id(name),
            &search("live.esp", Exact),
        );
        assert_eq!(current.rows.len(), 1);
        assert_eq!(current.rows[0].editor_id.as_proven_text(), Some(name));
    }
}

#[test]
fn invalid_or_unbounded_typed_names_supply_no_evidence() {
    let mut records = Vec::new();
    for (i, body) in [
        sub(b"EDID", b"Twin"),
        sub(b"EDID", b"Twin\0x\0"),
        sub(b"EDID", b"Twin\xff\0"),
        [sub(b"EDID", b"Twin\0"), sub(b"EDID", b"Twin\0")].concat(),
        [sub(b"EDID", b"Twin\0"), sub(b"ZZZZ", &[1; 4096])].concat(),
    ]
    .into_iter()
    .enumerate()
    {
        records.push(record(b"GLOB", 0x800 + i as u32, 0, &body));
    }
    let d = open(OpenRequest::new(vec![PluginInput::from_memory(
        "Bad.esp",
        file(&[], 0x805, records),
        true,
    )]));
    let p = page(
        &d,
        &CatalogQuery::new().with_editor_id("Twin"),
        &search("bad.esp", Prefix),
    );
    assert_eq!((p.candidates_scanned, p.edid_unavailable_skipped), (5, 5));
    assert!(p.exhausted && p.rows.is_empty());
}
