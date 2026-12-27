use std::fmt::Write;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc, Arc,
};
use std::thread;
use std::time::Duration;

use ck_decode::{DecodeErrorKind, DecodeLimits};
use ck_format::{ErrorKind, WalkEvent};
use ck_io::{
    ByteSource, ImmutabilityGuarantee, MemorySource, SourceError, SourceGeneration, SourceIdentity,
    StaleReason,
};
use ck_prep::*;

const PLUGIN: &[u8] = include_bytes!("../../ck-decode/tests/fixtures/l-w1/plugin.bin");
const EXPECTED: &str = include_str!("../../ck-decode/tests/fixtures/l-w1/expected.txt");

fn config(workers: usize, width: usize) -> Config {
    Config {
        workers,
        window_bytes: width,
        decode: DecodeLimits::strict_subrecords(),
        ..Config::default()
    }
}

fn memory(bytes: Vec<u8>) -> MemorySource {
    MemorySource::from_vec(bytes, SourceGeneration::new(7))
}

fn timed(f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        f();
        tx.send(()).unwrap();
    });
    if matches!(
        rx.recv_timeout(Duration::from_secs(15)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ) {
        panic!("pipeline timed out");
    }
    handle.join().unwrap();
}

fn plugin(count: usize, body: &[u8]) -> Vec<u8> {
    let mut bytes = PLUGIN[..42].to_vec();
    for i in 0..count {
        let mut header = PLUGIN[66..90].to_vec();
        header[4..8].copy_from_slice(&(body.len() as u32).to_le_bytes());
        header[12..16].copy_from_slice(&(i as u32).to_le_bytes());
        bytes.extend(header);
        bytes.extend(body);
    }
    bytes
}

struct Probe<F> {
    inner: MemorySource,
    read: F,
    stale: AtomicBool,
}

impl<F: Fn(u64, usize) -> Result<usize, SourceError>> Probe<F> {
    fn new(bytes: Vec<u8>, read: F) -> Self {
        Self {
            inner: memory(bytes),
            read,
            stale: AtomicBool::new(false),
        }
    }
}

impl<F: Fn(u64, usize) -> Result<usize, SourceError>> ByteSource for Probe<F> {
    fn len(&self) -> u64 {
        self.inner.len()
    }
    fn identity(&self) -> &SourceIdentity {
        self.inner.identity()
    }
    fn guarantee(&self) -> ImmutabilityGuarantee {
        self.inner.guarantee()
    }
    fn validate_handle(&self) -> Result<(), SourceError> {
        Ok(())
    }
    fn validate_path_target(&self) -> Result<(), SourceError> {
        if self.stale.load(Ordering::Acquire) {
            return Err(SourceError::StaleSource {
                reason: StaleReason::PathTargetReplaced,
                generation: self.identity().generation(),
            });
        }
        Ok(())
    }
    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        let len = (self.read)(offset, dst.len())?;
        self.inner.read_some_at(offset, &mut dst[..len])
    }
}

