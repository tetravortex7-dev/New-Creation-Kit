mod common;

use ck_format::Limits;
use ck_io::{MemorySource, ShareMode, SourceGeneration};
use ck_masters::{
    extract_plugin_metadata_from_bytes, resolve_standalone, CatalogCandidate, MasterPolicy,
    NamePolicyVersion, PluginCatalog, PluginSelection, SelectionEntry,
};
use ck_resources::{
    is_texture_archive_name, plan_ckpe_archive_attachments, AbsenceReason,
    AttachmentPlanProvenance, Ba2Archive, Ba2SupportPolicy, ConfigVersion, IniArchiveConfig,
    IniArchiveKeys, InvalidationReason, LanguageScope, LanguageTag, PathPolicyVersion,
    PlannedArchiveKind, ReadOptions, ResourceCatalog, ResourceDomain, ResourceErrorKind,
    ResourceLimits, ResourceLookupOutcome, ResourceOperation, ResourceOrigin, ResourcePath,
    ResourceRequest, TexturePolicy, INI_NONE_SENTINEL,
};
use common::{build_minimal_tes4, build_synthetic_ba2, SyntheticBa2Entry, TempTestDir};

fn lang(tag: &str) -> LanguageTag {
    LanguageTag::parse(tag).expect("valid language")
}

fn path(raw: &str) -> ResourcePath {
    ResourcePath::parse(raw, PathPolicyVersion::AsciiCaseInsensitiveBackslashV1)
        .expect("valid path")
}

fn open_mem_ba2(name: &str, gen: u64, entries: &[SyntheticBa2Entry<'_>]) -> Ba2Archive {
    let raw = build_synthetic_ba2(1, *b"GNRL", entries);
    let src = Box::new(MemorySource::from_vec(raw, SourceGeneration::new(gen)));
    Ba2Archive::open(
        name,
        src,
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        Ba2SupportPolicy::GnrlV1AndV8,
        &ResourceLimits::default(),
        None,
    )
    .expect("open synthetic ba2")
}

#[test]
fn ckpe_ini_exclusions_and_load_order_attachment_plan_respect_order_and_textures() {
    let fmt_limits = Limits::default();
    let f4_meta =
        extract_plugin_metadata_from_bytes(&build_minimal_tes4(&[], 0x0000_0001), fmt_limits)
            .expect("f4 meta");
    let mod_a_meta = extract_plugin_metadata_from_bytes(
        &build_minimal_tes4(&["Fallout4.esm"], 0x0000_0000),
        fmt_limits,
    )
    .expect("mod a meta");
    let mod_b_meta = extract_plugin_metadata_from_bytes(
        &build_minimal_tes4(&["Fallout4.esm"], 0x0000_0000),
        fmt_limits,
    )
    .expect("mod b meta");

    let catalog = PluginCatalog::build(
        vec![
            CatalogCandidate::new(b"Fallout4.esm".to_vec(), f4_meta),
            CatalogCandidate::new(b"ModA.esp".to_vec(), mod_a_meta),
            CatalogCandidate::new(b"ModB.esp".to_vec(), mod_b_meta),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .expect("build plugin catalog");

    let policy = MasterPolicy::fallout4_default();
    let plan_ab = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![
            SelectionEntry::selected(b"Fallout4.esm".to_vec()),
            SelectionEntry::selected(b"ModA.esp".to_vec()),
            SelectionEntry::active(b"ModB.esp".to_vec()),
        ]),
        &policy,
    )
    .expect("resolve plan AB");

    let plan_ba = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![
            SelectionEntry::selected(b"Fallout4.esm".to_vec()),
            SelectionEntry::selected(b"ModB.esp".to_vec()),
            SelectionEntry::active(b"ModA.esp".to_vec()),
        ]),
        &policy,
    )
    .expect("resolve plan BA");

    let discovered = vec![
        "Fallout4 - Main.ba2".to_string(),
        "ModA - Main.ba2".to_string(),
        "ModA - Textures.ba2".to_string(),
        "ModB - Main.ba2".to_string(),
        "ModB - Textures.ba2".to_string(),
        "CreationKit - Textures.ba2".to_string(),
    ];

    let ini_v1 = IniArchiveConfig::new(
        ConfigVersion::new(1),
        IniArchiveKeys {
            s_resource_archive_list: Some("Fallout4 - Main.ba2".to_string()),
            s_resource_archive_list2: Some("ModB - Main.ba2".to_string()),
            ..Default::default()
        },
        IniArchiveKeys {
            s_resource_archive_list: Some(INI_NONE_SENTINEL.to_string()),
            s_resource_archive_list2: Some("".to_string()),
            ..Default::default()
        },
    );

    assert!(ini_v1.is_excluded_from_modded_auto_attach("fallout4 - main.ba2"));
    assert!(!ini_v1.is_excluded_from_modded_auto_attach("ModB - Main.ba2"));

    let attach_ab =
        plan_ckpe_archive_attachments(&plan_ab, &discovered, &ini_v1, TexturePolicy::AllowAll);
    assert_eq!(
        attach_ab.provenance,
        AttachmentPlanProvenance::CkpeModdedDiscoveryModelNonResolver
    );
    let names_ab: Vec<&str> = attach_ab
        .planned_attachments
        .iter()
        .map(|a| a.archive_name.as_str())
        .collect();
    assert_eq!(
        names_ab,
        vec![
            "ModA - Main.ba2",
            "ModA - Textures.ba2",
            "ModB - Main.ba2",
            "ModB - Textures.ba2",
            "CreationKit - Textures.ba2",
        ]
    );
    assert_eq!(
        attach_ab.planned_attachments.last().expect("primary").kind,
        PlannedArchiveKind::PrimaryEditorTextures
    );

    let attach_no_tex = plan_ckpe_archive_attachments(
        &plan_ab,
        &discovered,
        &ini_v1,
        TexturePolicy::NoTextureArchives,
    );
    let names_no_tex: Vec<&str> = attach_no_tex
        .planned_attachments
        .iter()
        .map(|a| a.archive_name.as_str())
        .collect();
    assert_eq!(names_no_tex, vec!["ModA - Main.ba2", "ModB - Main.ba2"]);

    let attach_ba = plan_ckpe_archive_attachments(
        &plan_ba,
        &discovered,
        &ini_v1,
        TexturePolicy::NoTextureArchives,
    );
    let names_ba: Vec<&str> = attach_ba
        .planned_attachments
        .iter()
        .map(|a| a.archive_name.as_str())
        .collect();
    assert_eq!(names_ba, vec!["ModB - Main.ba2", "ModA - Main.ba2"]);

    let mut res_catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        lang("en"),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    res_catalog.apply_load_order_plan(&plan_ab);
    let stamp_before = res_catalog.current_stamp();
    res_catalog.apply_load_order_plan(&plan_ba);
    let err = res_catalog
        .validate_stamp(&stamp_before)
        .expect_err("plugin order change must invalidate stamp");
    assert!(matches!(
        err.kind,
        ResourceErrorKind::StaleResult {
            reason: InvalidationReason::PluginOrderChanged { .. }
        }
    ));
}

