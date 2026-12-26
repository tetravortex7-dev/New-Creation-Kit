mod common;

use ck_io::{
    read_available_at, read_exact_at, snapshot_source_within_budget, ByteSource, CancelToken,
    FileSource, ImmutabilityGuarantee, MemorySource, ReadWindow, SourceError, SourceGeneration,
    SourceGenerationCounter, WindowBudget, WindowBudgetTracker, MAX_CONSECUTIVE_INTERRUPTS,
};
use common::{MockByteSource, TempDirGuard};

#[test]
fn boundary_lengths_and_zero_length_exact_memory_and_file() {
    let dir = TempDirGuard::new("boundary");
    let gen_counter = SourceGenerationCounter::default();

    for &len in &[0usize, 1, 23, 24, 25, 63, 64, 65, 512] {
        let data: Vec<u8> = (0..len).map(|i| ((i * 37 + 13) & 0xFF) as u8).collect();
        let mem = MemorySource::from_vec(data.clone(), gen_counter.allocate().unwrap());
        let path = dir.write_file(&format!("len_{}.bin", len), &data);
        let file = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();

        assert_eq!(mem.len(), len as u64);
        assert_eq!(file.len(), len as u64);
        assert_eq!(mem.is_empty(), len == 0);
        assert_eq!(file.is_empty(), len == 0);

        read_exact_at(&mem, 0, &mut [], None).expect("mem zero at 0");
        read_exact_at(&file, 0, &mut [], None).expect("file zero at 0");
        read_exact_at(&mem, len as u64, &mut [], None).expect("mem zero at eof");
        read_exact_at(&file, len as u64, &mut [], None).expect("file zero at eof");

        assert!(matches!(
            read_exact_at(&mem, len as u64 + 1, &mut [], None),
            Err(SourceError::OutOfBounds {
                len: 0,
                source_len,
                ..
            }) if source_len == len as u64
        ));
        assert!(matches!(
            read_exact_at(&file, len as u64 + 1, &mut [], None),
            Err(SourceError::OutOfBounds {
                len: 0,
                source_len,
                ..
            }) if source_len == len as u64
        ));

        let mut one = [0u8; 1];
        assert!(matches!(
            read_exact_at(&mem, len as u64, &mut one, None),
            Err(SourceError::OutOfBounds { .. })
        ));
        assert!(matches!(
            read_exact_at(&file, len as u64, &mut one, None),
            Err(SourceError::OutOfBounds { .. })
        ));
        assert_eq!(
            read_available_at(&mem, len as u64, &mut one, None).unwrap(),
            0
        );
        assert_eq!(
            read_available_at(&file, len as u64, &mut one, None).unwrap(),
            0
        );

        if len > 0 {
            let mut m_all = vec![0u8; len];
            let mut f_all = vec![0u8; len];
            read_exact_at(&mem, 0, &mut m_all, None).unwrap();
            read_exact_at(&file, 0, &mut f_all, None).unwrap();
            assert_eq!(m_all, data);
            assert_eq!(f_all, data);

            let mid = len / 2;
            let mut m_tail = vec![0u8; len - mid + 4];
            let mut f_tail = vec![0u8; len - mid + 4];
            let mn = read_available_at(&mem, mid as u64, &mut m_tail, None).unwrap();
            let fn_ = read_available_at(&file, mid as u64, &mut f_tail, None).unwrap();
            assert_eq!(mn, len - mid);
            assert_eq!(fn_, len - mid);
            assert_eq!(&m_tail[..mn], &data[mid..]);
            assert_eq!(&f_tail[..fn_], &data[mid..]);
        }
    }
}

