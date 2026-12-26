mod common;

use std::sync::atomic::Ordering;

use ck_fields::{
    materialize_record, reconstruct_body_from_owned, run_prep_fields, ExtractLimits,
    FieldStreamEvent, MaterializeBudget, OpaqueRetention, SchemaRegistry, SpanSpace,
    FALLOUT4_INTERNAL_VERSION, FOURCC_EDID, FOURCC_LCTN,
};
use ck_format::{FourCc, FILE_FLAG_ESM};
use ck_io::{ByteSource, ImmutabilityGuarantee, SourceError, SourceIdentity, StaleReason};
use ck_keys::{KeyProfile, KeySession, LocalFormNumber, SessionGeneration, StableFormKey};
use ck_prep::Config as PrepConfig;
use ck_store::{
    build_registry_from_prep, FieldRetentionPolicy, FormRegistry, FormRegistryBuilder,
    PrepRegistryError, RegistryErrorKind, RegistryLimits,
};

use common::{
    build_bundle, compressed_record, default_hedr, group, record_with_meta, subrecord,
    subrecord_xxxx, tes4_record, FOURCC_MISC,
};

struct FlakyValidationSource {
    inner: ck_io::MemorySource,
    fail_at_call: std::sync::atomic::AtomicUsize,
    validate_calls: std::sync::atomic::AtomicUsize,
}

impl ByteSource for FlakyValidationSource {
    fn len(&self) -> u64 {
        self.inner.len()
    }

    fn identity(&self) -> &SourceIdentity {
        self.inner.identity()
    }

    fn guarantee(&self) -> ImmutabilityGuarantee {
        self.inner.guarantee()
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        self.inner.read_some_at(offset, dst)
    }

    fn validate_handle(&self) -> Result<(), SourceError> {
        let n = self.validate_calls.fetch_add(1, Ordering::SeqCst);
        let fail_at = self.fail_at_call.load(Ordering::SeqCst);
        if n >= fail_at {
            return Err(SourceError::StaleSource {
                reason: StaleReason::ObjectIdentityChanged,
                generation: self.inner.identity().generation(),
            });
        }
        self.inner.validate_handle()
    }

    fn validate_path_target(&self) -> Result<(), SourceError> {
        self.inner.validate_path_target()
    }
}

