mod common;

use std::collections::{BTreeMap, HashSet};

use ck_fields::{ExtractLimits, SchemaRegistry, FALLOUT4_INTERNAL_VERSION, FOURCC_LCTN};
use ck_format::{FourCc, FILE_FLAG_ESM};
use ck_keys::{KeyProfile, LocalFormNumber, SessionGeneration, StableFormKey};
use ck_prep::Config;
use ck_store::{
    build_registry_from_prep, ContributionKind, FormHandle, FormRegistry, FormTypeState,
    PrepRegistryError, RegistryErrorKind, RegistryLimits, VersionHandle, RECORD_FLAG_DELETED,
    RECORD_FLAG_IGNORED,
};

use common::{build_bundle, default_hedr, group, record, tes4_record, TestBundle, FOURCC_MISC};

fn type_plugin(
    flags: u32,
    masters: &[(&[u8], Option<u64>)],
    records: &[(FourCc, u32, u32)],
) -> Vec<u8> {
    let mut out = tes4_record(
        flags,
        default_hedr(records.len() as u32, 0x900),
        masters,
        &[],
    );
    for &(kind, raw_id, record_flags) in records {
        out.extend_from_slice(&group(
            kind.0,
            0,
            &record(kind, record_flags, raw_id, FALLOUT4_INTERNAL_VERSION, &[]),
        ));
    }
    out
}

fn fixture() -> TestBundle {
    let base = type_plugin(
        FILE_FLAG_ESM,
        &[],
        &[
            (FOURCC_LCTN, 0x803, 0),
            (FOURCC_MISC, 0x801, 0),
            (FOURCC_LCTN, 0x802, RECORD_FLAG_IGNORED),
            (FOURCC_MISC, 0x801, RECORD_FLAG_DELETED),
        ],
    );
    let patch = type_plugin(
        0,
        &[(b"BASE.ESM\0", Some(0))],
        &[
            (FOURCC_MISC, 0x803, 0),
            (FOURCC_LCTN, 0x803, 0),
            (FOURCC_MISC, 0x803, RECORD_FLAG_IGNORED),
            (FOURCC_LCTN, 0x801, 0),
            (FOURCC_LCTN, 0x801, RECORD_FLAG_DELETED),
            (FOURCC_MISC, 0x899, 0),
            (FOURCC_LCTN, 0x899, 0),
            (FOURCC_MISC, 0x899, 0),
            (FOURCC_MISC, 0x01000801, 0),
        ],
    );
    build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, true),
        ],
        SessionGeneration::new(951),
        KeyProfile::fallout4_candidate_conservative(),
    )
}

fn assert_reference_indexes(reg: &FormRegistry) {
    let mut reference =
        BTreeMap::<[u8; 4], (Vec<VersionHandle>, Vec<FormHandle>, HashSet<FormHandle>)>::new();
    let mut distinct_by_form = BTreeMap::<FormHandle, Vec<FourCc>>::new();
    for &vh in reg.versions_in_load_order() {
        let ver = reg.version(vh).unwrap();
        let typ = ver.record_type();
        let (versions, forms, seen) = reference.entry(typ.0).or_default();
        versions.push(vh);
        if seen.insert(ver.form_handle) {
            forms.push(ver.form_handle);
            distinct_by_form
                .entry(ver.form_handle)
                .or_default()
                .push(typ);
        }
    }
    assert_eq!(
        reg.record_types(),
        reference.keys().copied().map(FourCc).collect::<Vec<_>>()
    );
    for (typ, (versions, forms, _)) in reference {
        let typ = FourCc(typ);
        assert_eq!(reg.versions_by_type(typ), versions);
        assert_eq!(reg.forms_by_type(typ), forms);
        let mut canonical = forms.clone();
        canonical.sort_by(|a, b| {
            reg.form(*a)
                .unwrap()
                .stable_key
                .cmp(&reg.form(*b).unwrap().stable_key)
        });
        assert_eq!(reg.forms_by_type_canonical(typ), canonical);
    }
    for (fh, distinct) in distinct_by_form {
        let state = &reg.form(fh).unwrap().type_state;
        if distinct.len() == 1 {
            assert_eq!(*state, FormTypeState::Uniform(distinct[0]));
        } else {
            assert_eq!(
                *state,
                FormTypeState::Conflicting {
                    first_type: distinct[0],
                    distinct_types: distinct,
                }
            );
        }
    }
}

