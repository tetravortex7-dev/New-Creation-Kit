mod staleness_and_fallback;
mod support;

use ck_fields::LocalizedTableKind as Kind;
use ck_format::FILE_FLAG_ESM;
use ck_masters::SourceRevision;
use ck_resources::{
    AmbiguityReason, ArchiveTieOrder, Ba2Version, EntryCompression, LanguageScope,
    PolicyProvenance, PrecedencePolicy, ResourceDomain, ResourceOperation, ResourceOrigin,
    StandaloneSourceOrder,
};
use support::{
    assert_ambiguous, assert_archive_winner, assert_missing, assert_unique, load_found,
    make_catalog, make_plan, open_ba2, pack_table, register_loose, set_standalone, string_ref,
    table_request, ArchiveExpect, AAA_EN_PATH, ARCHIVE_AAA, ARCHIVE_ZZZ, LOOSE_EN_PATH,
    MASTER_PLUGIN, TARGET_PLUGIN, ZZZ_EN_PATH,
};

#[test]
fn localized_conflict_ambiguity_standalone_policies_and_attachment_order() {
    assert!(ARCHIVE_AAA < ARCHIVE_ZZZ);

    let loose_bytes = pack_table(
        Kind::Strings,
        &[
            (10, b"loose-beacon-en-v1"),
            (20, b"loose-only-signal"),
            (30, b"\xfe\x80loose-raw"),
        ],
    );
    let zzz_bytes = pack_table(
        Kind::Strings,
        &[
            (10, b"archive-zzz-first-en"),
            (20, b""),
            (40, b"zzz-only-marker"),
        ],
    );
    let aaa_bytes = pack_table(
        Kind::Strings,
        &[(10, b"archive-aaa-second-en"), (50, b"aaa-only-marker")],
    );

    let mut catalog = make_catalog("en");
    catalog.apply_load_order_plan(&make_plan(
        &[
            (MASTER_PLUGIN, FILE_FLAG_ESM, SourceRevision(1)),
            (TARGET_PLUGIN, 0, SourceRevision(41)),
        ],
        &[MASTER_PLUGIN, TARGET_PLUGIN],
    ));

    let (loose_id, loose_identity) = register_loose(
        &mut catalog,
        LOOSE_EN_PATH,
        LanguageScope::Any,
        101,
        loose_bytes.clone(),
    );
    let (ba2_zzz, zzz_identity) =
        open_ba2(ARCHIVE_ZZZ, 1, 202, &[(ZZZ_EN_PATH, &zzz_bytes, false)]);
    let (ba2_aaa, aaa_identity) = open_ba2(ARCHIVE_AAA, 8, 303, &[(AAA_EN_PATH, &aaa_bytes, true)]);
    let id_zzz = catalog
        .try_attach_archive(ba2_zzz, LanguageScope::Any, None)
        .unwrap();
    let id_aaa = catalog
        .try_attach_archive(ba2_aaa, LanguageScope::Any, None)
        .unwrap();
    let req = table_request(TARGET_PLUGIN, 41, Kind::Strings, "en");

    let zzz_expect = |attach_index| ArchiveExpect {
        archive_id: id_zzz,
        archive_name: ARCHIVE_ZZZ,
        attach_index,
        version: Ba2Version::V1,
        entry_raw_name: ZZZ_EN_PATH,
        identity: &zzz_identity,
        compression: EntryCompression::Uncompressed,
        logical_len: zzz_bytes.len() as u64,
    };
    let aaa_expect = |attach_index| ArchiveExpect {
        archive_id: id_aaa,
        archive_name: ARCHIVE_AAA,
        attach_index,
        version: Ba2Version::V8,
        entry_raw_name: AAA_EN_PATH,
        identity: &aaa_identity,
        compression: EntryCompression::Zlib {
            unpacked_len: aaa_bytes.len() as u64,
        },
        logical_len: aaa_bytes.len() as u64,
    };

    let amb = assert_ambiguous(
        &catalog,
        &req,
        AmbiguityReason::UnknownNativeCkPrecedence,
        3,
    );
    assert_eq!(amb.domain, ResourceDomain::Strings);
    assert_eq!(amb.operation, ResourceOperation::ReadPayload);
    assert_eq!(
        amb.request_path.canonical(),
        "strings\\beacon.synthetic_en.strings"
    );
    assert!(matches!(
        &amb.candidates[0].origin,
        ResourceOrigin::LooseSource { entry_id, identity, .. }
            if *entry_id == loose_id && identity == &loose_identity
    ));
    assert!(matches!(
        &amb.candidates[1].origin,
        ResourceOrigin::ArchiveEntry {
            archive_id,
            archive_name,
            attach_index: 0,
            version: Ba2Version::V1,
            identity,
            ..
        } if *archive_id == id_zzz && archive_name == ARCHIVE_ZZZ && identity == &zzz_identity
    ));
    assert!(matches!(
        &amb.candidates[2].origin,
        ResourceOrigin::ArchiveEntry {
            archive_id,
            archive_name,
            attach_index: 1,
            version: Ba2Version::V8,
            identity,
            ..
        } if *archive_id == id_aaa && archive_name == ARCHIVE_AAA && identity == &aaa_identity
    ));

    for tie in [
        ArchiveTieOrder::FirstAttachedWins,
        ArchiveTieOrder::LastAttachedWins,
        ArchiveTieOrder::AmbiguousOnMultipleArchives,
    ] {
        let prov = set_standalone(
            &mut catalog,
            "r05-loose",
            1,
            StandaloneSourceOrder::LooseBeforeArchives,
            tie,
        );
        let table = load_found(&catalog, &req);
        let res = table.resource();
        assert_eq!(res.candidate_count, 3);
        assert_eq!(res.policy_provenance, prov);
        assert_eq!(res.stamp, catalog.current_stamp());
        assert_eq!(res.range.source_generation, loose_identity.generation());
        assert_eq!(res.range.source_instance_id, loose_identity.instance_id());
        assert_eq!(res.range.compression, EntryCompression::Uncompressed);
        assert_eq!(res.range.logical_len, loose_bytes.len() as u64);
        assert!(matches!(
            &res.origin,
            ResourceOrigin::LooseSource { entry_id, relative_path, identity }
                if *entry_id == loose_id
                    && relative_path.raw() == LOOSE_EN_PATH
                    && identity == &loose_identity
        ));
        let bound = table.bind(&catalog).unwrap();
        assert_unique(&bound, &table, &req, 10, b"loose-beacon-en-v1");
        assert_unique(&bound, &table, &req, 20, b"loose-only-signal");
        let raw_entry = bound
            .lookup(string_ref(&req.plugin, req.revision, req.kind, 30))
            .unwrap();
        let raw_val = raw_entry.entries.values().next().unwrap();
        assert_eq!(raw_val.bytes, b"\xfe\x80loose-raw");
        assert!(raw_val.as_utf8().is_err());
        assert_missing(&bound, &req, 40);
        assert_missing(&bound, &req, 50);
        assert_missing(&bound, &req, 99);
    }

    let prov_first = set_standalone(
        &mut catalog,
        "r05-arch-first",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::FirstAttachedWins,
    );
    let table_zzz = load_found(&catalog, &req);
    assert_archive_winner(&table_zzz, &catalog, &zzz_expect(0), 3, prov_first);
    let bound_zzz = table_zzz.bind(&catalog).unwrap();
    assert_unique(&bound_zzz, &table_zzz, &req, 10, b"archive-zzz-first-en");
    assert_unique(&bound_zzz, &table_zzz, &req, 20, b"");
    assert_unique(&bound_zzz, &table_zzz, &req, 40, b"zzz-only-marker");
    assert_missing(&bound_zzz, &req, 30);
    assert_missing(&bound_zzz, &req, 50);

    let prov_last = set_standalone(
        &mut catalog,
        "r05-arch-last",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::LastAttachedWins,
    );
    let table_aaa = load_found(&catalog, &req);
    assert_archive_winner(&table_aaa, &catalog, &aaa_expect(1), 3, prov_last);
    let bound_aaa = table_aaa.bind(&catalog).unwrap();
    assert_unique(&bound_aaa, &table_aaa, &req, 10, b"archive-aaa-second-en");
    assert_unique(&bound_aaa, &table_aaa, &req, 50, b"aaa-only-marker");
    assert_missing(&bound_aaa, &req, 20);
    assert_missing(&bound_aaa, &req, 40);

    set_standalone(
        &mut catalog,
        "r05-arch-ambig",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::AmbiguousOnMultipleArchives,
    );
    assert_ambiguous(
        &catalog,
        &req,
        AmbiguityReason::MultipleArchivesNotRanked,
        3,
    );

    catalog.reorder_archives(&[id_aaa, id_zzz]).unwrap();
    assert_eq!(
        catalog.attached_archive_names(),
        vec![ARCHIVE_AAA, ARCHIVE_ZZZ]
    );

    let prov_first_v2 = set_standalone(
        &mut catalog,
        "r05-arch-first",
        2,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::FirstAttachedWins,
    );
    let table_aaa_first = load_found(&catalog, &req);
    assert_archive_winner(&table_aaa_first, &catalog, &aaa_expect(0), 3, prov_first_v2);
    let bound_aaa_first = table_aaa_first.bind(&catalog).unwrap();
    assert_unique(
        &bound_aaa_first,
        &table_aaa_first,
        &req,
        10,
        b"archive-aaa-second-en",
    );
    assert_unique(
        &bound_aaa_first,
        &table_aaa_first,
        &req,
        50,
        b"aaa-only-marker",
    );
    assert_missing(&bound_aaa_first, &req, 40);

    let prov_last_v2 = set_standalone(
        &mut catalog,
        "r05-arch-last",
        2,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::LastAttachedWins,
    );
    let table_zzz_last = load_found(&catalog, &req);
    assert_archive_winner(&table_zzz_last, &catalog, &zzz_expect(1), 3, prov_last_v2);
    let bound_zzz_last = table_zzz_last.bind(&catalog).unwrap();
    assert_unique(
        &bound_zzz_last,
        &table_zzz_last,
        &req,
        10,
        b"archive-zzz-first-en",
    );
    assert_unique(
        &bound_zzz_last,
        &table_zzz_last,
        &req,
        40,
        b"zzz-only-marker",
    );
    assert_missing(&bound_zzz_last, &req, 50);

    for tie in [
        ArchiveTieOrder::FirstAttachedWins,
        ArchiveTieOrder::LastAttachedWins,
        ArchiveTieOrder::AmbiguousOnMultipleArchives,
    ] {
        set_standalone(
            &mut catalog,
            "r05-single-kind",
            1,
            StandaloneSourceOrder::RequireSingleSourceKind,
            tie,
        );
        assert_ambiguous(&catalog, &req, AmbiguityReason::UnrankedSourceKinds, 3);
    }

    assert!(catalog.remove_loose_source(loose_id));
    for order in [
        StandaloneSourceOrder::RequireSingleSourceKind,
        StandaloneSourceOrder::LooseBeforeArchives,
    ] {
        let p_first = set_standalone(
            &mut catalog,
            "r05-only-arch-first",
            1,
            order,
            ArchiveTieOrder::FirstAttachedWins,
        );
        let first = load_found(&catalog, &req);
        assert_archive_winner(&first, &catalog, &aaa_expect(0), 2, p_first);
        assert_unique(
            &first.bind(&catalog).unwrap(),
            &first,
            &req,
            10,
            b"archive-aaa-second-en",
        );

        let p_last = set_standalone(
            &mut catalog,
            "r05-only-arch-last",
            1,
            order,
            ArchiveTieOrder::LastAttachedWins,
        );
        let last = load_found(&catalog, &req);
        assert_archive_winner(&last, &catalog, &zzz_expect(1), 2, p_last);
        assert_unique(
            &last.bind(&catalog).unwrap(),
            &last,
            &req,
            10,
            b"archive-zzz-first-en",
        );

        set_standalone(
            &mut catalog,
            "r05-only-arch-ambig",
            1,
            order,
            ArchiveTieOrder::AmbiguousOnMultipleArchives,
        );
        assert_ambiguous(
            &catalog,
            &req,
            AmbiguityReason::MultipleArchivesNotRanked,
            2,
        );
    }

    assert!(catalog.detach_archive(id_zzz));
    let (loose_readded_id, _) = register_loose(
        &mut catalog,
        LOOSE_EN_PATH,
        LanguageScope::Any,
        102,
        loose_bytes,
    );
    let prov_sole = set_standalone(
        &mut catalog,
        "r05-sole-arch",
        1,
        StandaloneSourceOrder::ArchivesBeforeLoose,
        ArchiveTieOrder::AmbiguousOnMultipleArchives,
    );
    let sole_vs_loose = load_found(&catalog, &req);
    assert_archive_winner(&sole_vs_loose, &catalog, &aaa_expect(0), 2, prov_sole);
    assert_unique(
        &sole_vs_loose.bind(&catalog).unwrap(),
        &sole_vs_loose,
        &req,
        10,
        b"archive-aaa-second-en",
    );

    assert!(catalog.remove_loose_source(loose_readded_id));
    catalog.set_precedence_policy(PrecedencePolicy::UnknownNativeCkOrder);
    let uncontested = load_found(&catalog, &req);
    assert_archive_winner(
        &uncontested,
        &catalog,
        &aaa_expect(0),
        1,
        PolicyProvenance::SingleCandidateUncontested,
    );
    assert_unique(
        &uncontested.bind(&catalog).unwrap(),
        &uncontested,
        &req,
        10,
        b"archive-aaa-second-en",
    );
}
