use crate::{
    CancelControl, CatalogCursor, CatalogQuery, CatalogScopeFilter, Document, DocumentConfig,
    Error, FormNamespaceClass, FourCc, OpenRequest, PluginInput, SlotRange,
    DEFAULT_CATALOG_PAGE_SIZE, MAX_CATALOG_CANDIDATES_PER_CALL, MAX_CATALOG_PAGE_SIZE,
    MAX_FILTER_INPUT_LEN, MAX_INSPECTOR_SLOT_LIMIT,
};
use ck_store::{RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED};
use ck_validate::Scope;
use std::collections::HashSet;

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

pub(crate) fn tes4(flags: u32, count: u32, masters: &[&[u8]]) -> Vec<u8> {
    let hedr = [
        0.95f32.to_le_bytes(),
        count.to_le_bytes(),
        0x2000u32.to_le_bytes(),
    ]
    .concat();
    let mut body = sub(b"HEDR", &hedr);
    for m in masters {
        body.extend(sub(b"MAST", m));
        body.extend(sub(b"DATA", &[0; 8]));
    }
    record(b"TES4", 0, flags, &body)
}

fn empty_plugin_bytes() -> Vec<u8> {
    tes4(0x1, 0, &[])
}

fn single_form_plugin_bytes() -> Vec<u8> {
    let k = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Solo\0"));
    [tes4(0x1, 1, &[]), group(b"KYWD", &[k])].concat()
}

fn base_with_many_records_bytes(kywd_count: u32, include_flst: bool) -> Vec<u8> {
    let mut kywds = Vec::with_capacity(kywd_count as usize);
    for i in 0..kywd_count {
        kywds.push(record(b"KYWD", 0x00000801 + i, 0, &[]));
    }
    let mut out = tes4(0x1, kywd_count + u32::from(include_flst), &[]);
    if !kywds.is_empty() {
        out.extend(group(b"KYWD", &kywds));
    }
    if include_flst {
        let flst = record(
            b"FLST",
            0x00000801 + kywd_count,
            0,
            &sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        );
        out.extend(group(b"FLST", &[flst]));
    }
    out
}

pub(crate) fn base_esm_rich() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"Alpha\0"));
    let k2 = record(b"KYWD", 0x00000802, 0, &sub(b"EDID", b"Beta\0"));
    let k3 = record(b"KYWD", 0x00000803, 0, &sub(b"EDID", b"Gamma\0"));
    let k4 = record(
        b"KYWD",
        0x00000804,
        RECORD_FLAG_IGNORED,
        &sub(b"EDID", b"IgnoredRec\0"),
    );
    let k5 = record(b"KYWD", 0x00001000, 0, &sub(b"EDID", b"HighRegular\0"));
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
        tes4(0x1, 7, &[]),
        group(b"KYWD", &[k1, k2, k3, k4, k5]),
        group(b"GLOB", &[g1]),
        group(b"FLST", &[f1]),
    ]
    .concat()
}

pub(crate) fn light_esl_bytes() -> Vec<u8> {
    let k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"LightAlpha\0"));
    let g1 = record(b"GLOB", 0x00000802, 0, &sub(b"EDID", b"LightGlob\0"));
    [
        tes4(0x201, 2, &[]),
        group(b"KYWD", &[k1]),
        group(b"GLOB", &[g1]),
    ]
    .concat()
}

