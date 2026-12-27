mod common;

use ck_fields::{
    materialize_record, run_prep_fields, FieldStreamEvent, MaterializeBudget, OpaqueRetention,
    RecordFormIdFact, SchemaRegistry, SpanSpace, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID,
    FOURCC_LCTN,
};
use ck_format::{EndGroupEvent, GroupHeader, FILE_FLAG_ESM};
use ck_io::ByteSource;
use ck_keys::{
    KeyProfile, LocalFormNumber, ProvenanceKind, RawFormContext, SessionGeneration, StableFormKey,
};
use ck_masters::PluginSlotClass;
use ck_prep::Config as PrepConfig;
use ck_store::{
    ContributionKind, FormRegistryBuilder, PluginIngestState, RegistryErrorKind, RegistryLimits,
};

use common::{build_bundle, default_hedr, group, record, subrecord, tes4_record};

#[test]
fn defect1_incomplete_master_rejected_and_partial_ingest_never_claims_injection() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let base_rec = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"RealBaseLoc\0"),
    );
    base.extend_from_slice(&group(FOURCC_LCTN.0, 0, &base_rec));

    let mut patch = tes4_record(0, default_hedr(1, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let patch_override = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"PatchedLoc\0"),
    );
    patch.extend_from_slice(&group(FOURCC_LCTN.0, 0, &patch_override));

    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, false),
        ],
        SessionGeneration::new(500),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let bindings = bundle.bindings();
    let base_ctx = bindings[0].context();
    let patch_ctx = bindings[1].context();

    let mut tes4_only_budget = MaterializeBudget::new(64 * 1024);
    let mut base_tes4_owned = None;
    let _ = run_prep_fields(PrepConfig::default(), &schema, &[bindings[0]], |event| {
        if let FieldStreamEvent::Record { facts, .. } = event {
            if facts.record_seq == 0 {
                base_tes4_owned = Some(
                    materialize_record(
                        &facts,
                        OpaqueRetention::CopyWithinBudget,
                        &mut tes4_only_budget,
                    )
                    .unwrap(),
                );
                return Ok(false);
            }
        }
        Ok(true)
    });
    let base_tes4 = base_tes4_owned.expect("tes4 owned");

    let mut strict_builder = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    strict_builder.begin_plugin(base_ctx).unwrap();
    strict_builder
        .push_record_owned(base_ctx, base_tes4.clone(), 0)
        .unwrap();
    let incomplete_err = strict_builder.finish_plugin(base_ctx).unwrap_err();
    assert!(matches!(
        incomplete_err.kind,
        RegistryErrorKind::IncompletePluginStream {
            consumed_bytes,
            expected_bytes,
            ..
        } if consumed_bytes < expected_bytes
    ));
    assert!(strict_builder.is_poisoned());

    let mut partial_builder = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    partial_builder.begin_plugin(base_ctx).unwrap();
    partial_builder
        .push_record_owned(base_ctx, base_tes4, 0)
        .unwrap();
    partial_builder.finish_plugin_partial(base_ctx).unwrap();

    partial_builder.begin_plugin(patch_ctx).unwrap();
    run_prep_fields(PrepConfig::default(), &schema, &[bindings[1]], |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame, .. } => {
                partial_builder.push_begin_group(patch_ctx, frame).unwrap();
            }
            FieldStreamEvent::Record {
                position, facts, ..
            } => {
                partial_builder
                    .push_record_view(patch_ctx, &facts, position.event)
                    .unwrap();
            }
            FieldStreamEvent::EndGroup { event: eg, .. } => {
                partial_builder.push_end_group(patch_ctx, eg).unwrap();
            }
        }
        Ok(true)
    })
    .unwrap();
    partial_builder.finish_plugin(patch_ctx).unwrap();
    let reg = partial_builder.build().unwrap();

    assert_eq!(reg.plugins()[0].ingest_state, PluginIngestState::Partial);
    assert_eq!(reg.plugins()[1].ingest_state, PluginIngestState::Completed);
    assert_eq!(reg.stats().partial_plugin_count, 1);
    assert_eq!(reg.stats().ingested_plugin_count, 1);

    let key = StableFormKey::new(
        bundle.keys[0].clone(),
        LocalFormNumber::from_regular_24(0x801).unwrap(),
    );
    let form = reg.form_by_stable_key(&key).unwrap();
    let ver = reg.version(form.versions[0]).unwrap();
    assert_eq!(
        ver.contribution_kind,
        ContributionKind::UnverifiedForeignContribution
    );
    assert_eq!(ver.defining_plugin_idx, None);
    assert_eq!(
        ver.provenance_kind,
        ProvenanceKind::TargetPresenceUnverified
    );
}

