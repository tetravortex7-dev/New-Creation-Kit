mod common;

use ck_fields::{ExtractLimits, SchemaRegistry, FALLOUT4_INTERNAL_VERSION};
use ck_format::FILE_FLAG_ESM;
use ck_keys::{
    FormNamespaceClass, KeyProfile, LocalFormNumber, SessionFormKey, SessionGeneration,
    StableFormKey,
};
use ck_prep::Config;
use ck_store::{
    build_registry_from_prep, FormEntry, FormHandle, FormTypeState, PluginIdx, PrepRegistryError,
    RegistryErrorKind, RegistryLimits, SlotTable, VersionChain, VersionHandle, RECORD_FLAG_DELETED,
    RECORD_FLAG_IGNORED,
};
use std::mem::size_of;

use common::{build_bundle, default_hedr, group, record, tes4_record, TestBundle, FOURCC_MISC};

#[allow(dead_code)]
struct LegacyFormEntry {
    handle: FormHandle,
    stable_key: StableFormKey,
    session_key: SessionFormKey,
    namespace_idx: PluginIdx,
    target_class: FormNamespaceClass,
    defining_plugin_idx: Option<PluginIdx>,
    type_state: FormTypeState,
    versions: Vec<VersionHandle>,
}

fn fixture() -> TestBundle {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(4, 0x900), &[], &[]);
    let records = [
        record(FOURCC_MISC, 0, 0x801, FALLOUT4_INTERNAL_VERSION, &[]),
        record(FOURCC_MISC, 0, 0x802, FALLOUT4_INTERNAL_VERSION, &[]),
        record(
            FOURCC_MISC,
            RECORD_FLAG_IGNORED,
            0x801,
            FALLOUT4_INTERNAL_VERSION,
            &[],
        ),
        record(FOURCC_MISC, 0, 0, FALLOUT4_INTERNAL_VERSION, &[]),
    ]
    .concat();
    base.extend_from_slice(&group(FOURCC_MISC.0, 0, &records));
    let mut patch = tes4_record(0, default_hedr(2, 0x900), &[(b"BASE.ESM\0", Some(0))], &[]);
    let overrides = [
        record(FOURCC_MISC, 0, 0x801, FALLOUT4_INTERNAL_VERSION, &[]),
        record(
            FOURCC_MISC,
            RECORD_FLAG_DELETED,
            0x801,
            FALLOUT4_INTERNAL_VERSION,
            &[],
        ),
    ]
    .concat();
    patch.extend_from_slice(&group(FOURCC_MISC.0, 0, &overrides));
    build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, true),
        ],
        SessionGeneration::new(912),
        KeyProfile::fallout4_candidate_conservative(),
    )
}

#[test]
fn physical_chain_promotes_only_for_real_contributions_and_keeps_order() {
    let bundle = fixture();
    let schema = SchemaRegistry::fallout4_proven();
    let mut prior = None;
    for workers in [1, 4] {
        let reg = bundle
            .build_registry(
                &schema,
                Config {
                    workers,
                    batch_size: if workers == 1 { 1 } else { 128 },
                    ..Config::default()
                },
                RegistryLimits::default(),
            )
            .registry;
        let chain = |local| {
            reg.form_by_stable_key(&StableFormKey::new(
                bundle.keys[0].clone(),
                LocalFormNumber::from_regular_24(local).unwrap(),
            ))
            .unwrap()
        };
        let single = chain(0x802);
        let layered = chain(0x801);
        assert_eq!(single.versions.heap_capacity(), 0);
        assert_eq!(single.versions.len(), 1);
        assert_eq!(single.contributions(), &[single.versions[0]]);
        assert_eq!(layered.versions.len(), 4);
        assert!(layered.versions.heap_capacity() >= 4);
        assert_eq!(&layered.versions[..], layered.contributions());
        assert_eq!(layered.versions.clone(), layered.versions);
        assert_eq!(reg.unkeyed_records_in_load_order().len(), 1);
        let observed = (&layered.versions)
            .into_iter()
            .map(|&h| {
                let ver = reg.version(h).unwrap();
                (
                    ver.plugin_idx,
                    ver.record_seq,
                    ver.raw_header.flags,
                    ver.stream_order,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            observed
                .iter()
                .map(|(p, s, f, _)| (*p, *s, *f))
                .collect::<Vec<_>>(),
            [
                (PluginIdx(0), 1, 0),
                (PluginIdx(0), 3, RECORD_FLAG_IGNORED),
                (PluginIdx(1), 1, 0),
                (PluginIdx(1), 2, RECORD_FLAG_DELETED)
            ]
        );
        assert!(observed.windows(2).all(|w| w[0].3 < w[1].3));
        if let Some((old, handle)) = prior.take() {
            assert_eq!(old, observed);
            assert!(reg.version(handle).is_err());
        } else {
            prior = Some((observed, layered.versions[0]));
        }
    }
    println!(
        "layout legacy_form={} inline_form={} legacy_slot={} inline_slot={} handle={} chain={}",
        size_of::<LegacyFormEntry>(),
        size_of::<FormEntry>(),
        SlotTable::<LegacyFormEntry>::slot_entry_size(),
        SlotTable::<FormEntry>::slot_entry_size(),
        size_of::<VersionHandle>(),
        size_of::<VersionChain>()
    );
}

#[test]
fn promotion_retains_actual_capacity_in_budget_and_version_limit() {
    let bundle = fixture();
    let schema = SchemaRegistry::fallout4_proven();
    let reg = bundle.build_registry_default(&schema);
    let exact = reg.memory().used_total_bytes();
    let bindings = bundle.bindings();
    let run = |limits| {
        build_registry_from_prep(
            &bundle.plan,
            &bundle.session,
            &bundle.trusted,
            &bindings,
            &schema,
            Config::default(),
            ExtractLimits::default(),
            limits,
        )
    };
    assert_eq!(
        run(RegistryLimits {
            max_total_memory_bytes: exact,
            ..RegistryLimits::default()
        })
        .unwrap()
        .registry
        .memory()
        .used_total_bytes(),
        exact
    );
    assert!(
        matches!(run(RegistryLimits { max_total_memory_bytes: exact - 1, ..RegistryLimits::default() })
        .unwrap_err(), PrepRegistryError::Registry(e) if matches!(e.kind, RegistryErrorKind::MemoryBudgetExceeded { .. }))
    );
    assert!(
        matches!(run(RegistryLimits { max_versions_per_form: 3, ..RegistryLimits::default() })
        .unwrap_err(), PrepRegistryError::Registry(e) if matches!(e.kind,
            RegistryErrorKind::VersionsPerFormLimitExceeded { count: 4, limit: 3 }))
    );
}
