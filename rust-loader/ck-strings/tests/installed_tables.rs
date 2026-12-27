use ck_fields::{FieldPath, LocalizedStringView, LocalizedTableKind as Kind};
use ck_format::FourCc;
use ck_io::{FileSource, SourceGeneration};
use ck_masters::{parse_plugin_key, NamePolicyVersion, SourceRevision};
use ck_resources::{
    Ba2Archive, Ba2SupportPolicy, ConfigVersion, LanguageScope, LanguageTag, PathPolicyVersion,
    ReadOptions, ResourceCatalog, ResourceLimits, TexturePolicy,
};
use ck_strings::{FieldOrigin, LoadOutcome, StringField, TableOptions, TableRequest};
use std::path::PathBuf;

#[test]
#[ignore = "requires an explicitly selected local Fallout 4 Data directory"]
fn installed_base_and_far_harbor_tables() {
    let dir =
        PathBuf::from(std::env::var_os("CK_STRINGS_FO4_DATA").expect("set CK_STRINGS_FO4_DATA"));
    let policy = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;
    let mut catalog = ResourceCatalog::new(
        policy,
        LanguageTag::parse("en").unwrap(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    for name in ["Fallout4 - Interface.ba2", "DLCCoast - Main.ba2"] {
        let source = FileSource::open_autonomous(dir.join(name), SourceGeneration::new(1)).unwrap();
        let archive = Ba2Archive::open(
            name,
            Box::new(source),
            policy,
            Ba2SupportPolicy::GnrlV1AndV8,
            catalog.limits(),
            None,
        )
        .unwrap();
        catalog.attach_archive(archive, LanguageScope::Any, None);
    }
    let word = |bytes: &[u8]| u32::from_le_bytes(bytes[..4].try_into().unwrap());
    for language in ["en", "fr", "ru"] {
        let language = LanguageTag::parse(language).unwrap();
        catalog.set_language(language.clone());
        for plugin in ["Fallout4.esm", "DLCCoast.esm"] {
            let plugin =
                parse_plugin_key(plugin.as_bytes(), NamePolicyVersion::AsciiCaseInsensitiveV1)
                    .unwrap();
            for kind in [Kind::Strings, Kind::DlStrings, Kind::IlStrings] {
                let req = TableRequest {
                    plugin: plugin.clone(),
                    revision: SourceRevision(1),
                    language: language.clone(),
                    kind,
                };
                let LoadOutcome::Found(table) = req
                    .clone()
                    .load(&catalog, TableOptions::autonomous(), None)
                    .unwrap()
                else {
                    panic!("unresolved {req:?}")
                };
                let raw = catalog
                    .read_resolved(
                        table.resource(),
                        ReadOptions {
                            strict_publication: true,
                            verify_stamp: true,
                        },
                        None,
                    )
                    .unwrap();
                let count = word(&raw) as usize;
                let data = &raw[8 + count * 8..];
                assert_eq!(count, table.entry_count());
                assert!(count > 0);
                let bound = table.bind(&catalog).unwrap();
                for row in [0, count / 2, count - 1] {
                    let entry = &raw[8 + 8 * row..];
                    let id = word(entry);
                    let offset = word(&entry[4..]) as usize;
                    let rest = &data[offset..];
                    let value = if kind == Kind::Strings {
                        &rest[..rest.iter().position(|&v| v == 0).unwrap()]
                    } else {
                        &rest[4..4 + word(rest) as usize - 1]
                    };
                    let origin = FieldOrigin {
                        plugin: &plugin,
                        revision: Some(req.revision),
                        record_seq: 1,
                        path: FieldPath::root(FourCc(*b"FULL"), 0),
                    };
                    let field = LocalizedStringView::StringId {
                        id,
                        table: kind,
                        source_plugin: plugin.clone(),
                        source_revision: origin.revision,
                        raw_bytes: id.to_le_bytes(),
                    };
                    let StringField::Localized(reference) =
                        StringField::from_view(origin, &field).unwrap()
                    else {
                        panic!()
                    };
                    let result = bound.lookup(reference).unwrap();
                    assert!(result.entries.values().any(|v| v.bytes == value
                        && v.directory_row == row as u32
                        && v.data_offset as usize == offset));
                }
            }
        }
    }
}
