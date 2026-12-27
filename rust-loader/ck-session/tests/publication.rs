mod support;
use ck_format::FourCc;
use ck_io::{ByteSource, ImmutabilityGuarantee, MemorySource, SourceError, SourceIdentity};
use ck_session::{Phase, Session, TableCoverage};
use ck_usage::{Event, Identity};
use ck_validate::{Scope, UsageEvidence};
use std::sync::atomic::{AtomicBool, Ordering};
use support::{plugin, record, source, sub};

fn fixture(id: u32) -> MemorySource {
    source(vec![
        (FourCc(*b"KYWD"), vec![record(*b"KYWD", 0x801, 0, &[])]),
        (
            FourCc(*b"FLST"),
            vec![record(
                *b"FLST",
                0x802,
                0,
                &sub(*b"LNAM", &id.to_le_bytes()),
            )],
        ),
    ])
}

#[test]
fn published_forms_use_registered_targets_and_label_partial_coverage() {
    let src = fixture(0x801);
    let mut s = Session::new(2, 1 << 20);
    let view = s.load(&[plugin(&src)]).unwrap();
    assert_eq!(view.forms().len(), 2);
    assert_eq!(view.tables(), TableCoverage::NotRequested);
    for (i, f) in view.forms().iter().enumerate() {
        assert_eq!(f.usage, UsageEvidence::NotSupplied);
        match f.scope {
            Scope::NativeOnly { kind, version } => {
                assert_eq!((kind, version), (FourCc(*b"KYWD"), 131));
                assert!(view.slots_at(i).unwrap().is_empty());
            }
            Scope::PartialFormList => {
                let slot = &view.slots_at(i).unwrap()[0];
                assert_eq!(slot.raw, 0x801);
                assert_eq!(
                    view.registry()
                        .version(slot.target.physical().unwrap())
                        .unwrap()
                        .raw_form_id(),
                    0x801
                );
            }
            _ => panic!("unexpected scope"),
        }
    }
    assert!(view.slots_at(2).is_none());
}

#[test]
fn phase_cancellation_never_tears_down_current_snapshot() {
    use Phase::*;
    let phases = [
        Admission,
        Sources,
        Masters,
        Keys,
        PrepareStore,
        Resources,
        Strings,
        Links,
        Usage,
        Init,
        Validate,
        Publish,
    ];
    let src = fixture(0x801);
    let mut s = Session::new(2, 1 << 20);
    let old = s.load(&[plugin(&src)]).unwrap();
    let reader = s.reader();
    for (idx, phase) in phases.iter().enumerate() {
        let mut seen = Vec::new();
        let e = s
            .load_with(&[plugin(&src)], None, None, |p| {
                seen.push(p);
                assert_eq!(reader.current().unwrap().generation(), 1);
                p != *phase
            })
            .err()
            .unwrap();
        assert_eq!(e.phase, *phase);
        assert_eq!(&seen, &phases[..=idx]);
        assert_eq!(
            reader.current().unwrap().forms()[0].handle,
            old.forms()[0].handle
        );
    }
    assert_eq!(s.load(&[plugin(&src)]).unwrap().generation(), 2);
}

#[test]
fn retained_readers_count_towards_generation_and_byte_limits() {
    let src = fixture(0x801);
    let mut s = Session::new(2, 1 << 20);
    let old = s.load(&[plugin(&src)]).unwrap();
    let charge = old.retained_charge();
    let next = s.load(&[plugin(&src)]).unwrap();
    let old_handle = old.forms()[0].handle;
    assert!(old.registry().form(old_handle).is_ok());
    assert!(next.registry().form(old_handle).is_err());
    assert_eq!(
        s.load(&[plugin(&src)]).err().unwrap().phase,
        Phase::Admission
    );
    drop(old);
    assert_eq!(s.load(&[plugin(&src)]).unwrap().generation(), 3);
    let mut exact = Session::new(3, 2 * charge);
    let pinned = exact.load(&[plugin(&src)]).unwrap();
    assert_eq!(exact.load(&[plugin(&src)]).unwrap().generation(), 2);
    assert_eq!(
        exact.load(&[plugin(&src)]).err().unwrap().phase,
        Phase::Admission
    );
    drop(pinned);
    assert_eq!(exact.load(&[plugin(&src)]).unwrap().generation(), 3);
    let mut tiny = Session::new(3, charge - 1);
    assert!(tiny.load(&[plugin(&src)]).is_err());
    assert!(tiny.reader().current().is_none());
}

#[test]
fn missing_targets_and_duplicate_names_report_failure_not_success() {
    let good = fixture(0x801);
    let bad = fixture(0x823);
    let mut s = Session::new(2, 1 << 20);
    s.load(&[plugin(&good)]).unwrap();
    let e = s.load(&[plugin(&bad)]).err().unwrap();
    assert_eq!(e.phase, Phase::Validate);
    assert!(e.detail.contains("Unbound"), "{e:?}");
    assert_eq!(
        s.load(&[plugin(&good), plugin(&good)]).err().unwrap().phase,
        Phase::Masters
    );
    assert_eq!(s.reader().current().unwrap().generation(), 1);
}