fn assert_registries_deeply_equivalent(a: &FormRegistry, b: &FormRegistry) {
    assert_ne!(a.store_id(), b.store_id());
    assert_eq!(a.session_instance_id(), b.session_instance_id());
    assert_eq!(a.session_generation(), b.session_generation());
    assert_eq!(a.plan_snapshot_id(), b.plan_snapshot_id());
    assert_eq!(a.active_plugin_idx(), b.active_plugin_idx());
    assert_eq!(a.stats(), b.stats());
    assert_eq!(a.record_types(), b.record_types());
    assert_eq!(a.edid_exact_keys_sorted(), b.edid_exact_keys_sorted());
    assert_eq!(
        a.parent_keys_with_child_groups(),
        b.parent_keys_with_child_groups()
    );
    assert_eq!(
        a.orphan_parent_groups().len(),
        b.orphan_parent_groups().len()
    );
    assert_eq!(
        a.unresolved_parent_groups().len(),
        b.unresolved_parent_groups().len()
    );
    assert_eq!(a.empty_edid_versions().len(), b.empty_edid_versions().len());

    assert_eq!(a.plugins().len(), b.plugins().len());
    for (pa, pb) in a.plugins().iter().zip(b.plugins().iter()) {
        assert_eq!(pa.idx, pb.idx);
        assert_eq!(pa.plan_index, pb.plan_index);
        assert_eq!(pa.key, pb.key);
        assert_eq!(pa.revision, pb.revision);
        assert_eq!(pa.source_identity, pb.source_identity);
        assert_eq!(pa.slot, pb.slot);
        assert_eq!(pa.role, pb.role);
        assert_eq!(pa.header_flags, pb.header_flags);
        assert_eq!(pa.hedr, pb.hedr);
        assert_eq!(pa.file_localized, pb.file_localized);
        assert_eq!(pa.ingest_state, pb.ingest_state);
        assert_eq!(pa.tes4, pb.tes4);
        assert_eq!(pa.root_groups.len(), pb.root_groups.len());
        assert_eq!(pa.all_groups.len(), pb.all_groups.len());
        assert_eq!(pa.versions.len(), pb.versions.len());
        assert_eq!(pa.unkeyed_records.len(), pb.unkeyed_records.len());
    }

    let groups_a = a.groups_in_load_order();
    let groups_b = b.groups_in_load_order();
    assert_eq!(groups_a.len(), groups_b.len());
    for (&ga, &gb) in groups_a.iter().zip(groups_b.iter()) {
        let na = a.group(ga).unwrap();
        let nb = b.group(gb).unwrap();
        assert_eq!(na.plugin_idx, nb.plugin_idx);
        assert_eq!(na.load_order_index, nb.load_order_index);
        assert_eq!(na.stream_order, nb.stream_order);
        assert_eq!(na.file_order, nb.file_order);
        assert_eq!(na.group_id, nb.group_id);
        assert_eq!(na.depth, nb.depth);
        assert_eq!(na.header_span, nb.header_span);
        assert_eq!(na.total_span, nb.total_span);
        assert_eq!(na.header, nb.header);
        assert_eq!(na.label_kind, nb.label_kind);
        assert_eq!(na.parent_target, nb.parent_target);
        assert_eq!(na.children.len(), nb.children.len());
        let path_a: Vec<u64> = a
            .group_path(ga)
            .unwrap()
            .into_iter()
            .map(|h| a.group(h).unwrap().group_id)
            .collect();
        let path_b: Vec<u64> = b
            .group_path(gb)
            .unwrap()
            .into_iter()
            .map(|h| b.group(h).unwrap().group_id)
            .collect();
        assert_eq!(path_a, path_b);
    }

    let forms_enc_a: Vec<(StableFormKey, ck_keys::SessionFormKey, usize)> = a
        .forms_in_encounter_order()
        .iter()
        .map(|&fh| {
            let f = a.form(fh).unwrap();
            (f.stable_key.clone(), f.session_key, f.versions.len())
        })
        .collect();
    let forms_enc_b: Vec<(StableFormKey, ck_keys::SessionFormKey, usize)> = b
        .forms_in_encounter_order()
        .iter()
        .map(|&fh| {
            let f = b.form(fh).unwrap();
            (f.stable_key.clone(), f.session_key, f.versions.len())
        })
        .collect();
    assert_eq!(forms_enc_a, forms_enc_b);

    let forms_canon_a: Vec<StableFormKey> = a
        .forms_in_canonical_key_order()
        .iter()
        .map(|&fh| a.form(fh).unwrap().stable_key.clone())
        .collect();
    let forms_canon_b: Vec<StableFormKey> = b
        .forms_in_canonical_key_order()
        .iter()
        .map(|&fh| b.form(fh).unwrap().stable_key.clone())
        .collect();
    assert_eq!(forms_canon_a, forms_canon_b);

    for &ty in a.record_types() {
        let va: Vec<u64> = a
            .versions_by_type(ty)
            .iter()
            .map(|&vh| a.version(vh).unwrap().stream_order)
            .collect();
        let vb: Vec<u64> = b
            .versions_by_type(ty)
            .iter()
            .map(|&vh| b.version(vh).unwrap().stream_order)
            .collect();
        assert_eq!(va, vb);
        let fa: Vec<StableFormKey> = a
            .forms_by_type(ty)
            .iter()
            .map(|&fh| a.form(fh).unwrap().stable_key.clone())
            .collect();
        let fb: Vec<StableFormKey> = b
            .forms_by_type(ty)
            .iter()
            .map(|&fh| b.form(fh).unwrap().stable_key.clone())
            .collect();
        assert_eq!(fa, fb);
    }

    let vers_a = a.versions_in_load_order();
    let vers_b = b.versions_in_load_order();
    assert_eq!(vers_a.len(), vers_b.len());
    for (&va_h, &vb_h) in vers_a.iter().zip(vers_b.iter()) {
        let va = a.version(va_h).unwrap();
        let vb = b.version(vb_h).unwrap();
        assert_eq!(
            a.form(va.form_handle).unwrap().stable_key,
            b.form(vb.form_handle).unwrap().stable_key
        );
        assert_eq!(
            a.form(va.form_handle).unwrap().session_key,
            b.form(vb.form_handle).unwrap().session_key
        );
        assert_eq!(va.plugin_idx, vb.plugin_idx);
        assert_eq!(va.load_order_index, vb.load_order_index);
        assert_eq!(va.stream_order, vb.stream_order);
        assert_eq!(va.file_event_index, vb.file_event_index);
        assert_eq!(va.record_seq, vb.record_seq);
        assert_eq!(va.raw_header, vb.raw_header);
        assert_eq!(va.header_span, vb.header_span);
        assert_eq!(va.payload_span, vb.payload_span);
        assert_eq!(va.is_compressed, vb.is_compressed);
        assert_eq!(va.span_space, vb.span_space);
        assert_eq!(va.namespace_idx, vb.namespace_idx);
        assert_eq!(va.defining_plugin_idx, vb.defining_plugin_idx);
        assert_eq!(va.relation, vb.relation);
        assert_eq!(va.target_class, vb.target_class);
        assert_eq!(va.provenance_kind, vb.provenance_kind);
        assert_eq!(
            a.version_provenance(va_h).unwrap(),
            b.version_provenance(vb_h).unwrap()
        );
        assert_eq!(va.parse_state, vb.parse_state);
        assert_eq!(va.remap_safety, vb.remap_safety);
        assert_eq!(va.editor_ids, vb.editor_ids);
        let gpa: Vec<u64> = a
            .version_group_path(va_h)
            .unwrap()
            .into_iter()
            .map(|h| a.group(h).unwrap().group_id)
            .collect();
        let gpb: Vec<u64> = b
            .version_group_path(vb_h)
            .unwrap()
            .into_iter()
            .map(|h| b.group(h).unwrap().group_id)
            .collect();
        assert_eq!(gpa, gpb);
    }
}

