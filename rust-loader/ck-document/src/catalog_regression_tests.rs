use crate::catalog_tests::{base_esm_rich, collect_all_pages, group, record, sub, tes4};
use crate::{
    ActiveWinnerKind, AmbiguityReason, CancelControl, CatalogQuery, Command, CommandOutput,
    ContributionKind, Document, DocumentConfig, Error, FormTypeSummary, FourCc, OpenRequest,
    PluginInput, SlotRange, WinnerOutcome, WinnerSummary, MAX_CONFLICTING_TYPES_SHOWN,
    MAX_INSPECTOR_VERSIONS, MAX_RESULT_ALLOCATION_BYTES,
};

fn mod_flst_bytes(slots: &[u32]) -> Vec<u8> {
    let mut body = Vec::new();
    for &id in slots {
        body.extend(sub(b"LNAM", &id.to_le_bytes()));
    }
    let flst = record(b"FLST", 0x01000801, 0, &body);
    [tes4(0, 1, &[b"Base.esm\0"]), group(b"FLST", &[flst])].concat()
}

fn injector_esm_bytes() -> Vec<u8> {
    let inj_only = record(b"KYWD", 0x00000900, 0, &sub(b"EDID", b"InjectedOnly\0"));
    let inj_overridden = record(b"KYWD", 0x00000901, 0, &sub(b"EDID", b"InjectedBase\0"));
    [
        tes4(0x1, 2, &[b"Base.esm\0"]),
        group(b"KYWD", &[inj_only, inj_overridden]),
    ]
    .concat()
}

fn override_of_injected_esp_bytes() -> Vec<u8> {
    let ovr = record(b"KYWD", 0x00000901, 0, &sub(b"EDID", b"InjectedOverride\0"));
    [
        tes4(0, 1, &[b"Base.esm\0", b"Injector.esm\0"]),
        group(b"KYWD", &[ovr]),
    ]
    .concat()
}

fn many_kywd_plugin_bytes(count: u32) -> Vec<u8> {
    let mut records = Vec::with_capacity(count as usize);
    for i in 0..count {
        records.push(record(b"KYWD", 0x00000801 + i, 0, &[]));
    }
    [tes4(0x1, count, &[]), group(b"KYWD", &records)].concat()
}

fn fourcc_for_index(idx: usize) -> FourCc {
    let d0 = b'0' + ((idx / 100) % 10) as u8;
    let d1 = b'0' + ((idx / 10) % 10) as u8;
    let d2 = b'0' + (idx % 10) as u8;
    FourCc([b'T', d0, d1, d2])
}

#[test]
fn leading_space_namespace_distinct_roundtrip_and_find_form() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory(
                    "Mod.esp",
                    mod_flst_bytes(&[0x00000801, 0x00000810]),
                    false,
                ),
                PluginInput::from_memory(
                    " Mod.esp",
                    mod_flst_bytes(&[0x00000810, 0x00000801]),
                    true,
                ),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;

    let h_plain = doc.find_form("Mod.esp", 0x00000801).unwrap();
    let h_space = doc.find_form(" Mod.esp", 0x00000801).unwrap();
    assert_ne!(h_plain, h_space);

    let (local_rows, _, _) =
        collect_all_pages(&doc, &CatalogQuery::new().with_local_id(0x00000801));
    assert_eq!(
        local_rows
            .iter()
            .map(|r| r.namespace.as_str())
            .collect::<Vec<_>>(),
        vec![" mod.esp", "base.esm", "mod.esp"]
    );
    for row in &local_rows {
        let selected = doc
            .select_form(&rev, row.namespace.as_str(), row.local_id)
            .unwrap();
        assert_eq!(selected.handle(), row.handle);
        assert_eq!(selected.canonical_row(), row.canonical_row);
        assert_eq!(selected.namespace(), row.namespace.as_str());
        assert_eq!(
            doc.find_form(row.namespace.as_str(), row.local_id),
            Some(row.handle)
        );
    }

    let plain_page = doc
        .catalog_page(&rev, &CatalogQuery::new().with_namespace("Mod.esp"), None)
        .unwrap();
    assert_eq!(plain_page.rows.len(), 1);
    assert_eq!(plain_page.rows[0].namespace, "mod.esp");
    assert_eq!(plain_page.rows[0].handle, h_plain);

    let space_page = doc
        .catalog_page(&rev, &CatalogQuery::new().with_namespace(" Mod.esp"), None)
        .unwrap();
    assert_eq!(space_page.rows.len(), 1);
    assert_eq!(space_page.rows[0].namespace, " mod.esp");
    assert_eq!(space_page.rows[0].handle, h_space);

    let CommandOutput::Edited { revision: rev1, .. } = doc
        .execute(Command::ReplaceListSlot {
            revision: rev,
            form: h_space,
            index: 0,
            original_value_from: 1,
        })
        .unwrap()
    else {
        panic!("expected edit");
    };
    let space_slots = doc.projected_slots(h_space).unwrap();
    let plain_slots = doc.projected_slots(h_plain).unwrap();
    assert_eq!(space_slots[0].raw, 0x00000801);
    assert_eq!(space_slots[1].raw, 0x00000801);
    assert_eq!(plain_slots[0].raw, 0x00000801);
    assert_eq!(plain_slots[1].raw, 0x00000810);
    assert_eq!(rev1.edit_sequence(), 1);
}

