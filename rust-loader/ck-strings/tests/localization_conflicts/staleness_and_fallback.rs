use ck_fields::LocalizedTableKind as Kind;
use ck_format::FILE_FLAG_ESM;
use ck_masters::SourceRevision;
use ck_resources::{
    AmbiguityReason, ArchiveTieOrder, InvalidationReason, LanguageScope, PolicyProvenance,
    PrecedencePolicy, ResourceOrigin, StandaloneSourceOrder,
};
use ck_strings::{Error, TableOptions};

use crate::support::{
    assert_ambiguous, assert_missing_table, assert_stale_bind, assert_unique, lang, load_found,
    make_catalog, make_plan, open_ba2, pack_table, plugin_key, register_loose, set_standalone,
    string_ref, table_request, ARCHIVE_AAA, ARCHIVE_SCOPED_FR, ARCHIVE_ZZZ, AUX_PLUGIN,
    LOOSE_EN_PATH, MASTER_PLUGIN, TARGET_PLUGIN,
};

#[test]
fn stale_table_bind_and_lookup_after_selection_and_language_changes() {
    let loose_bytes = pack_table(Kind::Strings, &[(10, b"loose-state")]);
    let zzz_bytes = pack_table(Kind::Strings, &[(10, b"zzz-state")]);
    let aaa_bytes = pack_table(Kind::Strings, &[(10, b"aaa-state")]);

    let mut catalog = make_catalog("en");
    catalog.apply_load_order_plan(&make_plan(
        &[
            (MASTER_PLUGIN, FILE_FLAG_ESM, SourceRevision(1)),
            (TARGET_PLUGIN, 0, SourceRevision(41)),
        ],
        &[MASTER_PLUGIN, TARGET_PLUGIN],
    ));

    let (loose_id, _) = register_loose(
        &mut catalog,
        LOOSE_EN_PATH,
        LanguageScope::Any,
        11,
        loose_bytes,
    );
    let (ba2_zzz, _) = open_ba2(ARCHIVE_ZZZ, 1, 12, &[(LOOSE_EN_PATH, &zzz_bytes, false)]);
    let (ba2_aaa, _) = open_ba2(ARCHIVE_AAA, 8, 13, &[(LOOSE_EN_PATH, &aaa_bytes, true)]);
    let id_zzz = catalog
        .try_attach_archive(ba2_zzz, LanguageScope::Any, None)
        .unwrap();
    let id_aaa = catalog
        .try_attach_archive(ba2_aaa, LanguageScope::Any, None)
        .unwrap();

    set_standalone(
        &mut catalog,
        "r05-stale-1",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::FirstAttachedWins,
    );
    let req_rev41 = table_request(TARGET_PLUGIN, 41, Kind::Strings, "en");
    let table_policy = load_found(&catalog, &req_rev41);
    assert_unique(
        &table_policy.bind(&catalog).unwrap(),
        &table_policy,
        &req_rev41,
        10,
        b"zzz-state",
    );

    set_standalone(
        &mut catalog,
        "r05-stale-2",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::LastAttachedWins,
    );
    assert_stale_bind(&table_policy, &catalog, |r| {
        matches!(r, InvalidationReason::PrecedencePolicyChanged { .. })
    });

    let table_reorder = load_found(&catalog, &req_rev41);
    assert_unique(
        &table_reorder.bind(&catalog).unwrap(),
        &table_reorder,
        &req_rev41,
        10,
        b"aaa-state",
    );
    catalog.reorder_archives(&[id_aaa, id_zzz]).unwrap();
    assert_stale_bind(&table_reorder, &catalog, |r| {
        matches!(r, InvalidationReason::ArchiveListChanged { .. })
    });

    let table_loose_remove = load_found(&catalog, &req_rev41);
    assert!(catalog.remove_loose_source(loose_id));
    assert_stale_bind(&table_loose_remove, &catalog, |r| {
        matches!(r, InvalidationReason::FileEpochChanged { .. })
    });

    let table_detach = load_found(&catalog, &req_rev41);
    assert!(catalog.detach_archive(id_aaa));
    assert_stale_bind(&table_detach, &catalog, |r| {
        matches!(r, InvalidationReason::ArchiveListChanged { .. })
    });

    let table_plan_order = load_found(&catalog, &req_rev41);
    catalog.apply_load_order_plan(&make_plan(
        &[
            (MASTER_PLUGIN, FILE_FLAG_ESM, SourceRevision(1)),
            (AUX_PLUGIN, 0, SourceRevision(2)),
            (TARGET_PLUGIN, 0, SourceRevision(41)),
        ],
        &[MASTER_PLUGIN, AUX_PLUGIN, TARGET_PLUGIN],
    ));
    assert_stale_bind(&table_plan_order, &catalog, |r| {
        matches!(r, InvalidationReason::PluginOrderChanged { .. })
    });

    let table_rev_change = load_found(&catalog, &req_rev41);
    catalog.apply_load_order_plan(&make_plan(
        &[
            (MASTER_PLUGIN, FILE_FLAG_ESM, SourceRevision(1)),
            (AUX_PLUGIN, 0, SourceRevision(2)),
            (TARGET_PLUGIN, 0, SourceRevision(42)),
        ],
        &[MASTER_PLUGIN, AUX_PLUGIN, TARGET_PLUGIN],
    ));
    assert!(matches!(
        table_rev_change.bind(&catalog),
        Err(Error::InactiveSourceRevision)
    ));
    assert!(matches!(
        req_rev41
            .clone()
            .load(&catalog, TableOptions::default(), None),
        Err(Error::InactiveSourceRevision)
    ));

    let req_rev42 = table_request(TARGET_PLUGIN, 42, Kind::Strings, "en");
    let table_rev42 = load_found(&catalog, &req_rev42);
    {
        let bound = table_rev42.bind(&catalog).unwrap();
        let other_plugin = plugin_key(MASTER_PLUGIN);
        assert!(matches!(
            bound.lookup(string_ref(
                &req_rev41.plugin,
                req_rev41.revision,
                Kind::Strings,
                10
            )),
            Err(Error::ReferenceMismatch)
        ));
        assert!(matches!(
            bound.lookup(string_ref(
                &other_plugin,
                SourceRevision(1),
                Kind::Strings,
                10
            )),
            Err(Error::ReferenceMismatch)
        ));
        assert!(matches!(
            bound.lookup(string_ref(
                &req_rev42.plugin,
                req_rev42.revision,
                Kind::DlStrings,
                10
            )),
            Err(Error::ReferenceMismatch)
        ));
        assert_unique(&bound, &table_rev42, &req_rev42, 10, b"zzz-state");
    }

    catalog.set_language(lang("de"));
    assert!(matches!(
        table_rev42.bind(&catalog),
        Err(Error::LanguageMismatch)
    ));
    catalog.set_language(lang("en"));
    assert_stale_bind(&table_rev42, &catalog, |r| {
        matches!(r, InvalidationReason::CatalogEpochChanged { .. })
    });

    let table_before_remove = load_found(&catalog, &req_rev42);
    catalog.apply_load_order_plan(&make_plan(
        &[(MASTER_PLUGIN, FILE_FLAG_ESM, SourceRevision(1))],
        &[MASTER_PLUGIN],
    ));
    assert!(matches!(
        table_before_remove.bind(&catalog),
        Err(Error::InactiveSourceRevision)
    ));
}

