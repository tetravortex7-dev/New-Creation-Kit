use super::*;
use std::panic::panic_any;

struct CancelOnDrop {
    session: Arc<Session>,
    dropped: Arc<AtomicBool>,
    panic_again: bool,
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.session.cancel();
        self.dropped.store(true, Ordering::Release);
        if self.panic_again {
            panic!("panic in payload destructor");
        }
    }
}

#[test]
fn caller_payload_can_reenter_cancel() {
    timed(|| {
        for workers in [1, 2, 4, 6] {
            for panic_again in [false, true] {
                let session = Arc::new(Session::new(config(workers, 1)));
                let dropped = Arc::new(AtomicBool::new(false));
                let err = session
                    .run(&[&memory(PLUGIN.to_vec())], |_| {
                        panic_any(CancelOnDrop {
                            session: session.clone(),
                            dropped: dropped.clone(),
                            panic_again,
                        })
                    })
                    .unwrap_err();
                assert_eq!(err.failure, Failure::CallerPanic);
                assert!(dropped.load(Ordering::Acquire));
                assert_eq!(session.reserved_bytes(), 0);
            }
        }
    });
}

#[test]
fn worker_payload_can_reenter_cancel_and_panic() {
    timed(|| {
        for workers in [2, 4, 6] {
            for panic_again in [false, true] {
                let session = Arc::new(Session::new(config(workers, 1)));
                let dropped = Arc::new(AtomicBool::new(false));
                let source = Probe::new(PLUGIN.to_vec(), |offset, n| {
                    if offset == 90 {
                        panic_any(CancelOnDrop {
                            session: session.clone(),
                            dropped: dropped.clone(),
                            panic_again,
                        });
                    }
                    Ok(n)
                });
                let err = session.run(&[&source], |_| true).unwrap_err();
                assert_eq!(err.failure, Failure::WorkerPanic);
                assert!(dropped.load(Ordering::Acquire));
                assert_eq!(session.reserved_bytes(), 0);
            }
        }
    });
}

#[test]
fn transient_peak_includes_output_when_retention_is_refused() {
    timed(|| {
        let mut body = b"DATA\xfa\x0f".to_vec();
        body.resize(4096, 0);
        let mut bytes = plugin(1, &body);
        bytes.extend_from_slice(&PLUGIN[105..167]);
        let source = memory(bytes);
        let mut cfg = config(2, 1);
        cfg.decode.retain_streamed_compressed_original = true;
        let base = Session::new(cfg).run(&[], |_| false).unwrap().peak_reserved;
        for (allowance, peak) in [
            (4174, 4174),
            (4173, 4096),
            (4211, 4096 + 18 + size_of::<ck_format::Tes4Header>() as u64),
            (4212, 4212),
        ] {
            cfg.budget_bytes = base + allowance;
            let session = Session::new(cfg);
            let summary = session
                .run(&[&source], |e| {
                    let v = e.record.unwrap();
                    if v.record_seq() == 2 {
                        assert_eq!(v.reconstruct_held_original(62).unwrap(), &PLUGIN[105..167]);
                    }
                    true
                })
                .unwrap();
            assert_eq!(session.reserved_bytes(), 0);
            assert_eq!(summary.records, 3);
            assert_eq!(summary.peak_reserved, base + peak, "allowance {allowance}");
            if allowance < 4212 {
                assert!(summary.pressure_drains >= 1);
            }
        }
    });
}

#[test]
fn compressed_stream_limit_is_a_budget_failure() {
    for workers in [1, 2, 4, 6] {
        for width in [1, 191] {
            let mut cfg = config(workers, width);
            cfg.decode.max_compressed_stream_bytes = 33;
            let session = Session::new(cfg);
            let err = session
                .run(&[&memory(PLUGIN.to_vec())], |_| true)
                .unwrap_err();
            assert_eq!(err.position.event, 3);
            assert_eq!(
                err.failure,
                Failure::BudgetExceeded {
                    requested: 34,
                    available: 33,
                    offset: 133
                }
            );
            assert_eq!(session.reserved_bytes(), 0);
            cfg.decode.max_compressed_stream_bytes = 34;
            golden(&memory(PLUGIN.to_vec()), cfg);
        }
    }
}

fn extended_body() -> Vec<u8> {
    let mut bytes = b"XXXX\x04\0\0\0\x01\0DATA\0\0".to_vec();
    bytes.extend((0..65536).map(|i| (i % 251) as u8));
    bytes
}

