use ck_fields::{FieldPath, LocalizedStringOwned, LocalizedStringView, LocalizedTableKind as Kind};
use ck_format::FourCc;
use ck_io::{CancelToken, MemorySource, SourceGeneration};
use ck_masters::{parse_plugin_key, NamePolicyVersion, PluginKey, SourceRevision};
use ck_resources::{
    ConfigVersion, LanguageScope, LanguageTag, PathPolicyVersion, ResourceCatalog, ResourceLimits,
    ResourceOrigin, ResourcePath, TexturePolicy,
};
use ck_strings::*;

const POLICY: PathPolicyVersion = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;

fn lang(tag: &str) -> LanguageTag {
    LanguageTag::parse(tag).unwrap()
}
fn key(s: &str) -> PluginKey {
    parse_plugin_key(s.as_bytes(), NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap()
}
fn catalog() -> ResourceCatalog {
    ResourceCatalog::new(
        POLICY,
        lang("en"),
        ConfigVersion::new(2),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    )
}
fn request(kind: Kind) -> TableRequest {
    TableRequest {
        plugin: key("DLC.Example.esp"),
        revision: SourceRevision(7),
        kind,
        language: lang("en"),
    }
}
fn origin(plugin: &PluginKey) -> FieldOrigin<'_> {
    FieldOrigin {
        plugin,
        revision: Some(SourceRevision(7)),
        record_seq: 99,
        path: FieldPath::root(FourCc(*b"DESC"), 2),
    }
}
fn reference(req: &TableRequest, id: u32) -> StringReference<'_> {
    let mut orig = origin(&req.plugin);
    orig.revision = Some(req.revision);
    let view = LocalizedStringView::StringId {
        id,
        table: req.kind,
        source_plugin: req.plugin.clone(),
        source_revision: orig.revision,
        raw_bytes: id.to_le_bytes(),
    };
    let StringField::Localized(reference) = StringField::from_view(orig, &view).unwrap() else {
        panic!()
    };
    reference
}
fn pack(rows: &[(u32, u32)], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for n in [rows.len() as u32, data.len() as u32] {
        out.extend(n.to_le_bytes());
    }
    for (id, offset) in rows {
        out.extend(id.to_le_bytes());
        out.extend(offset.to_le_bytes());
    }
    out.extend(data);
    out
}
fn register(cat: &mut ResourceCatalog, path: &str, bytes: Vec<u8>) {
    cat.register_loose_source(
        ResourcePath::parse(path, POLICY).unwrap(),
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(bytes, SourceGeneration::new(3))),
    );
}
fn load(cat: &ResourceCatalog, req: &TableRequest) -> LoadedTable {
    match req
        .clone()
        .load(cat, TableOptions::autonomous(), None)
        .unwrap()
    {
        LoadOutcome::Found(t) => t,
        _ => panic!(),
    }
}
fn raw_error(kind: Kind, bytes: Vec<u8>) -> TableError {
    let mut cat = catalog();
    let req = request(kind);
    let extension = match kind {
        Kind::Strings => "strings",
        Kind::DlStrings => "dlstrings",
        Kind::IlStrings => "ilstrings",
    };
    register(
        &mut cat,
        &format!("strings/dlc.example_en.{extension}"),
        bytes,
    );
    let Error::Table(error) = req
        .load(&cat, TableOptions::autonomous(), None)
        .unwrap_err()
    else {
        panic!()
    };
    error
}