fn golden(source: Source<'_>, cfg: Config) {
    let session = Session::new(cfg);
    let mut text = String::new();
    let mut events = Vec::new();
    let caller = thread::current().id();
    let summary = session
        .run(&[source], |item| {
            assert_eq!(thread::current().id(), caller);
            assert_eq!(
                item.position,
                Position {
                    file: 0,
                    event: events.len() as u64
                }
            );
            match item.framing {
                WalkEvent::BeginGroup(_) => events.push('['),
                WalkEvent::EndGroup(_) => events.push(']'),
                WalkEvent::Record(rec) => {
                    events.push('R');
                    let view = item.record.unwrap();
                    let b = view.binding();
                    assert_eq!(rec.seq, b.record_seq);
                    assert_eq!(rec.header, b.header);
                    write!(
                        text,
                        "{} {} {} {} {} {} {} {} {}:",
                        b.record_seq,
                        b.header_span.offset,
                        b.payload_span.offset,
                        b.header.record_type.to_u32_le(),
                        b.header.form_id,
                        b.header.flags,
                        b.header.data_size,
                        b.compressed_envelope
                            .map_or(b.header.data_size, |e| e.declared_uncompressed_size),
                        u8::from(b.is_compressed())
                    )
                    .unwrap();
                    for byte in view.body() {
                        write!(text, "{byte:02x}").unwrap();
                    }
                    text.push('\n');
                    if cfg.decode.retain_streamed_compressed_original {
                        assert_eq!(
                            view.reconstruct_held_original(191).unwrap(),
                            b.total_record_span().unwrap().slice(0, PLUGIN).unwrap()
                        );
                    }
                }
            }
            true
        })
        .unwrap();
    assert_eq!(events.into_iter().collect::<String>(), "R[RRR]");
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        EXPECTED.lines().collect::<Vec<_>>()
    );
    assert_eq!(
        (summary.events, summary.records, summary.peak_inflight),
        (6, 4, cfg.workers)
    );
    assert_eq!(session.reserved_bytes(), 0);
}

#[test]
fn native_l_all_descriptors_and_bytes_including_split_input() {
    timed(|| {
        let input = Probe::new(PLUGIN.to_vec(), |_, _| Ok(1));
        for w in [1, 2, 4, 6] {
            for width in [1, 2, 23, 24, 25, 38, 191] {
                let mut cfg = config(w, width);
                golden(&input, cfg);
                cfg.decode.retain_streamed_compressed_original = true;
                golden(&input, cfg);
            }
        }
    });
}

#[cfg(windows)]
#[test]
fn native_l_file_source() {
    let file = ck_io::FileSource::open_autonomous(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ck-decode/tests/fixtures/l-w1/plugin.bin"
        ),
        SourceGeneration::new(5),
    )
    .unwrap();
    for w in [1, 2, 4, 6] {
        golden(&file, config(w, 23));
    }
}

#[test]
fn large_xxxx_body_and_tes4_cross_many_windows() {
    timed(|| {
        let mut body = b"XXXX\x04\0\0\0\x01\0DATA\0\0".to_vec();
        body.resize(body.len() + 65536, 0xab);
        let mut bytes = PLUGIN[..42].to_vec();
        bytes.extend_from_slice(b"MAST\x02\0a\0DATA\x08\0abcdefgh");
        bytes[4..8].copy_from_slice(&40u32.to_le_bytes());
        bytes.extend_from_slice(&plugin(2, &body)[42..]);
        let input = Probe::new(bytes, |_, len| Ok(len.min(5)));
        for w in [1, 2, 4, 6] {
            for width in [1, 2, 23, 24, 25] {
                let session = Session::new(config(w, width));
                let stats = session
                    .run(&[&input], |ev| {
                        let v = ev.record.unwrap();
                        if v.record_seq() == 0 {
                            let WalkEvent::Record(r) = ev.framing else {
                                panic!()
                            };
                            assert_eq!(r.tes4.as_ref().unwrap().masters.len(), 1);
                        } else {
                            assert_eq!(v.body(), body);
                            assert_eq!(
                                v.subrecords().next().unwrap().unwrap().data_span.len,
                                65536
                            );
                        }
                        true
                    })
                    .unwrap();
                assert_eq!(stats.events, 3);
                assert_eq!(session.reserved_bytes(), 0);
            }
        }
    });
}

#[test]
fn ordered_files_many_wraps_and_slow_consumer() {
    timed(|| {
        let a = memory(plugin(257, &PLUGIN[90..105]));
        let b = memory(PLUGIN.to_vec());
        for w in [1, 2, 4, 6] {
            let session = Session::new(config(w, 25));
            let mut seen = [0; 2];
            let s = session
                .run(&[&a, &b], |ev| {
                    let file = ev.position.file;
                    assert_eq!(ev.position.event, seen[file]);
                    if file == 1 {
                        assert_eq!(seen[0], 258);
                    }
                    if file == 0 {
                        assert_eq!(ev.record.unwrap().record_seq(), seen[0]);
                    }
                    if ev.position.event % 64 == 0 {
                        thread::sleep(Duration::from_millis(2));
                    }
                    seen[file] += 1;
                    true
                })
                .unwrap();
            assert_eq!((s.events, s.records, s.peak_inflight), (264, 262, w));
            assert_eq!(seen, [258, 6]);
            assert_eq!(session.reserved_bytes(), 0);
        }
    });
}

