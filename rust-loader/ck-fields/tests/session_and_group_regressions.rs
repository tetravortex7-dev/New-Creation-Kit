mod common;

use ck_decode::{DecodeLimits, RecordDecoder, VerifiedRecordEnvelope};
use ck_fields::{
    extract_record_view, run_prep_fields_with_session, ExtractLimits, FieldError, FieldErrorKind,
    FieldStreamEvent, GroupFrame, PrepFieldsError, SchemaRegistry, FALLOUT4_INTERNAL_VERSION,
    FOURCC_EDID, FOURCC_LCTN,
};
use ck_format::{
    walk_plugin, ByteSpan, GroupHeader, GroupLabelKind, Limits, SubrecordPolicy, WalkEvent,
    FILE_FLAG_ESL, FILE_FLAG_ESM,
};
use ck_keys::{KeyProfile, KeySession, SessionGeneration};
use ck_prep::{Config, Position, Session as PrepSession};

#[test]
fn equal_generation_sessions_with_different_profile_or_master_and_mixed_bindings_are_rejected() {
    let base_reg = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let base_light = common::tes4_record(
        FILE_FLAG_ESM | FILE_FLAG_ESL,
        common::default_hedr(0, 0x800),
        &[],
        &[],
    );
    let mod_bytes = common::tes4_record(
        0,
        common::default_hedr(0, 0x800),
        &[(b"Base.esm\0", Some(0))],
        &[],
    );

    let b1 = common::build_bundle(
        &[("Base.esm", 1, &base_reg), ("Mod.esp", 2, &mod_bytes)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );

    let other_profile_session = KeySession::build(
        &b1.plan,
        SessionGeneration::new(1),
        KeyProfile::fallout4_confirmed_external(0x001),
    )
    .unwrap();
    assert_eq!(other_profile_session.generation(), b1.session.generation());
    assert_ne!(
        other_profile_session.instance_id(),
        b1.session.instance_id()
    );
    let err_profile = b1
        .trusted
        .plugin_context(&other_profile_session, &b1.keys[1])
        .err()
        .expect("equal generation with different profile must fail");
    assert_eq!(
        err_profile.kind,
        FieldErrorKind::SessionIdentityMismatch {
            expected: b1.session.instance_id(),
            actual: other_profile_session.instance_id(),
        }
    );

    let b_light_master = common::build_bundle(
        &[("Base.esm", 1, &base_light), ("Mod.esp", 2, &mod_bytes)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let err_master_session = b1
        .trusted
        .plugin_context(&b_light_master.session, &b1.keys[1])
        .err()
        .expect("equal generation with different target master class must fail");
    assert_eq!(
        err_master_session.kind,
        FieldErrorKind::SessionIdentityMismatch {
            expected: b1.session.instance_id(),
            actual: b_light_master.session.instance_id(),
        }
    );

    let bind_a = b1
        .trusted
        .bind_source(&b1.session, &b1.keys[0], &b1.sources[0])
        .unwrap();
    let bind_b = b_light_master
        .trusted
        .bind_source(
            &b_light_master.session,
            &b_light_master.keys[1],
            &b_light_master.sources[1],
        )
        .unwrap();
    let prep = PrepSession::new(Config::default());
    let mut called = false;
    let err_mixed = run_prep_fields_with_session(
        &prep,
        &SchemaRegistry::fallout4_proven(),
        &[bind_a, bind_b],
        ExtractLimits::default(),
        |_| {
            called = true;
            Ok(true)
        },
    )
    .unwrap_err();
    assert!(!called);
    assert_eq!(prep.reserved_bytes(), 0);
    assert!(matches!(
        err_mixed,
        PrepFieldsError::Field(FieldError {
            kind: FieldErrorKind::MixedSessionOrPlanBindings,
            position: Some(Position { file: 1, event: 0 }),
            ..
        })
    ));
}

#[test]
fn direct_extract_rejects_forged_or_contradictory_group_frames_and_accepts_valid_nested_groups() {
    let base = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let rec = common::record(
        FOURCC_LCTN,
        0,
        0x0100_0805,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FOURCC_EDID, b"NestedLoc\0"),
    );
    let inner_cell = common::group(0x0000_0801u32.to_le_bytes(), 6, &rec);
    let outer_world = common::group(0x0000_0800u32.to_le_bytes(), 1, &inner_cell);
    let mut mod_bytes = common::tes4_record(
        0,
        common::default_hedr(3, 0x810),
        &[(b"Base.esm\0", Some(0))],
        &[],
    );
    mod_bytes.extend_from_slice(&outer_world);

    let bundle = common::build_bundle(
        &[("Base.esm", 1, &base), ("Mod.esp", 2, &mod_bytes)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let ctx = bundle
        .trusted
        .plugin_context(&bundle.session, &bundle.keys[1])
        .unwrap();
    let registry = SchemaRegistry::fallout4_proven();

    let bind = bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[1], &bundle.sources[1])
        .unwrap();
    let mut valid_frames: Vec<GroupFrame> = Vec::new();
    run_prep_fields_with_session(
        &PrepSession::new(Config::default()),
        &registry,
        &[bind],
        ExtractLimits::default(),
        |ev| {
            if let FieldStreamEvent::BeginGroup { frame, .. } = ev {
                valid_frames.push(frame.clone());
            }
            Ok(true)
        },
    )
    .unwrap();
    assert_eq!(valid_frames.len(), 2);

    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut checked = false;
    walk_plugin(
        &mod_bytes,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        |ev| {
            if let WalkEvent::Record(rec_ev) = ev {
                if rec_ev.seq == 1 {
                    let env =
                        VerifiedRecordEnvelope::from_memory_source(&bundle.sources[1], &rec_ev)
                            .unwrap();
                    let view = decoder
                        .decode_from_memory_source(&bundle.sources[1], &env, None)
                        .unwrap();

                    let ok = extract_record_view(&registry, ctx, &view, &valid_frames).unwrap();
                    assert_eq!(ok.group_path.len(), 2);

                    let mut bad_label = valid_frames.clone();
                    bad_label[0].label_kind = GroupLabelKind::RecordType(FOURCC_LCTN);
                    assert!(matches!(
                        extract_record_view(&registry, ctx, &view, &bad_label)
                            .unwrap_err()
                            .kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    let mut missing_parent_id = valid_frames.clone();
                    missing_parent_id[0].parent_form_id = None;
                    assert!(matches!(
                        extract_record_view(&registry, ctx, &view, &missing_parent_id)
                            .unwrap_err()
                            .kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    let mut forged_foreign_parent = valid_frames.clone();
                    forged_foreign_parent[1].parent_form_id =
                        valid_frames[0].parent_form_id.clone();
                    assert!(matches!(
                        extract_record_view(&registry, ctx, &view, &forged_foreign_parent)
                            .unwrap_err()
                            .kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    let mut spurious_parent_on_top = valid_frames.clone();
                    spurious_parent_on_top[0].header = GroupHeader {
                        size: spurious_parent_on_top[0].header.size,
                        label: FOURCC_LCTN.0,
                        group_type_raw: 0,
                        tail: [0; 8],
                    };
                    spurious_parent_on_top[0].label_kind = GroupLabelKind::RecordType(FOURCC_LCTN);
                    assert!(matches!(
                        extract_record_view(&registry, ctx, &view, &spurious_parent_on_top)
                            .unwrap_err()
                            .kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    let mut bad_header_span = valid_frames.clone();
                    bad_header_span[1].header_span =
                        ByteSpan::new(bad_header_span[1].header_span.offset, 20);
                    assert!(matches!(
                        extract_record_view(&registry, ctx, &view, &bad_header_span)
                            .unwrap_err()
                            .kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    let mut record_outside_group = valid_frames.clone();
                    record_outside_group[1].header.size = 24;
                    record_outside_group[1].total_span =
                        ByteSpan::new(record_outside_group[1].header_span.offset, 24);
                    assert!(matches!(
                        extract_record_view(&registry, ctx, &view, &record_outside_group)
                            .unwrap_err()
                            .kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    let mut child_outside_outer = valid_frames.clone();
                    child_outside_outer[0].header.size = 24;
                    child_outside_outer[0].total_span =
                        ByteSpan::new(child_outside_outer[0].header_span.offset, 24);
                    assert!(matches!(
                        extract_record_view(&registry, ctx, &view, &child_outside_outer)
                            .unwrap_err()
                            .kind,
                        FieldErrorKind::GroupContextMismatch { .. }
                    ));

                    checked = true;
                }
            }
            Ok(())
        },
    )
    .unwrap();
    assert!(checked);
}