#[test]
fn all_splits_in_xxxx_marker_length_next_header_and_compressed_prefix() {
    timed(|| {
        let body = extended_body();
        let mut bytes = plugin(1, &body);
        let compressed = bytes.len();
        bytes.extend_from_slice(&PLUGIN[105..167]);
        let prefix = compressed + 24;
        for cut in (67..82).chain(prefix + 1..prefix + 4) {
            let split = AtomicBool::new(false);
            let source = Probe::new(bytes.clone(), |offset, n| {
                let start = offset as usize;
                if start < cut && cut < start + n {
                    split.store(true, Ordering::Relaxed);
                    return Ok(cut - start);
                }
                Ok(n)
            });
            let session = Session::new(config(2, 1));
            let summary = session
                .run(&[&source], |item| {
                    let record = item.record.unwrap();
                    match record.record_seq() {
                        0 => {}
                        1 => {
                            assert_eq!(record.body(), body);
                            assert_eq!(
                                record.subrecords().next().unwrap().unwrap().data_span.len,
                                65536
                            );
                        }
                        2 => assert_eq!(&record.body()[6..], b"native reference\0\xff".repeat(4)),
                        _ => panic!(),
                    }
                    true
                })
                .unwrap();
            assert!(split.load(Ordering::Relaxed), "cut {cut}");
            assert_eq!(summary.records, 3);
            assert_eq!(session.reserved_bytes(), 0);
        }
    });
}

#[test]
fn large_stream_retention_charges_exact_capacity_across_many_chunks() {
    use ck_decode::STREAM_CHUNK_STACK_BYTES as CHUNK;
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;

    timed(|| {
        let mut body = extended_body();
        body.extend_from_slice(b"XXXX\x04\0\0\x80\x01\0DATA\0\0");
        for word in 0..24576u32 {
            body.extend_from_slice(&word.wrapping_mul(2654435761).to_le_bytes());
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&body).unwrap();
        let stream = encoder.finish().unwrap();
        assert!(stream.len() > 8 * CHUNK && stream.len() < body.len());
        let mut record = PLUGIN[105..129].to_vec();
        record[4..8].copy_from_slice(&((stream.len() + 4) as u32).to_le_bytes());
        record.extend_from_slice(&(body.len() as u32).to_le_bytes());
        record.extend_from_slice(&stream);
        let mut data = PLUGIN[..42].to_vec();
        data.extend_from_slice(&record);
        for workers in [1, 2, 4, 6] {
            for retain in [false, true] {
                let mut cfg = config(workers, 1);
                cfg.decode.retain_streamed_compressed_original = retain;
                let base = Session::new(cfg).run(&[], |_| false).unwrap().peak_reserved;
                let required = body.len() + if retain { stream.len() + 4 } else { 0 };
                let chunks = AtomicUsize::new(0);
                let source = Probe::new(data.clone(), |offset, n| {
                    if offset >= 70 {
                        assert!(n <= CHUNK);
                        chunks.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(n)
                });
                cfg.budget_bytes = base + required as u64;
                let session = Session::new(cfg);
                let summary = session
                    .run(&[&source], |item| {
                        let v = item.record.unwrap();
                        if v.record_seq() == 1 {
                            assert_eq!(v.body(), body);
                            assert_eq!(v.stats().consumed_stream_bytes, stream.len() as u64);
                            if retain {
                                assert_eq!(
                                    v.reconstruct_held_original(record.len() as u64).unwrap(),
                                    record
                                );
                            } else {
                                assert!(v.original().borrowed_raw_payload().is_none());
                            }
                        }
                        true
                    })
                    .unwrap();
                assert_eq!(summary.records, 2);
                assert_eq!(summary.peak_reserved, cfg.budget_bytes);
                assert_eq!(session.reserved_bytes(), 0);
                assert_eq!(chunks.load(Ordering::Relaxed), stream.len().div_ceil(CHUNK));
                cfg.budget_bytes -= 1;
                let tight = Session::new(cfg);
                let err = tight.run(&[&source], |_| true).unwrap_err();
                let requested = if retain { stream.len() + 4 } else { body.len() } as u64;
                assert_eq!(err.position.event, 1);
                assert_eq!(
                    err.failure,
                    Failure::BudgetExceeded {
                        requested,
                        available: requested - 1,
                        offset: if retain { 66 } else { 70 }
                    }
                );
                assert_eq!(tight.reserved_bytes(), 0);
                assert_eq!(chunks.load(Ordering::Relaxed), stream.len().div_ceil(CHUNK));
            }
        }
    });
}