#[test]
fn language_config_and_texture_policy_changes_invalidate_dependent_results() {
    assert!(is_texture_archive_name("MyMod - Textures.ba2"));
    assert!(is_texture_archive_name("mymod - textures1.ba2"));
    assert!(!is_texture_archive_name("MyMod - Main.ba2"));

    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        lang("en"),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );

    let ba2_en = open_mem_ba2(
        "LocEn - Main.ba2",
        1,
        &[SyntheticBa2Entry {
            path: "Strings\\Mod.STRINGS",
            payload: b"ENGLISH-TEXT",
            compress: false,
        }],
    );
    let ba2_ru = open_mem_ba2(
        "LocRu - Main.ba2",
        2,
        &[SyntheticBa2Entry {
            path: "Strings\\Mod.STRINGS",
            payload: b"RUSSIAN-TEXT",
            compress: false,
        }],
    );
    let ba2_tex = open_mem_ba2(
        "Mod - Textures.ba2",
        3,
        &[SyntheticBa2Entry {
            path: "Textures\\Obj\\Crate.dds",
            payload: b"DDS-BYTES",
            compress: false,
        }],
    );

    catalog.attach_archive(ba2_en, LanguageScope::Only(lang("en")), None);
    catalog.attach_archive(ba2_ru, LanguageScope::Only(lang("ru")), None);
    catalog.attach_archive(ba2_tex, LanguageScope::Any, None);

    let mismatch_req = ResourceRequest::new(
        ResourceDomain::Strings,
        ResourceOperation::ReadPayload,
        path("Strings\\Mod.STRINGS"),
        lang("ru"),
    );
    let mismatch_err = catalog
        .resolve(&mismatch_req)
        .expect_err("mismatched request language must fail");
    assert!(matches!(
        mismatch_err.kind,
        ResourceErrorKind::LanguageMismatch { .. }
    ));

    let en_req = ResourceRequest::new(
        ResourceDomain::Strings,
        ResourceOperation::ReadPayload,
        path("Strings\\Mod.STRINGS"),
        lang("en"),
    );
    let en_res = match catalog.resolve(&en_req).expect("resolve en") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found en, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&en_res, ReadOptions::default(), None)
            .expect("read en"),
        b"ENGLISH-TEXT"
    );

    let tex_req = ResourceRequest::new(
        ResourceDomain::Textures,
        ResourceOperation::ReadPayload,
        path("Textures\\Obj\\Crate.dds"),
        lang("en"),
    );
    let tex_res = match catalog.resolve(&tex_req).expect("resolve tex") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found tex, got {:?}", other),
    };

    catalog.set_config_version(ConfigVersion::new(2));
    assert!(matches!(
        catalog.verify_resolution(&tex_res, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::ConfigVersionChanged { .. }
            }
        )
    ));

    catalog.set_language(lang("ru"));
    assert!(matches!(
        catalog.read_resolved(&en_res, ReadOptions::default(), None),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::LanguageChanged { .. }
            }
        )
    ));

    let ru_req = ResourceRequest::new(
        ResourceDomain::Strings,
        ResourceOperation::ReadPayload,
        path("Strings\\Mod.STRINGS"),
        lang("ru"),
    );
    let ru_res = match catalog.resolve(&ru_req).expect("resolve ru") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found ru, got {:?}", other),
    };
    assert_eq!(
        catalog
            .read_resolved(&ru_res, ReadOptions::default(), None)
            .expect("read ru"),
        b"RUSSIAN-TEXT"
    );

    let tex_req_ru = ResourceRequest::new(
        ResourceDomain::Textures,
        ResourceOperation::ReadPayload,
        path("Textures\\Obj\\Crate.dds"),
        lang("ru"),
    );
    let tex_res_v2 = match catalog.resolve(&tex_req_ru).expect("resolve tex under ru") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found tex, got {:?}", other),
    };

    catalog.set_texture_policy(TexturePolicy::NoTextureArchives);
    assert!(matches!(
        catalog.verify_resolution(&tex_res_v2, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::TexturePolicyChanged { .. }
            }
        )
    ));
    match catalog
        .resolve(&tex_req_ru)
        .expect("resolve tex under NoTextureArchives")
    {
        ResourceLookupOutcome::NotFound(abs) => {
            assert_eq!(abs.reason, AbsenceReason::NotFoundInActiveSources);
            assert_eq!(abs.searched_archives, 1);
        }
        other => panic!(
            "expected NotFound when texture archive skipped, got {:?}",
            other
        ),
    }

    catalog.register_loose_source(
        path("Textures\\Obj\\Crate.dds"),
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"LOOSE-DDS".to_vec(),
            SourceGeneration::new(9),
        )),
    );
    assert!(matches!(
        catalog
            .resolve(&tex_req_ru)
            .expect("loose tex still allowed under NoTextureArchives"),
        ResourceLookupOutcome::Found(_)
    ));

    catalog.set_texture_policy(TexturePolicy::DisableTexturesDomain);
    match catalog
        .resolve(&tex_req_ru)
        .expect("resolve tex under DisableTexturesDomain")
    {
        ResourceLookupOutcome::NotFound(abs) => {
            assert_eq!(abs.reason, AbsenceReason::TexturesDisabledByPolicy);
        }
        other => panic!("expected TexturesDisabledByPolicy, got {:?}", other),
    }
}

