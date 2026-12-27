mod support;
use ck_format::FourCc;
use ck_session::{Phase, Progress, Session, StageLimits};
use ck_validate::{Diagnostic, Scope};
use support::{plugin, record, source, sub};

fn sample(target: u32) -> ck_io::MemorySource {
    source(vec![
        (FourCc(*b"KYWD"), vec![record(*b"KYWD", 0x801, 0, &[])]),
        (
            FourCc(*b"FLST"),
            vec![record(
                *b"FLST",
                0x876,
                0,
                &sub(*b"LNAM", &target.to_le_bytes()),
            )],
        ),
    ])
}

fn compact() -> StageLimits {
    StageLimits {
        compact_opaque_records: true,
        ..Default::default()
    }
}

#[test]
fn only_opaque_bodies_use_the_compact_summary() {
    let data = sample(0x801);
    let mut session = Session::new(1, 1 << 20).with_stage_limits(compact());
    let mut stats = Vec::new();
    let view = session
        .load_observed(&[plugin(&data)], None, None, |event| {
            match event {
                Progress::Prepared(p) => {
                    assert_eq!(p.prep_fields.stats.opaque_records, 1);
                    assert!(p.structural_bytes > 0);
                    for &h in p.registry.versions_in_load_order() {
                        let v = p.registry.version(h).unwrap();
                        assert_eq!(
                            v.retained_fields().is_some(),
                            v.record_type() == FourCc(*b"FLST")
                        );
                    }
                    stats.push(Phase::PrepareStore);
                }
                Progress::Linked(n) => {
                    assert_eq!(n, 1);
                    stats.push(Phase::Links);
                }
                Progress::Validated(_, rows) => {
                    assert_eq!(rows.len(), 2);
                    stats.push(Phase::Validate);
                }
                _ => {}
            }
            true
        })
        .unwrap();
    assert_eq!(stats, [Phase::PrepareStore, Phase::Links, Phase::Validate]);
    let i = view
        .forms()
        .iter()
        .position(|f| f.scope == Scope::PartialFormList)
        .unwrap();
    assert_eq!(view.slots_at(i).unwrap()[0].raw, 0x801);
    let baseline = Session::new(1, 1 << 20).load(&[plugin(&data)]).unwrap();
    for &v in baseline.registry().versions_in_load_order() {
        assert!(baseline
            .registry()
            .version(v)
            .unwrap()
            .retained_fields()
            .is_some());
    }
}

#[test]
fn checked_limits_and_cancellation_still_prevent_publication() {
    let data = sample(0x801);
    for limits in [
        StageLimits {
            registry_bytes: 1,
            ..compact()
        },
        StageLimits {
            structural_bytes: 1,
            ..compact()
        },
        StageLimits {
            forms: 1,
            ..compact()
        },
    ] {
        let mut session = Session::new(1, 1 << 20).with_stage_limits(limits);
        assert_eq!(
            session.load(&[plugin(&data)]).err().unwrap().phase,
            Phase::PrepareStore
        );
        assert!(session.reader().current().is_none());
    }
    let mut session = Session::new(1, 1 << 20).with_stage_limits(compact());
    let err = session
        .load_observed(&[plugin(&data)], None, None, |e| {
            !matches!(e, Progress::Prepared(_))
        })
        .err()
        .unwrap();
    assert_eq!(err.phase, Phase::PrepareStore);
    assert!(session.reader().current().is_none());
}

#[test]
fn null_and_missing_low_ids_do_not_create_external_forms() {
    for (target, reason) in [
        (0, "Null"),
        (
            0x2c0,
            "AbsentFromRegistry namespace=projection.esm local=0002C0",
        ),
        (
            0x310,
            "AbsentFromRegistry namespace=projection.esm local=000310",
        ),
    ] {
        let good = sample(0x801);
        let bad = sample(target);
        let mut session = Session::new(2, 1 << 20).with_stage_limits(compact());
        let old = session.load(&[plugin(&good)]).unwrap();
        let err = session.load(&[plugin(&bad)]).err().unwrap();
        assert_eq!(err.phase, Phase::Validate);
        assert!(err.detail.contains(reason), "{err:?}");
        assert_eq!(
            session.reader().current().unwrap().generation(),
            old.generation()
        );
    }
}

#[test]
fn out_of_range_master_is_never_remapped_to_self() {
    let data = sample(0x01000801);
    let mut session = Session::new(1, 1 << 20).with_stage_limits(compact());
    let mut blocked = 0;
    let err = session
        .load_observed(&[plugin(&data)], None, None, |event| {
            if let Progress::Validated(_, rows) = event {
                for f in rows.iter().filter(|r| r.scope == Scope::Blocked) {
                    assert!(matches!(
                        f.diagnostics.as_slice(),
                        [Diagnostic::Unbound {
                            raw: 0x01000801,
                            ..
                        }]
                    ));
                    blocked += 1;
                }
            }
            true
        })
        .err()
        .unwrap();
    assert_eq!(blocked, 1);
    assert_eq!(err.phase, Phase::Validate);
    assert!(err.detail.contains("id=00000876"));
    assert!(err.detail.contains("raw=01000801"));
    assert!(err
        .detail
        .contains("MasterIndexOutOfRange { raw_index: 1, master_count: 0 }"));
    assert!(session.reader().current().is_none());
}

