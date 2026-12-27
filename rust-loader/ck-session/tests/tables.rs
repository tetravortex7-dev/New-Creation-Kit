mod support;
use ck_fields::{inspect_plugin_source, LocalizedTableKind};
use ck_format::{FourCc, Limits};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::{
    resolve_standalone, MasterPolicy, NamePolicyVersion, PluginCatalog, PluginSelection,
    SelectionEntry, SourceRevision,
};
use ck_resources::{
    ConfigVersion, LanguageScope, LanguageTag, PathPolicyVersion, ResourceCatalog, ResourceLimits,
    ResourcePath, TexturePolicy,
};
use ck_session::{Phase, Session, TableCoverage, Tables};
use ck_strings::TableRequest;
use support::{plugin, record, source};

#[test]
fn only_requested_tables_of_this_plan_are_verified() {
    let src = source(vec![(
        FourCc(*b"KYWD"),
        vec![record(*b"KYWD", 0x801, 0, &[])],
    )]);
    let p = plugin(&src);
    let snap =
        inspect_plugin_source(p.source, p.name, p.revision, Limits::load_lab_default()).unwrap();
    let manifest = PluginCatalog::build(
        vec![snap.to_catalog_candidate()],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let plan = resolve_standalone(
        &manifest,
        &PluginSelection::new(vec![SelectionEntry::selected(p.name)]),
        &MasterPolicy::default(),
    )
    .unwrap();
    let path_policy = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;
    let lang = LanguageTag::parse("en").unwrap();
    let mut cat = ResourceCatalog::new(
        path_policy,
        lang.clone(),
        ConfigVersion(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    let req = TableRequest {
        plugin: plan.ordered_plugins[0].key.clone(),
        revision: SourceRevision(7),
        kind: LocalizedTableKind::Strings,
        language: lang,
    };
    let mut s = Session::new(3, 1 << 20);
    s.load(&[plugin(&src)]).unwrap();
    let required = |c, requests| {
        Some(Tables {
            catalog: c,
            requests,
        })
    };
    assert_eq!(
        s.load_with(
            &[plugin(&src)],
            required(&cat, std::slice::from_ref(&req)),
            None,
            |_| true
        )
        .err()
        .unwrap()
        .phase,
        Phase::Resources
    );
    cat.apply_load_order_plan(&plan);
    assert_eq!(
        s.load_with(
            &[plugin(&src)],
            Some(Tables {
                catalog: &cat,
                requests: std::slice::from_ref(&req)
            }),
            None,
            |_| true
        )
        .err()
        .unwrap()
        .phase,
        Phase::Strings
    );
    assert_eq!(s.reader().current().unwrap().generation(), 1);
    let data = [
        &1u32.to_le_bytes()[..],
        &2u32.to_le_bytes(),
        &1u32.to_le_bytes(),
        &0u32.to_le_bytes(),
        b"x\0",
    ]
    .concat();
    cat.register_loose_source(
        ResourcePath::parse("Strings/Projection_en.STRINGS", path_policy).unwrap(),
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(data, SourceGeneration::new(1))),
    );
    let v = s
        .load_with(
            &[plugin(&src)],
            Some(Tables {
                catalog: &cat,
                requests: &[req],
            }),
            None,
            |_| true,
        )
        .unwrap();
    assert_eq!(
        v.tables(),
        TableCoverage::VerifiedRequests {
            tables: 1,
            entries: 1
        }
    );
}