#[test]
fn tight_budget_drains_then_retries_once_or_returns_exact_shortfall() {
    timed(|| {
        let mut body = b"DATA\xfa\x0f".to_vec();
        body.resize(4096, 0);
        let input = memory(plugin(20, &body));
        for workers in [1, 2, 4, 6] {
            let mut cfg = config(workers, 1);
            let base = Session::new(cfg).run(&[], |_| false).unwrap().peak_reserved;
            cfg.budget_bytes = base + 4096;
            let session = Session::new(cfg);
            let summary = session.run(&[&input], |_| true).unwrap();
            assert_eq!(summary.records, 21);
            assert_eq!(summary.peak_reserved, cfg.budget_bytes);
            if workers > 1 {
                assert!(summary.pressure_drains >= 19);
            }
            assert_eq!(session.reserved_bytes(), 0);
            cfg.budget_bytes -= 1;
            let session = Session::new(cfg);
            let mut calls = 0;
            let err = session
                .run(&[&input], |_| {
                    calls += 1;
                    true
                })
                .unwrap_err();
            assert_eq!(calls, 1);
            assert_eq!(err.position, Position { file: 0, event: 1 });
            assert_eq!(
                err.failure,
                Failure::BudgetExceeded {
                    requested: 4096,
                    available: 4095,
                    offset: 66
                }
            );
            assert_eq!(session.reserved_bytes(), 0);
        }
    });
}

#[test]
fn earlier_decode_failure_wins_over_faster_bad_record_and_later_framing() {
    timed(|| {
        let mut bad = plugin(2, b"oops");
        bad.push(0);
        for w in [1, 2, 4, 6] {
            let later = AtomicBool::new(false);
            let input = Probe::new(bad.clone(), |offset, len| {
                if offset == 94 {
                    later.store(true, Ordering::Release);
                }
                if w > 1 && offset == 66 {
                    for _ in 0..1000 {
                        if later.load(Ordering::Acquire) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(1));
                    }
                    thread::sleep(Duration::from_millis(3));
                }
                Ok(len)
            });
            let session = Session::new(config(w, 1));
            let mut seen = vec![];
            let e = session
                .run(&[&input], |ev| {
                    seen.push(ev.position.event);
                    true
                })
                .unwrap_err();
            assert_eq!(seen, [0]);
            assert_eq!(e.position, Position { file: 0, event: 1 });
            assert!(
                matches!(e.failure,Failure::Decode(ref d) if d.record_seq==Some(1) && matches!(d.kind,DecodeErrorKind::SubrecordValidationFailed(_)))
            );
            if w > 1 {
                assert!(later.load(Ordering::Acquire));
            }
            assert_eq!(session.reserved_bytes(), 0);
            let mut bytes = plugin(2, &[]);
            bytes.push(0);
            let session = Session::new(config(w, 1));
            let err = session.run(&[&memory(bytes)], |_| true).unwrap_err();
            assert_eq!(err.position.event, 3);
            assert!(
                matches!(err.failure, Failure::Format(f) if f.kind==ErrorKind::TruncatedHeader)
            );
            assert_eq!(session.reserved_bytes(), 0);
        }
    });
}