fn snapshot_registry_facts(
    reg: &FormRegistry,
) -> Vec<(StableFormKey, FourCc, u32, u64, Option<Vec<u8>>)> {
    reg.versions_in_load_order()
        .iter()
        .map(|&vh| {
            let v = reg.version(vh).unwrap();
            let f = reg.form(v.form_handle).unwrap();
            (
                f.stable_key.clone(),
                v.record_type(),
                v.raw_header.flags,
                v.record_seq,
                v.editor_id().map(|e| e.raw_bytes().to_vec()),
            )
        })
        .collect()
}

#[test]
fn prep_pipeline_w1_vs_w4_exact_facts_compressed_xxxx_and_owned_roundtrip() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(3, 0x900), &[], &[]);
    let body_xxxx = [
        subrecord(FOURCC_EDID, b"CompressedXxxxLoc\0"),
        subrecord_xxxx(FourCc(*b"FULL"), 0, b"ExtendedPayloadBytes1234567890"),
    ]
    .concat();
    let rec_comp = compressed_record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &body_xxxx,
    );
    let rec_meta = record_with_meta(
        FOURCC_LCTN,
        0x0000_0800,
        0x0000_0802,
        0x2233,
        0x4455,
        FALLOUT4_INTERNAL_VERSION,
        0x7788,
        &subrecord(FOURCC_EDID, b"ExactHeaderLoc\0"),
    );
    let rec_opaque = record_with_meta(
        FOURCC_MISC,
        0x8000_0000,
        0x0000_0803,
        0x1111,
        0x2222,
        FALLOUT4_INTERNAL_VERSION,
        0x3333,
        &subrecord(FOURCC_EDID, b"OpaqueMisc\0"),
    );
    base.extend_from_slice(&group(
        FOURCC_LCTN.0,
        0,
        &[rec_comp.as_slice(), rec_meta.as_slice()].concat(),
    ));
    base.extend_from_slice(&group(FOURCC_MISC.0, 0, &rec_opaque));

    let bundle = build_bundle(
        &[("Base.esm", 77, &base, false)],
        SessionGeneration::new(400),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();

    let mut cfg_w1 = PrepConfig::default();
    cfg_w1.workers = 1;
    let mut cfg_w4 = PrepConfig::default();
    cfg_w4.workers = 4;

    let reg_w1 = bundle
        .build_registry(&schema, cfg_w1, RegistryLimits::default())
        .registry;
    let reg_w4 = bundle
        .build_registry(&schema, cfg_w4, RegistryLimits::default())
        .registry;

    assert_registries_deeply_equivalent(&reg_w1, &reg_w4);
    assert_eq!(
        snapshot_registry_facts(&reg_w1),
        snapshot_registry_facts(&reg_w4)
    );
    assert_eq!(reg_w1.stats().version_count, 3);
    assert_eq!(reg_w1.stats().group_count, 2);

    let key_comp = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x801).unwrap(),
    );
    let v_comp = reg_w1
        .version(reg_w1.form_by_stable_key(&key_comp).unwrap().versions[0])
        .unwrap();
    assert!(v_comp.is_compressed);
    assert!(v_comp.raw_flags().is_file_compressed_bit());
    assert!(matches!(
        v_comp.span_space,
        SpanSpace::DecodedBody { record_seq: 1, .. }
    ));
    assert_eq!(
        v_comp.editor_id().unwrap().text_bytes(),
        b"CompressedXxxxLoc"
    );
    assert!(v_comp.retained_fields().is_none());

    let key_meta = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x802).unwrap(),
    );
    let v_meta = reg_w1
        .version(reg_w1.form_by_stable_key(&key_meta).unwrap().versions[0])
        .unwrap();
    assert_eq!(v_meta.raw_header.timestamp, 0x2233);
    assert_eq!(v_meta.raw_header.version_control_info, 0x4455);
    assert_eq!(
        v_meta.raw_header.internal_version,
        FALLOUT4_INTERNAL_VERSION
    );
    assert_eq!(v_meta.raw_header.unknown, 0x7788);
    assert!(!v_meta.is_compressed);
    assert!(matches!(v_meta.span_space, SpanSpace::SourceFile { .. }));

    let key_opaque = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x803).unwrap(),
    );
    let v_opaque = reg_w1
        .version(reg_w1.form_by_stable_key(&key_opaque).unwrap().versions[0])
        .unwrap();
    assert_eq!(v_opaque.raw_flags().unknown_bits(), 0x8000_0000);
    assert!(v_opaque.editor_id().is_none());

    let owned_limits = RegistryLimits {
        field_retention: FieldRetentionPolicy::RetainOwnedFields {
            opaque_retention: OpaqueRetention::CopyWithinBudget,
            materialize_budget: MaterializeBudget::new(64 * 1024),
        },
        ..RegistryLimits::default()
    };
    let reg_retained = bundle
        .build_registry(&schema, PrepConfig::default(), owned_limits)
        .registry;
    let v_comp_ret = reg_retained
        .version(reg_retained.form_by_stable_key(&key_comp).unwrap().versions[0])
        .unwrap();
    let retained_owned = v_comp_ret.retained_fields().expect("retained owned fields");
    let reconstructed = reconstruct_body_from_owned(retained_owned).expect("reconstruct body");
    assert_eq!(reconstructed, body_xxxx);

    let bindings = bundle.bindings();
    let ctx = bindings[0].context();
    let mut owned_builder =
        FormRegistryBuilder::new(&bundle.plan, &bundle.session, &bundle.trusted, owned_limits)
            .unwrap();
    owned_builder.begin_plugin(ctx).unwrap();
    let mut mat_budget = MaterializeBudget::new(64 * 1024);
    run_prep_fields(PrepConfig::default(), &schema, &bindings, |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame, .. } => {
                owned_builder.push_begin_group(ctx, frame).unwrap();
            }
            FieldStreamEvent::Record {
                position, facts, ..
            } => {
                let owned =
                    materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut mat_budget)
                        .unwrap();
                owned_builder
                    .push_record_owned(ctx, owned, position.event)
                    .unwrap();
            }
            FieldStreamEvent::EndGroup { event: eg, .. } => {
                owned_builder.push_end_group(ctx, eg).unwrap();
            }
        }
        Ok(true)
    })
    .unwrap();
    owned_builder.finish_plugin(ctx).unwrap();
    let reg_direct_owned = owned_builder.build().unwrap();
    assert_eq!(
        snapshot_registry_facts(&reg_w1),
        snapshot_registry_facts(&reg_direct_owned)
    );
}