#[test]
fn overflow_and_checked_arithmetic_before_allocation() {
    let mem = MemorySource::from_vec(vec![1, 2, 3, 4], SourceGeneration::new(1));
    let mut buf = [0u8; 8];

    assert!(matches!(
        read_exact_at(&mem, u64::MAX, &mut buf[..1], None),
        Err(SourceError::OffsetOverflow {
            offset: u64::MAX,
            len: 1
        })
    ));
    assert!(matches!(
        read_exact_at(&mem, u64::MAX - 3, &mut buf, None),
        Err(SourceError::OffsetOverflow { .. })
    ));
    assert!(matches!(
        read_available_at(&mem, u64::MAX - 2, &mut buf, None),
        Err(SourceError::OffsetOverflow { .. })
    ));

    let budget = WindowBudget::new(1024, 4096);
    assert!(matches!(
        ReadWindow::new(0, &budget),
        Err(SourceError::InvalidWindowCapacity { requested: 0 })
    ));
    assert!(matches!(
        ReadWindow::new(u64::MAX, &budget),
        Err(SourceError::BudgetExceeded {
            requested: u64::MAX,
            limit: 1024,
            offset: 0
        })
    ));
    assert!(matches!(
        ReadWindow::new(1025, &budget),
        Err(SourceError::BudgetExceeded {
            requested: 1025,
            limit: 1024,
            offset: 0
        })
    ));

    let mut win = ReadWindow::new(16, &budget).unwrap();
    assert!(matches!(
        win.ensure_range(&mem, u64::MAX - 1, 4, None),
        Err(SourceError::OffsetOverflow { .. })
    ));
    assert!(matches!(
        win.ensure_range(&mem, 0, 17, None),
        Err(SourceError::BudgetExceeded {
            requested: 17,
            limit: 16,
            offset: 0
        })
    ));

    let tracker = WindowBudgetTracker::new(100);
    let _lease = tracker.try_reserve(60).unwrap();
    assert!(matches!(
        tracker.try_reserve(u64::MAX),
        Err(SourceError::BudgetExceeded {
            requested: u64::MAX,
            limit: 40,
            offset: 0
        })
    ));
    assert_eq!(tracker.in_use_bytes(), 60);

    assert!(matches!(
        SourceGeneration::new(u64::MAX).checked_next(),
        Err(SourceError::GenerationExhausted)
    ));
}

#[test]
fn short_reads_interrupts_premature_eof_and_protocol_violation() {
    let data: Vec<u8> = (0..100u8).collect();

    let mock_short = MockByteSource::new(data.clone(), SourceGeneration::new(1))
        .with_max_chunk(3)
        .with_interrupt_every(4);
    let mut out = vec![0u8; 100];
    read_exact_at(&mock_short, 0, &mut out, None).expect("retry short and interrupted");
    assert_eq!(out, data);
    assert!(mock_short.call_count() >= 34);

    let mock_inf_intr =
        MockByteSource::new(data.clone(), SourceGeneration::new(2)).with_always_interrupt();
    let err = read_exact_at(&mock_inf_intr, 10, &mut out[..10], None).unwrap_err();
    assert!(matches!(
        err,
        SourceError::TooManyInterrupts {
            offset: 10,
            retries
        } if retries == MAX_CONSECUTIVE_INTERRUPTS + 1
    ));

    let mock_eof = MockByteSource::new(data.clone(), SourceGeneration::new(3))
        .with_max_chunk(5)
        .with_premature_eof_at(27);
    let err = read_exact_at(&mock_eof, 10, &mut out[..30], None).unwrap_err();
    assert_eq!(
        err,
        SourceError::UnexpectedEof {
            offset: 10,
            expected: 30,
            read: 17,
            source_len: 100,
        }
    );

    let mock_bad =
        MockByteSource::new(data.clone(), SourceGeneration::new(4)).with_protocol_excess();
    let err = read_exact_at(&mock_bad, 0, &mut out[..10], None).unwrap_err();
    assert_eq!(
        err,
        SourceError::BackendProtocolViolation {
            offset: 0,
            requested: 10,
            returned: 11,
        }
    );
}