#[test]
fn bad_zlib_and_consumer_refusal_preserve_first_event() {
    timed(|| {
        let mut bytes = PLUGIN.to_vec();
        bytes[133] = 0;
        let source = memory(bytes);
        for w in [1, 2, 4, 6] {
            for stop in [true, false] {
                let session = Session::new(config(w, 1));
                let mut seen = vec![];
                let err = session
                    .run(&[&source], |ev| {
                        seen.push(ev.position.event);
                        !stop || ev.position.event != 2
                    })
                    .unwrap_err();
                assert_eq!(seen, [0, 1, 2]);
                if stop {
                    assert_eq!(err.position.event, 2);
                    assert_eq!(err.failure, Failure::ConsumerStopped);
                } else {
                    assert_eq!(err.position.event, 3);
                    assert!(
                        matches!(err.failure,Failure::Decode(d) if matches!(d.kind,DecodeErrorKind::InvalidZlibHeader{..}))
                    );
                }
                assert_eq!(session.reserved_bytes(), 0);
            }
        }
    });
}

#[test]
fn worker_read_failure_worker_panic_and_consumer_panic_join() {
    timed(|| {
        for w in [1, 2, 4, 6] {
            for mode in 0..3 {
                let input = Probe::new(plugin(10, &PLUGIN[90..105]), |offset, len| {
                    if offset == 105 {
                        if mode == 0 {
                            return Ok(0);
                        }
                        if mode == 1 {
                            panic!("injected worker panic");
                        }
                    }
                    Ok(len)
                });
                let session = Session::new(config(w, 1));
                let err = session
                    .run(&[&input], |ev| {
                        if mode == 2 && ev.position.event == 1 {
                            panic!("consumer");
                        }
                        true
                    })
                    .unwrap_err();
                match mode {
                    0 => {
                        assert_eq!(err.position.event, 2);
                        assert!(matches!(
                            err.failure,
                            Failure::Source(SourceError::UnexpectedEof { .. })
                        ));
                    }
                    1 if w > 1 => assert_eq!(err.failure, Failure::WorkerPanic),
                    _ => assert_eq!(err.failure, Failure::CallerPanic),
                }
                assert_eq!(session.reserved_bytes(), 0);
            }
        }
    });
}

#[test]
fn cancel_before_start_from_callback_and_from_last_read() {
    timed(|| {
        for w in [1, 2, 4, 6] {
            for mode in 0..3 {
                let session = Session::new(config(w, 1));
                if mode == 0 {
                    session.cancel();
                }
                let input = Probe::new(plugin(2, &PLUGIN[90..105]), |offset, len| {
                    if offset == 105 && mode == 2 {
                        session.cancel();
                    }
                    Ok(len)
                });
                let mut seen = vec![];
                let err = session
                    .run(&[&input], |ev| {
                        seen.push(ev.position.event);
                        if mode == 1 {
                            session.cancel();
                        }
                        true
                    })
                    .unwrap_err();
                assert_eq!(err.failure, Failure::Cancelled);
                assert!(!seen.contains(&2));
                if mode == 1 {
                    assert_eq!(seen, [0]);
                }
                assert_eq!(session.reserved_bytes(), 0);
                assert_eq!(
                    session.run(&[], |_| true).unwrap_err().failure,
                    Failure::AlreadyStarted
                );
            }
        }
    });
}

