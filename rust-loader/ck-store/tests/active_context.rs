mod common;

use ck_fields::{
    materialize_record, run_prep_fields, ExtractLimits, FieldErrorKind, FieldStreamEvent,
    MaterializeBudget, OpaqueRetention, PrepFieldsError, SchemaRegistry, TrustedPlanSnapshot,
    FALLOUT4_INTERNAL_VERSION,
};
use ck_format::FILE_FLAG_ESM;
use ck_keys::{KeyProfile, KeySession, SessionGeneration};
use ck_prep::{Config, Failure, Session};
use ck_store::{
    build_registry_from_prep_session, FormRegistryBuilder, PrepRegistryError, RegistryErrorKind,
    RegistryLimits,
};

use common::{build_bundle, default_hedr, group, record, tes4_record, TestBundle, FOURCC_MISC};

fn fixture() -> TestBundle {
    let mut base = tes4_record(FILE_FLAG_ESM, default_hedr(1, 0x900), &[], &[]);
    base.extend_from_slice(&group(
        FOURCC_MISC.0,
        0,
        &record(FOURCC_MISC, 0, 0x801, FALLOUT4_INTERNAL_VERSION, &[]),
    ));
    let mut patch = tes4_record(0, default_hedr(1, 0x900), &[(b"BASE.ESM\0", Some(0))], &[]);
    patch.extend_from_slice(&group(
        FOURCC_MISC.0,
        0,
        &record(FOURCC_MISC, 0, 0x801, FALLOUT4_INTERNAL_VERSION, &[]),
    ));
    build_bundle(
        &[
            ("Base.esm", 1, &base, false),
            ("Patch.esp", 2, &patch, true),
        ],
        SessionGeneration::new(940),
        KeyProfile::fallout4_candidate_conservative(),
    )
}

fn prep() -> Session {
    Session::new(Config {
        workers: 4,
        batch_size: 128,
        ..Config::default()
    })
}

#[test]
fn public_view_and_owned_reject_foreign_context_even_after_valid_begin() {
    let bundle = fixture();
    let bindings = bundle.bindings();
    let ctx = bindings[0].context();
    let other_session = KeySession::build(
        &bundle.plan,
        bundle.session.generation(),
        *bundle.session.profile(),
    )
    .unwrap();
    let other_trusted = TrustedPlanSnapshot::build(
        &bundle.plan,
        &other_session,
        bundle.trusted.mast_nul_policy(),
        &bundle.snapshots,
    )
    .unwrap();
    let different_snapshot = TrustedPlanSnapshot::build(
        &bundle.plan,
        &bundle.session,
        bundle.trusted.mast_nul_policy(),
        &bundle.snapshots,
    )
    .unwrap();
    let foreign = other_trusted
        .plugin_context(&other_session, ctx.plugin_key())
        .unwrap();
    let stale = different_snapshot
        .plugin_context(&bundle.session, ctx.plugin_key())
        .unwrap();
    let schema = SchemaRegistry::fallout4_proven();
    for (bad, expected) in [
        (foreign, "session"),
        (stale, "snapshot"),
        (bindings[1].context(), "active"),
    ] {
        for owned in [false, true] {
            let mut builder = FormRegistryBuilder::new(
                &bundle.plan,
                &bundle.session,
                &bundle.trusted,
                RegistryLimits::default(),
            )
            .unwrap();
            builder.begin_plugin(ctx).unwrap();
            let result = run_prep_fields(Config::default(), &schema, &bindings[..1], |event| {
                match event {
                    FieldStreamEvent::Record {
                        facts, position, ..
                    } if facts.record_seq == 0 => {
                        builder
                            .push_record_view(ctx, &facts, position.event)
                            .unwrap();
                    }
                    FieldStreamEvent::BeginGroup { frame, .. } => {
                        builder.push_begin_group(ctx, frame).unwrap();
                    }
                    FieldStreamEvent::Record {
                        facts, position, ..
                    } => {
                        let err = if owned {
                            let rec = materialize_record(
                                &facts,
                                OpaqueRetention::CopyWithinBudget,
                                &mut MaterializeBudget::new(64 * 1024),
                            )
                            .unwrap();
                            builder
                                .push_record_owned(bad, rec, position.event)
                                .unwrap_err()
                        } else {
                            builder
                                .push_record_view(bad, &facts, position.event)
                                .unwrap_err()
                        };
                        assert!(match expected {
                            "session" => matches!(
                                err.kind,
                                RegistryErrorKind::SessionIdentityMismatch { .. }
                            ),
                            "snapshot" =>
                                matches!(err.kind, RegistryErrorKind::PlanSnapshotMismatch { .. }),
                            "active" =>
                                matches!(err.kind, RegistryErrorKind::ActivePluginMismatch { .. }),
                            _ => false,
                        });
                        return Ok(false);
                    }
                    _ => panic!("unexpected end"),
                }
                Ok(true)
            });
            assert!(result.is_err());
            assert!(builder.is_poisoned());
            assert!(builder.build().is_err());
        }
    }
}

#[test]
fn mixed_plan_on_second_file_fails_without_publication_or_reserved_bytes() {
    let bundle = fixture();
    let mut bindings = bundle.bindings();
    let different_snapshot = TrustedPlanSnapshot::build(
        &bundle.plan,
        &bundle.session,
        bundle.trusted.mast_nul_policy(),
        &bundle.snapshots,
    )
    .unwrap();
    bindings[1] = different_snapshot
        .bind_source(&bundle.session, &bundle.keys[1], &bundle.sources[1])
        .unwrap();
    let session = prep();
    let err = build_registry_from_prep_session(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bindings,
        &SchemaRegistry::fallout4_proven(),
        &session,
        ExtractLimits::default(),
        RegistryLimits::default(),
    )
    .unwrap_err();
    assert!(
        matches!(err, PrepRegistryError::PrepFields(PrepFieldsError::Field(e))
        if matches!(e.kind, FieldErrorKind::MixedSessionOrPlanBindings)
        && e.position.is_some_and(|p| p.file == 1 && p.event == 0))
    );
    assert_eq!(session.reserved_bytes(), 0);
}

#[test]
fn cancelled_prep_does_not_publish_and_releases_reservations() {
    let bundle = fixture();
    let session = prep();
    session.cancel();
    let err = build_registry_from_prep_session(
        &bundle.plan,
        &bundle.session,
        &bundle.trusted,
        &bundle.bindings(),
        &SchemaRegistry::fallout4_proven(),
        &session,
        ExtractLimits::default(),
        RegistryLimits::default(),
    )
    .unwrap_err();
    assert!(
        matches!(err, PrepRegistryError::PrepFields(PrepFieldsError::Prep(e))
        if matches!(e.failure, Failure::Cancelled))
    );
    assert_eq!(session.reserved_bytes(), 0);
}