#[test]
fn first_and_secondary_type_membership_matches_full_reference_for_aliases_and_layers() {
    let bundle = fixture();
    for workers in [1, 4] {
        let reg = bundle
            .build_registry(
                &SchemaRegistry::fallout4_proven(),
                Config {
                    workers,
                    batch_size: if workers == 1 { 1 } else { 128 },
                    ..Config::default()
                },
                RegistryLimits::default(),
            )
            .registry;
        assert_eq!(reg.stats().version_count, 13);
        assert_eq!(reg.stats().form_count, 5);
        assert_reference_indexes(&reg);
        let local_ids = |kind| {
            reg.forms_by_type(kind)
                .iter()
                .map(|&h| reg.form(h).unwrap().stable_key.local().raw())
                .collect::<Vec<_>>()
        };
        assert_eq!(local_ids(FOURCC_LCTN), [0x803, 0x802, 0x801, 0x899]);
        assert_eq!(local_ids(FOURCC_MISC), [0x801, 0x803, 0x899, 0x801]);
        let injected = StableFormKey::new(
            bundle.keys[0].clone(),
            LocalFormNumber::from_regular_24(0x899).unwrap(),
        );
        let form = reg.form_by_stable_key(&injected).unwrap();
        assert_eq!(
            reg.version(form.versions[0]).unwrap().contribution_kind,
            ContributionKind::InjectedDefinition
        );
        assert_eq!(form.versions.len(), 3);
        let collision = StableFormKey::new(
            bundle.keys[0].clone(),
            LocalFormNumber::from_regular_24(0x803).unwrap(),
        );
        let form = reg.form_by_stable_key(&collision).unwrap();
        assert_eq!(form.versions.len(), 4);
        assert!(matches!(
            reg.version(form.versions[2]).unwrap().contribution_kind,
            ContributionKind::DuplicateInSamePlugin { .. }
        ));
    }
}

fn many_types() -> TestBundle {
    let types: Vec<FourCc> = (0..1024)
        .map(|i| {
            let spelling = format!("T{i:03X}");
            FourCc(spelling.as_bytes().try_into().unwrap())
        })
        .collect();
    let mut records: Vec<_> = types.iter().map(|&typ| (typ, 0x801, 0)).collect();
    records.extend(
        types
            .iter()
            .rev()
            .map(|&typ| (typ, 0x801, RECORD_FLAG_IGNORED)),
    );
    let base = type_plugin(FILE_FLAG_ESM, &[], &records);
    build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(952),
        KeyProfile::fallout4_candidate_conservative(),
    )
}

#[test]
fn many_distinct_types_and_revisits_use_same_order_and_fail_closed_at_limits() {
    let bundle = many_types();
    let schema = SchemaRegistry::fallout4_proven();
    let bindings = bundle.bindings();
    let run = |limits| {
        build_registry_from_prep(
            &bundle.plan,
            &bundle.session,
            &bundle.trusted,
            &bindings,
            &schema,
            Config {
                workers: 4,
                batch_size: 128,
                ..Config::default()
            },
            ExtractLimits::default(),
            limits,
        )
    };
    let registry = run(RegistryLimits::default()).unwrap().registry;
    assert_eq!(registry.stats().form_count, 1);
    assert_eq!(registry.stats().version_count, 2048);
    assert_eq!(registry.record_types().len(), 1024);
    for &typ in registry.record_types() {
        assert_eq!(registry.forms_by_type(typ).len(), 1);
        assert_eq!(registry.versions_by_type(typ).len(), 2);
    }
    assert_reference_indexes(&registry);
    let exact = registry.memory().used_total_bytes();
    assert_eq!(
        run(RegistryLimits {
            max_total_memory_bytes: exact,
            max_versions_per_form: 2048,
            ..RegistryLimits::default()
        })
        .unwrap()
        .registry
        .memory()
        .used_total_bytes(),
        exact
    );
    assert!(
        matches!(run(RegistryLimits { max_total_memory_bytes: exact - 1, ..RegistryLimits::default() }).unwrap_err(), PrepRegistryError::Registry(e) if matches!(e.kind, RegistryErrorKind::MemoryBudgetExceeded { .. }))
    );
    assert!(
        matches!(run(RegistryLimits { max_versions_per_form: 2047, ..RegistryLimits::default() }).unwrap_err(), PrepRegistryError::Registry(e) if matches!(e.kind, RegistryErrorKind::VersionsPerFormLimitExceeded { count: 2048, limit: 2047 }))
    );
}