#[test]
fn injected_definition_and_override_of_injected_winners() {
    let mut doc = Document::new(DocumentConfig::default());
    let opened = doc
        .open(
            OpenRequest::new(vec![
                PluginInput::from_memory("Base.esm", base_esm_rich(), false),
                PluginInput::from_memory("Injector.esm", injector_esm_bytes(), false),
                PluginInput::from_memory("Override.esp", override_of_injected_esp_bytes(), true),
            ]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;

    let (rows, _, _) = collect_all_pages(&doc, &CatalogQuery::new().with_namespace("base.esm"));
    let own = rows.iter().find(|r| r.local_id == 0x00000801).unwrap();
    let injected = rows.iter().find(|r| r.local_id == 0x00000900).unwrap();
    let ovr_injected = rows.iter().find(|r| r.local_id == 0x00000901).unwrap();

    assert!(matches!(
        own.winner,
        WinnerSummary::Active {
            kind: ActiveWinnerKind::OwnDefinition,
            ..
        }
    ));
    assert!(matches!(
        injected.winner,
        WinnerSummary::Active {
            kind: ActiveWinnerKind::InjectedDefinition,
            is_active_plugin: false,
            ..
        }
    ));
    assert_eq!(injected.winner_plugin.as_deref(), Some("injector.esm"));
    assert!(matches!(
        ovr_injected.winner,
        WinnerSummary::Active {
            kind: ActiveWinnerKind::OverrideOfInjected {
                injector_plugin_idx: 1,
            },
            is_active_plugin: true,
            ..
        }
    ));
    assert_eq!(ovr_injected.winner_plugin.as_deref(), Some("override.esp"));

    let inj_info = doc
        .inspect_form(&rev, injected.handle, SlotRange::default())
        .unwrap();
    assert_eq!(inj_info.defining_plugin.as_deref(), Some("injector.esm"));
    assert_eq!(
        inj_info.winner_source_plugin.as_deref(),
        Some("injector.esm")
    );
    assert_eq!(inj_info.total_versions, 1);
    assert_eq!(
        inj_info.versions[0].contribution_kind,
        ContributionKind::InjectedDefinition
    );

    let ovr_info = doc
        .inspect_form(&rev, ovr_injected.handle, SlotRange::default())
        .unwrap();
    assert_eq!(ovr_info.defining_plugin.as_deref(), Some("injector.esm"));
    assert_eq!(
        ovr_info.winner_source_plugin.as_deref(),
        Some("override.esp")
    );
    assert_eq!(ovr_info.total_versions, 2);
    assert_eq!(
        ovr_info.versions[0].contribution_kind,
        ContributionKind::InjectedDefinition
    );
    assert!(matches!(
        ovr_info.versions[1].contribution_kind,
        ContributionKind::OverrideOfInjected { .. }
    ));
}

#[test]
fn long_4096_byte_namespace_256_rows_roundtrip_and_budget_bounds() {
    let long_name = format!("{}.esm", "a".repeat(4092));
    assert_eq!(long_name.len(), 4096);
    let mut cfg = DocumentConfig::default();
    cfg.stage_limits.compact_opaque_records = true;
    let mut doc = Document::new(cfg);
    let opened = doc
        .open(
            OpenRequest::new(vec![PluginInput::from_memory(
                long_name.clone(),
                many_kywd_plugin_bytes(256),
                false,
            )]),
            CancelControl::none(),
        )
        .unwrap();
    let rev = opened.revision;

    let page = doc
        .catalog_page(&rev, &CatalogQuery::new().with_page_size(256), None)
        .unwrap();
    assert_eq!(page.rows.len(), 256);
    assert!(page.exhausted);
    assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    let first_ns = &page.rows[0].namespace;
    assert_eq!(first_ns.len(), 4096);
    assert_eq!(first_ns.as_str(), long_name.as_str());
    for row in &page.rows {
        assert!(row.namespace.ptr_eq(first_ns));
        assert!(row
            .winner_plugin
            .as_ref()
            .is_some_and(|p| p.ptr_eq(first_ns)));
    }

    let last = &page.rows[255];
    let selected = doc
        .select_form(&rev, last.namespace.as_str(), last.local_id)
        .unwrap();
    assert_eq!(selected.handle(), last.handle);
    assert_eq!(selected.canonical_row(), last.canonical_row);
    assert!(selected.namespace_shared().ptr_eq(first_ns));
    assert_eq!(
        doc.find_form(last.namespace.as_str(), last.local_id),
        Some(last.handle)
    );

    assert!(matches!(
        doc.catalog_page(&rev, &CatalogQuery::new().with_namespace(long_name), None),
        Err(Error::InvalidQuery(_))
    ));
    assert!(matches!(
        doc.catalog_page_with_budget(&rev, &CatalogQuery::new().with_page_size(256), None, 1024),
        Err(Error::ResultBudgetExceeded {
            budget_bytes: 1024,
            ..
        })
    ));
    assert!(matches!(
        doc.inspect_form_with_budget(&rev, last.handle, SlotRange::default(), 64),
        Err(Error::ResultBudgetExceeded {
            budget_bytes: 64,
            ..
        })
    ));
}

#[test]
fn bounded_257_versions_and_257_conflicting_types_stay_within_1mib_and_truthful() {
    let mut cfg = DocumentConfig::default();
    cfg.stage_limits.compact_opaque_records = true;
    let mut doc = Document::new(cfg);

    let first_tag = fourcc_for_index(0);
    let base_rec = record(&first_tag.0, 0x00000801, 0, &[]);
    let base_bytes = [tes4(0x1, 1, &[]), group(&first_tag.0, &[base_rec])].concat();
    let mut plugins = Vec::with_capacity(257);
    plugins.push(PluginInput::from_memory("Base.esm", base_bytes, false));
    for i in 1..=256usize {
        let tag = fourcc_for_index(i);
        let rec = record(&tag.0, 0x00000801, 0, &[]);
        let bytes = [tes4(0x201, 1, &[b"Base.esm\0"]), group(&tag.0, &[rec])].concat();
        let name = format!("{}_{i:03}.esl", "p".repeat(4088));
        assert_eq!(name.len(), 4096);
        plugins.push(PluginInput::from_memory(name, bytes, false));
    }

    let opened = doc
        .open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    let rev = opened.revision;

    let page = doc
        .catalog_page(&rev, &CatalogQuery::new().with_page_size(10), None)
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    assert!(page.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    let row = &page.rows[0];
    assert_eq!(row.version_count, 257);
    assert!(matches!(
        row.winner,
        WinnerSummary::Ambiguous {
            reason: AmbiguityReason::ConflictingRecordTypes,
            contribution_count: 257,
        }
    ));
    let FormTypeSummary::Conflicting {
        first_type,
        distinct_types,
        total_distinct_types,
        truncated,
    } = &row.form_type
    else {
        panic!("expected conflicting form type");
    };
    assert_eq!(*first_type, first_tag);
    assert_eq!(distinct_types.len(), MAX_CONFLICTING_TYPES_SHOWN);
    assert_eq!(*total_distinct_types, 257);
    assert!(*truncated);

    let last_tag = fourcc_for_index(256);
    let filtered = doc
        .catalog_page(&rev, &CatalogQuery::new().with_record_type(last_tag), None)
        .unwrap();
    assert_eq!(filtered.rows.len(), 1);
    assert_eq!(filtered.rows[0].handle, row.handle);

    let info = doc
        .inspect_form(&rev, row.handle, SlotRange::default())
        .unwrap();
    assert!(info.result_bytes <= MAX_RESULT_ALLOCATION_BYTES);
    assert_eq!(info.total_versions, 257);
    assert_eq!(info.versions.len(), MAX_INSPECTOR_VERSIONS);
    assert!(info.versions_truncated);
    assert!(matches!(
        info.winner,
        WinnerOutcome::Ambiguous {
            reason: AmbiguityReason::ConflictingRecordTypes,
            contribution_count: 257,
            ..
        }
    ));
    assert!(matches!(
        info.form_type,
        FormTypeSummary::Conflicting {
            total_distinct_types: 257,
            truncated: true,
            ..
        }
    ));
    assert_eq!(info.versions[1].plugin_name.len(), 4096);
    let selection = doc.resolve_selection_by_handle(&rev, row.handle).unwrap();
    let compared = doc
        .compare_form_versions(
            &rev,
            &selection,
            [
                crate::VersionSelector::Index(0),
                crate::VersionSelector::Index(256),
            ],
            Default::default(),
            None,
        )
        .unwrap();
    assert_eq!(compared.total_versions, 257);
    assert_eq!(compared.sides[0].metadata.record_type, first_tag);
    assert_eq!(compared.sides[1].metadata.record_type, last_tag);
    assert!(compared.differences.record_type);
    assert!(!compared.sides[1].fields_retained);
    assert!(compared.rows.is_empty() && compared.next_cursor.is_none());
    assert!(matches!(
        doc.inspect_form_with_budget(&rev, row.handle, SlotRange::default(), 4096),
        Err(Error::ResultBudgetExceeded {
            budget_bytes: 4096,
            ..
        })
    ));
}
