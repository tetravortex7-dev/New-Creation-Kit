use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::open_doc;
use crate::*;
use std::mem::size_of;

#[test]
fn avif_physical_identity_raw_diff_and_shared_budget() {
    let plugin = |patch: bool| {
        let mut body = sub(b"EDID", if patch { b"A" } else { b"A\0" });
        body.extend(sub(b"FULL", &[patch as u8; 4]));
        if patch {
            body.extend(sub(b"NAM1", &[0; 4]));
        }
        body.extend(sub(b"AVFL", &[0xff; 4]));
        if !patch {
            body.extend(sub(b"NAM0", &[0; 4]));
        }
        body.extend(sub(b"FULL", b"x"));
        let header = if patch {
            tes4(0, 1, &[b"Base.esm\0"])
        } else {
            tes4(
                ck_format::FILE_FLAG_ESM | ck_format::FILE_FLAG_LOCALIZED,
                1,
                &[],
            )
        };
        [header, group(b"AVIF", &[record(b"AVIF", 0x800, 0, &body)])].concat()
    };
    let doc = open_doc(vec![
        PluginInput::from_memory("Base.esm", plugin(false), false),
        PluginInput::from_memory("Patch.esp", plugin(true), true),
    ]);
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x800)
        .unwrap();
    let winner = doc.inspect_typed_selection(&rev, &sel).unwrap();
    let TypedInspectionPayload::AvifV131 {
        fields,
        opaque_fields,
        ..
    } = winner.payload
    else {
        panic!()
    };
    assert_eq!(fields.avfl.unwrap().raw_u32(), u32::MAX);
    assert_eq!(fields.nam1.unwrap().framing.subrecord_index, 2);
    assert_eq!(
        opaque_fields
            .iter()
            .map(|v| v.framing.subrecord_index)
            .collect::<Vec<_>>(),
        [1, 4]
    );
    let base = doc
        .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
        .unwrap();
    assert!(base.version.provenance.plugin_localized);
    assert!(!base.version.provenance.is_winner);
    let TypedVersionPayload::AvifV131 { fields, .. } = base.version.payload else {
        panic!()
    };
    assert_eq!(fields.edid.unwrap().raw_bytes(), b"A\0");
    let selectors = [
        VersionSelector::Handle(base.version.provenance.handle),
        VersionSelector::Index(1),
    ];
    let cmp = doc.compare_typed_versions(&rev, &sel, selectors).unwrap();
    assert_eq!(cmp.sides[0].provenance.plugin_name, "base.esm");
    assert_eq!(cmp.sides[1].provenance.plugin_name, "patch.esp");
    assert!(cmp.sides[1].provenance.is_winner);
    assert!(!cmp.full_record_equality_claimed);
    use TypedFieldDifference::*;
    assert!(matches!(
        cmp.outcome,
        TypedVersionCompareOutcome::AvifV131 {
            fields: AvifV131FieldDiffs {
                edid: DifferentValue,
                nam0: RemovedOnRight,
                avfl: Same,
                nam1: AddedOnRight
            },
            any_known_field_different: true,
            left_opaque_fields: 2,
            right_opaque_fields: 2,
            opaque_fields_compared: false
        }
    ));
    let exact = size_of::<TypedVersionComparison>() + 4 * size_of::<TypedOpaqueField>() + 3;
    assert_eq!(cmp.result_bytes, exact);
    assert!(doc
        .compare_typed_versions_with_budget(&rev, &sel, selectors, exact)
        .is_ok());
    assert!(matches!(
        doc.compare_typed_versions_with_budget(&rev, &sel, selectors, exact - 1),
        Err(Error::ResultBudgetExceeded { requested_bytes, .. }) if requested_bytes == exact
    ));
    assert!(!doc.is_dirty());
    assert!(doc.check_revision(&rev).is_ok());
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm and six DLC masters"]
fn installed_avif_catalog_read_only() {
    let root = std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let plugins = [
        "Fallout4.esm",
        "DLCRobot.esm",
        "DLCworkshop01.esm",
        "DLCCoast.esm",
        "DLCworkshop02.esm",
        "DLCworkshop03.esm",
        "DLCNukaWorld.esm",
    ]
    .into_iter()
    .map(|name| PluginInput::from_file(root.join(name), false).unwrap())
    .collect();
    let mut doc = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    doc.open(OpenRequest::new(plugins), CancelControl::none())
        .unwrap();
    let rev = doc.revision();
    let query = CatalogQuery {
        record_type: Some(FourCc(*b"AVIF")),
        ..Default::default()
    };
    let mut cursor = None;
    let mut count = 0;
    let mut nam1_count = 0;
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
            let TypedInspectionPayload::AvifV131 {
                fields,
                opaque_fields,
                ..
            } = winner.payload
            else {
                panic!("{row:?}")
            };
            assert_eq!(row.version_count, 1);
            let edid = fields.edid.as_ref().unwrap();
            assert!(edid.nul_terminated() && !edid.has_interior_nul());
            assert_eq!(edid.framing.subrecord_index, 0);
            let avfl = fields.avfl.unwrap().framing.subrecord_index;
            assert_eq!(fields.nam0.unwrap().framing.subrecord_index + 1, avfl);
            if let Some(nam1) = fields.nam1 {
                assert_eq!(nam1.framing.subrecord_index, avfl + 1);
                nam1_count += 1;
            }
            assert!(opaque_fields
                .iter()
                .all(|f| matches!(&f.framing.tag.0, b"FULL" | b"DESC" | b"ANAM")
                    && f.framing.data_len == 4));
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            let physical = doc
                .inspect_typed_version(&rev, &sel, VersionSelector::Index(0))
                .unwrap();
            assert!(physical.version.provenance.is_winner);
            let TypedVersionPayload::AvifV131 { fields: loaded, .. } = physical.version.payload
            else {
                panic!()
            };
            assert_eq!(fields, loaded);
            count += 1;
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!((count, nam1_count), (433, 389));
    assert!(doc.check_revision(&rev).is_ok());
    assert!(!doc.is_dirty());
}