#[test]
fn no_implicit_alternate_language_or_family_fallback_across_loose_and_archives() {
    let loose_en_str = pack_table(Kind::Strings, &[(10, b"loose-en-strings")]);
    let loose_fr_str = pack_table(Kind::Strings, &[(10, b"loose-fr-strings")]);
    let loose_en_dl = pack_table(Kind::DlStrings, &[(10, b"loose-en-dl")]);
    let zzz_en_str = pack_table(Kind::Strings, &[(10, b"zzz-en-strings")]);
    let zzz_fr_str = pack_table(Kind::Strings, &[(10, b"zzz-fr-strings")]);
    let zzz_en_dl = pack_table(Kind::DlStrings, &[(10, b"zzz-en-dl")]);
    let aaa_en_str = pack_table(Kind::Strings, &[(10, b"aaa-en-strings")]);
    let aaa_fr_str = pack_table(Kind::Strings, &[(10, b"aaa-fr-strings")]);
    let aaa_en_dl = pack_table(Kind::DlStrings, &[(10, b"aaa-en-dl")]);
    let scoped_fr_en_str = pack_table(Kind::Strings, &[(10, b"scoped-fr-not-for-en")]);
    let scoped_fr_il = pack_table(Kind::IlStrings, &[(10, b"scoped-fr-il")]);

    let mut catalog = make_catalog("en");
    catalog.apply_load_order_plan(&make_plan(
        &[
            (MASTER_PLUGIN, FILE_FLAG_ESM, SourceRevision(1)),
            (TARGET_PLUGIN, 0, SourceRevision(41)),
        ],
        &[MASTER_PLUGIN, TARGET_PLUGIN],
    ));

    register_loose(
        &mut catalog,
        LOOSE_EN_PATH,
        LanguageScope::Any,
        201,
        loose_en_str,
    );
    register_loose(
        &mut catalog,
        "Strings/Beacon.Synthetic_fr.STRINGS",
        LanguageScope::Any,
        202,
        loose_fr_str,
    );
    register_loose(
        &mut catalog,
        "Strings/Beacon.Synthetic_en.DLSTRINGS",
        LanguageScope::Any,
        203,
        loose_en_dl,
    );

    let (ba2_zzz, zzz_identity) = open_ba2(
        ARCHIVE_ZZZ,
        1,
        204,
        &[
            ("Strings\\Beacon.Synthetic_en.STRINGS", &zzz_en_str, false),
            ("Strings\\Beacon.Synthetic_fr.STRINGS", &zzz_fr_str, false),
            ("Strings\\Beacon.Synthetic_en.DLSTRINGS", &zzz_en_dl, false),
        ],
    );
    let (ba2_aaa, aaa_identity) = open_ba2(
        ARCHIVE_AAA,
        8,
        205,
        &[
            ("strings/beacon.synthetic_en.strings", &aaa_en_str, true),
            ("strings/beacon.synthetic_fr.strings", &aaa_fr_str, true),
            ("strings/beacon.synthetic_en.dlstrings", &aaa_en_dl, true),
        ],
    );
    let (ba2_scoped_fr, scoped_fr_identity) = open_ba2(
        ARCHIVE_SCOPED_FR,
        1,
        206,
        &[
            (LOOSE_EN_PATH, &scoped_fr_en_str, false),
            (
                "Strings/Beacon.Synthetic_fr.ILSTRINGS",
                &scoped_fr_il,
                false,
            ),
        ],
    );

    let id_zzz = catalog
        .try_attach_archive(ba2_zzz, LanguageScope::Any, None)
        .unwrap();
    let id_aaa = catalog
        .try_attach_archive(ba2_aaa, LanguageScope::Any, None)
        .unwrap();
    let id_scoped_fr = catalog
        .try_attach_archive(ba2_scoped_fr, LanguageScope::Only(lang("fr")), None)
        .unwrap();

    let req_en_str = table_request(TARGET_PLUGIN, 41, Kind::Strings, "en");
    let req_en_dl = table_request(TARGET_PLUGIN, 41, Kind::DlStrings, "en");
    let req_en_il = table_request(TARGET_PLUGIN, 41, Kind::IlStrings, "en");
    let req_fr_str = table_request(TARGET_PLUGIN, 41, Kind::Strings, "fr");
    let req_fr_dl = table_request(TARGET_PLUGIN, 41, Kind::DlStrings, "fr");
    let req_fr_il = table_request(TARGET_PLUGIN, 41, Kind::IlStrings, "fr");

    assert_ambiguous(
        &catalog,
        &req_en_str,
        AmbiguityReason::UnknownNativeCkPrecedence,
        3,
    );
    assert!(matches!(
        req_fr_str
            .clone()
            .load(&catalog, TableOptions::default(), None),
        Err(Error::LanguageMismatch)
    ));
    assert_missing_table(&catalog, &req_en_il, Some(2));

    set_standalone(
        &mut catalog,
        "r05-dl-loose",
        1,
        StandaloneSourceOrder::LooseBeforeArchives,
        ArchiveTieOrder::FirstAttachedWins,
    );
    let dl_loose = load_found(&catalog, &req_en_dl);
    assert_unique(
        &dl_loose.bind(&catalog).unwrap(),
        &dl_loose,
        &req_en_dl,
        10,
        b"loose-en-dl",
    );

    let prov_dl_zzz = set_standalone(
        &mut catalog,
        "r05-dl-first",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::FirstAttachedWins,
    );
    let dl_zzz = load_found(&catalog, &req_en_dl);
    assert_eq!(dl_zzz.resource().policy_provenance, prov_dl_zzz);
    assert_eq!(dl_zzz.resource().candidate_count, 3);
    assert!(matches!(
        &dl_zzz.resource().origin,
        ResourceOrigin::ArchiveEntry { archive_id, archive_name, attach_index: 0, identity, .. }
            if *archive_id == id_zzz && archive_name == ARCHIVE_ZZZ && identity == &zzz_identity
    ));
    assert_unique(
        &dl_zzz.bind(&catalog).unwrap(),
        &dl_zzz,
        &req_en_dl,
        10,
        b"zzz-en-dl",
    );

    let prov_dl_aaa = set_standalone(
        &mut catalog,
        "r05-dl-last",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::LastAttachedWins,
    );
    let dl_aaa = load_found(&catalog, &req_en_dl);
    assert_eq!(dl_aaa.resource().policy_provenance, prov_dl_aaa);
    assert_eq!(dl_aaa.resource().candidate_count, 3);
    assert!(matches!(
        &dl_aaa.resource().origin,
        ResourceOrigin::ArchiveEntry { archive_id, archive_name, attach_index: 1, identity, .. }
            if *archive_id == id_aaa && archive_name == ARCHIVE_AAA && identity == &aaa_identity
    ));
    assert_unique(
        &dl_aaa.bind(&catalog).unwrap(),
        &dl_aaa,
        &req_en_dl,
        10,
        b"aaa-en-dl",
    );

    catalog.set_language(lang("de"));
    for kind in [Kind::Strings, Kind::DlStrings, Kind::IlStrings] {
        let req_de = table_request(TARGET_PLUGIN, 41, kind, "de");
        assert_missing_table(&catalog, &req_de, Some(2));
    }
    assert!(matches!(
        req_en_str
            .clone()
            .load(&catalog, TableOptions::default(), None),
        Err(Error::LanguageMismatch)
    ));

    catalog.set_language(lang("fr"));
    catalog.set_precedence_policy(PrecedencePolicy::UnknownNativeCkOrder);
    let fr_amb = assert_ambiguous(
        &catalog,
        &req_fr_str,
        AmbiguityReason::UnknownNativeCkPrecedence,
        3,
    );
    assert_eq!(fr_amb.stamp.language, lang("fr"));

    set_standalone(
        &mut catalog,
        "r05-fr-first",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::FirstAttachedWins,
    );
    let fr_zzz = load_found(&catalog, &req_fr_str);
    assert_eq!(fr_zzz.request().language, lang("fr"));
    assert_eq!(fr_zzz.resource().stamp.language, lang("fr"));
    assert!(matches!(
        &fr_zzz.resource().origin,
        ResourceOrigin::ArchiveEntry { archive_id, archive_name, attach_index: 0, identity, .. }
            if *archive_id == id_zzz && archive_name == ARCHIVE_ZZZ && identity == &zzz_identity
    ));
    assert_unique(
        &fr_zzz.bind(&catalog).unwrap(),
        &fr_zzz,
        &req_fr_str,
        10,
        b"zzz-fr-strings",
    );

    catalog.set_precedence_policy(PrecedencePolicy::UnknownNativeCkOrder);
    let fr_il = load_found(&catalog, &req_fr_il);
    assert_eq!(
        fr_il.resource().policy_provenance,
        PolicyProvenance::SingleCandidateUncontested
    );
    assert_eq!(fr_il.resource().candidate_count, 1);
    assert!(matches!(
        &fr_il.resource().origin,
        ResourceOrigin::ArchiveEntry { archive_id, archive_name, attach_index: 2, identity, .. }
            if *archive_id == id_scoped_fr
                && archive_name == ARCHIVE_SCOPED_FR
                && identity == &scoped_fr_identity
    ));
    assert_unique(
        &fr_il.bind(&catalog).unwrap(),
        &fr_il,
        &req_fr_il,
        10,
        b"scoped-fr-il",
    );
    assert_missing_table(&catalog, &req_fr_dl, Some(3));
}