#[test]
fn defect1_and_2_event_gap_seq_gap_and_forged_form_id_fact_rejected() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let rec = record(
        FOURCC_LCTN,
        0,
        0x0000_0801,
        FALLOUT4_INTERNAL_VERSION,
        &subrecord(FOURCC_EDID, b"CheckLoc\0"),
    );
    base.extend_from_slice(&group(FOURCC_LCTN.0, 0, &rec));

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(505),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven_with_experimental_lctn();
    let bindings = bundle.bindings();
    let ctx = bindings[0].context();

    let mut mat = MaterializeBudget::new(64 * 1024);
    let mut frames = Vec::new();
    let mut records = Vec::new();
    let mut ends = Vec::new();
    run_prep_fields(PrepConfig::default(), &schema, &bindings, |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame, .. } => frames.push(frame.clone()),
            FieldStreamEvent::Record {
                position, facts, ..
            } => {
                let owned = materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut mat)
                    .unwrap();
                records.push((position.event, owned));
            }
            FieldStreamEvent::EndGroup { event: eg, .. } => ends.push(eg),
        }
        Ok(true)
    })
    .unwrap();

    let mut b_event_gap = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_event_gap.begin_plugin(ctx).unwrap();
    let err = b_event_gap
        .push_record_owned(ctx, records[0].1.clone(), 5)
        .unwrap_err();
    assert!(matches!(
        err.kind,
        RegistryErrorKind::EventSequenceMismatch {
            expected: 0,
            actual: 5,
            ..
        }
    ));

    let mut b_seq_gap = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_seq_gap.begin_plugin(ctx).unwrap();
    b_seq_gap
        .push_record_owned(ctx, records[0].1.clone(), records[0].0)
        .unwrap();
    b_seq_gap.push_begin_group(ctx, &frames[0]).unwrap();
    let mut bad_seq = records[1].1.clone();
    bad_seq.record_seq = 2;
    let err = b_seq_gap
        .push_record_owned(ctx, bad_seq, records[1].0)
        .unwrap_err();
    assert!(matches!(
        err.kind,
        RegistryErrorKind::RecordSequenceGap {
            expected: 1,
            actual: 2,
            ..
        }
    ));

    let mut b_forged_fact = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_forged_fact.begin_plugin(ctx).unwrap();
    b_forged_fact
        .push_record_owned(ctx, records[0].1.clone(), records[0].0)
        .unwrap();
    b_forged_fact.push_begin_group(ctx, &frames[0]).unwrap();
    let mut forged = records[1].1.clone();
    if let RecordFormIdFact::Form(ref mut fact) = forged.form_id {
        let wrong_raw = ctx.resolver().make_raw_id(
            0x0000_0899,
            RawFormContext::record_definition(Some(FOURCC_LCTN), Some(1)),
        );
        fact.resolution = ctx.resolver().resolve_raw(&wrong_raw).unwrap();
        fact.session_key = fact
            .resolution
            .stable_key()
            .map(|k| ctx.resolver().stable_to_session(k).unwrap());
        fact.raw = wrong_raw;
    }
    let err = b_forged_fact
        .push_record_owned(ctx, forged, records[1].0)
        .unwrap_err();
    assert!(matches!(
        err.kind,
        RegistryErrorKind::FormIdFactMismatch { .. }
    ));

    let mut b_bad_space = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_bad_space.begin_plugin(ctx).unwrap();
    b_bad_space
        .push_record_owned(ctx, records[0].1.clone(), records[0].0)
        .unwrap();
    b_bad_space.push_begin_group(ctx, &frames[0]).unwrap();
    let mut bad_space = records[1].1.clone();
    bad_space.span_space = SpanSpace::DecodedBody {
        source_generation: bundle.sources[0].identity().generation(),
        source_instance: bundle.sources[0].identity().instance_id(),
        record_seq: 1,
    };
    let err = b_bad_space
        .push_record_owned(ctx, bad_space, records[1].0)
        .unwrap_err();
    assert!(matches!(
        err.kind,
        RegistryErrorKind::RecordSpanMismatch { .. }
    ));
    assert!(!ends.is_empty());
}

