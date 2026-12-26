mod common;

use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};

use ck_format::{HedrFields, Limits, RecordHeader, SubrecordPolicy, FOURCC_HEDR, FOURCC_TES4};
use ck_io::{
    read_exact_at, reconstruct_source_bytes, snapshot_source_within_budget,
    validate_for_publication, walk_source, walk_source_for_publication, ByteSource, FileSource,
    ImmutabilityGuarantee, MemorySource, ReadWindow, ShareMode, SnapshotCoherence, SourceError,
    SourceGeneration, SourceGenerationCounter, StaleReason, UnprovenReason, WindowBudget,
    WindowBudgetTracker,
};
use common::{append_subrecord, build_rich_plugin, make_record, MockByteSource, TempDirGuard};

#[test]
fn shared_all_window_never_returns_stale_bytes_on_truncation_or_same_mtime_rewrite() {
    let dir = TempDirGuard::new("shared_window_stale");
    let path = dir.write_file("mutable.esp", &[0xAAu8; 256]);
    let orig_mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let gen_counter = SourceGenerationCounter::default();

    let shared = FileSource::open_with_share_mode(
        &path,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    let mut win = ReadWindow::new(128, &WindowBudget::new(128, 128)).unwrap();

    let first = win.load_exact(&shared, 0, 64, None).unwrap();
    assert_eq!(first, &[0xAAu8; 64]);
    assert!(!win.contains_range(shared.identity(), 0, 16));
    assert_eq!(win.slice_range(shared.identity(), 0, 16).unwrap(), None);

    let mut w = OpenOptions::new().write(true).open(&path).unwrap();
    w.seek(SeekFrom::Start(0)).unwrap();
    w.write_all(&[0xBBu8; 256]).unwrap();
    w.set_modified(orig_mtime).unwrap();
    w.sync_all().unwrap();
    drop(w);

    let second = win.load_exact(&shared, 0, 32, None).unwrap();
    assert_eq!(second, &[0xBBu8; 32]);
    assert_eq!(win.stats().cache_hits, 0);
    assert_eq!(win.stats().overlap_bytes_reused, 0);

    let overlapped = win.load_exact(&shared, 16, 48, None).unwrap();
    assert_eq!(overlapped, &[0xBBu8; 48]);
    assert_eq!(win.stats().cache_hits, 0);
    assert_eq!(win.stats().overlap_bytes_reused, 0);

    let trunc = OpenOptions::new().write(true).open(&path).unwrap();
    trunc.set_len(128).unwrap();
    trunc.sync_all().unwrap();
    drop(trunc);

    let win_err = win.load_exact(&shared, 0, 32, None).unwrap_err();
    assert!(matches!(
        win_err,
        SourceError::StaleSource {
            reason: StaleReason::Truncated {
                recorded_len: 256,
                actual_len: 128,
            },
            ..
        }
    ));
    assert_eq!(win.valid_len(), 0);

    let mut direct_buf = [0u8; 16];
    let direct_err = read_exact_at(&shared, 0, &mut direct_buf, None).unwrap_err();
    assert!(matches!(
        direct_err,
        SourceError::StaleSource {
            reason: StaleReason::Truncated {
                recorded_len: 256,
                actual_len: 128,
            },
            ..
        }
    ));
}

#[test]
fn validate_for_publication_rejects_unproven_file_and_unproven_snapshot() {
    let dir = TempDirGuard::new("strict_pub");
    let path = dir.write_file("shared.esp", &[0x11u8; 256]);
    let gen_counter = SourceGenerationCounter::default();

    let shared = FileSource::open_with_share_mode(
        &path,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    let file_err = validate_for_publication(&shared).unwrap_err();
    assert!(matches!(
        file_err,
        SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::NonExclusiveSharing,
            ..
        }
    ));

    let unproven_snap =
        snapshot_source_within_budget(&shared, 256, gen_counter.allocate().unwrap(), None).unwrap();
    assert_eq!(
        unproven_snap.snapshot_coherence(),
        SnapshotCoherence::UnprovenOrigin {
            reason: UnprovenReason::NonExclusiveSharing,
        }
    );
    let snap_err = validate_for_publication(&unproven_snap).unwrap_err();
    assert!(matches!(
        snap_err,
        SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::NonExclusiveSharing,
            ..
        }
    ));

    let coherent_mem = MemorySource::from_vec(vec![0x22u8; 64], gen_counter.allocate().unwrap());
    assert_eq!(
        validate_for_publication(&coherent_mem).unwrap(),
        ImmutabilityGuarantee::OwnedImmutableMemory
    );
}