#[test]
fn negative_lookup_reuse_only_in_closed_immutable_space_and_appearance_after_miss() {
    let mut closed_catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        lang("en"),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    let ba2 = open_mem_ba2(
        "Closed - Main.ba2",
        1,
        &[SyntheticBa2Entry {
            path: "Meshes\\Exists.nif",
            payload: b"EXISTS",
            compress: false,
        }],
    );
    closed_catalog.attach_archive(ba2, LanguageScope::Any, None);

    let miss_req = ResourceRequest::new(
        ResourceDomain::Meshes,
        ResourceOperation::Exists,
        path("Meshes\\AppearsLater.nif"),
        lang("en"),
    );
    let absence = match closed_catalog.resolve(&miss_req).expect("resolve miss") {
        ResourceLookupOutcome::NotFound(abs) => abs,
        other => panic!("expected NotFound, got {:?}", other),
    };
    assert!(absence.reusable_in_unchanged_space);
    closed_catalog
        .verify_negative_lookup(&absence)
        .expect("unchanged closed catalog allows negative reuse");

    closed_catalog.register_loose_source(
        path("Meshes\\AppearsLater.nif"),
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"LATE-LOOSE-BYTES".to_vec(),
            SourceGeneration::new(2),
        )),
    );
    assert!(matches!(
        closed_catalog.verify_negative_lookup(&absence),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::FileEpochChanged { .. }
            }
        )
    ));

    let found_after_appear = match closed_catalog
        .resolve(&miss_req)
        .expect("resolve after appear")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found after loose addition, got {:?}", other),
    };
    assert_eq!(
        closed_catalog
            .read_resolved(&found_after_appear, ReadOptions::default(), None)
            .expect("read late loose"),
        b"LATE-LOOSE-BYTES"
    );

    let dir = TempTestDir::new("appear_after_miss");
    let mut disk_catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        lang("en"),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    disk_catalog.add_loose_directory_root(
        dir.path(),
        ShareMode::AutonomousReadOnly,
        LanguageScope::Any,
    );

    let disk_miss = match disk_catalog.resolve(&miss_req).expect("disk miss") {
        ResourceLookupOutcome::NotFound(abs) => abs,
        other => panic!("expected NotFound on empty disk root, got {:?}", other),
    };
    assert!(!disk_miss.reusable_in_unchanged_space);
    assert_eq!(
        disk_catalog
            .verify_negative_lookup(&disk_miss)
            .expect_err("open filesystem root must not allow reusable negative lookup")
            .kind,
        ResourceErrorKind::NegativeLookupNotReusable
    );

    dir.write_file("Meshes\\AppearsLater.nif", b"DISK-APPEARED");
    let disk_found = match disk_catalog
        .resolve(&miss_req)
        .expect("disk hit after creation")
    {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found after disk file creation, got {:?}", other),
    };
    assert!(matches!(
        disk_found.origin,
        ResourceOrigin::LooseDiskFile { .. }
    ));
    assert_eq!(
        disk_catalog
            .read_resolved(&disk_found, ReadOptions::default(), None)
            .expect("read newly created disk file"),
        b"DISK-APPEARED"
    );
}

