mod common;

use ck_fields::{
    ExtractLimits, MaterializeBudget, OpaqueRetention, SchemaRegistry, FALLOUT4_INTERNAL_VERSION,
    FOURCC_EDID, FOURCC_LCTN,
};
use ck_format::FILE_FLAG_ESM;
use ck_keys::{KeyProfile, SessionGeneration};
use ck_prep::Config as PrepConfig;
use ck_store::{
    build_registry_from_prep, FieldRetentionPolicy, FormHandle, FormRegistryBuilder, GroupHandle,
    HandleError, HandleKind, HandleSlotState, PrepRegistryError, RegistryErrorKind, RegistryLimits,
    SlotGeneration, SlotTable, VersionHandle,
};

use common::{build_bundle, default_hedr, group, record, subrecord, tes4_record};

#[test]
fn handles_reject_cross_session_cross_store_zero_generation_and_out_of_range() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let lctn = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"HandleLoc\0"),
    );
    base.extend_from_slice(&group(FOURCC_LCTN.0, 0, &lctn));

    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let bundle_1 = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(300),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg_1a = bundle_1.build_registry_default(&schema);
    let reg_1b = bundle_1.build_registry_default(&schema);

    let bundle_2 = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(301),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg_2 = bundle_2.build_registry_default(&schema);

    let fh_1a = reg_1a.forms_in_encounter_order()[0];
    let vh_1a = reg_1a.versions_in_load_order()[0];
    let gh_1a = reg_1a.groups_in_load_order()[0];
    let sk_1a = reg_1a.form(fh_1a).unwrap().session_key;

    assert_eq!(
        reg_1b.form(fh_1a),
        Err(HandleError::StoreInstanceMismatch {
            kind: HandleKind::Form,
            expected: reg_1b.store_id(),
            actual: reg_1a.store_id(),
        })
    );
    assert_eq!(
        reg_1b.version(vh_1a),
        Err(HandleError::StoreInstanceMismatch {
            kind: HandleKind::Version,
            expected: reg_1b.store_id(),
            actual: reg_1a.store_id(),
        })
    );
    assert_eq!(
        reg_1b.group(gh_1a),
        Err(HandleError::StoreInstanceMismatch {
            kind: HandleKind::Group,
            expected: reg_1b.store_id(),
            actual: reg_1a.store_id(),
        })
    );

    assert_eq!(
        reg_2.form(fh_1a),
        Err(HandleError::SessionGenerationMismatch {
            kind: HandleKind::Form,
            expected: SessionGeneration::new(301),
            actual: SessionGeneration::new(300),
        })
    );
    assert!(matches!(
        reg_2.form_handle_by_session_key(sk_1a),
        Err(err) if matches!(
            err.kind,
            RegistryErrorKind::SessionGenerationMismatch {
                expected,
                actual,
            } if expected == SessionGeneration::new(301) && actual == SessionGeneration::new(300)
        )
    ));

    let zero_gen_fh = FormHandle::from_raw_parts(
        reg_1a.store_id(),
        reg_1a.session_generation(),
        0,
        SlotGeneration::INVALID,
    );
    assert_eq!(
        reg_1a.form(zero_gen_fh),
        Err(HandleError::InvalidGeneration {
            kind: HandleKind::Form,
            slot_index: 0,
        })
    );

    let oob_vh = VersionHandle::from_raw_parts(
        reg_1a.store_id(),
        reg_1a.session_generation(),
        99,
        SlotGeneration::FIRST,
    );
    assert_eq!(
        reg_1a.version(oob_vh),
        Err(HandleError::SlotOutOfRange {
            kind: HandleKind::Version,
            slot_index: 99,
            slot_count: 1,
        })
    );

    let stale_gh = GroupHandle::from_raw_parts(
        reg_1a.store_id(),
        reg_1a.session_generation(),
        0,
        SlotGeneration::new(2),
    );
    assert_eq!(
        reg_1a.group(stale_gh),
        Err(HandleError::StaleGeneration {
            kind: HandleKind::Group,
            slot_index: 0,
            expected: SlotGeneration::FIRST,
            actual: SlotGeneration::new(2),
        })
    );
}

#[test]
fn slot_table_stale_reuse_and_generation_exhaustion_retires_slot_permanently() {
    let base = tes4_record(FILE_FLAG_ESM, default_hedr(0, 0x900), &[], &[]);
    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(310),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let reg = bundle.build_registry_default(&SchemaRegistry::fallout4_proven());
    let store_id = reg.store_id();
    let sess_gen = reg.session_generation();

    let mut table: SlotTable<&'static str> = SlotTable::new(HandleKind::Form, store_id, sess_gen);
    let h1 = table.allocate("alpha").unwrap();
    assert_eq!(table.get(h1), Ok(&"alpha"));
    assert_eq!(
        table.slot_state(h1.slot_index()),
        Some(HandleSlotState::Occupied)
    );

    let (removed, state) = table.remove(h1).unwrap();
    assert_eq!(removed, "alpha");
    assert_eq!(state, HandleSlotState::Vacant);
    assert_eq!(
        table.get(h1),
        Err(HandleError::SlotVacant {
            kind: HandleKind::Form,
            slot_index: 0,
        })
    );

    let h2 = table.allocate("beta").unwrap();
    assert_eq!(h2.slot_index(), h1.slot_index());
    assert_eq!(h2.slot_generation(), SlotGeneration::new(2));
    assert_eq!(table.get(h2), Ok(&"beta"));
    assert_eq!(
        table.get(h1),
        Err(HandleError::StaleGeneration {
            kind: HandleKind::Form,
            slot_index: 0,
            expected: SlotGeneration::new(2),
            actual: SlotGeneration::FIRST,
        })
    );

    let mut max_table: SlotTable<u32> = SlotTable::with_initial_generation(
        HandleKind::Form,
        store_id,
        sess_gen,
        SlotGeneration::MAX,
    )
    .unwrap();
    let h_max = max_table.allocate(42).unwrap();
    assert_eq!(h_max.slot_index(), 0);
    assert_eq!(h_max.slot_generation(), SlotGeneration::MAX);

    let (val, retired_state) = max_table.remove(h_max).unwrap();
    assert_eq!(val, 42);
    assert_eq!(retired_state, HandleSlotState::Retired);
    assert_eq!(max_table.retired_count(), 1);
    assert_eq!(max_table.vacant_count(), 0);
    assert_eq!(max_table.slot_state(0), Some(HandleSlotState::Retired));
    assert_eq!(
        max_table.get(h_max),
        Err(HandleError::SlotRetired {
            kind: HandleKind::Form,
            slot_index: 0,
        })
    );

    let h_next = max_table.allocate(99).unwrap();
    assert_eq!(h_next.slot_index(), 1);
    assert_eq!(max_table.get(h_next), Ok(&99));
}

