use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::open_doc;
use crate::*;
use ck_format::{FILE_FLAG_ESM, FILE_FLAG_LOCALIZED};
use std::mem::size_of;

#[test]
fn gmst_string_physical_localization_and_budget() {
    let plugin = |flags, master: bool, data: Option<u32>| {
        let mut body = sub(b"EDID", b"sX\0");
        if let Some(id) = data {
            body.extend(sub(b"DATA", &id.to_le_bytes()));
        }
        let header = if master {
            tes4(flags, 1, &[])
        } else {
            tes4(flags, 1, &[b"Base.esm\0"])
        };
        [header, group(b"GMST", &[record(b"GMST", 0x801, 0, &body)])].concat()
    };
    let loc = FILE_FLAG_LOCALIZED;
    let doc = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            plugin(FILE_FLAG_ESM | loc, true, Some(0)),
            false,
        ),
        PluginInput::from_memory("Missing.esp", plugin(loc, false, None), false),
        PluginInput::from_memory("Plain.esp", plugin(0, false, Some(0)), false),
        PluginInput::from_memory("Equal.esp", plugin(loc, false, Some(0)), false),
        PluginInput::from_memory("Last.esp", plugin(loc, false, Some(u32::MAX)), false),
    ]);
    let rev = doc.revision();
    let sel = doc
        .resolve_selection_by_key(&rev, "Base.esm", 0x801)
        .unwrap();
    let winner = doc.inspect_typed_selection(&rev, &sel).unwrap();
    assert_eq!(winner.winner_plugin_localized, Some(true));
    let TypedInspectionPayload::GmstV131 { fields, .. } = winner.payload else {
        panic!()
    };
    let Some(GmstData::LocalizedStringId(id)) = fields.data else {
        panic!()
    };
    assert_eq!(id.raw_u32(), u32::MAX);
    let v = VersionSelector::Index;
    let base = doc.inspect_typed_version(&rev, &sel, v(0)).unwrap().version;
    assert!(base.provenance.plugin_localized && !base.provenance.is_winner);
    let TypedVersionPayload::GmstV131 { fields, .. } = base.payload else {
        panic!()
    };
    let Some(GmstData::LocalizedStringId(id)) = fields.data else {
        panic!()
    };
    assert_eq!(id.raw_bytes(), [0; 4]);
    use TypedFieldDifference::*;
    for (left, right, diff, extra) in [
        (0, 0, Same, 0),
        (0, 1, RemovedOnRight, 0),
        (1, 0, AddedOnRight, 0),
        (0, 2, DifferentValue, 4),
        (0, 3, Same, 0),
        (0, 4, DifferentValue, 0),
    ] {
        let selectors = [v(left), v(right)];
        let exact = size_of::<TypedVersionComparison>() + 6 + extra;
        assert!(matches!(
            doc.compare_typed_versions_with_budget(&rev, &sel, selectors, exact - 1),
            Err(Error::ResultBudgetExceeded { requested_bytes, .. }) if requested_bytes == exact
        ));
        let cmp = doc
            .compare_typed_versions_with_budget(&rev, &sel, selectors, exact)
            .unwrap();
        assert_eq!(cmp.result_bytes, exact);
        assert!(!cmp.full_record_equality_claimed);
        let TypedVersionCompareOutcome::GmstV131 { fields, .. } = cmp.outcome else {
            panic!()
        };
        assert_eq!(fields.data, diff);
        assert_eq!(fields.edid, Same);
    }
    assert!(!doc.is_dirty());
    assert!(doc.check_revision(&rev).is_ok());
}

#[test]
fn gmst_string_unknown_framing_stays_raw() {
    for (name, width) in [
        (b"sX\0".as_slice(), 0),
        (b"sX\0", 3),
        (b"sX\0", 5),
        (b"s\0", 4),
        (b"SX\0", 4),
        (b"sX", 4),
        (b"s\0X\0", 4),
        (b"s\xff\0", 4),
    ] {
        let raw = vec![255; width];
        let body = [sub(b"EDID", name), sub(b"DATA", &raw)].concat();
        let bytes = [
            tes4(FILE_FLAG_LOCALIZED, 1, &[]),
            group(b"GMST", &[record(b"GMST", 0x801, 0, &body)]),
        ]
        .concat();
        let doc = open_doc(vec![PluginInput::from_memory("Test.esp", bytes, false)]);
        let winner = doc
            .inspect_typed_by_key(&doc.revision(), "Test.esp", 0x801)
            .unwrap();
        let TypedInspectionPayload::GmstV131 { fields, .. } = winner.payload else {
            panic!()
        };
        assert!(matches!(
            fields.data,
            Some(GmstData::Unsupported { raw: bytes, .. }) if bytes == raw
        ));
    }
}

#[test]
#[ignore = "requires CK_CLI_DATA with Fallout4.esm and six DLC masters"]
fn installed_gmst_string_catalog() {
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
        record_type: Some(FourCc(*b"GMST")),
        ..Default::default()
    };
    let mut cursor = None;
    let mut counts = [0; 3];
    loop {
        let page = doc.catalog_page(&rev, &query, cursor.as_ref()).unwrap();
        for row in page.rows {
            let winner = doc.inspect_typed_form(&rev, row.handle).unwrap();
            let TypedInspectionPayload::GmstV131 {
                fields,
                opaque_fields,
                ..
            } = winner.payload
            else {
                continue;
            };
            let Some(GmstData::LocalizedStringId(id)) = fields.data.as_ref() else {
                continue;
            };
            assert_eq!(winner.winner_plugin_localized, Some(true));
            assert!(opaque_fields.is_empty());
            let edid = fields.edid.as_ref().unwrap();
            assert!(edid.text_bytes().starts_with(b"s") && edid.nul_terminated());
            assert_eq!(edid.framing.subrecord_index, 0);
            assert_eq!(id.framing.subrecord_index, 1);
            assert_eq!(id.framing.data_len, 4);
            assert!(!id.framing.extended_size && !edid.framing.extended_size);
            let sel = doc
                .resolve_selection_by_key(&rev, &row.namespace, row.local_id)
                .unwrap();
            let v = VersionSelector::Index(0);
            let side = doc.inspect_typed_version(&rev, &sel, v).unwrap().version;
            assert!(side.provenance.plugin_localized && side.provenance.is_winner);
            match side.provenance.plugin_name.as_str() {
                "fallout4.esm" => counts[0] += 1,
                "dlcrobot.esm" => counts[1] += 1,
                _ => panic!(),
            }
            counts[2] += usize::from(id.raw_u32() == 0);
            let TypedVersionPayload::GmstV131 { fields: loaded, .. } = side.payload else {
                panic!()
            };
            assert_eq!(fields, loaded);
            let cmp = doc.compare_typed_versions(&rev, &sel, [v, v]).unwrap();
            assert!(matches!(
                cmp.outcome,
                TypedVersionCompareOutcome::GmstV131 {
                    any_known_field_different: false,
                    ..
                }
            ));
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(counts, [1207, 9, 51]);
    assert!(doc.check_revision(&rev).is_ok() && !doc.is_dirty());
}
