use super::*;
use ck_io::{MemorySource, SourceGeneration};

#[test]
fn spawn_failure_after_each_partial_start_joins_all_workers() {
    for i in 0..MAX_WORKERS {
        let mut run = Session::new(Config {
            workers: MAX_WORKERS,
            ..Config::default()
        });
        run.fail_spawn = Some(i);
        let err = run.run(&[], |_| panic!()).unwrap_err();
        assert!(matches!(err.failure, Failure::Spawn{index,..} if index==i));
        assert_eq!(run.reserved_bytes(), 0);
    }
}

#[test]
fn actual_fallible_window_allocation_failure_returns_leases() {
    let run = Session::new(Config {
        workers: MAX_WORKERS,
        window_bytes: isize::MAX as usize + 1,
        budget_bytes: u64::MAX,
        ..Config::default()
    });
    let err = run.run(&[], |_| panic!()).unwrap_err();
    assert!(matches!(
        err.failure,
        Failure::Source(SourceError::AllocationFailed { .. })
    ));
    assert_eq!(run.reserved_bytes(), 0);
}

#[test]
fn base_and_windows_and_worker_state_are_charged_before_admission() {
    for workers in [1, 2, 4, 6] {
        let cfg = Config {
            workers,
            window_bytes: 31,
            ..Config::default()
        };
        let base = CALLER_ALLOWANCE
            + size_of::<Session>() as u64
            + input::parser_allowance(cfg.format)
            + if workers == 1 {
                0
            } else {
                (workers * WORKER_STACK) as u64
            }
            + workers as u64 * ck_decode::ZLIB_DECODER_WORKING_BYTES
            + ((workers + 1) * 31) as u64;
        let session = Session::new(cfg);
        assert_eq!(session.run(&[], |_| false).unwrap().peak_reserved, base);
        assert_eq!(session.reserved_bytes(), 0);
        let data = MemorySource::from_vec(vec![], SourceGeneration::new(1));
        let tight = Session::new(Config {
            budget_bytes: base - 1,
            ..cfg
        });
        assert!(matches!(
            tight.run(&[&data], |_| false).unwrap_err().failure,
            Failure::BudgetExceeded { .. }
        ));
        assert_eq!(tight.reserved_bytes(), 0);
    }
}

#[test]
fn waits_for_worker_tls_on_success_partial_start_and_unwinding() {
    use std::sync::{atomic::AtomicUsize, mpsc};
    use std::time::Duration;

    static EXITS: AtomicUsize = AtomicUsize::new(0);
    struct Exit;
    impl Drop for Exit {
        fn drop(&mut self) {
            thread::sleep(Duration::from_millis(30));
            EXITS.fetch_add(1, Ordering::Release);
        }
    }
    thread_local! {static MARKER: Exit=const {Exit};}
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        for (partial, unwind) in [
            (Some(3), false),
            (Some(1), false),
            (None, true),
            (None, false),
        ] {
            let mut session = Session::new(Config {
                workers: MAX_WORKERS,
                ..Config::default()
            });
            session.fail_spawn = partial;
            session.worker_start = Some(|| MARKER.with(|_| {}));
            let before = EXITS.load(Ordering::Acquire);
            let data = MemorySource::from_vec(
                include_bytes!("../../ck-decode/tests/fixtures/l-w1/plugin.bin").to_vec(),
                SourceGeneration::new(1),
            );

            let result = session.run(&[&data], |_| {
                assert!(!unwind, "consumer panic");
                true
            });
            assert_eq!(
                EXITS.load(Ordering::Acquire) - before,
                partial.unwrap_or(MAX_WORKERS)
            );
            assert_eq!(session.reserved_bytes(), 0);
            if partial.is_some() {
                assert!(matches!(result.unwrap_err().failure, Failure::Spawn { .. }));
            } else if unwind {
                assert_eq!(result.unwrap_err().failure, Failure::CallerPanic);
            } else {
                assert_eq!(result.unwrap().records, 4);
            }
        }
        tx.send(()).unwrap();
    });
    assert!(!matches!(
        rx.recv_timeout(Duration::from_secs(5)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    handle.join().unwrap();
}