#[test]
fn contains_range_and_slice_range_require_full_identity_even_with_same_generation() {
    let src_a = MemorySource::from_vec(vec![0xAAu8; 128], SourceGeneration::new(77));
    let src_b = MemorySource::from_vec(vec![0xBBu8; 128], SourceGeneration::new(77));
    assert_eq!(src_a.identity().generation(), src_b.identity().generation());
    assert_ne!(
        src_a.identity().instance_id(),
        src_b.identity().instance_id()
    );

    let mut win = ReadWindow::new(64, &WindowBudget::new(64, 64)).unwrap();
    let loaded = win.ensure_range(&src_a, 0, 32, None).unwrap();
    assert_eq!(&loaded[..32], &[0xAAu8; 32]);

    assert!(win.contains_range(src_a.identity(), 0, 16));
    assert_eq!(
        win.slice_range(src_a.identity(), 0, 16).unwrap(),
        Some(&[0xAAu8; 16][..])
    );

    assert!(!win.contains_range(src_b.identity(), 0, 16));
    assert_eq!(win.slice_range(src_b.identity(), 0, 16).unwrap(), None);
}

#[test]
fn window_accounts_real_allocated_capacity_against_strict_budget() {
    let cap = 256u64;
    let budget = WindowBudget::new(cap as usize, cap);
    let win = ReadWindow::new(cap, &budget).unwrap();
    assert_eq!(win.capacity(), cap as usize);
    assert!(win.allocated_capacity() as u64 <= cap);
    assert_eq!(win.leased_bytes(), 0);

    let tracker = WindowBudgetTracker::new(cap);
    let tracked = ReadWindow::new_tracked(cap, &tracker, cap as usize).unwrap();
    assert_eq!(tracked.capacity(), cap as usize);
    assert!(tracked.allocated_capacity() as u64 <= cap);
    assert_eq!(tracked.leased_bytes(), tracked.allocated_capacity() as u64);
    assert_eq!(tracker.in_use_bytes(), tracked.allocated_capacity() as u64);
    drop(tracked);
    assert_eq!(tracker.in_use_bytes(), 0);
}

