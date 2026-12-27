mod common;

use std::collections::HashMap;

use ck_fields::{ExtractLimits, SchemaRegistry, FALLOUT4_INTERNAL_VERSION};
use ck_format::{FourCc, FILE_FLAG_ESL, FILE_FLAG_ESM};
use ck_keys::{
    FormNamespaceClass, KeyProfile, LocalFormNumber, SessionFormKey, SessionGeneration,
    StableFormKey,
};
use ck_masters::{parse_plugin_key, NamePolicyVersion};
use ck_prep::Config;
use ck_store::{
    build_registry_from_prep, FormRegistry, PrepRegistryError, RegistryErrorKind, RegistryLimits,
    RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED,
};

use common::{build_bundle, default_hedr, group, record, tes4_record, TestBundle, FOURCC_MISC};

fn plugin(flags: u32, masters: &[(&[u8], Option<u64>)], records: &[(u32, u32)]) -> Vec<u8> {
    let mut bytes = tes4_record(
        flags,
        default_hedr(records.len() as u32, 0x900),
        masters,
        &[],
    );
    let data = records
        .iter()
        .flat_map(|&(id, flags)| record(FOURCC_MISC, flags, id, FALLOUT4_INTERNAL_VERSION, &[]))
        .collect::<Vec<_>>();
    bytes.extend_from_slice(&group(FOURCC_MISC.0, 0, &data));
    bytes
}

fn fixture() -> TestBundle {
    let mut records = (0..1024u32)
        .map(|i| (0x800 + ((i * 513) % 1024), 0))
        .collect::<Vec<_>>();
    records.extend([
        (0xFFFFFF, 0),
        (0x800000, RECORD_FLAG_IGNORED),
        (0x400000, RECORD_FLAG_DELETED),
        (0x801, 0),
        (0, 0),
        (0x03000800, 0),
    ]);
    let base = plugin(FILE_FLAG_ESM, &[], &records);
    let light = plugin(
        FILE_FLAG_ESM | FILE_FLAG_ESL,
        &[(b"BASE.ESM\0", Some(0))],
        &[
            (0x01000801, 0),
            (0x01000FFF, 0),
            (0x801, 0),
            (0x999, 0),
            (0x90000, 0),
        ],
    );
    let patch = plugin(
        0,
        &[(b"Base.esm\0", Some(0)), (b"LIGHT.ESL\0", Some(0))],
        &[
            (0x801, RECORD_FLAG_DELETED),
            (0x01000801, RECORD_FLAG_IGNORED),
            (0x01000FFF, 0),
            (0x999, 0),
            (0x02000801, 0),
            (0x02FFFFFF, 0),
            (0xFF000801, 0),
        ],
    );
    build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Light.esl", 2, &light, false),
            ("Patch.esp", 3, &patch, true),
        ],
        SessionGeneration::new(982),
        KeyProfile::fallout4_candidate_conservative(),
    )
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

fn assert_oracle(reg: &FormRegistry) {
    let oracle: HashMap<_, _> = reg
        .forms_in_encounter_order()
        .iter()
        .map(|&h| (reg.form(h).unwrap().session_key, h))
        .collect();
    assert_eq!(oracle.len(), reg.stats().form_count);
    for (&key, &h) in &oracle {
        assert_eq!(reg.form_handle_by_session_key(key).unwrap(), Some(h));
        let form = reg.form(h).unwrap();
        assert_eq!(reg.form_handle_by_stable_key(&form.stable_key), Some(h));
        assert_eq!(reg.form_by_session_key(key).unwrap().unwrap().handle, h);
    }
    for class in [FormNamespaceClass::Regular, FormNamespaceClass::Light] {
        for slot in [0, 1, 2, 3, 255, 4095, u16::MAX] {
            for local in [
                1, 0x7FF, 0x800, 0x801, 0x999, 0xFFF, 0x1000, 0x400000, 0xFFFFFF,
            ] {
                let key = SessionFormKey::from_parts(
                    reg.session_generation(),
                    class,
                    slot,
                    LocalFormNumber::from_regular_24(local).unwrap(),
                );
                assert_eq!(
                    reg.form_handle_by_session_key(key).unwrap(),
                    oracle.get(&key).copied()
                );
            }
        }
    }
    let key = SessionFormKey::from_parts(
        reg.session_generation().checked_next().unwrap(),
        FormNamespaceClass::Regular,
        0,
        LocalFormNumber::from_regular_24(0x801).unwrap(),
    );
    assert!(matches!(
        reg.form_handle_by_session_key(key).unwrap_err().kind,
        RegistryErrorKind::SessionGenerationMismatch { .. }
    ));
    let alias = StableFormKey::new(
        parse_plugin_key(b"BASE.ESM", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap(),
        LocalFormNumber::from_regular_24(0x801).unwrap(),
    );
    let regular = reg.form_by_stable_key(&alias).unwrap();
    assert_eq!(regular.versions.len(), 4);
    let light = StableFormKey::new(
        parse_plugin_key(b"LIGHT.ESL", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap(),
        LocalFormNumber::from_light_12(0x801).unwrap(),
    );
    let light = reg.form_by_stable_key(&light).unwrap();
    assert_ne!(light.handle, regular.handle);
    assert_eq!(light.versions.len(), 2);
    assert_ne!(light.session_key.class(), regular.session_key.class());
    let mut expected = reg.forms_in_encounter_order().to_vec();
    expected.sort_by_key(|&h| &reg.form(h).unwrap().stable_key);
    assert_eq!(reg.forms_in_canonical_key_order(), expected);
    assert_eq!(reg.forms_by_type_canonical(FourCc(*b"MISC")), expected);
}

#[test]
fn indexed_registry_matches_map_oracle_order_roles_and_budget_boundaries() {
    let bundle = fixture();
    let registry = run(&bundle, RegistryLimits::default()).unwrap();
    assert_oracle(&registry);
    assert_eq!(registry.stats().unkeyed_record_count, 3);
    assert!(registry.stats().form_count > 1024);
    let exact = registry.memory().used_total_bytes();
    let bounded = run(
        &bundle,
        RegistryLimits {
            max_total_memory_bytes: exact,
            ..RegistryLimits::default()
        },
    )
    .unwrap();
    assert_oracle(&bounded);
    assert_eq!(registry.stats(), bounded.stats());
    for (&a, &b) in registry
        .versions_in_load_order()
        .iter()
        .zip(bounded.versions_in_load_order())
    {
        let a = registry.version(a).unwrap();
        let b = bounded.version(b).unwrap();
        assert_eq!(
            (
                a.raw_header,
                a.header_span,
                a.payload_span,
                a.stream_order,
                a.record_seq,
                a.plugin_idx
            ),
            (
                b.raw_header,
                b.header_span,
                b.payload_span,
                b.stream_order,
                b.record_seq,
                b.plugin_idx
            )
        );
        assert_eq!(
            registry.form(a.form_handle).unwrap().stable_key,
            bounded.form(b.form_handle).unwrap().stable_key
        );
    }
    assert!(
        matches!(run(&bundle, RegistryLimits { max_total_memory_bytes: exact - 1, ..RegistryLimits::default() }).unwrap_err(), PrepRegistryError::Registry(e) if matches!(e.kind, RegistryErrorKind::MemoryBudgetExceeded { .. }))
    );
}
