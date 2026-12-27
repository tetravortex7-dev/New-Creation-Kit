mod common;

use ck_fields::{
    extract_record_view, run_prep_fields_with_session, ExtractLimits, FieldErrorKind,
    FieldStreamEvent, PrepFieldsError, SchemaRegistry, FALLOUT4_INTERNAL_VERSION,
};
use ck_format::{FourCc, FILE_FLAG_ESM};
use ck_keys::{KeyProfile, SessionGeneration};
use ck_prep::{Config, Session};

#[test]
fn verified_stream_is_equivalent_to_public_full_path_and_resets_at_file_boundary() {
    let record = common::record(
        FourCc(*b"MISC"),
        0,
        0x800,
        FALLOUT4_INTERNAL_VERSION,
        &common::subrecord(FourCc(*b"EDID"), b"entry\0"),
    );
    let sibling = common::group(0x801u32.to_le_bytes(), 6, &record);
    let nested = common::group(
        0x800u32.to_le_bytes(),
        1,
        &[sibling.clone(), sibling].concat(),
    );
    let mut a = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(5, 0x900), &[], &[]);
    a.extend_from_slice(&nested);
    let b = a.clone();
    let bundle = common::build_bundle(
        &[("A.esm", 1, &a), ("B.esm", 2, &b)],
        SessionGeneration::new(3),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let bindings: Vec<_> = bundle
        .keys
        .iter()
        .zip(&bundle.sources)
        .map(|(key, source)| {
            bundle
                .trusted
                .bind_source(&bundle.session, key, source)
                .unwrap()
        })
        .collect();
    let registry = SchemaRegistry::fallout4_proven();
    for workers in [1, 4] {
        let mut seen = [0usize; 2];
        let session = Session::new(Config {
            workers,
            batch_size: if workers == 1 { 1 } else { 128 },
            ..Config::default()
        });
        run_prep_fields_with_session(
            &session,
            &registry,
            &bindings,
            ExtractLimits::default(),
            |event| {
                if let FieldStreamEvent::Record {
                    position,
                    facts,
                    decoded,
                } = event
                {
                    let ctx = bindings[position.file].context();
                    let exact = extract_record_view(&registry, ctx, &decoded, facts.group_path)?;
                    assert_eq!(facts, exact);
                    assert_eq!(facts.record_seq, seen[position.file] as u64);
                    if facts.record_seq != 0 {
                        assert_eq!(facts.group_path.len(), 2);
                        assert_eq!(
                            facts.group_path[0].source_generation,
                            ctx.source_identity().generation()
                        );
                        assert_eq!(
                            facts.group_path[1].source_instance,
                            ctx.source_identity().instance_id()
                        );
                        let mut forged = facts.group_path.to_vec();
                        forged[0].source_generation = ck_io::SourceGeneration::new(999);
                        assert!(matches!(
                            extract_record_view(&registry, ctx, &decoded, &forged)
                                .unwrap_err()
                                .kind,
                            FieldErrorKind::GroupContextMismatch { .. }
                        ));
                    }
                    seen[position.file] += 1;
                }
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(seen, [3, 3]);
        assert_eq!(session.reserved_bytes(), 0);
    }

    let session = Session::new(Config::default());
    let err = run_prep_fields_with_session(
        &session,
        &registry,
        &bindings,
        ExtractLimits {
            max_group_depth: 1,
            ..ExtractLimits::default()
        },
        |_| Ok(true),
    )
    .unwrap_err();
    assert!(matches!(err, PrepFieldsError::Field(ref e)
        if matches!(e.kind, FieldErrorKind::GroupDepthLimitExceeded { depth: 2, limit: 1 })
            && e.position == Some(ck_prep::Position { file: 0, event: 2 })));
    assert_eq!(session.reserved_bytes(), 0);
}