#[test]
fn full_ring_cancellation_and_slow_head_or_tail_have_bounded_admission() {
    timed(|| {
        for workers in [2, 4, 6] {
            for (slow, cancel) in [(1, true), (1, false), (9, false)] {
                let session = Arc::new(Session::new(config(workers, 1)));
                let started = Arc::new(AtomicUsize::new(0));
                let observed = started.clone();
                let (tx, rx) = mpsc::channel();
                let (resume, release) = mpsc::channel();
                let paused = std::sync::Mutex::new(release);
                let data = Probe::new(plugin(9, &PLUGIN[90..105]), move |offset, len| {
                    if offset >= 66 && (offset - 66) % 39 == 0 {
                        let index = (offset - 66) / 39 + 1;
                        observed.fetch_add(1, Ordering::AcqRel);
                        if index == slow {
                            tx.send(()).unwrap();
                            paused
                                .lock()
                                .unwrap()
                                .recv_timeout(Duration::from_secs(5))
                                .unwrap();
                        }
                    }
                    Ok(len)
                });
                let other = session.clone();
                let handle = thread::spawn(move || {
                    let mut seen = vec![];
                    let result = other.run(&[&data], |ev| {
                        seen.push(ev.position.event);
                        true
                    });
                    (result, seen)
                });
                rx.recv_timeout(Duration::from_secs(3)).unwrap();
                if slow == 1 {
                    for _ in 0..1000 {
                        if started.load(Ordering::Acquire) == workers {
                            break;
                        }
                        thread::sleep(Duration::from_millis(1));
                    }
                    assert_eq!(started.load(Ordering::Acquire), workers);
                }
                if cancel {
                    session.cancel();
                }
                resume.send(()).unwrap();
                let (result, seen) = handle.join().unwrap();
                if cancel {
                    assert_eq!(result.unwrap_err().failure, Failure::Cancelled);
                    assert_eq!(seen, [0]);
                } else {
                    assert_eq!(result.unwrap().peak_inflight, workers);
                    assert_eq!(seen, (0..10).collect::<Vec<_>>());
                }
                assert_eq!(session.reserved_bytes(), 0);
            }
        }
    });
}

#[test]
fn publication_rechecks_earlier_files_and_rejects_invalid_widths() {
    for w in [0, 3, 5, 7] {
        let run = Session::new(config(w, 5));
        assert_eq!(
            run.run(&[], |_| true).unwrap_err().failure,
            Failure::InvalidConfig
        );
    }
    let first = Probe::new(PLUGIN.to_vec(), |_, n| Ok(n));
    let next = memory(PLUGIN.to_vec());
    let run = Session::new(config(4, 2));
    let err = run
        .run(&[&first, &next], |event| {
            if event.position.file == 1 {
                first.stale.store(true, Ordering::Release);
            }
            true
        })
        .unwrap_err();
    assert_eq!(err.position.file, 0);
    assert!(matches!(
        err.failure,
        Failure::Source(SourceError::StaleSource { .. })
    ));
    assert_eq!(run.reserved_bytes(), 0);
}
#[test]
fn buffered_header_and_prefix_verification_uses_bound_scanner_bytes() {
    for w in [1, 2, 4, 6] {
        let calls = AtomicUsize::new(0);
        let source = Probe::new(PLUGIN.to_vec(), |offset, n| {
            assert!(matches!(offset, 0 | 24 | 90 | 129));
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(n)
        });
        golden(&source, config(w, PLUGIN.len()));
        assert_eq!(calls.load(Ordering::Relaxed), 1 + w.min(3));
    }
}

#[test]
fn too_large_declared_result_is_not_corrupt_data() {
    for w in [1, 2, 4, 6] {
        let mut cfg = config(w, 23);
        cfg.format.max_single_record_bytes = 50;
        let session = Session::new(cfg);
        let mut seen = vec![];
        let err = session
            .run(&[&memory(PLUGIN.to_vec())], |e| {
                seen.push(e.position.event);
                true
            })
            .unwrap_err();
        assert_eq!(err.position.event, 3);
        assert_eq!(seen, [0, 1, 2]);
        assert_eq!(
            err.failure,
            Failure::BudgetExceeded {
                requested: 78,
                available: 50,
                offset: 105
            }
        );
        assert_eq!(session.reserved_bytes(), 0);
    }
}