#[test]
fn window_reuse_overlap_slide_generation_isolation_and_budget_leases() {
    let data1: Vec<u8> = (0..256u16).map(|i| (i & 0xFF) as u8).collect();
    let data2: Vec<u8> = (0..256u16).map(|i| (255 - (i & 0xFF)) as u8).collect();
    let src1 = MockByteSource::new(data1.clone(), SourceGeneration::new(10))
        .with_guarantee(ImmutabilityGuarantee::StableHandleExcludedWriters);
    let src2 = MockByteSource::new(data2.clone(), SourceGeneration::new(11))
        .with_guarantee(ImmutabilityGuarantee::StableHandleExcludedWriters);

    let tracker = WindowBudgetTracker::new(128);
    let mut win1 = ReadWindow::new_tracked(64, &tracker, 64).unwrap();
    let win2 = ReadWindow::new_tracked(64, &tracker, 64).unwrap();
    assert_eq!(win1.leased_bytes(), win1.allocated_capacity() as u64);
    assert_eq!(tracker.in_use_bytes(), 128);
    assert_eq!(tracker.remaining_bytes(), 0);
    assert!(matches!(
        ReadWindow::new_tracked(1, &tracker, 64),
        Err(SourceError::BudgetExceeded { .. })
    ));
    drop(win2);
    assert_eq!(tracker.in_use_bytes(), 64);

    assert_eq!(win1.load_exact(&src1, 0, 0, None).unwrap(), &[]);
    assert_eq!(win1.stats().read_ops, 0);

    let s0 = win1.load_exact(&src1, 0, 24, None).unwrap();
    assert_eq!(s0, &data1[0..24]);
    assert_eq!(win1.stats().read_ops, 1);
    assert_eq!(win1.stats().bytes_fetched, 64);

    let s1 = win1.load_exact(&src1, 24, 24, None).unwrap();
    assert_eq!(s1, &data1[24..48]);
    assert_eq!(win1.stats().read_ops, 1);
    assert_eq!(win1.stats().cache_hits, 1);

    let s2 = win1.load_exact(&src1, 48, 32, None).unwrap();
    assert_eq!(s2, &data1[48..80]);
    assert_eq!(win1.stats().read_ops, 2);
    assert_eq!(win1.stats().overlap_bytes_reused, 16);
    assert_eq!(win1.stats().bytes_fetched, 64 + 48);

    let s3 = win1.load_exact(&src2, 48, 32, None).unwrap();
    assert_eq!(s3, &data2[48..80]);
    assert_eq!(win1.source_generation(), Some(SourceGeneration::new(11)));

    let failing_src =
        MockByteSource::new(data1, SourceGeneration::new(12)).with_premature_eof_at(10);
    let err = win1.ensure_range(&failing_src, 0, 32, None).unwrap_err();
    assert!(matches!(err, SourceError::UnexpectedEof { .. }));
    assert_eq!(win1.valid_len(), 0);
    assert_eq!(win1.source_generation(), None);

    drop(win1);
    assert_eq!(tracker.in_use_bytes(), 0);
}

#[test]
fn cancellation_before_and_during_reads_and_snapshot() {
    let data: Vec<u8> = (0..128u8).collect();
    let pre_cancel = CancelToken::new();
    pre_cancel.cancel();

    let mock_pre = MockByteSource::new(data.clone(), SourceGeneration::new(1));
    let mut dst = [0u8; 32];
    assert!(matches!(
        read_exact_at(&mock_pre, 0, &mut dst, Some(&pre_cancel)),
        Err(SourceError::Cancelled {
            offset: 0,
            bytes_read: 0
        })
    ));
    assert_eq!(mock_pre.call_count(), 0);
    assert!(matches!(
        read_exact_at(&mock_pre, 0, &mut [], Some(&pre_cancel)),
        Err(SourceError::Cancelled {
            offset: 0,
            bytes_read: 0
        })
    ));
    assert!(matches!(
        snapshot_source_within_budget(&mock_pre, 256, SourceGeneration::new(2), Some(&pre_cancel)),
        Err(SourceError::Cancelled {
            offset: 0,
            bytes_read: 0
        })
    ));

    let mid_cancel = CancelToken::new();
    let mock_mid = MockByteSource::new(data, SourceGeneration::new(3))
        .with_max_chunk(4)
        .with_cancel_on_call(3, mid_cancel.clone());
    let err = read_exact_at(&mock_mid, 16, &mut dst, Some(&mid_cancel)).unwrap_err();
    assert_eq!(
        err,
        SourceError::Cancelled {
            offset: 28,
            bytes_read: 12
        }
    );
}