#[test]
fn source_binding_session_identity_order_and_stale_source_fail_closed() {
    let base = tes4_record(FILE_FLAG_ESM, default_hedr(0, 0x900), &[], &[]);
    let patch = tes4_record(0, default_hedr(0, 0x900), &[(b"Base.esm\0", Some(0))], &[]);

    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, false),
        ],
        SessionGeneration::new(410),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven();

    let other_session_same_gen = KeySession::build(
        &bundle.plan,
        SessionGeneration::new(410),
        KeyProfile::fallout4_candidate_conservative(),
    )
    .unwrap();
    let err = FormRegistryBuilder::new(
        &bundle.plan,
        &other_session_same_gen,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .err()
    .expect("must reject different KeySession instance even with equal SessionGeneration");
    assert!(matches!(
        err.kind,
        RegistryErrorKind::SessionIdentityMismatch { .. }
    ));

    let swapped_source = common::memory_source(base.clone(), 99999);
    assert!(bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[0], &swapped_source)
        .is_err());

    let mut reversed_bindings = bundle.bindings();
    reversed_bindings.reverse();
    let order_err = build_registry_from_prep(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &reversed_bindings,
        &schema,
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits::default(),
    )
    .unwrap_err();
    assert!(matches!(
        order_err,
        PrepRegistryError::Registry(err) if matches!(err.kind, RegistryErrorKind::PluginBindingMismatch { .. })
    ));

    let flaky = FlakyValidationSource {
        inner: common::memory_source(base.clone(), 7777),
        fail_at_call: std::sync::atomic::AtomicUsize::new(usize::MAX),
        validate_calls: std::sync::atomic::AtomicUsize::new(0),
    };
    let snap = ck_fields::inspect_plugin_source(
        &flaky,
        b"Base.esm",
        Some(ck_masters::SourceRevision(1)),
        ck_format::Limits::load_lab_default(),
    )
    .unwrap();
    let catalog = ck_masters::PluginCatalog::build(
        vec![snap.to_catalog_candidate()],
        ck_masters::NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let selection = ck_masters::PluginSelection::from_names([b"Base.esm".as_slice()]);
    let policy = ck_masters::MasterPolicy::default();
    let plan = ck_masters::resolve_standalone(&catalog, &selection, &policy).unwrap();
    let session = KeySession::build(
        &plan,
        SessionGeneration::new(411),
        KeyProfile::fallout4_candidate_conservative(),
    )
    .unwrap();
    let trusted =
        ck_fields::TrustedPlanSnapshot::build(&plan, &session, policy.mast_nul_policy, &[snap])
            .unwrap();
    let binding = trusted
        .bind_source(&session, &plan.ordered_plugins[0].key, &flaky)
        .unwrap();

    flaky.validate_calls.store(0, Ordering::SeqCst);
    flaky.fail_at_call.store(usize::MAX, Ordering::SeqCst);
    build_registry_from_prep(
        &plan,
        &session,
        &trusted,
        &[binding],
        &schema,
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits::default(),
    )
    .unwrap();
    let total_validates = flaky.validate_calls.load(Ordering::SeqCst);
    assert!(total_validates >= 2);

    flaky.validate_calls.store(0, Ordering::SeqCst);
    flaky
        .fail_at_call
        .store(total_validates - 1, Ordering::SeqCst);
    let post_stale_err = build_registry_from_prep(
        &plan,
        &session,
        &trusted,
        &[binding],
        &schema,
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits::default(),
    )
    .unwrap_err();
    assert!(matches!(
        post_stale_err,
        PrepRegistryError::Registry(err)
            if matches!(err.kind, RegistryErrorKind::Source(SourceError::StaleSource { .. }))
    ));

    flaky.validate_calls.store(0, Ordering::SeqCst);
    flaky.fail_at_call.store(0, Ordering::SeqCst);
    let pre_stale_err = build_registry_from_prep(
        &plan,
        &session,
        &trusted,
        &[binding],
        &schema,
        PrepConfig::default(),
        ExtractLimits::default(),
        RegistryLimits::default(),
    )
    .unwrap_err();
    assert!(matches!(
        pre_stale_err,
        PrepRegistryError::Registry(err)
            if matches!(err.kind, RegistryErrorKind::Source(SourceError::StaleSource { .. }))
    ));
}
