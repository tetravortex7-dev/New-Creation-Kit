use super::*;
use ck_io::{MemorySource, SourceGeneration};

#[test]
fn spawn_failure_after_each_partial_start_joins_all_workers() {
    for i in 0..4 {
        let mut run = Session::new(Config {
            workers: 4,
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
        workers: 4,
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
    for workers in [1, 2, 4] {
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