#[test]
fn memory_source_keeps_backing_vec_without_second_allocation_or_copy() {
    let mut backing = Vec::new();
    backing.try_reserve_exact(4096).unwrap();
    backing.resize(4096, 0xA5);
    let ptr_before = backing.as_ptr();
    let cap_before = backing.capacity();

    let mem = MemorySource::from_vec(backing, SourceGeneration::new(1));
    assert_eq!(mem.as_slice().as_ptr(), ptr_before);
    assert_eq!(mem.backing_capacity(), cap_before);
    assert_eq!(mem.len(), 4096);

    let from_slice = MemorySource::from_slice(&[0x5Au8; 2048], SourceGeneration::new(2)).unwrap();
    assert_eq!(from_slice.len(), 2048);
    assert_eq!(from_slice.backing_capacity(), 2048);

    let snap = snapshot_source_within_budget(&mem, 4096, SourceGeneration::new(3), None).unwrap();
    assert_eq!(snap.len(), 4096);
    assert_eq!(snap.backing_capacity(), 4096);
    assert_eq!(snap.as_slice(), mem.as_slice());

    let cloned = snap.try_clone().unwrap();
    assert_eq!(cloned.as_slice(), snap.as_slice());
    assert_ne!(
        cloned.identity().instance_id(),
        snap.identity().instance_id()
    );
}

#[test]
fn ensure_range_zero_clears_old_source_and_enforces_unique_instance_binding() {
    let data_a: Vec<u8> = vec![0xAA; 128];
    let data_b: Vec<u8> = vec![0xBB; 128];
    let src_a = MockByteSource::new(data_a.clone(), SourceGeneration::new(1))
        .with_guarantee(ImmutabilityGuarantee::StableHandleExcludedWriters);
    let src_b = MockByteSource::new(data_b.clone(), SourceGeneration::new(2))
        .with_guarantee(ImmutabilityGuarantee::StableHandleExcludedWriters);

    let budget = WindowBudget::new(64, 64);
    let mut win = ReadWindow::new(64, &budget).unwrap();

    let loaded_a = win.ensure_range(&src_a, 0, 32, None).unwrap();
    assert_eq!(loaded_a.len(), 64);
    assert_eq!(&loaded_a[..32], &data_a[..32]);
    let reads_after_a = win.stats().read_ops;

    let empty_same = win.ensure_range(&src_a, 16, 0, None).unwrap();
    assert!(empty_same.is_empty());
    assert_eq!(win.source_generation(), Some(SourceGeneration::new(1)));
    assert_eq!(win.source_instance(), Some(src_a.identity().instance_id()));
    assert_eq!(win.stats().read_ops, reads_after_a);

    let hit_a = win.load_exact(&src_a, 16, 16, None).unwrap();
    assert_eq!(hit_a, &data_a[16..32]);
    assert_eq!(win.stats().read_ops, reads_after_a);

    let empty_switch = win.ensure_range(&src_b, 0, 0, None).unwrap();
    assert!(empty_switch.is_empty());
    assert!(win.as_slice().is_empty());
    assert_eq!(win.valid_len(), 0);
    assert_eq!(win.source_generation(), Some(SourceGeneration::new(2)));
    assert_eq!(win.source_instance(), Some(src_b.identity().instance_id()));
    assert_eq!(win.stats().read_ops, reads_after_a);

    let dup_gen_x = MockByteSource::new(vec![0x11; 128], SourceGeneration::new(77))
        .with_guarantee(ImmutabilityGuarantee::StableHandleExcludedWriters);
    let dup_gen_y = MockByteSource::new(vec![0x22; 128], SourceGeneration::new(77))
        .with_guarantee(ImmutabilityGuarantee::StableHandleExcludedWriters);
    assert_ne!(
        dup_gen_x.identity().instance_id(),
        dup_gen_y.identity().instance_id()
    );

    let sx = win.load_exact(&dup_gen_x, 0, 16, None).unwrap();
    assert_eq!(sx, &[0x11; 16]);

    let empty_dup_switch = win.ensure_range(&dup_gen_y, 0, 0, None).unwrap();
    assert!(empty_dup_switch.is_empty());
    assert!(win.as_slice().is_empty());
    assert_eq!(
        win.source_instance(),
        Some(dup_gen_y.identity().instance_id())
    );

    let sx2 = win.load_exact(&dup_gen_x, 0, 16, None).unwrap();
    assert_eq!(sx2, &[0x11; 16]);
    let sy = win.load_exact(&dup_gen_y, 0, 16, None).unwrap();
    assert_eq!(sy, &[0x22; 16]);
}