#[test]
fn pressure_drain_preserves_prior_error_position_and_stops_immediately() {
    timed(|| {
        let mut body = b"DATA\xfa\x0f".to_vec();
        body.resize(4096, 0);
        let mut bytes = plugin(3, &body);
        bytes[70..72].copy_from_slice(&4096u16.to_le_bytes());
        let input = memory(bytes);
        let mut cfg = config(4, 1);
        cfg.budget_bytes = Session::new(cfg).run(&[], |_| false).unwrap().peak_reserved + 4096;
        let session = Session::new(cfg);
        let mut seen = vec![];
        let err = session
            .run(&[&input], |e| {
                seen.push(e.position.event);
                true
            })
            .unwrap_err();
        assert_eq!(err.position.event, 1);
        assert_eq!(seen, [0]);
        assert!(matches!(err.failure, Failure::Decode(_)));
        assert_eq!(session.reserved_bytes(), 0);
    });
}

#[test]
fn repeated_compressed_streams_charge_both_live_outputs() {
    timed(|| {
        let mut bytes = PLUGIN[..42].to_vec();
        for _ in 0..64 {
            bytes.extend_from_slice(&PLUGIN[105..167]);
        }
        let source = memory(bytes);
        for (w, slots) in [(1, 4), (2, 4), (4, 4), (6, 4), (6, 6)] {
            let mut cfg = config(w, 1);
            cfg.decode.retain_streamed_compressed_original = true;
            let base = Session::new(cfg).run(&[], |_| false).unwrap().peak_reserved;
            cfg.budget_bytes = base + slots as u64 * (78 + 38);
            let session = Session::new(cfg);
            let mut count = 0;
            let summary = session
                .run(&[&source], |ev| {
                    let v = ev.record.unwrap();
                    assert_eq!(v.record_seq(), count);
                    if count != 0 {
                        assert_eq!(v.reconstruct_held_original(62).unwrap(), &PLUGIN[105..167]);
                        assert_eq!(&v.body()[6..], b"native reference\0\xff".repeat(4));
                    }
                    count += 1;
                    true
                })
                .unwrap();
            assert_eq!(count, 65);
            assert_eq!(summary.peak_inflight, w.min(slots));
            if w > slots {
                assert!(summary.pressure_drains > 0);
            }
            assert!(summary.peak_reserved >= base + w.min(slots) as u64 * (78 + 38));
            assert!(summary.peak_reserved <= cfg.budget_bytes);
            assert_eq!(session.reserved_bytes(), 0);
        }
    });
}

#[test]
fn cancellation_during_pressure_drain_never_admits_the_waiting_record() {
    timed(|| {
        let mut body = b"DATA\xfa\x0f".to_vec();
        body.resize(4096, 0);
        let reads = AtomicUsize::new(0);
        let source = Probe::new(plugin(4, &body), |_, len| {
            if len == 4096 {
                reads.fetch_add(1, Ordering::Relaxed);
            }
            Ok(len)
        });
        let mut cfg = config(4, 1);
        cfg.budget_bytes = Session::new(cfg).run(&[], |_| false).unwrap().peak_reserved + 4096;
        let session = Session::new(cfg);
        let err = session
            .run(&[&source], |ev| {
                if ev.position.event == 1 {
                    session.cancel();
                }
                true
            })
            .unwrap_err();
        assert_eq!(err.failure, Failure::Cancelled);
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        assert_eq!(session.reserved_bytes(), 0);
    });
}

#[test]
fn session_cancel_observer_is_read_only_and_reflects_cancel_across_workers() {
    timed(|| {
        for w in [1, 2, 4, 6] {
            let session = Session::new(config(w, 16));
            let observer = session.cancel_observer();
            assert!(!session.is_cancelled());
            assert!(!observer.is_cancelled());
            let source = memory(plugin(16, &PLUGIN[90..105]));
            let err = session
                .run(&[&source], |ev| {
                    if ev.position.event == 1 {
                        assert!(!observer.is_cancelled());
                        session.cancel();
                        assert!(observer.is_cancelled());
                        assert!(session.is_cancelled());
                    }
                    true
                })
                .unwrap_err();
            assert_eq!(err.failure, Failure::Cancelled);
            assert!(observer.is_cancelled());
            assert_eq!(session.reserved_bytes(), 0);
        }
    });
}

#[path = "pipeline/review.rs"]
mod review;