#[test]
fn limits_and_memory_budgets_fail_closed_and_poison_builder() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(3, 0x900), &[], &[]);
    let r1 = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"LocOneLongEditorId\0"),
    );
    let r2 = record(
        FOURCC_LCTN,
        0,
        0x0000_0802,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"LocTwoLongEditorId\0"),
    );
    let r3 = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"LocOneDuplicate\0"),
    );
    let nested = group(
        0x0000_0801u32.to_le_bytes(),
        6,
        &[r1.as_slice(), r2.as_slice(), r3.as_slice()].concat(),
    );
    base.extend_from_slice(&group(FOURCC_LCTN.0, 0, &nested));

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(320),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let bindings = bundle.bindings();

    let test_limit = |limits: RegistryLimits| {
        build_registry_from_prep(
            &bundle.plan,
            &bundle.session,
            &bundle.trusted,
            &bindings,
            &schema,
            PrepConfig::default(),
            ExtractLimits::default(),
            limits,
        )
    };

    assert!(matches!(
        test_limit(RegistryLimits { max_plugins: 0, ..RegistryLimits::default() }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::PluginLimitExceeded { .. })
    ));
    assert!(matches!(
        test_limit(RegistryLimits { max_forms: 1, ..RegistryLimits::default() }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::FormLimitExceeded { .. })
    ));
    assert!(matches!(
        test_limit(RegistryLimits { max_versions: 2, ..RegistryLimits::default() }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::VersionLimitExceeded { .. })
    ));
    assert!(matches!(
        test_limit(RegistryLimits { max_versions_per_form: 1, ..RegistryLimits::default() }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::VersionsPerFormLimitExceeded { .. })
    ));
    assert!(matches!(
        test_limit(RegistryLimits { max_groups: 1, ..RegistryLimits::default() }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::GroupLimitExceeded { .. })
    ));
    assert!(matches!(
        test_limit(RegistryLimits { max_group_depth: 1, ..RegistryLimits::default() }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::GroupDepthLimitExceeded { .. })
    ));
    assert!(matches!(
        test_limit(RegistryLimits { max_edid_bytes_total: 10, ..RegistryLimits::default() }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::EdidBudgetExceeded { .. })
    ));
    assert!(matches!(
        test_limit(RegistryLimits { max_total_memory_bytes: 128, ..RegistryLimits::default() }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::MemoryBudgetExceeded { .. })
    ));
    assert!(matches!(
        test_limit(RegistryLimits {
            field_retention: FieldRetentionPolicy::RetainOwnedFields {
                opaque_retention: OpaqueRetention::CopyWithinBudget,
                materialize_budget: MaterializeBudget::new(4),
            },
            ..RegistryLimits::default()
        }),
        Err(PrepRegistryError::Registry(err)) if matches!(err.kind, RegistryErrorKind::Field(_))
    ));

    let mut builder = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[0])
        .unwrap();
    let err = builder.finish_plugin(ctx).unwrap_err();
    assert!(matches!(err.kind, RegistryErrorKind::NoActivePlugin));
    assert!(builder.is_poisoned());
    let build_err = builder.build().unwrap_err();
    assert!(matches!(build_err.kind, RegistryErrorKind::BuilderPoisoned));

    let mut unkeyed_base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let null_rec = record(FOURCC_LCTN, 0, 0x0000_0000, FALLOUT4_INTERNAL_VERSION, &[]);
    unkeyed_base.extend_from_slice(&group(FOURCC_LCTN.0, 0, &null_rec));
    let unkeyed_bundle = build_bundle(
        &[("Base.esm", 1, &unkeyed_base, false)],
        SessionGeneration::new(321),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let unkeyed_bindings = unkeyed_bundle.bindings();
    let unkeyed_err = build_registry_from_prep(
        &unkeyed_bundle.plan,
        &unkeyed_bundle.session,
        &unkeyed_bundle.trusted,
        &unkeyed_bindings,
        &SchemaRegistry::fallout4_proven(),
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits {
            max_unkeyed_records: 0,
            ..RegistryLimits::default()
        },
    )
    .unwrap_err();
    assert!(matches!(
        unkeyed_err,
        PrepRegistryError::Registry(err)
            if matches!(err.kind, RegistryErrorKind::UnkeyedRecordLimitExceeded { .. })
    ));
}