#[test]
fn publication_walk_performs_exact_two_boundary_checks_not_four() {
    let plugin = build_rich_plugin(false, false);
    let mock = MockByteSource::new(plugin.clone(), SourceGeneration::new(1))
        .with_guarantee(ImmutabilityGuarantee::StableHandleExcludedWriters);
    let mut win = ReadWindow::new(256, &WindowBudget::new(256, 256)).unwrap();

    let summary = walk_source_for_publication(
        &mock,
        &mut win,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        None,
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(summary.input_bytes, plugin.len() as u64);
    assert_eq!(mock.validate_handle_calls(), 2);
    assert_eq!(mock.validate_path_calls(), 2);
}

fn build_tiny_hedr_plugin(num_records: u32, next_form_id: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    let mut hedr_bytes = Vec::with_capacity(12);
    HedrFields {
        version_bits: 1.0f32.to_bits(),
        num_records,
        next_form_id,
    }
    .write_to(&mut hedr_bytes);
    append_subrecord(&mut payload, FOURCC_HEDR.0, &hedr_bytes);
    make_record(
        RecordHeader {
            record_type: FOURCC_TES4,
            data_size: 0,
            flags: 0,
            form_id: 0,
            timestamp: 0,
            version_control_info: 0,
            internal_version: 131,
            unknown: 0,
        },
        &payload,
    )
}

#[test]
fn shared_all_repeat_walk_and_reconstruct_same_window_see_rewritten_hedr_with_restored_mtime() {
    let dir = TempDirGuard::new("shared_walk_rewrite");
    let plugin_v1 = build_tiny_hedr_plugin(1, 0x0000_0801);
    let plugin_v2 = build_tiny_hedr_plugin(7, 0x0000_0999);
    let plugin_v3 = build_tiny_hedr_plugin(9, 0x0000_0ABC);
    assert_eq!(plugin_v1.len(), plugin_v2.len());
    assert_eq!(plugin_v1.len(), plugin_v3.len());

    let path = dir.write_file("tiny_shared.esp", &plugin_v1);
    let orig_mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let gen_counter = SourceGenerationCounter::default();
    let limits = Limits::load_lab_default();

    let shared = FileSource::open_with_share_mode(
        &path,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    let mut win = ReadWindow::new(256, &WindowBudget::new(256, 256)).unwrap();

    let sum1 = walk_source(
        &shared,
        &mut win,
        limits,
        SubrecordPolicy::Strict,
        None,
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(sum1.tes4.hedr.num_records, 1);
    assert_eq!(sum1.tes4.hedr.next_form_id, 0x0000_0801);
    assert!(win.as_slice().is_empty());

    let (rebuilt1, sum_r1, _) = reconstruct_source_bytes(
        &shared,
        &mut win,
        limits,
        SubrecordPolicy::Strict,
        None,
        256,
    )
    .unwrap();
    assert_eq!(rebuilt1, plugin_v1);
    assert_eq!(sum_r1.tes4.hedr.next_form_id, 0x0000_0801);
    assert!(win.as_slice().is_empty());

    assert_eq!(
        win.load_exact(&shared, 0, plugin_v1.len() as u64, None)
            .unwrap(),
        plugin_v1.as_slice()
    );
    assert_eq!(win.as_slice(), plugin_v1.as_slice());

    let mut w = OpenOptions::new().write(true).open(&path).unwrap();
    w.seek(SeekFrom::Start(0)).unwrap();
    w.write_all(&plugin_v2).unwrap();
    w.set_modified(orig_mtime).unwrap();
    w.sync_all().unwrap();
    drop(w);

    let sum2 = walk_source(
        &shared,
        &mut win,
        limits,
        SubrecordPolicy::Strict,
        None,
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(sum2.tes4.hedr.num_records, 7);
    assert_eq!(sum2.tes4.hedr.next_form_id, 0x0000_0999);
    assert!(win.as_slice().is_empty());

    let (rebuilt2, sum_r2, _) = reconstruct_source_bytes(
        &shared,
        &mut win,
        limits,
        SubrecordPolicy::Strict,
        None,
        256,
    )
    .unwrap();
    assert_eq!(rebuilt2, plugin_v2);
    assert_ne!(rebuilt2, plugin_v1);
    assert_eq!(sum_r2.tes4.hedr.next_form_id, 0x0000_0999);
    assert!(win.as_slice().is_empty());

    assert_eq!(
        win.load_exact(&shared, 0, plugin_v2.len() as u64, None)
            .unwrap(),
        plugin_v2.as_slice()
    );

    let mut w2 = OpenOptions::new().write(true).open(&path).unwrap();
    w2.seek(SeekFrom::Start(0)).unwrap();
    w2.write_all(&plugin_v3).unwrap();
    w2.set_modified(orig_mtime).unwrap();
    w2.sync_all().unwrap();
    drop(w2);

    let (rebuilt3, sum_r3, _) = reconstruct_source_bytes(
        &shared,
        &mut win,
        limits,
        SubrecordPolicy::Strict,
        None,
        256,
    )
    .unwrap();
    assert_eq!(rebuilt3, plugin_v3);
    assert_ne!(rebuilt3, plugin_v2);
    assert_eq!(sum_r3.tes4.hedr.num_records, 9);
    assert_eq!(sum_r3.tes4.hedr.next_form_id, 0x0000_0ABC);
    assert!(win.as_slice().is_empty());
}