#[test]
fn table_and_field_provenance_shared_offsets_duplicates_and_zero_id() {
    let mut cat = catalog();
    let req = request(Kind::Strings);
    register(
        &mut cat,
        "strings/dlc.example_en.strings",
        pack(
            &[(9, 2), (0, 0), (9, 2), (9, 4), (11, 2), (11, 0), (13, 1)],
            b"\0\0A\0A\0",
        ),
    );
    let reference9 = reference(&req, 9);
    assert_eq!(reference9.raw_bytes(), 9u32.to_le_bytes());
    let table = load(&cat, &reference9.table_request(lang("en")).unwrap());
    assert_eq!(table.entry_count(), 7);
    let bound = table.bind(&cat).unwrap();
    let found = bound.lookup(reference9).unwrap();
    assert_eq!(found.reference.origin(), origin(&req.plugin));
    assert_eq!(found.table_request, &req);
    assert_eq!(found.resource.stamp.language, lang("en"));
    assert!(matches!(
        found.resource.origin,
        ResourceOrigin::LooseSource { .. }
    ));
    assert_eq!(found.entries.status(), IdStatus::DuplicateIdentical);
    assert_eq!(
        found
            .entries
            .values()
            .map(|v| (v.directory_row, v.data_offset, v.bytes))
            .collect::<Vec<_>>(),
        [(0, 2, &b"A"[..]), (2, 2, &b"A"[..]), (3, 4, &b"A"[..])]
    );
    let conflict = bound.lookup(reference(&req, 11)).unwrap();
    assert_eq!(conflict.entries.status(), IdStatus::Conflicting);
    assert_eq!(
        conflict
            .entries
            .values()
            .map(|v| v.bytes)
            .collect::<Vec<_>>(),
        [&b"A"[..], &b""[..]]
    );
    let zero = bound.lookup(reference(&req, 0)).unwrap();
    assert_eq!(zero.entries.status(), IdStatus::Unique);
    assert_eq!(zero.entries.values().next().unwrap().bytes, b"");
    let absent = bound.lookup(reference(&req, 88)).unwrap();
    assert_eq!(absent.entries.status(), IdStatus::Missing);
    assert_eq!(absent.entries.values().len(), 0);
}
#[test]
fn both_length_prefixed_families_keep_raw_encoding_and_empty_value() {
    for (kind, ext) in [
        (Kind::DlStrings, "dlstrings"),
        (Kind::IlStrings, "ilstrings"),
    ] {
        let req = request(kind);
        let mut cat = catalog();
        register(
            &mut cat,
            &format!("strings/dlc.example_en.{ext}"),
            pack(&[(0, 6), (1, 0)], &[2, 0, 0, 0, 0xff, 0, 1, 0, 0, 0, 0]),
        );
        let table = load(&cat, &req);
        let bound = table.bind(&cat).unwrap();
        let bad_utf = bound
            .lookup(reference(&req, 1))
            .unwrap()
            .entries
            .values()
            .next()
            .unwrap();
        assert_eq!(bad_utf.bytes, &[0xff]);
        assert!(bad_utf.as_utf8().is_err());
        assert_eq!(
            bound
                .lookup(reference(&req, 0))
                .unwrap()
                .entries
                .values()
                .next()
                .unwrap()
                .as_utf8(),
            Ok("")
        );
    }
}
#[test]
fn inline_is_not_an_id_even_for_four_bytes() {
    let plugin = key("Test.esp");
    let raw = [9, 0, 0, 0];
    let orig = origin(&plugin);
    let owned = LocalizedStringOwned::Inline {
        raw_bytes: raw.to_vec(),
    };
    for field in [
        StringField::from_view(orig, &LocalizedStringView::Inline { raw_bytes: &raw }).unwrap(),
        StringField::from_owned(orig, &owned).unwrap(),
    ] {
        assert_eq!(
            field,
            StringField::Inline {
                origin: orig,
                raw_bytes: &raw
            }
        );
    }
}
#[test]
fn field_adapters_reject_mismatched_identity_bytes_or_unknown_revision() {
    let plugin = key("Test.esp");
    let orig = origin(&plugin);
    let val = |plug: PluginKey, revision, id| LocalizedStringOwned::StringId {
        id,
        table: Kind::Strings,
        source_plugin: plug,
        source_revision: revision,
        raw_bytes: [2, 0, 0, 0],
    };
    assert!(matches!(
        StringField::from_owned(orig, &val(key("Other.esm"), orig.revision, 2)),
        Err(Error::FieldSourceMismatch)
    ));
    assert!(matches!(
        StringField::from_owned(orig, &val(plugin.clone(), None, 2)),
        Err(Error::FieldSourceMismatch)
    ));
    assert!(matches!(
        StringField::from_owned(orig, &val(plugin.clone(), orig.revision, 3)),
        Err(Error::FieldIdMismatch)
    ));
    let unknown = val(plugin.clone(), None, 2);
    let StringField::Localized(v) = StringField::from_owned(
        FieldOrigin {
            revision: None,
            ..orig
        },
        &unknown,
    )
    .unwrap() else {
        panic!()
    };
    assert!(matches!(
        v.table_request(lang("en")),
        Err(Error::UnknownPluginRevision)
    ));
}
#[test]
fn no_implicit_language_resource_winner_or_wrong_revision() {
    let req = request(Kind::Strings);
    let mut cat = catalog();
    register(&mut cat, "strings/dlc.example_fr.strings", pack(&[], b""));
    assert!(
        matches!(req.clone().load(&cat,TableOptions::autonomous(),None).unwrap(),LoadOutcome::Missing{request,..} if request==req)
    );
    let fr = TableRequest {
        language: lang("fr"),
        ..req.clone()
    };
    assert!(matches!(
        fr.load(&cat, TableOptions::autonomous(), None),
        Err(Error::LanguageMismatch)
    ));
    register(&mut cat, "strings/dlc.example_en.strings", pack(&[], b""));
    let table = load(&cat, &req);
    let bound = table.bind(&cat).unwrap();
    for other in [
        TableRequest {
            revision: SourceRevision(8),
            ..req.clone()
        },
        TableRequest {
            plugin: key("Other.esp"),
            ..req.clone()
        },
        request(Kind::DlStrings),
    ] {
        assert!(matches!(
            bound.lookup(reference(&other, 0)),
            Err(Error::ReferenceMismatch)
        ));
    }
    register(&mut cat, "strings/dlc.example_en.strings", pack(&[], b""));
    assert!(matches!(table.bind(&cat), Err(Error::Resource(_))));
    assert!(
        matches!(req.load(&cat,TableOptions::autonomous(),None).unwrap(),LoadOutcome::Ambiguous{resource,..} if resource.candidates.len()==2)
    );
}
#[test]
fn retained_table_stale_across_catalog_epoch_language_switch_back_and_instances() {
    let req = request(Kind::Strings);
    let mut cat = catalog();
    register(&mut cat, "strings/dlc.example_en.strings", pack(&[], b""));
    let table = load(&cat, &req);
    assert!(table.bind(&catalog()).is_err());
    cat.set_language(lang("fr"));
    assert!(matches!(table.bind(&cat), Err(Error::LanguageMismatch)));
    cat.set_language(lang("en"));
    assert!(table.bind(&cat).is_err());
    let fresh = load(&cat, &req);
    cat.bump_file_epoch();
    assert!(fresh.bind(&cat).is_err());
}
#[test]
fn file_header_directory_and_offsets_are_bounded() {
    assert_eq!(
        raw_error(Kind::Strings, vec![0; 7]),
        TableError::ShortHeader
    );
    let mut huge = vec![255; 4];
    huge.extend([0; 4]);
    assert!(matches!(
        raw_error(Kind::Strings, huge),
        TableError::SizeMismatch { .. }
    ));
    let mut trailing = pack(&[(1, 0)], b"abc\0");
    trailing.push(255);
    assert!(matches!(
        raw_error(Kind::Strings, trailing),
        TableError::SizeMismatch { .. }
    ));
    for offset in [1, 3, 4, u32::MAX] {
        assert!(
            matches!(raw_error(Kind::Strings,pack(&[(9,offset)],b"abc\0")),TableError::InvalidOffset{row:0,offset:n} if n==offset)
        );
    }
    assert!(matches!(
        raw_error(Kind::Strings, pack(&[(3, 0)], b"abc")),
        TableError::MissingTerminator { offset: 0 }
    ));
}
#[test]
fn length_prefix_bounds_and_nul_rules() {
    for kind in [Kind::DlStrings, Kind::IlStrings] {
        let err = |s: &[u8]| raw_error(kind, pack(&[(1, 0)], s));
        assert_eq!(err(&[0]), TableError::TruncatedLength { offset: 0 });
        assert_eq!(err(&[0; 4]), TableError::ZeroLength { offset: 0 });
        assert_eq!(
            err(&[255; 4]),
            TableError::TruncatedValue {
                offset: 0,
                length: u32::MAX
            }
        );
        assert_eq!(
            err(&[1, 0, 0, 0, 120]),
            TableError::MissingTerminator { offset: 0 }
        );
        assert_eq!(
            err(&[3, 0, 0, 0, 0, 120, 0]),
            TableError::InteriorNul { offset: 0 }
        );
    }
}
#[test]
fn cancelled_and_over_budget_tables_are_not_published() {
    let req = request(Kind::Strings);
    let mut cat = catalog();
    let token = CancelToken::new();
    token.cancel();
    assert!(matches!(
        req.clone()
            .load(&cat, TableOptions::autonomous(), Some(&token)),
        Err(Error::Table(TableError::Cancelled))
    ));
    register(
        &mut cat,
        "strings/dlc.example_en.strings",
        pack(&[(1, 0)], b"\0"),
    );
    assert!(matches!(
        req.load(
            &cat,
            TableOptions {
                max_entries: 0,
                ..TableOptions::autonomous()
            },
            None
        ),
        Err(Error::Table(TableError::EntryLimit {
            entries: 1,
            limit: 0
        }))
    ));
}