pub(crate) fn patch_esp_bytes() -> Vec<u8> {
    let override_k1 = record(b"KYWD", 0x00000801, 0, &sub(b"EDID", b"AlphaPatch\0"));
    let deleted_k2 = record(
        b"KYWD",
        0x00000802,
        RECORD_FLAG_DELETED,
        &sub(b"EDID", b"BetaDeleted\0"),
    );
    let conflict_k3 = record(b"GLOB", 0x00000803, 0, &sub(b"EDID", b"GammaGlob\0"));
    let dup_a = record(b"KYWD", 0x01000805, 0, &[]);
    let dup_b = record(b"KYWD", 0x01000805, 0, &[]);
    let own_flst = record(
        b"FLST",
        0x01000801,
        0,
        &[
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
            sub(b"LNAM", &0x00000810u32.to_le_bytes()),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    let named_flst = record(
        b"FLST",
        0x01000806,
        0,
        &[
            sub(b"EDID", b"NamedList\0"),
            sub(b"LNAM", &0x00000801u32.to_le_bytes()),
        ]
        .concat(),
    );
    let empty_flst = record(b"FLST", 0x01000807, 0, &[]);
    [
        tes4(0, 8, &[b"Base.esm\0"]),
        group(b"KYWD", &[override_k1, deleted_k2, dup_a, dup_b]),
        group(b"GLOB", &[conflict_k3]),
        group(b"FLST", &[own_flst, named_flst, empty_flst]),
    ]
    .concat()
}

pub(crate) fn collect_all_pages(
    doc: &Document,
    query: &CatalogQuery,
) -> (Vec<crate::CatalogRow>, usize, usize) {
    let rev = doc.revision();
    let mut rows = Vec::new();
    let mut cursor: Option<CatalogCursor> = None;
    let mut pages = 0usize;
    let mut empty_continuations = 0usize;
    loop {
        let page = doc.catalog_page(&rev, query, cursor.as_ref()).unwrap();
        pages += 1;
        assert!(page.rows.len() <= query.page_size);
        assert!(page.candidates_scanned <= query.max_candidates);
        if page.rows.is_empty() && page.next_cursor.is_some() {
            empty_continuations += 1;
        }
        rows.extend(page.rows);
        assert_eq!(page.cumulative_returned, rows.len());
        if page.exhausted {
            assert!(page.next_cursor.is_none());
            break;
        }
        assert!(page.next_cursor.is_some());
        cursor = page.next_cursor;
    }
    (rows, pages, empty_continuations)
}

#[test]
fn empty_one_and_last_page_and_zero_and_overlimit_bounds() {
    let mut doc = Document::new(DocumentConfig::default());
    let empty_open = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Empty.esm",
                empty_plugin_bytes(),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let empty_page = doc
        .catalog_page(&empty_open.revision, &CatalogQuery::default(), None)
        .unwrap();
    assert_eq!(empty_page.total_forms_in_document, 0);
    assert!(empty_page.rows.is_empty());
    assert!(empty_page.exhausted);
    assert!(empty_page.next_cursor.is_none());
    assert_eq!(empty_page.cumulative_returned, 0);
    assert_eq!(CatalogQuery::default().page_size, DEFAULT_CATALOG_PAGE_SIZE);

    let one_open = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Solo.esm",
                single_form_plugin_bytes(),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let one_page = doc
        .catalog_page(&one_open.revision, &CatalogQuery::default(), None)
        .unwrap();
    assert_eq!(one_page.total_forms_in_document, 1);
    assert_eq!(one_page.rows.len(), 1);
    assert!(one_page.exhausted);
    assert!(one_page.next_cursor.is_none());
    assert_eq!(one_page.cumulative_returned, 1);

    let exact_open = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Four.esm",
                base_with_many_records_bytes(4, false),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let p1 = doc
        .catalog_page(
            &exact_open.revision,
            &CatalogQuery::new().with_page_size(2),
            None,
        )
        .unwrap();
    assert_eq!(p1.rows.len(), 2);
    assert!(!p1.exhausted);
    let c1 = p1.next_cursor.as_ref().unwrap();
    assert_eq!(c1.next_position(), 2);
    assert_eq!(c1.cumulative_returned(), 2);
    let p2 = doc
        .catalog_page(
            &exact_open.revision,
            &CatalogQuery::new().with_page_size(2),
            Some(c1),
        )
        .unwrap();
    assert_eq!(p2.rows.len(), 2);
    assert!(p2.exhausted);
    assert!(p2.next_cursor.is_none());
    assert_eq!(p2.cumulative_returned, 4);

    let rev = exact_open.revision;
    let bad_queries = [
        CatalogQuery::new().with_page_size(0),
        CatalogQuery::new().with_page_size(MAX_CATALOG_PAGE_SIZE + 1),
        CatalogQuery::new().with_max_candidates(0),
        CatalogQuery::new().with_max_candidates(MAX_CATALOG_CANDIDATES_PER_CALL + 1),
        CatalogQuery::new().with_namespace(""),
        CatalogQuery::new().with_namespace("a".repeat(MAX_FILTER_INPUT_LEN + 1)),
        CatalogQuery::new().with_namespace("bad\0.esm"),
        CatalogQuery::new().with_local_id(0),
        CatalogQuery::new().with_local_id(0x0100_0000),
        CatalogQuery::new().with_editor_id(""),
        CatalogQuery::new().with_editor_id("   "),
        CatalogQuery::new().with_editor_id("e".repeat(MAX_FILTER_INPUT_LEN + 1)),
        CatalogQuery::new().with_editor_id("bad\0edid"),
    ];
    for q in &bad_queries {
        assert!(
            matches!(doc.catalog_page(&rev, q, None), Err(Error::InvalidQuery(_))),
            "expected InvalidQuery for {q:?}"
        );
    }
    let handle = p1.rows[0].handle;
    assert!(matches!(
        doc.inspect_form(&rev, handle, SlotRange::new(0, 0)),
        Err(Error::InvalidQuery(_))
    ));
    assert!(matches!(
        doc.inspect_form(
            &rev,
            handle,
            SlotRange::new(0, MAX_INSPECTOR_SLOT_LIMIT + 1)
        ),
        Err(Error::InvalidQuery(_))
    ));
    assert!(matches!(
        doc.inspect_form(&rev, handle, SlotRange::new(1, 10)),
        Err(Error::InvalidQuery(_))
    ));
}

#[test]
fn sparse_candidate_bounds_returns_empty_page_with_valid_continuation() {
    let mut cfg = DocumentConfig::default();
    cfg.stage_limits.compact_opaque_records = true;
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                "Sparse.esm",
                base_with_many_records_bytes(8_500, true),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let q = CatalogQuery::new().with_record_type(FourCc(*b"FLST"));
    let page1 = doc.catalog_page(&opened.revision, &q, None).unwrap();
    assert_eq!(page1.total_forms_in_document, 8_501);
    assert!(page1.rows.is_empty());
    assert_eq!(page1.candidates_scanned, MAX_CATALOG_CANDIDATES_PER_CALL);
    assert_eq!(page1.next_position, MAX_CATALOG_CANDIDATES_PER_CALL);
    assert!(!page1.exhausted);
    assert_eq!(page1.cumulative_returned, 0);
    let cursor = page1.next_cursor.as_ref().unwrap();
    let page2 = doc
        .catalog_page(&opened.revision, &q, Some(cursor))
        .unwrap();
    assert_eq!(page2.rows.len(), 1);
    assert_eq!(page2.rows[0].local_id, 0x00000801 + 8_500);
    assert_eq!(page2.rows[0].scope, Scope::PartialFormList);
    assert!(page2.exhausted);
    assert!(page2.next_cursor.is_none());
    assert_eq!(page2.cumulative_returned, 1);

    let (all_rows, pages, empty_cont) =
        collect_all_pages(&doc, &q.clone().with_max_candidates(1024));
    assert_eq!(all_rows.len(), 1);
    assert!(pages >= 9);
    assert!(empty_cont >= 8);
}

#[test]
fn exhaustive_paged_equivalence_to_independent_reference() {
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![
            PluginInput::from_memory("Base.esm", base_esm_rich(), false),
            PluginInput::from_memory("Light.esl", light_esl_bytes(), false),
            PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    let view = doc.view().unwrap();
    let reg = view.registry();

    let filters = [
        CatalogQuery::new(),
        CatalogQuery::new().with_namespace("base.esm"),
        CatalogQuery::new().with_namespace("LIGHT.ESL"),
        CatalogQuery::new().with_namespace("patch.esp"),
        CatalogQuery::new().with_namespace("missing.esp"),
        CatalogQuery::new().with_record_type(FourCc(*b"KYWD")),
        CatalogQuery::new().with_record_type(FourCc(*b"GLOB")),
        CatalogQuery::new().with_record_type(FourCc(*b"FLST")),
        CatalogQuery::new().with_scope(CatalogScopeFilter::PartialFormList),
        CatalogQuery::new().with_scope(CatalogScopeFilter::NativeOnly),
        CatalogQuery::new().with_scope(CatalogScopeFilter::Inactive),
        CatalogQuery::new().with_local_id(0x00000801),
        CatalogQuery::new()
            .with_namespace("patch.esp")
            .with_local_id(0x00000801),
        CatalogQuery::new()
            .with_namespace("light.esl")
            .with_local_id(0x00001000),
        CatalogQuery::new()
            .with_record_type(FourCc(*b"FLST"))
            .with_scope(CatalogScopeFilter::PartialFormList),
        CatalogQuery::new().with_editor_id("Alpha"),
    ];

    for base_filter in &filters {
        let expected: Vec<(usize, crate::FormHandle, String, u32)> = view
            .forms()
            .iter()
            .enumerate()
            .filter_map(|(idx, form)| {
                let entry = reg.form(form.handle).unwrap();
                let ns = entry.stable_key.namespace().canonical_name();
                if let Some(ref want_ns) = base_filter.namespace {
                    if !ns.eq_ignore_ascii_case(want_ns) {
                        return None;
                    }
                }
                if let Some(want_local) = base_filter.local_id {
                    if entry.stable_key.local().raw() != want_local {
                        return None;
                    }
                }
                if let Some(want_ty) = base_filter.record_type {
                    let matched = match &entry.type_state {
                        ck_store::FormTypeState::Uniform(t) => *t == want_ty,
                        ck_store::FormTypeState::Conflicting { distinct_types, .. } => {
                            distinct_types.contains(&want_ty)
                        }
                    };
                    if !matched {
                        return None;
                    }
                }
                if let Some(want_scope) = base_filter.scope {
                    let matched = match want_scope {
                        CatalogScopeFilter::PartialFormList => {
                            matches!(form.scope, Scope::PartialFormList)
                        }
                        CatalogScopeFilter::NativeOnly => {
                            matches!(form.scope, Scope::NativeOnly { .. })
                        }
                        CatalogScopeFilter::Inactive => matches!(form.scope, Scope::Inactive),
                        CatalogScopeFilter::Blocked => matches!(form.scope, Scope::Blocked),
                    };
                    if !matched {
                        return None;
                    }
                }
                if base_filter.editor_id.is_some() {
                    let proven = form
                        .winner
                        .active_version()
                        .and_then(|vh| reg.version(vh).ok())
                        .and_then(|v| v.editor_id());
                    if proven.is_none() {
                        return None;
                    }
                }
                Some((
                    idx,
                    form.handle,
                    ns.to_owned(),
                    entry.stable_key.local().raw(),
                ))
            })
            .collect();

        for page_size in [1usize, 2, 3, 7, 100] {
            for max_candidates in [1usize, 2, 5, 8192] {
                let q = base_filter
                    .clone()
                    .with_page_size(page_size)
                    .with_max_candidates(max_candidates);
                let (actual_rows, _, _) = collect_all_pages(&doc, &q);
                let actual: Vec<(usize, crate::FormHandle, String, u32)> = actual_rows
                    .iter()
                    .map(|r| {
                        (
                            r.canonical_row,
                            r.handle,
                            r.namespace.as_str().to_owned(),
                            r.local_id,
                        )
                    })
                    .collect();
                assert_eq!(actual, expected, "mismatch for {q:?}");
                let mut seen = HashSet::new();
                for pair in actual_rows.windows(2) {
                    assert!(pair[0].canonical_row < pair[1].canonical_row);
                }
                for row in &actual_rows {
                    assert!(seen.insert(row.handle));
                }
            }
        }
    }
}

#[test]
fn changed_filter_rejected_and_normalized_equivalent_accepted() {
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
    let q1 = CatalogQuery::new()
        .with_namespace("Base.ESM")
        .with_page_size(2);
    let p1 = doc.catalog_page(&rev, &q1, None).unwrap();
    let cursor = p1.next_cursor.as_ref().unwrap();

    let equiv = CatalogQuery::new()
        .with_namespace("base.esm")
        .with_page_size(3);
    let p2 = doc.catalog_page(&rev, &equiv, Some(cursor)).unwrap();
    assert!(!p2.rows.is_empty());

    let changed = [
        CatalogQuery::new().with_namespace(" Base.esm"),
        CatalogQuery::new().with_namespace("Base.esm "),
        CatalogQuery::new().with_namespace("patch.esp"),
        CatalogQuery::new()
            .with_namespace("base.esm")
            .with_record_type(FourCc(*b"KYWD")),
        CatalogQuery::new()
            .with_namespace("base.esm")
            .with_scope(CatalogScopeFilter::NativeOnly),
        CatalogQuery::new()
            .with_namespace("base.esm")
            .with_local_id(0x00000801),
        CatalogQuery::new()
            .with_namespace("base.esm")
            .with_editor_id("Alpha"),
        CatalogQuery::new(),
    ];
    for q in &changed {
        assert!(
            matches!(
                doc.catalog_page(&rev, q, Some(cursor)),
                Err(Error::CursorFilterMismatch)
            ),
            "expected CursorFilterMismatch for {q:?}"
        );
    }
}

#[test]
fn duplicate_local_id_namespace_and_regular_light_selection() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Light.esl", light_esl_bytes(), false),
                PluginInput::from_memory("Patch.esp", patch_esp_bytes(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;
    let (rows, _, _) = collect_all_pages(&doc, &CatalogQuery::new().with_local_id(0x00000801));
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows.iter()
            .map(|r| (r.namespace.as_str(), r.namespace_class))
            .collect::<Vec<_>>(),
        vec![
            ("base.esm", FormNamespaceClass::Regular),
            ("light.esl", FormNamespaceClass::Light),
            ("patch.esp", FormNamespaceClass::Regular),
        ]
    );

    let sel_base = doc.select_form(&rev, "BASE.ESM", 0x00000801).unwrap();
    let sel_light = doc.select_form(&rev, "Light.esl", 0x00000801).unwrap();
    let sel_patch = doc.select_form(&rev, "patch.esp", 0x00000801).unwrap();
    assert_ne!(sel_base.handle(), sel_light.handle());
    assert_ne!(sel_base.handle(), sel_patch.handle());
    assert_ne!(sel_light.handle(), sel_patch.handle());
    assert_eq!(sel_base.namespace_class(), FormNamespaceClass::Regular);
    assert_eq!(sel_light.namespace_class(), FormNamespaceClass::Light);
    assert_eq!(sel_patch.namespace_class(), FormNamespaceClass::Regular);
    assert_eq!(sel_base.canonical_row(), rows[0].canonical_row);
    assert_eq!(sel_light.canonical_row(), rows[1].canonical_row);
    assert_eq!(sel_patch.canonical_row(), rows[2].canonical_row);

    let sel_high_reg = doc.select_form(&rev, "base.esm", 0x00001000).unwrap();
    assert_eq!(sel_high_reg.local_id(), 0x00001000);
    assert!(matches!(
        doc.select_form(&rev, "light.esl", 0x00001000),
        Err(Error::FormNotFound)
    ));
    assert!(matches!(
        doc.select_form(&rev, "missing.esp", 0x00000801),
        Err(Error::FormNotFound)
    ));
}