#[test]
fn unknown_mutation_performs_full_invalidation() {
    let mut catalog = ResourceCatalog::new(
        PathPolicyVersion::AsciiCaseInsensitiveBackslashV1,
        lang("en"),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    catalog.register_loose_source(
        path("Scripts\\Alpha.pex"),
        LanguageScope::Any,
        Box::new(MemorySource::from_vec(
            b"ALPHA".to_vec(),
            SourceGeneration::new(1),
        )),
    );

    let hit_req = ResourceRequest::new(
        ResourceDomain::Scripts,
        ResourceOperation::ReadPayload,
        path("Scripts\\Alpha.pex"),
        lang("en"),
    );
    let miss_req = ResourceRequest::new(
        ResourceDomain::Scripts,
        ResourceOperation::Exists,
        path("Scripts\\Missing.pex"),
        lang("en"),
    );

    let hit = match catalog.resolve(&hit_req).expect("resolve hit") {
        ResourceLookupOutcome::Found(r) => r,
        other => panic!("expected Found, got {:?}", other),
    };
    let miss = match catalog.resolve(&miss_req).expect("resolve miss") {
        ResourceLookupOutcome::NotFound(a) => a,
        other => panic!("expected NotFound, got {:?}", other),
    };

    catalog.invalidate_unknown_mutation();

    assert!(matches!(
        catalog.verify_resolution(&hit, false),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::UnknownMutation {
                    recorded_epoch: 0,
                    current_epoch: 1
                }
            }
        )
    ));
    assert!(matches!(
        catalog.verify_negative_lookup(&miss),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::UnknownMutation {
                    recorded_epoch: 0,
                    current_epoch: 1
                }
            }
        )
    ));
    assert!(matches!(
        catalog.read_resolved(&hit, ReadOptions::default(), None),
        Err(err) if matches!(
            err.kind,
            ResourceErrorKind::StaleResult {
                reason: InvalidationReason::UnknownMutation { .. }
            }
        )
    ));
}