fn revision_plan(revision: SourceRevision, selected: &[&str]) -> ck_masters::LoadOrderPlan {
    use ck_masters::{
        resolve_standalone, CatalogCandidate, MasterPolicy, PluginCatalog, PluginMetadata,
        PluginSelection, SelectionEntry,
    };
    let metadata = |flags| {
        PluginMetadata::synthetic(
            flags,
            ck_format::HedrFields {
                version_bits: 1f32.to_bits(),
                num_records: 0,
                next_form_id: 0x800,
            },
            &[],
        )
    };
    let catalog = PluginCatalog::build(
        vec![
            CatalogCandidate::new(b"Fallout4.esm".to_vec(), metadata(ck_format::FILE_FLAG_ESM))
                .with_revision(SourceRevision(1)),
            CatalogCandidate::new(b"DLC.Example.esp".to_vec(), metadata(0)).with_revision(revision),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    resolve_standalone(
        &catalog,
        &PluginSelection::new(
            selected
                .iter()
                .map(|s| SelectionEntry::selected(s.as_bytes().to_vec()))
                .collect(),
        ),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap()
}

#[test]
fn required_plan_rejects_empty_plan_even_when_resource_remains() {
    let req = request(Kind::Strings);
    let mut cat = catalog();
    register(
        &mut cat,
        "strings/dlc.example_en.strings",
        pack(&[(7, 0)], b"text\0"),
    );
    assert!(matches!(
        req.clone().load(&cat, TableOptions::default(), None),
        Err(Error::InactiveSourceRevision)
    ));
    cat.apply_load_order_plan(&revision_plan(req.revision, &["DLC.Example.esp"]));
    let LoadOutcome::Found(table) = req
        .clone()
        .load(&cat, TableOptions::default(), None)
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        table.source_revision_policy(),
        SourceRevisionPolicy::RequireActivePlan
    );
    assert_eq!(
        table
            .bind(&cat)
            .unwrap()
            .lookup(reference(&req, 7))
            .unwrap()
            .entries
            .values()
            .next()
            .unwrap()
            .bytes,
        b"text"
    );
    let empty = revision_plan(req.revision, &[]);
    assert!(empty.is_empty());
    cat.apply_load_order_plan(&empty);
    assert!(matches!(
        req.load(&cat, TableOptions::default(), None),
        Err(Error::InactiveSourceRevision)
    ));
    assert!(matches!(
        table.bind(&cat),
        Err(Error::InactiveSourceRevision)
    ));
}

#[test]
fn required_plan_rejects_revision_change_and_removal_from_nonempty_plan() {
    let req = request(Kind::Strings);
    let mut cat = catalog();
    register(
        &mut cat,
        "strings/dlc.example_en.strings",
        pack(&[(1, 0)], b"present\0"),
    );
    cat.apply_load_order_plan(&revision_plan(
        req.revision,
        &["Fallout4.esm", "DLC.Example.esp"],
    ));
    let LoadOutcome::Found(table) = req
        .clone()
        .load(&cat, TableOptions::default(), None)
        .unwrap()
    else {
        panic!()
    };
    cat.apply_load_order_plan(&revision_plan(
        SourceRevision(8),
        &["Fallout4.esm", "DLC.Example.esp"],
    ));
    assert!(matches!(
        table.bind(&cat),
        Err(Error::InactiveSourceRevision)
    ));
    assert!(matches!(
        req.clone().load(&cat, TableOptions::default(), None),
        Err(Error::InactiveSourceRevision)
    ));
    let new_req = TableRequest {
        revision: SourceRevision(8),
        ..req
    };
    let LoadOutcome::Found(new_table) = new_req
        .clone()
        .load(&cat, TableOptions::default(), None)
        .unwrap()
    else {
        panic!()
    };
    assert!(new_table.bind(&cat).is_ok());
    cat.apply_load_order_plan(&revision_plan(new_req.revision, &["Fallout4.esm"]));
    assert!(matches!(
        new_table.bind(&cat),
        Err(Error::InactiveSourceRevision)
    ));
    assert!(matches!(
        new_req.load(&cat, TableOptions::default(), None),
        Err(Error::InactiveSourceRevision)
    ));
}

#[test]
fn explicit_autonomous_mode_works_without_plan_and_does_not_rebind_to_planned_catalog() {
    let req = request(Kind::Strings);
    let mut cat = catalog();
    register(
        &mut cat,
        "strings/dlc.example_en.strings",
        pack(&[(2, 0)], b"present\0"),
    );
    let table = load(&cat, &req);
    assert_eq!(
        table.source_revision_policy(),
        SourceRevisionPolicy::CallerSuppliedRevision
    );
    assert_eq!(
        table
            .bind(&cat)
            .unwrap()
            .lookup(reference(&req, 2))
            .unwrap()
            .entries
            .status(),
        IdStatus::Unique
    );
    cat.apply_load_order_plan(&revision_plan(req.revision, &["DLC.Example.esp"]));
    assert!(matches!(
        req.load(&cat, TableOptions::autonomous(), None),
        Err(Error::UnexpectedActivePlan)
    ));
    assert!(matches!(table.bind(&cat), Err(Error::UnexpectedActivePlan)));
}

#[test]
fn lookup_fast_path_preserves_ids_around_directory_edges_and_duplicates() {
    let req = request(Kind::Strings);
    let mut cat = catalog();
    register(
        &mut cat,
        "strings/dlc.example_en.strings",
        pack(
            &[(9, 0), (1, 2), (9, 0), (30, 4), (u32::MAX, 2)],
            b"a\0b\0c\0",
        ),
    );
    let table = load(&cat, &req);
    let bound = table.bind(&cat).unwrap();
    for id in [0, 2, 8, 10, 29, 31, u32::MAX - 1] {
        let found = bound.lookup(reference(&req, id)).unwrap();
        assert_eq!(found.entries.status(), IdStatus::Missing);
        assert_eq!(found.entries.values().len(), 0);
    }
    for (id, value) in [(1, &b"b"[..]), (30, &b"c"[..]), (u32::MAX, &b"b"[..])] {
        let found = bound.lookup(reference(&req, id)).unwrap();
        assert_eq!(found.entries.status(), IdStatus::Unique);
        assert_eq!(found.entries.values().next().unwrap().bytes, value);
    }
    let duplicates = bound.lookup(reference(&req, 9)).unwrap();
    assert_eq!(duplicates.entries.status(), IdStatus::DuplicateIdentical);
    assert_eq!(
        duplicates
            .entries
            .values()
            .map(|v| v.directory_row)
            .collect::<Vec<_>>(),
        [0, 2]
    );
    let mut empty = catalog();
    register(&mut empty, "strings/dlc.example_en.strings", pack(&[], b""));
    let empty_table = load(&empty, &req);
    assert_eq!(
        empty_table
            .bind(&empty)
            .unwrap()
            .lookup(reference(&req, 0))
            .unwrap()
            .entries
            .status(),
        IdStatus::Missing
    );
}
