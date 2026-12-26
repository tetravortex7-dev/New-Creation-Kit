mod common;

use ck_decode::DecodeLimits;
use ck_fields::{
    inspect_plugin_source, materialize_record, reconstruct_body_from_owned,
    reconstruct_body_from_view, run_prep_fields, run_prep_fields_with_session, Cardinality,
    ExtractLimits, FieldError, FieldErrorKind, FieldKind, FieldRule, FieldStreamEvent,
    MaterializeBudget, OpaqueBlockReason, OpaqueRetention, OrderConstraint, PrepFieldsError,
    RecordFactsOwned, RecordSchema, RemapSafety, SchemaCoverage, SchemaRegistry,
    TrustedPlanSnapshot, VersionSpec, FALLOUT4_INTERNAL_VERSION, FOURCC_EDID, FOURCC_GRUP,
    FOURCC_LCTN,
};
use ck_format::{
    FourCc, GroupLabelKind, Limits, FILE_FLAG_ESL, FILE_FLAG_ESM, FILE_FLAG_LOCALIZED,
};
use ck_keys::{
    FormNamespaceClass, KeyError, KeyProfile, LocalFormNumber, SessionGeneration, StableFormKey,
};
use ck_masters::{parse_plugin_key, MastNulPolicy, NamePolicyVersion, SourceRevision};
use ck_prep::{Config, Failure, Position, Session as PrepSession};

const NATIVE_L_PLUGIN: &[u8] = include_bytes!("../../ck-decode/tests/fixtures/l-w1/plugin.bin");
const FOURCC_PNAM: FourCc = FourCc(*b"PNAM");
const FOURCC_MISC: FourCc = FourCc(*b"MISC");

fn build_multi_plugin_fixture() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let lctn_a = [
        common::subrecord(FOURCC_EDID, b"BaseLocA\0"),
        common::subrecord(FOURCC_PNAM, &0x0000_0000u32.to_le_bytes()),
    ]
    .concat();
    let lctn_b_compressed = [
        common::subrecord(FOURCC_EDID, b"BaseLocB\0"),
        common::subrecord_xxxx(FOURCC_PNAM, 0, &[0x11, 0x22, 0x33, 0x44, 0x55]),
    ]
    .concat();
    let base_lctn_group = common::group(
        FOURCC_LCTN.0,
        0,
        &[
            common::record(
                FOURCC_LCTN,
                0,
                0x0000_0800,
                FALLOUT4_INTERNAL_VERSION,
                &lctn_a,
            ),
            common::compressed_record(
                FOURCC_LCTN,
                0,
                0x0000_0801,
                FALLOUT4_INTERNAL_VERSION,
                &lctn_b_compressed,
            ),
        ]
        .concat(),
    );
    let empty_group = common::group(FOURCC_MISC.0, 0, &[]);
    let mut base_esm = common::tes4_record(
        FILE_FLAG_ESM | FILE_FLAG_LOCALIZED,
        common::default_hedr(4, 0x810),
        &[],
        &[],
    );
    base_esm.extend_from_slice(&base_lctn_group);
    base_esm.extend_from_slice(&empty_group);

    let esl_override_body = common::subrecord(FOURCC_EDID, b"LightOverrideBaseLocA\0");
    let esl_own_body = common::subrecord(FOURCC_EDID, b"LightOwnLoc\0");
    let esl_future_ver = common::subrecord(FOURCC_EDID, b"FutureVersionLoc\0");
    let esl_group = common::group(
        FOURCC_LCTN.0,
        0,
        &[
            common::record(
                FOURCC_LCTN,
                0,
                0x0000_0800,
                FALLOUT4_INTERNAL_VERSION,
                &esl_override_body,
            ),
            common::record(
                FOURCC_LCTN,
                0,
                0x0100_0805,
                FALLOUT4_INTERNAL_VERSION,
                &esl_own_body,
            ),
            common::record(FOURCC_LCTN, 0, 0x0100_0806, 132, &esl_future_ver),
        ]
        .concat(),
    );
    let mut light_esl = common::tes4_record(
        FILE_FLAG_ESL,
        common::default_hedr(4, 0x807),
        &[(b"Fallout4.esm\0", Some(0))],
        &[],
    );
    light_esl.extend_from_slice(&esl_group);

    let child_misc = common::record(
        FOURCC_MISC,
        0,
        0x0200_0900,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FOURCC_EDID, b"ChildMisc\0"),
    );
    let nested_cell_group = common::group(0x0000_0800u32.to_le_bytes(), 6, &child_misc);
    let world_children = common::group(0x0100_0805u32.to_le_bytes(), 1, &nested_cell_group);
    let unknown_group = common::group([0xAA, 0xBB, 0xCC, 0xDD], 99, &[]);
    let mut regular_esp = common::tes4_record(
        0,
        common::default_hedr(4, 0x901),
        &[(b"Fallout4.esm\0", Some(0)), (b"LightAddon.esl\0", Some(0))],
        &[],
    );
    regular_esp.extend_from_slice(&world_children);
    regular_esp.extend_from_slice(&unknown_group);

    (base_esm, light_esl, regular_esp)
}