#[test]
fn unverified_base_profile_never_publishes() {
    let src = sample(0x801);
    let mut p = plugin(&src);
    p.name = b"Fallout4.esm";
    let mut session = Session::new(1, 32 << 20).with_stage_limits(StageLimits {
        ck_1_11_246: true,
        ..compact()
    });
    let err = session.load(&[p]).err().unwrap();
    assert_eq!(err.phase, Phase::Links);
    assert!(err.detail.contains("fingerprint mismatch"));
    assert!(session.reader().current().is_none());
}

#[test]
fn borrowed_identity_does_not_certify_custom_read_bytes() {
    use ck_io::{ByteSource, ImmutabilityGuarantee, MemorySource, SourceError, SourceIdentity};
    struct Split<'a> {
        claimed: &'a MemorySource,
        reads: &'a MemorySource,
    }
    impl ByteSource for Split<'_> {
        fn len(&self) -> u64 {
            self.reads.len()
        }
        fn identity(&self) -> &SourceIdentity {
            self.claimed.identity()
        }
        fn guarantee(&self) -> ImmutabilityGuarantee {
            self.claimed.guarantee()
        }
        fn read_some_at(&self, o: u64, d: &mut [u8]) -> Result<usize, SourceError> {
            self.reads.read_some_at(o, d)
        }
        fn validate_handle(&self) -> Result<(), SourceError> {
            Ok(())
        }
        fn validate_path_target(&self) -> Result<(), SourceError> {
            Ok(())
        }
    }
    let claimed = sample(0x802);
    let reads = sample(0x801);
    assert_ne!(claimed.as_slice(), reads.as_slice());
    let source = Split {
        claimed: &claimed,
        reads: &reads,
    };
    assert_eq!(source.identity(), claimed.identity());
    let mut plugin = plugin(&source);
    plugin.name = b"Fallout4.esm";
    let mut strict = Session::new(1, 32 << 20);
    let view = strict
        .load(&[ck_session::Plugin {
            name: plugin.name,
            revision: plugin.revision,
            active: plugin.active,
            source: plugin.source,
        }])
        .unwrap();
    assert!(view.registry().concrete_base_source().is_none());
    let mut concrete = Session::new(1, 32 << 20);
    let view = concrete
        .load(&[ck_session::Plugin {
            name: plugin.name,
            revision: plugin.revision,
            active: plugin.active,
            source: &reads,
        }])
        .unwrap();
    assert_eq!(
        view.registry().concrete_base_source(),
        Some(reads.identity())
    );
    let mut s = Session::new(1, 32 << 20).with_stage_limits(StageLimits {
        ck_1_11_246: true,
        ..compact()
    });
    let err = s.load(&[plugin]).err().unwrap();
    assert_eq!(err.phase, Phase::Links);
    assert!(err.detail.contains("concrete immutable snapshot required"));
    assert!(s.reader().current().is_none());
}

#[test]
fn missing_base_and_cancelled_preparation_do_not_publish_or_report_later_digest_error() {
    let src = sample(0x801);
    let mut session = Session::new(1, 32 << 20).with_stage_limits(StageLimits {
        prep_workers: 4,
        ck_1_11_246: true,
        ..compact()
    });
    let absent = session.load(&[plugin(&src)]).err().unwrap();
    assert_eq!(absent.phase, Phase::Links);
    assert!(absent.detail.contains("missing base"));
    let mut p = plugin(&src);
    p.name = b"Fallout4.esm";
    let cancelled = session
        .load_observed(&[p], None, None, |e| !matches!(e, Progress::Prepared(_)))
        .err()
        .unwrap();
    assert_eq!(cancelled.phase, Phase::PrepareStore);
    assert!(cancelled.detail.contains("cancelled"));
    assert!(session.reader().current().is_none());
}

#[cfg(windows)]
#[test]
#[ignore = "requires the documented local Fallout4.esm; changes only the private memory copy"]
fn changed_author_byte_fails_at_links_unless_cancelled_earlier() {
    let path =
        std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let mut bytes = std::fs::read(path).unwrap();
    assert_eq!(bytes.len(), 330776576);
    assert_eq!(&bytes[42..48], b"CNAM\x0a\x00");
    assert_eq!(bytes[48], b'm');
    bytes[48] = b'n';
    let src = ck_io::MemorySource::from_vec(bytes, ck_io::SourceGeneration::new(17));
    for cancel in [true, false] {
        let mut session = Session::new(1, 3584 << 20).with_stage_limits(StageLimits {
            prep_workers: 4,
            prep_batch_size: 128,
            ck_1_11_246: true,
            compact_opaque_records: true,
            registry_bytes: 3072 << 20,
            structural_bytes: 64 << 20,
            forms: 2200000,
            ..Default::default()
        });
        let mut p = plugin(&src);
        p.name = b"Fallout4.esm";
        let mut prepared = false;
        let err = session
            .load_observed(&[p], None, None, |event| {
                if matches!(event, Progress::Prepared(_)) {
                    prepared = true;
                    return !cancel;
                }
                true
            })
            .err()
            .unwrap();
        assert!(prepared, "{err:?}");
        if cancel {
            assert_eq!(err.phase, Phase::PrepareStore);
            assert!(err.detail.contains("cancelled"));
        } else {
            assert_eq!(err.phase, Phase::Links);
            assert!(err.detail.contains("base fingerprint mismatch"), "{err:?}");
        }
        assert!(session.reader().current().is_none());
    }
}