struct Closeable {
    source: MemorySource,
    closed: AtomicBool,
}
impl ByteSource for Closeable {
    fn len(&self) -> u64 {
        self.source.len()
    }
    fn identity(&self) -> &SourceIdentity {
        self.source.identity()
    }
    fn guarantee(&self) -> ImmutabilityGuarantee {
        self.source.guarantee()
    }
    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        self.source.read_some_at(offset, dst)
    }
    fn validate_handle(&self) -> Result<(), SourceError> {
        if self.closed.load(Ordering::Acquire) {
            Err(SourceError::HandleClosed {
                generation: self.identity().generation(),
            })
        } else {
            Ok(())
        }
    }
    fn validate_path_target(&self) -> Result<(), SourceError> {
        Ok(())
    }
}

#[test]
fn invalidated_source_after_validation_cannot_replace_good_snapshot() {
    let src = Closeable {
        source: fixture(0x801),
        closed: AtomicBool::new(false),
    };
    let mut s = Session::new(2, 1 << 20);
    let first = s.load(&[plugin(&src)]).unwrap();
    let result = s.load_with(&[plugin(&src)], None, None, |phase| {
        if phase == Phase::Publish {
            src.closed.store(true, Ordering::Release);
        }
        true
    });
    assert_eq!(result.err().unwrap().phase, Phase::Publish);
    assert_eq!(
        first.forms()[0].handle,
        s.reader().current().unwrap().forms()[0].handle
    );
}

#[test]
fn usage_is_explicit_and_a_partial_trace_is_not_known_empty() {
    let src = fixture(0x801);
    let mut s = Session::new(2, 1 << 20);
    let v = s
        .load_with(
            &[plugin(&src)],
            None,
            Some(&mut |r, u| {
                let fs = r.forms_in_canonical_key_order();
                for (f, ev) in [
                    (fs[0], Event::ConstructEmpty),
                    (fs[1], Event::ObserveExisting),
                ] {
                    u.apply(Identity::from_form(f).unwrap(), ev)
                        .map_err(|e| format!("{e:?}"))?;
                }
                Ok(())
            }),
            |_| true,
        )
        .unwrap();
    assert_eq!(v.forms()[0].usage, UsageEvidence::KnownRows(0));
    assert!(matches!(v.forms()[1].usage, UsageEvidence::Partial(_)));
    let e = s
        .load_with(
            &[plugin(&src)],
            None,
            Some(&mut |_, _| Err("capture incomplete".into())),
            |_| true,
        )
        .err()
        .unwrap();
    assert_eq!(e.phase, Phase::Usage);
    assert_eq!(s.reader().current().unwrap().generation(), 1);
}

#[test]
fn reader_sees_old_generation_on_another_thread_until_publication() {
    let old_source = fixture(0x801);
    let new_source = fixture(0x802);
    let mut session = Session::new(2, 1 << 20);
    let first = session.load(&[plugin(&old_source)]).unwrap();
    let reader = session.reader();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (go_tx, go_rx) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || {
            session
                .load_with(&[plugin(&new_source)], None, None, |phase| {
                    if phase == Phase::Publish {
                        ready_tx.send(()).unwrap();
                        go_rx.recv().unwrap();
                    }
                    true
                })
                .unwrap()
        });
        ready_rx.recv().unwrap();
        let pinned = reader.current().unwrap();
        assert_eq!(pinned.generation(), 1);
        go_tx.send(()).unwrap();
        let second = writer.join().unwrap();
        assert_eq!(reader.current().unwrap().generation(), 2);
        assert_eq!(first.generation(), pinned.generation());
        assert_eq!(pinned.slots_at(1).unwrap()[0].raw, 0x801);
        assert_eq!(second.slots_at(1).unwrap()[0].raw, 0x802);
    });
}

#[test]
fn malformed_body_fails_in_real_prepare_stage_and_unreadable_header_in_sources() {
    let good = fixture(0x801);
    let broken = source(vec![(FourCc(*b"KYWD"), vec![vec![1, 2, 3, 4]])]);
    let empty = MemorySource::from_vec(vec![], ck_io::SourceGeneration::new(1));
    let mut s = Session::new(2, 1 << 20);
    let current = s.load(&[plugin(&good)]).unwrap();
    assert_eq!(
        s.load(&[plugin(&broken)]).err().unwrap().phase,
        Phase::PrepareStore
    );
    assert_eq!(
        s.load(&[plugin(&empty)]).err().unwrap().phase,
        Phase::Sources
    );
    assert_eq!(
        current.forms()[0].handle,
        s.reader().current().unwrap().forms()[0].handle
    );
}

#[test]
fn rejects_usage_with_foreign_registry_identity() {
    let src = fixture(0x801);
    let mut s = Session::new(2, 1 << 20);
    let result = s.load_with(
        &[plugin(&src)],
        None,
        Some(&mut |_, u| {
            *u = ck_usage::Usage::new(ck_usage::Source::Capture(123));
            Ok(())
        }),
        |_| true,
    );
    assert_eq!(result.err().unwrap().phase, Phase::Usage);
    assert!(s.reader().current().is_none());
}