#[test]
fn defect3_plan_session_snapshot_divergences_rejected() {
    let base = tes4_record(FILE_FLAG_ESM, default_hedr(0, 0x900), &[], &[]);
    let patch = tes4_record(0, default_hedr(0, 0x900), &[(b"Base.esm\0", Some(0))], &[]);
    let bundle = build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, true),
        ],
        SessionGeneration::new(510),
        KeyProfile::fallout4_candidate_conservative(),
    );

    let mut bad_slot_class = bundle.plan.clone();
    bad_slot_class.ordered_plugins[1].role.slot_class = PluginSlotClass::Light;
    assert!(matches!(
        FormRegistryBuilder::new(
            &bad_slot_class,
            &bundle.session,
            &bundle.trusted,
            RegistryLimits::default()
        )
        .err()
        .unwrap()
        .kind,
        RegistryErrorKind::PluginBindingMismatch { .. }
    ));

    let mut bad_masters = bundle.plan.clone();
    bad_masters.ordered_plugins[1].masters.clear();
    assert!(matches!(
        FormRegistryBuilder::new(
            &bad_masters,
            &bundle.session,
            &bundle.trusted,
            RegistryLimits::default()
        )
        .err()
        .unwrap()
        .kind,
        RegistryErrorKind::PluginBindingMismatch { .. }
    ));

    let mut bad_active_flag = bundle.plan.clone();
    bad_active_flag.ordered_plugins[1].role.is_active = false;
    assert!(matches!(
        FormRegistryBuilder::new(
            &bad_active_flag,
            &bundle.session,
            &bundle.trusted,
            RegistryLimits::default()
        )
        .err()
        .unwrap()
        .kind,
        RegistryErrorKind::PluginBindingMismatch { .. }
    ));

    let mut bad_active_key = bundle.plan.clone();
    bad_active_key.active_plugin = Some(bundle.keys[0].clone());
    assert!(matches!(
        FormRegistryBuilder::new(
            &bad_active_key,
            &bundle.session,
            &bundle.trusted,
            RegistryLimits::default()
        )
        .err()
        .unwrap()
        .kind,
        RegistryErrorKind::PluginBindingMismatch { .. }
    ));

    let mut two_active = bundle.plan.clone();
    two_active.ordered_plugins[0].role.is_active = true;
    assert!(matches!(
        FormRegistryBuilder::new(
            &two_active,
            &bundle.session,
            &bundle.trusted,
            RegistryLimits::default()
        )
        .err()
        .unwrap()
        .kind,
        RegistryErrorKind::PluginBindingMismatch { .. }
    ));
}

