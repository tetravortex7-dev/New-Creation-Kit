mod common;

use ck_fields::{
    inspect_plugin_source, ExtractLimits, SchemaRegistry, TrustedPlanSnapshot,
    FALLOUT4_INTERNAL_VERSION, FOURCC_LCTN,
};
use ck_format::{FourCc, Limits, FILE_FLAG_ESL, FILE_FLAG_ESM};
use ck_keys::{KeyProfile, KeySession, SessionGeneration, StableFormKey};
use ck_masters::{
    parse_plugin_key, resolve_standalone, MasterPolicy, NamePolicyVersion, PluginCatalog,
    PluginSelection, SelectionEntry, SourceRevision,
};
use ck_prep::Config;
use ck_store::{
    build_registry_from_prep, FormRegistry, PrepRegistryError, RegistryErrorKind, RegistryLimits,
};

use common::{default_hedr, group, memory_source, record, tes4_record, TestBundle, FOURCC_MISC};

fn plugin(flags: u32, masters: &[(&[u8], Option<u64>)], ids: &[(FourCc, u32)]) -> Vec<u8> {
    let mut bytes = tes4_record(flags, default_hedr(ids.len() as u32, 0x900), masters, &[]);
    for &(kind, id) in ids {
        bytes.extend_from_slice(&group(
            kind.0,
            0,
            &record(kind, 0, id, FALLOUT4_INTERNAL_VERSION, &[]),
        ));
    }
    bytes
}

fn build_with_policy(
    plugins: &[(&str, &[u8])],
    name_policy: NamePolicyVersion,
    generation: u64,
) -> TestBundle {
    let policy = MasterPolicy::default().with_name_policy(name_policy);
    let mut sources = Vec::new();
    let mut snapshots = Vec::new();
    let mut keys = Vec::new();
    let mut entries = Vec::new();
    for (idx, &(name, bytes)) in plugins.iter().enumerate() {
        let source = memory_source(bytes.to_vec(), 3000 + idx as u64);
        let snapshot = inspect_plugin_source(
            &source,
            name.as_bytes(),
            Some(SourceRevision(1)),
            Limits::load_lab_default(),
        )
        .unwrap();
        keys.push(parse_plugin_key(name.as_bytes(), name_policy).unwrap());
        sources.push(source);
        snapshots.push(snapshot);
        entries.push(SelectionEntry {
            raw_name: name.as_bytes().to_vec(),
            is_active: false,
        });
    }
    let catalog = PluginCatalog::build(
        snapshots.iter().map(|s| s.to_catalog_candidate()).collect(),
        name_policy,
    )
    .unwrap();
    let plan = resolve_standalone(&catalog, &PluginSelection::new(entries), &policy).unwrap();
    let session = KeySession::build(
        &plan,
        SessionGeneration::new(generation),
        KeyProfile::fallout4_candidate_conservative(),
    )
    .unwrap();
    let trusted =
        TrustedPlanSnapshot::build(&plan, &session, policy.mast_nul_policy, &snapshots).unwrap();
    TestBundle {
        sources,
        snapshots,
        plan,
        session,
        trusted,
        keys,
    }
}

fn fixture(name_policy: NamePolicyVersion, swapped: bool) -> TestBundle {
    let (base_mast, light_mast): (&[u8], &[u8]) = match name_policy {
        NamePolicyVersion::AsciiCaseInsensitiveV1 => (b"ZETA.ESM\0", b"BETA.ESL\0"),
        NamePolicyVersion::ExactAsciiV1 => (b"zeta.esm\0", b"Beta.esl\0"),
    };
    let base = plugin(
        FILE_FLAG_ESM,
        &[],
        &[
            (FOURCC_MISC, 0x00FFFFFF),
            (FOURCC_LCTN, 0x801),
            (FOURCC_MISC, 0x3001),
            (FOURCC_MISC, 0x00A00001),
            (FOURCC_LCTN, 0),
            (FOURCC_MISC, 0x03000800),
        ],
    );
    let light = plugin(
        FILE_FLAG_ESM | FILE_FLAG_ESL,
        &[(base_mast, Some(0))],
        &[
            (FOURCC_MISC, 0x01000FFF),
            (FOURCC_LCTN, 0x801),
            (FOURCC_MISC, 0x999),
            (FOURCC_MISC, 0x01000801),
            (FOURCC_MISC, 0x01000810),
        ],
    );
    let alpha = plugin(
        0,
        &[(base_mast, Some(0)), (light_mast, Some(0))],
        &[
            (FOURCC_LCTN, 0x0200D00D),
            (FOURCC_MISC, 0x00000999),
            (FOURCC_LCTN, 0x01000FFF),
            (FOURCC_MISC, 0x02000801),
            (FOURCC_MISC, 0x02FFFFFF),
        ],
    );
    let gamma = plugin(
        0,
        &[(base_mast, Some(0)), (light_mast, Some(0))],
        &[
            (FOURCC_MISC, 0x02000801),
            (FOURCC_LCTN, 0x02010000),
            (FOURCC_MISC, 0x01000801),
        ],
    );
    let order = if swapped {
        [
            ("zeta.esm", base.as_slice()),
            ("Beta.esl", light.as_slice()),
            ("Gamma.esp", gamma.as_slice()),
            ("alpha.esp", alpha.as_slice()),
        ]
    } else {
        [
            ("zeta.esm", base.as_slice()),
            ("Beta.esl", light.as_slice()),
            ("alpha.esp", alpha.as_slice()),
            ("Gamma.esp", gamma.as_slice()),
        ]
    };
    build_with_policy(&order, name_policy, 970 + u64::from(swapped))
}