fn editable_avif(body: &[u8], flags: u32, version: u16) -> Document {
    let bytes = [
        tes4(0, 1, &[]),
        group(
            b"AVIF",
            &[crate::typed_inspector_tests::record_ver(
                b"AVIF", 0x801, flags, version, body,
            )],
        ),
    ]
    .concat();
    open_doc(vec![PluginInput::from_memory("Actor.esp", bytes, true)])
}

#[test]
fn avif_refuses_unproven_layouts_and_missing_targets() {
    let valid = [
        sub(b"EDID", b"A\0"),
        sub(b"DESC", b"\0"),
        sub(b"NAM0", &[0; 4]),
        sub(b"AVFL", &[1; 4]),
    ];
    let mut bad = Vec::new();
    for i in 0..4 {
        let mut parts = valid.to_vec();
        parts.remove(i);
        bad.push(parts.concat());
        let mut parts = valid.to_vec();
        parts.insert(i, valid[i].clone());
        bad.push(parts.concat());
    }
    for name in [b"".as_slice(), b"\0", b"A", b"A\0B\0", b"A\0\0"] {
        let mut parts = valid.clone();
        parts[0] = sub(b"EDID", name);
        bad.push(parts.concat());
    }
    for (index, tag) in [(1, b"FULL"), (2, b"ANAM")] {
        for extra in [sub(tag, b""), sub(tag, b"A\0").repeat(2)] {
            let mut parts = valid.to_vec();
            parts.insert(index, extra);
            bad.push(parts.concat());
        }
    }
    let mut empty_desc = valid.clone();
    empty_desc[1] = sub(b"DESC", b"");
    bad.push(empty_desc.concat());
    for width in [3, 5] {
        for (i, tag) in [(2, b"NAM0"), (3, b"AVFL"), (4, b"NAM1")] {
            let mut parts = valid.to_vec();
            parts.push(sub(b"NAM1", &[0; 4]));
            parts[i] = sub(tag, &vec![1; width]);
            bad.push(parts.concat());
        }
    }
    let mut reversed = valid.clone();
    reversed.swap(2, 3);
    bad.push(reversed.concat());
    for extra in [
        sub(b"ZZZZ", b"x"),
        sub(b"NAM1", &[0; 4]).repeat(2),
        [sub(b"XXXX", &4u32.to_le_bytes()), sub(b"NAM1", &[0; 4])].concat(),
    ] {
        bad.push([valid.concat(), extra].concat());
    }
    for (body, flags, version) in bad.into_iter().map(|b| (b, 0, 131)).chain([
        (valid.concat(), 0, 130),
        (valid.concat(), 0x400, 131),
        (
            crate::typed_inspector_regression_tests::zlib_stored_payload(&valid.concat()),
            ck_format::RECORD_FLAG_COMPRESSED,
            131,
        ),
    ]) {
        let mut doc = editable_avif(&body, flags, version);
        let form = doc.find_form("Actor.esp", 0x801).unwrap();
        let rev = doc.revision();
        assert!(matches!(
            doc.set_avif_scalar(&rev, form, AvifField::Nam0, 0),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
        doc.check_revision(&rev).unwrap();
        assert!(!doc.is_dirty());
    }
    let mut doc = editable_avif(&valid.concat(), 0, 131);
    let form = doc.find_form("Actor.esp", 0x801).unwrap();
    let rev = doc.revision();
    assert!(matches!(
        doc.set_avif_scalar(&rev, form, AvifField::Nam1, 1),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    doc.group_history_budget = SCALAR_HISTORY_BYTES - 1;
    assert!(matches!(
        doc.set_avif_scalar(&rev, form, AvifField::Nam0, 1),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    doc.group_history_budget += 1;
    doc.batch_replay_budget = SCALAR_REPLAY_BYTES - 1;
    assert!(matches!(
        doc.set_avif_scalar(&rev, form, AvifField::Nam0, 1),
        Err(Error::BatchReplayBudgetExceeded { .. })
    ));
    doc.batch_replay_budget += 1;
    doc.set_avif_scalar(&rev, form, AvifField::Nam0, 1).unwrap();
    let rev = doc.revision();
    doc.set_avif_scalar(&rev, form, AvifField::Nam0, 1).unwrap();
    doc.check_revision(&rev).unwrap();
    assert_eq!(
        doc.projected_avif_scalar(&rev, form, AvifField::Nam0)
            .unwrap(),
        1
    );
    let charge = ck_edit::mixed_revert_bytes_with_avif(0, 0, 0, 0, 1).unwrap();
    doc.group_history_budget += charge - 1;
    assert!(matches!(
        doc.execute(Command::RevertAllChanges {
            revision: rev.clone()
        }),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    doc.group_history_budget += 1;
    doc.execute(Command::RevertAllChanges { revision: rev })
        .unwrap();
    assert!(!doc.is_dirty());
}

#[test]
fn avif_ownership_usage_and_restore() {
    let body = [
        sub(b"EDID", b"A\0"),
        sub(b"DESC", b"\0"),
        sub(b"NAM0", &[0; 4]),
        sub(b"AVFL", &[0; 4]),
    ]
    .concat();
    let records = group(b"AVIF", &[record(b"AVIF", 0x801, 0, &body)]);
    for flags in [0x200, ck_format::FILE_FLAG_LOCALIZED] {
        let bytes = [tes4(flags, 1, &[]), records.clone()].concat();
        let mut doc = open_doc(vec![PluginInput::from_memory("Actor.esp", bytes, true)]);
        let form = doc.find_form("Actor.esp", 0x801).unwrap();
        assert!(matches!(
            doc.set_avif_scalar(&doc.revision(), form, AvifField::Avfl, 1),
            Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
        ));
    }
    let mut doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            [tes4(ck_format::FILE_FLAG_ESM, 1, &[]), records.clone()].concat(),
            false,
        ),
        PluginInput::from_memory(
            "Actor.esp",
            [tes4(0, 1, &[b"Base.esm\0"]), records].concat(),
            true,
        ),
    ]);
    let form = doc.find_form("Base.esm", 0x801).unwrap();
    assert!(matches!(
        doc.set_avif_scalar(&doc.revision(), form, AvifField::Avfl, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    let mut doc = editable_avif(&body, 0, 131);
    let form = doc.find_form("Actor.esp", 0x801).unwrap();
    doc.set_has_usage_for_test(true);
    assert!(matches!(
        doc.projected_avif_scalar(&doc.revision(), form, AvifField::Avfl),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
    doc.set_has_usage_for_test(false);
    for value in [0x80000000, 0] {
        doc.set_avif_scalar(&doc.revision(), form, AvifField::Avfl, value)
            .unwrap();
        assert_eq!(doc.is_dirty(), value != 0);
    }
    assert_eq!(doc.undo_depth(), 2);
    assert!(doc.avif_changes().is_empty());
}