#[test]
fn defect4_physical_group_spans_parent_resolver_and_end_event_validation() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let rec = record(FOURCC_LCTN, 0, 0x0000_0801, FALLOUT4_INTERNAL_VERSION, &[]);
    let g_parent = group(0x0000_0801u32.to_le_bytes(), 6, &rec);
    base.extend_from_slice(&g_parent);

    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(520),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven();
    let bindings = bundle.bindings();
    let ctx = bindings[0].context();

    let mut mat = MaterializeBudget::new(64 * 1024);
    let mut frame = None;
    let mut recs = Vec::new();
    let mut end_ev = None;
    run_prep_fields(PrepConfig::default(), &schema, &bindings, |event| {
        match event {
            FieldStreamEvent::BeginGroup { frame: f, .. } => frame = Some(f.clone()),
            FieldStreamEvent::Record {
                position, facts, ..
            } => {
                recs.push((
                    position.event,
                    materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut mat)
                        .unwrap(),
                ));
            }
            FieldStreamEvent::EndGroup { event: eg, .. } => end_ev = Some(eg),
        }
        Ok(true)
    })
    .unwrap();
    let frame = frame.unwrap();
    let end_ev = end_ev.unwrap();

    let mut b_bad_span = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_bad_span.begin_plugin(ctx).unwrap();
    b_bad_span
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    let mut bad_frame = frame.clone();
    bad_frame.total_span.len += 4;
    assert!(matches!(
        b_bad_span
            .push_begin_group(ctx, &bad_frame)
            .unwrap_err()
            .kind,
        RegistryErrorKind::GroupNestingMismatch { .. }
    ));

    let mut b_bad_parent = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_bad_parent.begin_plugin(ctx).unwrap();
    b_bad_parent
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    let mut forged_parent = frame.clone();
    if let Some(ref mut pf) = forged_parent.parent_form_id {
        let wrong_raw = ctx.resolver().make_raw_id(
            0x0000_0899,
            RawFormContext::field_reference(
                Some(ck_format::FOURCC_GRUP),
                None,
                None,
                Some(forged_parent.header_span.offset + 8),
            ),
        );
        pf.resolution = ctx.resolver().resolve_raw(&wrong_raw).unwrap();
        pf.raw = wrong_raw;
    }
    assert!(matches!(
        b_bad_parent
            .push_begin_group(ctx, &forged_parent)
            .unwrap_err()
            .kind,
        RegistryErrorKind::GroupNestingMismatch { .. }
    ));

    let mut b_early_close = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_early_close.begin_plugin(ctx).unwrap();
    b_early_close
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_early_close.push_begin_group(ctx, &frame).unwrap();
    assert!(matches!(
        b_early_close.push_end_group(ctx, end_ev).unwrap_err().kind,
        RegistryErrorKind::GroupNestingMismatch { .. }
    ));

    let mut b_bad_end_meta = FormRegistryBuilder::new(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        RegistryLimits::default(),
    )
    .unwrap();
    b_bad_end_meta.begin_plugin(ctx).unwrap();
    b_bad_end_meta
        .push_record_owned(ctx, recs[0].1.clone(), recs[0].0)
        .unwrap();
    b_bad_end_meta.push_begin_group(ctx, &frame).unwrap();
    b_bad_end_meta
        .push_record_owned(ctx, recs[1].1.clone(), recs[1].0)
        .unwrap();
    let forged_end = EndGroupEvent {
        header: GroupHeader {
            size: end_ev.header.size,
            label: [0xFF; 4],
            group_type_raw: end_ev.header.group_type_raw,
            tail: end_ev.header.tail,
        },
        ..end_ev
    };
    assert!(matches!(
        b_bad_end_meta
            .push_end_group(ctx, forged_end)
            .unwrap_err()
            .kind,
        RegistryErrorKind::GroupNestingMismatch { .. }
    ));
}

#[test]
fn public_view_and_owned_reject_forged_ancestor_with_matching_parent() {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    let rec = record(FOURCC_LCTN, 0, 0x801, FALLOUT4_INTERNAL_VERSION, &[]);
    let inner = group(0x801u32.to_le_bytes(), 6, &rec);
    base.extend_from_slice(&group(FOURCC_LCTN.0, 0, &inner));
    let bundle = build_bundle(
        &[("Base.esm", 1, &base, false)],
        SessionGeneration::new(521),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let schema = SchemaRegistry::fallout4_proven();
    let bindings = bundle.bindings();
    let ctx = bindings[0].context();
    for owned in [false, true] {
        let mut builder = FormRegistryBuilder::new(
            &bundle.plan,
            &bundle.session,
            &bundle.trusted,
            RegistryLimits::default(),
        )
        .unwrap();
        builder.begin_plugin(ctx).unwrap();
        run_prep_fields(PrepConfig::default(), &schema, &bindings, |event| {
            match event {
                FieldStreamEvent::BeginGroup { frame, .. } => {
                    builder.push_begin_group(ctx, frame).unwrap();
                }
                FieldStreamEvent::Record {
                    position, facts, ..
                } if facts.record_seq == 0 => {
                    builder
                        .push_record_view(ctx, &facts, position.event)
                        .unwrap();
                }
                FieldStreamEvent::Record {
                    position, facts, ..
                } => {
                    assert_eq!(facts.group_path.len(), 2);
                    let result = if owned {
                        let mut forged = materialize_record(
                            &facts,
                            OpaqueRetention::CopyWithinBudget,
                            &mut MaterializeBudget::new(64 * 1024),
                        )
                        .unwrap();
                        forged.group_path[0].header.tail[0] ^= 1;
                        builder.push_record_owned(ctx, forged, position.event)
                    } else {
                        let mut path = facts.group_path.to_vec();
                        path[0].header.tail[0] ^= 1;
                        let forged = ck_fields::RecordFactsView {
                            group_path: &path,
                            ..facts
                        };
                        builder.push_record_view(ctx, &forged, position.event)
                    };
                    assert!(matches!(
                        result.unwrap_err().kind,
                        RegistryErrorKind::GroupNestingMismatch { .. }
                    ));
                }
                FieldStreamEvent::EndGroup { .. } => {}
            }
            Ok(true)
        })
        .unwrap();
        assert!(builder.is_poisoned());
    }
}
