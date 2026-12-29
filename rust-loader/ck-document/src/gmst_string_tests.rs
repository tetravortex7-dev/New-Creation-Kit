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
    check_lookup(&doc, &sel);
    let same = open_doc(vec![
        PluginInput::from_memory(
            "Base.esm",
            plugin(FILE_FLAG_ESM | loc, true, Some(0)),
            false,
        ),
        PluginInput::from_memory("Base.esp", plugin(loc, false, Some(0)), false),
    ]);
    let r = same.revision();
    let selection = same
        .resolve_selection_by_key(&r, "Base.esm", 0x801)
        .unwrap();
    use ck_resources::*;
    let en = LanguageTag::parse("en").unwrap();
    let cat = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        en.clone(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    assert!(matches!(
        same.lookup_gmst_string(&r, &selection, VersionSelector::Index(0), en, &cat, 0),
        Err(Error::GmstLookup(GmstLookupError::AmbiguousPluginStem))
    ));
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

fn check_lookup(doc: &Document, sel: &FormSelection) {
    use ck_io::{MemorySource, SourceGeneration};
    use ck_resources::*;
    use ck_strings::IdStatus::*;
    use GmstLookupError::*;
    let rev = doc.revision();
    let en = LanguageTag::parse("en").unwrap();
    let policy = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;
    let mut catalog = ResourceCatalog::new(
        policy,
        en.clone(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    let revisions: Vec<_> = doc
        .view()
        .unwrap()
        .registry()
        .plugins()
        .iter()
        .map(|p| (p.key.clone(), p.revision))
        .collect();
    let lookup = |cat: &ResourceCatalog, i, max| {
        doc.lookup_gmst_string(&rev, sel, VersionSelector::Index(i), en.clone(), cat, max)
    };
    let mut unrelated = revisions.clone();
    unrelated[2].1 = Some(ck_masters::SourceRevision(u64::MAX));
    catalog.apply_plugin_revisions(unrelated);
    assert!(matches!(
        lookup(&catalog, 0, 1),
        Err(Error::GmstLookup(Strings(
            ck_strings::Error::InactiveSourceRevision
        )))
    ));
    let mut limits = ResourceLimits::default();
    limits.max_read_bytes += 1;
    let mut oversized = ResourceCatalog::new(
        policy,
        en.clone(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        limits,
    );
    oversized.apply_plugin_revisions(revisions.clone());
    assert!(matches!(
        lookup(&oversized, 0, 1),
        Err(Error::GmstLookup(ResourceLimit))
    ));
    let mut stale = revisions.clone();
    stale[0].1 = Some(ck_masters::SourceRevision(u64::MAX));
    catalog.apply_plugin_revisions(stale);
    assert!(matches!(
        lookup(&catalog, 0, 1),
        Err(Error::GmstLookup(Strings(
            ck_strings::Error::InactiveSourceRevision
        )))
    ));
    catalog.apply_plugin_revisions(revisions.clone());
    let name = b"Strings/Base_en.STRINGS";
    let bytes = [
        b"BTDX".as_slice(),
        &1u32.to_le_bytes(),
        b"GNRL",
        &1u32.to_le_bytes(),
        &68u64.to_le_bytes(),
        &[0; 16],
        &60u64.to_le_bytes(),
        &0u32.to_le_bytes(),
        &8u32.to_le_bytes(),
        &0xbaadf00du32.to_le_bytes(),
        &[0; 8],
        &(name.len() as u16).to_le_bytes(),
        name,
    ]
    .concat();
    let archive = Ba2Archive::open(
        "Last.ba2",
        Box::new(MemorySource::from_vec(bytes, SourceGeneration::new(1))),
        policy,
        Ba2SupportPolicy::GnrlV1AndV8,
        catalog.limits(),
        None,
    )
    .unwrap();
    let id = catalog
        .try_attach_archive(archive, LanguageScope::Any, Some(revisions[4].0.clone()))
        .unwrap();
    assert!(matches!(
        lookup(&catalog, 0, 0),
        Err(Error::GmstLookup(ForeignArchive))
    ));
    assert!(catalog.detach_archive(id));
    assert!(matches!(
        lookup(&catalog, 1, 1),
        Err(Error::GmstLookup(MissingData))
    ));
    assert!(matches!(
        lookup(&catalog, 2, 1),
        Err(Error::GmstLookup(NotLocalizedString))
    ));
    let add = |cat: &mut ResourceCatalog, name, values: &[&[u8]]| {
        let mut raw = (values.len() as u32).to_le_bytes().to_vec();
        let mut payload = Vec::new();
        let mut directory = Vec::new();
        for value in values {
            directory.extend(0u32.to_le_bytes());
            directory.extend((payload.len() as u32).to_le_bytes());
            payload.extend_from_slice(value);
            payload.push(0);
        }
        raw.extend((payload.len() as u32).to_le_bytes());
        raw.extend(directory);
        raw.extend(payload);
        cat.register_loose_source(
            ResourcePath::parse(name, policy).unwrap(),
            LanguageScope::Any,
            Box::new(MemorySource::from_vec(raw, SourceGeneration::new(1))),
        )
    };
    add(&mut catalog, "Strings/Equal_en.STRINGS", &[b""]);
    add(&mut catalog, "Strings/Base_en.DLSTRINGS", &[b"bad"]);
    add(&mut catalog, "Strings/Base_fr.STRINGS", &[b"bad"]);
    assert!(matches!(
        lookup(&catalog, 0, 3),
        Err(Error::GmstLookup(MissingTable))
    ));
    assert!(matches!(
        doc.lookup_gmst_string(
            &rev,
            sel,
            VersionSelector::Index(0),
            LanguageTag::parse("fr").unwrap(),
            &catalog,
            3
        ),
        Err(Error::GmstLookup(Strings(
            ck_strings::Error::LanguageMismatch
        )))
    ));
    let empty = lookup(&catalog, 3, 0).unwrap();
    assert_eq!(empty.bytes, Some(vec![]));
    assert_eq!(empty.request.plugin.canonical_name(), "equal.esp");
    let base = "Strings/Base_en.STRINGS";
    for (values, status) in [
        (vec![], Missing),
        (vec![b"a".as_slice(), b"a"], DuplicateIdentical),
        (vec![b"a", b"b"], Conflicting),
    ] {
        let entry = add(&mut catalog, base, &values);
        let result = lookup(&catalog, 0, 0).unwrap();
        assert_eq!(
            (result.id, result.status, result.rows, result.bytes),
            (0, status, values.len(), None)
        );
        assert!(catalog.remove_loose_source(entry));
    }
    let large = vec![1; MAX_RESULT_ALLOCATION_BYTES / 2 + 1];
    let half = &large[..524288];
    let entry = add(&mut catalog, base, &[half, half]);
    let duplicate = lookup(&catalog, 0, 0).unwrap();
    assert_eq!(
        (duplicate.status, duplicate.rows, duplicate.bytes),
        (DuplicateIdentical, 2, None)
    );
    assert!(catalog.remove_loose_source(entry));
    let entry = add(&mut catalog, base, &[&large, &large]);
    assert!(matches!(
        lookup(&catalog, 0, 0),
        Err(Error::ResultBudgetExceeded {
            budget_bytes: MAX_RESULT_ALLOCATION_BYTES,
            requested_bytes,
        }) if requested_bytes == large.len() * 2
    ));
    assert!(catalog.remove_loose_source(entry));
    let exact = vec![0xff; MAX_GMST_TEXT_BYTES];
    let entry = add(&mut catalog, base, &[&exact]);
    assert_eq!(
        lookup(&catalog, 0, exact.len()).unwrap().bytes.as_ref(),
        Some(&exact)
    );
    assert!(matches!(
        lookup(&catalog, 0, exact.len() - 1),
        Err(Error::ResultBudgetExceeded { requested_bytes, budget_bytes })
            if requested_bytes == exact.len() && budget_bytes + 1 == exact.len()
    ));
    add(&mut catalog, base, &[&vec![1; MAX_GMST_TEXT_BYTES + 1]]);
    assert!(matches!(
        lookup(&catalog, 0, 1),
        Err(Error::GmstLookup(AmbiguousTable))
    ));
    assert!(catalog.remove_loose_source(entry));
    assert!(matches!(
        lookup(&catalog, 0, usize::MAX),
        Err(Error::ResultBudgetExceeded {
            budget_bytes: MAX_GMST_TEXT_BYTES,
            ..
        })
    ));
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
    let mut ids = Vec::new();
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
            ids.push((side.provenance, *id, sel));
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
    use ck_fields::{FieldPath, LocalizedStringView, LocalizedTableKind as Kind};
    use ck_io::{FileSource, SourceGeneration};
    use ck_resources::*;
    use ck_strings::*;
    let first_zero = ids
        .iter()
        .find(|(_, id, _)| id.raw_u32() == 0)
        .unwrap()
        .0
        .record_seq;
    let policy = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;
    let language = LanguageTag::parse("en").unwrap();
    for (plugin, archive) in [
        ("fallout4.esm", "Fallout4 - Interface.ba2"),
        ("dlcrobot.esm", "DLCRobot - Main.ba2"),
    ] {
        let reg = doc.view().unwrap().registry();
        let p = reg
            .plugins()
            .iter()
            .find(|p| p.key.canonical_name() == plugin)
            .unwrap();
        let mut catalog = ResourceCatalog::new(
            policy,
            language.clone(),
            ConfigVersion::new(1),
            TexturePolicy::AllowAll,
            ResourceLimits::default(),
        );
        let source =
            FileSource::open_autonomous(root.join(archive), SourceGeneration::new(1)).unwrap();
        let ba2 = Ba2Archive::open(
            archive,
            Box::new(source),
            policy,
            Ba2SupportPolicy::GnrlV1AndV8,
            catalog.limits(),
            None,
        )
        .unwrap();
        catalog
            .try_attach_archive(ba2, LanguageScope::Any, Some(p.key.clone()))
            .unwrap();
        catalog.apply_plugin_revisions(
            reg.plugins()
                .iter()
                .map(|p| (p.key.clone(), p.revision))
                .collect(),
        );
        for kind in [Kind::Strings, Kind::DlStrings, Kind::IlStrings] {
            let request = TableRequest {
                plugin: p.key.clone(),
                revision: p.revision.unwrap(),
                language: language.clone(),
                kind,
            };
            let LoadOutcome::Found(table) = request
                .load(&catalog, TableOptions::default(), None)
                .unwrap()
            else {
                panic!()
            };
            let bound = table.bind(&catalog).unwrap();

            for (side, id, sel) in ids
                .iter()
                .filter(|(s, _, _)| s.plugin_name.as_str() == plugin)
            {
                let origin = FieldOrigin {
                    plugin: &p.key,
                    revision: p.revision,
                    record_seq: side.record_seq,
                    path: FieldPath::root(FourCc(*b"DATA"), 0),
                };
                let field = LocalizedStringView::StringId {
                    id: id.raw_u32(),
                    table: kind,
                    source_plugin: p.key.clone(),
                    source_revision: p.revision,
                    raw_bytes: id.raw_bytes(),
                };
                let StringField::Localized(reference) =
                    StringField::from_view(origin, &field).unwrap()
                else {
                    panic!()
                };
                let result = bound.lookup(reference).unwrap();
                let expected = if kind == Kind::Strings && id.raw_u32() != 0 {
                    IdStatus::Unique
                } else {
                    IdStatus::Missing
                };
                assert_eq!(result.entries.status(), expected);
                if kind == Kind::Strings
                    && (id.raw_u32() == 0x36cd5
                        || id.raw_u32() == 0x1f8f
                        || (id.raw_u32() == 0 && side.record_seq == first_zero))
                {
                    let actual = doc
                        .lookup_gmst_string(
                            &rev,
                            sel,
                            VersionSelector::Index(0),
                            language.clone(),
                            &catalog,
                            MAX_GMST_TEXT_BYTES,
                        )
                        .unwrap();
                    assert_eq!(actual.request, *table.request());
                    assert_eq!(actual.id, id.raw_u32());
                    assert_eq!(actual.status, expected);
                    assert_eq!(
                        actual.bytes.as_deref(),
                        result.entries.values().next().map(|v| v.bytes)
                    );
                }
            }
        }
    }
    assert!(doc.check_revision(&rev).is_ok() && !doc.is_dirty());
}

#[test]
fn raw_data_public_budget_boundary() {
    let cap = MAX_RESULT_ALLOCATION_BYTES;
    let edid = b"sX\0";
    let mut records = Vec::new();
    let sizes = [
        size_of::<TypedFormInspector>(),
        size_of::<TypedVersionInspector>(),
        size_of::<TypedVersionComparison>(),
    ];
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    assert_eq!(sizes, [728, 752, 1344]);
    for (i, size) in sizes.into_iter().enumerate() {
        let sides = if i == 2 { 2 } else { 1 };
        let n = (cap - size) / sides - edid.len();
        for extra in [0, 1, 48] {
            let len = n + extra;
            let mut body = sub(b"EDID", edid);
            body.extend(sub(b"XXXX", &(len as u32).to_le_bytes()));
            body.extend(sub(b"DATA", &[]));
            body.resize(body.len() + len, 0xff);
            records.push(record(b"GMST", 0x800 + records.len() as u32, 0, &body));
        }
    }
    let count = records.len() as u32;
    let bytes = [tes4(0, count, &[]), group(b"GMST", &records)].concat();
    let doc = open_doc(vec![PluginInput::from_memory("Raw.esp", bytes, true)]);
    let r = doc.revision();
    for i in 0..count {
        let s = doc
            .resolve_selection_by_key(&r, "Raw.esp", 0x800 + i)
            .unwrap();
        let v = VersionSelector::Index(0);
        let result = match i / 3 {
            0 => doc.inspect_typed_selection(&r, &s).map(|x| x.result_bytes),
            1 => doc.inspect_typed_version(&r, &s, v).map(|x| x.result_bytes),
            _ => doc
                .compare_typed_versions(&r, &s, [v, v])
                .map(|x| x.result_bytes),
        };
        let extra = [0, 1, 48][i as usize % 3];
        if extra == 0 {
            assert_eq!(result.unwrap(), cap);
        } else {
            let expected = cap + extra * if i >= 6 { 2 } else { 1 };
            let Err(Error::ResultBudgetExceeded {
                requested_bytes,
                budget_bytes,
            }) = result
            else {
                panic!("{result:?}")
            };
            assert_eq!((requested_bytes, budget_bytes), (expected, cap));
        }
    }
}