fn run(bundle: &TestBundle, limits: RegistryLimits) -> Result<FormRegistry, PrepRegistryError> {
    Ok(build_registry_from_prep(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bundle.bindings(),
        &SchemaRegistry::fallout4_proven(),
        Config {
            workers: 4,
            batch_size: 128,
            ..Config::default()
        },
        ExtractLimits::default(),
        limits,
    )?
    .registry)
}

fn keys(registry: &FormRegistry) -> Vec<StableFormKey> {
    registry
        .forms_in_canonical_key_order()
        .iter()
        .map(|&h| registry.form(h).unwrap().stable_key.clone())
        .collect()
}

fn oracle(registry: &FormRegistry) {
    let encounter = registry.forms_in_encounter_order();
    let mut expected = encounter.to_vec();
    expected.sort_by(|a, b| {
        registry
            .form(*a)
            .unwrap()
            .stable_key
            .cmp(&registry.form(*b).unwrap().stable_key)
    });
    assert_eq!(registry.forms_in_canonical_key_order(), expected);
    for &ty in registry.record_types() {
        let mut expected = registry.forms_by_type(ty).to_vec();
        expected.sort_by(|a, b| {
            registry
                .form(*a)
                .unwrap()
                .stable_key
                .cmp(&registry.form(*b).unwrap().stable_key)
        });
        assert_eq!(registry.forms_by_type_canonical(ty), expected);
    }
    assert!(keys(registry).windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn numeric_sort_matches_stable_ord_with_aliases_light_and_regular_sparse_keys_and_permuted_load_order(
) {
    for policy in [
        NamePolicyVersion::AsciiCaseInsensitiveV1,
        NamePolicyVersion::ExactAsciiV1,
    ] {
        let a = run(&fixture(policy, false), RegistryLimits::default()).unwrap();
        let b = run(&fixture(policy, true), RegistryLimits::default()).unwrap();
        for registry in [&a, &b] {
            oracle(registry);
            assert_eq!(registry.stats().version_count, 17);
            assert_eq!(registry.stats().unkeyed_record_count, 2);
            let canonical = keys(registry);
            let first = canonical.first().unwrap();
            let expected_first = if policy == NamePolicyVersion::ExactAsciiV1 {
                "Beta.esl"
            } else {
                "alpha.esp"
            };
            assert_eq!(first.namespace().canonical_name(), expected_first);
            assert_eq!(first.namespace().policy(), policy);
            assert!(canonical.iter().any(|k| k.local().raw() == 0xFFFFFF));
            assert!(canonical.iter().any(|k| k.local().raw() == 0xFFF));
            assert!(canonical.iter().any(|k| k.local().raw() == 0x999));
        }
        assert_eq!(keys(&a), keys(&b));
        assert_ne!(
            a.forms_in_encounter_order()
                .iter()
                .map(|&h| a.form(h).unwrap().stable_key.clone())
                .collect::<Vec<_>>(),
            b.forms_in_encounter_order()
                .iter()
                .map(|&h| b.form(h).unwrap().stable_key.clone())
                .collect::<Vec<_>>()
        );
        assert!(b.form(a.forms_in_canonical_key_order()[0]).is_err());
    }
}

#[test]
fn exact_budget_falls_back_without_changing_canonical_or_physical_order() {
    let bundle = fixture(NamePolicyVersion::AsciiCaseInsensitiveV1, false);
    let registry = run(&bundle, RegistryLimits::default()).unwrap();
    let exact = registry.memory().used_total_bytes();
    let fallback = run(
        &bundle,
        RegistryLimits {
            max_total_memory_bytes: exact,
            ..RegistryLimits::default()
        },
    )
    .unwrap();
    oracle(&registry);
    oracle(&fallback);
    assert_eq!(keys(&registry), keys(&fallback));
    assert_eq!(registry.stats(), fallback.stats());
    assert_eq!(fallback.memory().used_total_bytes(), exact);
    for (&a, &b) in registry
        .versions_in_load_order()
        .iter()
        .zip(fallback.versions_in_load_order())
    {
        let a = registry.version(a).unwrap();
        let b = fallback.version(b).unwrap();
        assert_eq!(
            (
                a.raw_header,
                a.header_span,
                a.payload_span,
                a.plugin_idx,
                a.stream_order,
                a.record_seq
            ),
            (
                b.raw_header,
                b.header_span,
                b.payload_span,
                b.plugin_idx,
                b.stream_order,
                b.record_seq
            )
        );
        assert_eq!(
            registry.form(a.form_handle).unwrap().stable_key,
            fallback.form(b.form_handle).unwrap().stable_key
        );
    }
    assert!(
        matches!(run(&bundle, RegistryLimits { max_total_memory_bytes: exact - 1, ..RegistryLimits::default() }).unwrap_err(),
        PrepRegistryError::Registry(e) if matches!(e.kind, RegistryErrorKind::MemoryBudgetExceeded { .. }))
    );
}