#[derive(Debug, PartialEq, Eq)]
enum TraceEvent {
    BeginGroup {
        pos: Position,
        plugin: String,
        depth: u32,
        label: GroupLabelKind,
        parent_stable: Option<StableFormKey>,
    },
    Record {
        pos: Position,
        owned: RecordFactsOwned,
        reconstructed: Vec<u8>,
    },
    EndGroup {
        pos: Position,
        plugin: String,
        group_id: u64,
    },
}

#[test]
fn prep_to_fields_pipeline_is_deterministic_across_workers_and_window_sizes() {
    let (base_esm, light_esl, regular_esp) = build_multi_plugin_fixture();
    let bundle = common::build_bundle(
        &[
            ("Fallout4.esm", 1, &base_esm),
            ("LightAddon.esl", 2, &light_esl),
            ("ConsumerMod.esp", 3, &regular_esp),
        ],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let bindings = [
        bundle
            .trusted
            .bind_source(&bundle.session, &bundle.keys[0], &bundle.sources[0])
            .unwrap(),
        bundle
            .trusted
            .bind_source(&bundle.session, &bundle.keys[1], &bundle.sources[1])
            .unwrap(),
        bundle
            .trusted
            .bind_source(&bundle.session, &bundle.keys[2], &bundle.sources[2])
            .unwrap(),
    ];
    let registry = SchemaRegistry::fallout4_proven_with_experimental_lctn();

    let mut baseline: Option<Vec<TraceEvent>> = None;

    for workers in [1, 2, 4] {
        for window_bytes in [23, 24, 25, 256] {
            let prep_session = PrepSession::new(Config {
                workers,
                window_bytes,
                decode: DecodeLimits::strict_subrecords(),
                ..Config::default()
            });
            let mut budget = MaterializeBudget::new(64 * 1024);
            let mut trace = Vec::new();

            let summary = run_prep_fields_with_session(
                &prep_session,
                &registry,
                &bindings,
                ExtractLimits::default(),
                |ev| {
                    match ev {
                        FieldStreamEvent::BeginGroup {
                            position,
                            plugin_key,
                            frame,
                        } => {
                            trace.push(TraceEvent::BeginGroup {
                                pos: position,
                                plugin: plugin_key.raw_name().to_string(),
                                depth: frame.depth,
                                label: frame.label_kind,
                                parent_stable: frame
                                    .parent_form_id
                                    .as_ref()
                                    .and_then(|f| f.stable_key().cloned()),
                            });
                        }
                        FieldStreamEvent::Record {
                            position,
                            facts,
                            decoded,
                        } => {
                            let view_rebuilt = reconstruct_body_from_view(&facts);
                            assert_eq!(view_rebuilt, decoded.body());
                            assert_eq!(facts.file_localized, position.file == 0);
                            let owned = materialize_record(
                                &facts,
                                OpaqueRetention::CopyWithinBudget,
                                &mut budget,
                            )?;
                            let owned_rebuilt = reconstruct_body_from_owned(&owned).unwrap();
                            assert_eq!(owned_rebuilt, decoded.body());
                            trace.push(TraceEvent::Record {
                                pos: position,
                                owned,
                                reconstructed: owned_rebuilt,
                            });
                        }
                        FieldStreamEvent::EndGroup {
                            position,
                            plugin_key,
                            event,
                        } => {
                            trace.push(TraceEvent::EndGroup {
                                pos: position,
                                plugin: plugin_key.raw_name().to_string(),
                                group_id: event.group_id,
                            });
                        }
                    }
                    Ok(true)
                },
            )
            .unwrap();

            assert_eq!(prep_session.reserved_bytes(), 0);
            assert_eq!(summary.stats.files, 3);
            assert_eq!(summary.stats.groups, 6);
            assert_eq!(summary.stats.records, 9);
            assert_eq!(summary.stats.parsed_records, 7);
            assert_eq!(summary.stats.opaque_records, 2);

            if let Some(expected) = &baseline {
                assert_eq!(&trace, expected);
            } else {
                let world_group = trace
                    .iter()
                    .find_map(|e| match e {
                        TraceEvent::BeginGroup {
                            plugin,
                            depth: 0,
                            label: GroupLabelKind::ParentFormId(0x0100_0805),
                            parent_stable,
                            ..
                        } if plugin == "ConsumerMod.esp" => Some(parent_stable.clone()),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(
                    world_group,
                    Some(StableFormKey::new(
                        bundle.keys[1].clone(),
                        LocalFormNumber::from_light_12(0x805).unwrap()
                    ))
                );

                let unknown_grp = trace
                    .iter()
                    .find_map(|e| match e {
                        TraceEvent::BeginGroup {
                            label: GroupLabelKind::Opaque([0xAA, 0xBB, 0xCC, 0xDD]),
                            parent_stable,
                            ..
                        } => Some(parent_stable.clone()),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(unknown_grp, None);

                let child_misc_rec = trace
                    .iter()
                    .find_map(|e| match e {
                        TraceEvent::Record { owned, .. }
                            if owned.header.record_type == FOURCC_MISC =>
                        {
                            Some(owned)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(child_misc_rec.group_path.len(), 2);
                assert_eq!(
                    child_misc_rec.group_path[0]
                        .parent_form_id
                        .as_ref()
                        .unwrap()
                        .session_key()
                        .unwrap()
                        .class(),
                    FormNamespaceClass::Light
                );
                assert_eq!(
                    child_misc_rec.group_path[1]
                        .parent_form_id
                        .as_ref()
                        .unwrap()
                        .stable_key()
                        .unwrap(),
                    &StableFormKey::new(
                        bundle.keys[0].clone(),
                        LocalFormNumber::from_regular_24(0x800).unwrap()
                    )
                );
                assert_eq!(
                    child_misc_rec.remap_safety,
                    RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnknownRecordType)
                );

                baseline = Some(trace);
            }
        }
    }
}

#[test]
fn native_l_w1_fixture_flows_through_07_to_08_preserving_every_byte() {
    let bundle = common::build_bundle(
        &[("NativeL.esp", 7, NATIVE_L_PLUGIN)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let bindings = [bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[0], &bundle.sources[0])
        .unwrap()];
    let registry = SchemaRegistry::fallout4_proven();

    for workers in [1, 2, 4] {
        let mut record_seqs = Vec::new();
        let mut budget = MaterializeBudget::new(4096);
        let summary = run_prep_fields(
            Config {
                workers,
                window_bytes: 23,
                decode: DecodeLimits::strict_subrecords(),
                ..Config::default()
            },
            &registry,
            &bindings,
            |ev| {
                if let FieldStreamEvent::Record { facts, decoded, .. } = ev {
                    assert_eq!(reconstruct_body_from_view(&facts), decoded.body());
                    let owned =
                        materialize_record(&facts, OpaqueRetention::CopyWithinBudget, &mut budget)?;
                    assert_eq!(reconstruct_body_from_owned(&owned).unwrap(), decoded.body());
                    if facts.record_seq == 0 {
                        assert!(facts.hedr().is_some());
                    } else {
                        assert_eq!(facts.header.record_type, FOURCC_MISC);
                        assert_eq!(
                            facts.remap_safety,
                            RemapSafety::OpaqueBlocked(OpaqueBlockReason::UnknownRecordType)
                        );
                        let form = facts.form_id.as_form().unwrap();
                        assert_eq!(
                            form.stable_key().unwrap().local().raw(),
                            0x800 + (facts.record_seq as u32 - 1)
                        );
                    }
                    record_seqs.push(facts.record_seq);
                }
                Ok(true)
            },
        )
        .unwrap();

        assert_eq!(record_seqs, vec![0, 1, 2, 3]);
        assert_eq!(summary.stats.records, 4);
        assert_eq!(summary.stats.parsed_records, 1);
        assert_eq!(summary.stats.opaque_records, 3);
    }
}

#[test]
fn prep_fields_handles_consumer_stop_callback_error_position_and_cancellation_cleanly() {
    let (base_esm, _, _) = build_multi_plugin_fixture();
    let bundle = common::build_bundle(
        &[("Fallout4.esm", 1, &base_esm)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let bindings = [bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[0], &bundle.sources[0])
        .unwrap()];
    let registry = SchemaRegistry::fallout4_proven_with_experimental_lctn();

    for workers in [1, 2, 4] {
        let prep_stop = PrepSession::new(Config {
            workers,
            window_bytes: 24,
            decode: DecodeLimits::strict_subrecords(),
            ..Config::default()
        });
        let err_stop = run_prep_fields_with_session(
            &prep_stop,
            &registry,
            &bindings,
            ExtractLimits::default(),
            |ev| match ev {
                FieldStreamEvent::Record { facts, .. } if facts.record_seq == 1 => Ok(false),
                _ => Ok(true),
            },
        )
        .unwrap_err();
        assert_eq!(
            err_stop,
            PrepFieldsError::ConsumerStopped {
                position: Position { file: 0, event: 2 }
            }
        );
        assert_eq!(prep_stop.reserved_bytes(), 0);

        let prep_cancel = PrepSession::new(Config {
            workers,
            window_bytes: 24,
            decode: DecodeLimits::strict_subrecords(),
            ..Config::default()
        });
        let err_cancel = run_prep_fields_with_session(
            &prep_cancel,
            &registry,
            &bindings,
            ExtractLimits::default(),
            |ev| {
                if let FieldStreamEvent::Record { facts, .. } = ev {
                    if facts.record_seq == 0 {
                        prep_cancel.cancel();
                    }
                }
                Ok(true)
            },
        )
        .unwrap_err();
        assert!(matches!(
            err_cancel,
            PrepFieldsError::Prep(ref e) if e.failure == Failure::Cancelled
        ));
        assert_eq!(prep_cancel.reserved_bytes(), 0);

        let prep_budget = PrepSession::new(Config {
            workers,
            window_bytes: 24,
            decode: DecodeLimits::strict_subrecords(),
            ..Config::default()
        });
        let mut zero_budget = MaterializeBudget::new(0);
        let err_field = run_prep_fields_with_session(
            &prep_budget,
            &registry,
            &bindings,
            ExtractLimits::default(),
            |ev| {
                if let FieldStreamEvent::Record { facts, .. } = ev {
                    if facts.record_seq == 1 {
                        let _ = materialize_record(
                            &facts,
                            OpaqueRetention::CopyWithinBudget,
                            &mut zero_budget,
                        )?;
                    }
                }
                Ok(true)
            },
        )
        .unwrap_err();
        assert!(matches!(
            err_field,
            PrepFieldsError::Field(FieldError {
                kind: FieldErrorKind::MaterializeBudgetExceeded { .. },
                position: Some(Position { file: 0, event: 2 }),
                ..
            })
        ));
        assert_eq!(prep_budget.reserved_bytes(), 0);
    }
}

#[test]
fn prep_fields_rejects_invalid_light_parent_form_id_in_group_label() {
    let base = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let bad_group = common::group(0x0100_1801u32.to_le_bytes(), 1, &[]);
    let mut bad_esl = common::tes4_record(
        FILE_FLAG_ESL,
        common::default_hedr(1, 0x801),
        &[(b"Base.esm\0", Some(0))],
        &[],
    );
    bad_esl.extend_from_slice(&bad_group);

    let bundle = common::build_bundle(
        &[("Base.esm", 1, &base), ("BadGroup.esl", 2, &bad_esl)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let binding = bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[1], &bundle.sources[1])
        .unwrap();
    let registry = SchemaRegistry::fallout4_proven();
    let prep = PrepSession::new(Config::default());

    let err = run_prep_fields_with_session(
        &prep,
        &registry,
        &[binding],
        ExtractLimits::default(),
        |_| Ok(true),
    )
    .unwrap_err();
    match err {
        PrepFieldsError::Field(fe) => {
            assert_eq!(fe.record_seq, None);
            assert_eq!(fe.record_type, Some(FOURCC_GRUP));
            assert!(matches!(
                fe.kind,
                FieldErrorKind::Key(KeyError::LocalIdExceedsNamespaceWidth {
                    target_class: FormNamespaceClass::Light,
                    ..
                })
            ));
        }
        other => panic!("unexpected error: {:?}", other),
    }
    assert_eq!(prep.reserved_bytes(), 0);
}

#[test]
fn prep_fields_rejects_mismatched_plugin_binding_hedr_or_masters() {
    let base_a = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let base_b = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x800), &[], &[]);
    let mod_plan = common::tes4_record(
        0,
        common::default_hedr(1, 0x801),
        &[(b"BaseA.esm\0", Some(0)), (b"BaseB.esm\0", Some(0))],
        &[],
    );
    let mod_swapped_masters = common::tes4_record(
        0,
        common::default_hedr(1, 0x801),
        &[(b"BaseB.esm\0", Some(0)), (b"BaseA.esm\0", Some(0))],
        &[],
    );
    let mod_wrong_hedr = common::tes4_record(
        0,
        common::default_hedr(99, 0x801),
        &[(b"BaseA.esm\0", Some(0)), (b"BaseB.esm\0", Some(0))],
        &[],
    );

    let bundle = common::build_bundle(
        &[
            ("BaseA.esm", 1, &base_a),
            ("BaseB.esm", 2, &base_b),
            ("Mod.esp", 3, &mod_plan),
        ],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );

    let src_swapped = common::memory_source(mod_swapped_masters, 30);
    let snap_swapped = inspect_plugin_source(
        &src_swapped,
        b"Mod.esp",
        Some(SourceRevision(3)),
        Limits::load_lab_default(),
    )
    .unwrap();
    let err_masters = TrustedPlanSnapshot::build(
        &bundle.plan,
        &bundle.session,
        MastNulPolicy::RequireSingleTrailingNul,
        &[
            bundle.snapshots[0].clone(),
            bundle.snapshots[1].clone(),
            snap_swapped,
        ],
    )
    .unwrap_err();
    assert!(matches!(
        err_masters.kind,
        FieldErrorKind::PluginBindingMismatch { .. }
    ));

    let src_hedr = common::memory_source(mod_wrong_hedr, 31);
    let snap_hedr = inspect_plugin_source(
        &src_hedr,
        b"Mod.esp",
        Some(SourceRevision(3)),
        Limits::load_lab_default(),
    )
    .unwrap();
    let err_hedr = TrustedPlanSnapshot::build(
        &bundle.plan,
        &bundle.session,
        MastNulPolicy::RequireSingleTrailingNul,
        &[
            bundle.snapshots[0].clone(),
            bundle.snapshots[1].clone(),
            snap_hedr,
        ],
    )
    .unwrap_err();
    assert!(matches!(
        err_hedr.kind,
        FieldErrorKind::PluginBindingMismatch { .. }
    ));

    let missing_key =
        parse_plugin_key(b"Ghost.esp", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
    let err_missing = bundle
        .trusted
        .bind_source(&bundle.session, &missing_key, &bundle.sources[2])
        .err()
        .expect("Ghost.esp must be rejected");
    assert!(matches!(
        err_missing.kind,
        FieldErrorKind::PluginBindingMismatch { .. }
    ));
    assert!(matches!(
        bundle.session.plugin_resolver(&missing_key),
        Err(KeyError::PluginNotInSession { .. })
    ));
}

#[test]
fn prep_fields_observes_session_cancel_across_w2_and_w4_on_large_records() {
    let kwda = FourCc(*b"KWDA");
    let rec_tag = FourCc(*b"CNC1");
    let registry = SchemaRegistry::builder()
        .with_fallout4_proven()
        .unwrap()
        .with_schema(RecordSchema::new(
            rec_tag,
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Complete,
            vec![FieldRule::root(
                kwda,
                FieldKind::FormIdArray,
                Cardinality::ExactlyOne,
                OrderConstraint::Any,
            )],
        ))
        .unwrap()
        .build();

    let mut ids = Vec::with_capacity(2048 * 4);
    for i in 0u32..2048 {
        ids.extend_from_slice(&(0x0000_0800 + i).to_le_bytes());
    }
    let body = common::subrecord(kwda, &ids);
    let mut plugin = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(12, 0x3000), &[], &[]);
    for i in 0u32..12 {
        plugin.extend_from_slice(&common::compressed_record(
            rec_tag,
            0,
            0x0000_0800 + i,
            FALLOUT4_INTERNAL_VERSION,
            &body,
        ));
    }

    let bundle = common::build_bundle(
        &[("CancelLoad.esm", 1, &plugin)],
        SessionGeneration::new(1),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let binding = bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[0], &bundle.sources[0])
        .unwrap();

    for workers in [2, 4] {
        let prep = PrepSession::new(Config {
            workers,
            window_bytes: 64,
            decode: DecodeLimits::strict_subrecords(),
            ..Config::default()
        });
        let observer = prep.cancel_observer();
        assert!(!observer.is_cancelled());
        let mut seen = 0u64;
        let err = run_prep_fields_with_session(
            &prep,
            &registry,
            &[binding],
            ExtractLimits::default(),
            |ev| {
                if let FieldStreamEvent::Record { facts, .. } = ev {
                    seen += 1;
                    if facts.record_seq == 2 {
                        prep.cancel();
                        assert!(observer.is_cancelled());
                    }
                }
                Ok(true)
            },
        )
        .unwrap_err();
        assert!(matches!(
            err,
            PrepFieldsError::Prep(ref e) if e.failure == Failure::Cancelled
        ));
        assert!(seen <= 3);
        assert!(observer.is_cancelled());
        assert_eq!(prep.reserved_bytes(), 0);
    }
}
