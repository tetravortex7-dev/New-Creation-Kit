mod common;

use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use ck_format::{Limits, SubrecordPolicy};
use ck_io::{
    prepare_reusable_source, read_exact_at, snapshot_coherent_within_budget,
    snapshot_source_within_budget, validate_for_publication, validate_path_against_identity,
    walk_source_for_publication, ByteSource, CancelToken, DescriptorSnapshot, FileIdentity,
    FileSource, FileTimestamp, ImmutabilityGuarantee, MemorySource, ReadWindow, ReusableSource,
    ReusePolicy, ShareMode, SnapshotCoherence, SourceError, SourceGeneration,
    SourceGenerationCounter, SourceWalkError, StaleReason, StorageLocality, UnprovenReason,
    WindowBudget, WindowBudgetTracker,
};
use common::{build_rich_plugin, MockByteSource, TempDirGuard};

#[test]
fn autonomous_handle_release_and_bounded_snapshot_decoupling() {
    let dir = TempDirGuard::new("release");
    let content = vec![0x5Au8; 4096];
    let path = dir.write_file("mod.esm", &content);
    let gen_counter = SourceGenerationCounter::default();

    let mut source = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();
    assert!(source.is_open());
    assert_eq!(source.share_mode(), ShareMode::AutonomousReadOnly);

    #[cfg(windows)]
    {
        assert_eq!(
            source.guarantee(),
            ImmutabilityGuarantee::StableHandleExcludedWriters
        );
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        assert!(fs::remove_file(&path).is_err());
    }

    source.close();
    assert!(!source.is_open());

    let mut buf = [0u8; 8];
    assert!(matches!(
        read_exact_at(&source, 0, &mut buf, None),
        Err(SourceError::HandleClosed { .. })
    ));
    assert!(matches!(
        read_exact_at(&source, 0, &mut [], None),
        Err(SourceError::HandleClosed { .. })
    ));
    assert!(matches!(
        source.validate_handle(),
        Err(SourceError::HandleClosed { .. })
    ));
    assert!(matches!(
        source.validate_path_target(),
        Err(SourceError::HandleClosed { .. })
    ));

    let snap_err = FileSource::open_bounded_snapshot(
        &path,
        ShareMode::AutonomousReadOnly,
        1024,
        gen_counter.allocate().unwrap(),
        gen_counter.allocate().unwrap(),
        None,
    )
    .unwrap_err();
    assert_eq!(
        snap_err,
        SourceError::BudgetExceeded {
            requested: 4096,
            limit: 1024,
            offset: 0,
        }
    );

    let snap = FileSource::open_bounded_snapshot(
        &path,
        ShareMode::AutonomousReadOnly,
        4096,
        gen_counter.allocate().unwrap(),
        gen_counter.allocate().unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(
        snap.guarantee(),
        ImmutabilityGuarantee::OwnedImmutableMemory
    );
    assert_eq!(snap.as_slice(), content.as_slice());

    fs::remove_file(&path).expect("snapshot must not hold OS handle");
    assert!(matches!(
        snap.validate_origin_path(),
        Err(SourceError::StaleSource {
            reason: StaleReason::PathMissing,
            ..
        })
    ));
    assert_eq!(snap.as_slice(), content.as_slice());
}

#[test]
fn truncation_extension_and_mtime_change_detected_fail_closed() {
    let dir = TempDirGuard::new("trunc");
    let orig = vec![0x33u8; 1024];
    let path = dir.write_file("shared.esp", &orig);
    let gen_counter = SourceGenerationCounter::default();

    let source = FileSource::open_with_share_mode(
        &path,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    assert_eq!(
        source.guarantee(),
        ImmutabilityGuarantee::MetadataOnlyUnproven {
            reason: UnprovenReason::NonExclusiveSharing
        }
    );

    let writer = OpenOptions::new().write(true).open(&path).unwrap();
    writer.set_len(512).unwrap();
    writer.sync_all().unwrap();
    drop(writer);

    assert!(matches!(
        source.validate_handle(),
        Err(SourceError::StaleSource {
            reason: StaleReason::Truncated {
                recorded_len: 1024,
                actual_len: 512,
            },
            ..
        })
    ));

    let mut tail = [0u8; 64];
    assert!(matches!(
        read_exact_at(&source, 600, &mut tail, None),
        Err(SourceError::StaleSource {
            reason: StaleReason::Truncated {
                recorded_len: 1024,
                actual_len: 512,
            },
            ..
        })
    ));
    drop(source);

    let path2 = dir.write_file("extend.esp", &orig);
    let source2 = FileSource::open_with_share_mode(
        &path2,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    let mut writer2 = OpenOptions::new().append(true).open(&path2).unwrap();
    writer2.write_all(&[0x77u8; 64]).unwrap();
    writer2.sync_all().unwrap();
    drop(writer2);

    assert!(matches!(
        source2.validate_handle(),
        Err(SourceError::StaleSource {
            reason: StaleReason::Extended {
                recorded_len: 1024,
                actual_len: 1088,
            },
            ..
        })
    ));
    drop(source2);

    let path3 = dir.write_file("mtime.esp", &orig);
    let orig_mtime = fs::metadata(&path3).unwrap().modified().unwrap();
    let source3 = FileSource::open_with_share_mode(
        &path3,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    let writer3 = OpenOptions::new().write(true).open(&path3).unwrap();
    writer3
        .set_modified(orig_mtime + std::time::Duration::from_secs(5))
        .unwrap();
    writer3.sync_all().unwrap();
    drop(writer3);

    assert!(matches!(
        source3.validate_handle(),
        Err(SourceError::StaleSource {
            reason: StaleReason::ModifiedTimeChanged { .. },
            ..
        })
    ));
}

#[test]
fn preexisting_writer_fails_autonomous_open_and_hard_link_downgrades_guarantee() {
    let dir = TempDirGuard::new("prewrite_hardlink");
    let data = vec![0x7Au8; 512];
    let path = dir.write_file("busy.esp", &data);
    let gen_counter = SourceGenerationCounter::default();

    let writer = OpenOptions::new().write(true).open(&path).unwrap();
    #[cfg(windows)]
    {
        let err = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap_err();
        assert!(matches!(
            err,
            SourceError::Pal(ck_io::PalError {
                kind: ck_io::PalErrorKind::SharingViolation,
                ..
            })
        ));
    }
    drop(writer);

    let linked = dir.file_path("busy_hardlink.esp");
    if fs::hard_link(&path, &linked).is_ok() {
        let src = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();
        #[cfg(windows)]
        {
            assert_eq!(
                src.guarantee(),
                ImmutabilityGuarantee::MetadataOnlyUnproven {
                    reason: UnprovenReason::MultipleHardLinks { link_count: 2 }
                }
            );
            assert!(matches!(
                prepare_reusable_source(
                    &src,
                    ReusePolicy::RequireGuaranteeOrFailClosed,
                    gen_counter.allocate().unwrap(),
                    None,
                ),
                Err(SourceError::ImmutabilityUnproven {
                    reason: UnprovenReason::MultipleHardLinks { link_count: 2 },
                    ..
                })
            ));
            let snapped = prepare_reusable_source(
                &src,
                ReusePolicy::RequireGuaranteeOrSnapshot {
                    max_snapshot_bytes: 1024,
                },
                gen_counter.allocate().unwrap(),
                None,
            )
            .unwrap();
            assert!(matches!(snapped, ReusableSource::OwnedSnapshot(_)));
        }
        drop(src);
        let _ = fs::remove_file(&linked);
    }
}

#[test]
fn replacement_with_identical_len_and_mtime_rejected_and_metadata_not_content_proof() {
    let dir = TempDirGuard::new("same_meta");
    let path = dir.write_file("plugin.esp", &[0xAAu8; 256]);
    let orig_mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let gen_counter = SourceGenerationCounter::default();

    let source_a = FileSource::open_with_share_mode(
        &path,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    let recorded_id = source_a.file_identity().clone();

    let moved_a = dir.file_path("plugin_old.esp");
    fs::rename(&path, &moved_a).expect("rename while SharedAll open");

    let mut file_b = File::create(&path).unwrap();
    file_b.write_all(&[0xBBu8; 256]).unwrap();
    file_b.set_modified(orig_mtime).unwrap();
    file_b.sync_all().unwrap();
    drop(file_b);

    source_a
        .validate_handle()
        .expect("open handle still references original file A");

    #[cfg(windows)]
    {
        assert!(matches!(
            source_a.validate_path_target(),
            Err(SourceError::StaleSource {
                reason: StaleReason::PathTargetReplaced,
                ..
            })
        ));
        assert!(matches!(
            validate_for_publication(&source_a),
            Err(SourceError::StaleSource {
                reason: StaleReason::PathTargetReplaced,
                ..
            })
        ));
        assert!(matches!(
            validate_path_against_identity(&recorded_id, &path),
            Err(SourceError::StaleSource {
                reason: StaleReason::PathTargetReplaced,
                ..
            })
        ));
    }

    drop(source_a);

    let inplace_path = dir.write_file("inplace.esp", &[0x11u8; 256]);
    let inplace_mtime = fs::metadata(&inplace_path).unwrap().modified().unwrap();
    let shared_src = FileSource::open_with_share_mode(
        &inplace_path,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    let inplace_id = shared_src.file_identity().clone();

    let mut w = OpenOptions::new().write(true).open(&inplace_path).unwrap();
    w.seek(SeekFrom::Start(0)).unwrap();
    w.write_all(&[0x22u8; 256]).unwrap();
    w.set_modified(inplace_mtime).unwrap();
    w.sync_all().unwrap();
    drop(w);

    let post_probe = validate_path_against_identity(&inplace_id, &inplace_path).unwrap();
    assert_eq!(
        post_probe,
        ImmutabilityGuarantee::MetadataOnlyUnproven {
            reason: UnprovenReason::HandleReleased
        }
    );
    assert!(!post_probe.is_strong_for_reuse());

    assert!(matches!(
        prepare_reusable_source(
            &shared_src,
            ReusePolicy::RequireGuaranteeOrFailClosed,
            gen_counter.allocate().unwrap(),
            None,
        ),
        Err(SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::NonExclusiveSharing,
            ..
        })
    ));

    let snap_reusable = prepare_reusable_source(
        &shared_src,
        ReusePolicy::RequireGuaranteeOrSnapshot {
            max_snapshot_bytes: 512,
        },
        gen_counter.allocate().unwrap(),
        None,
    )
    .unwrap();
    assert!(matches!(snap_reusable, ReusableSource::OwnedSnapshot(_)));
    assert_eq!(
        snap_reusable.guarantee(),
        ImmutabilityGuarantee::OwnedImmutableMemory
    );

    assert!(matches!(
        prepare_reusable_source(
            &shared_src,
            ReusePolicy::RequireGuaranteeOrSnapshot {
                max_snapshot_bytes: 128,
            },
            gen_counter.allocate().unwrap(),
            None,
        ),
        Err(SourceError::BudgetExceeded {
            requested: 256,
            limit: 128,
            offset: 0,
        })
    ));
}

#[test]
fn reuse_policy_borrows_strong_sources_without_copy_and_snapshots_when_forced() {
    let dir = TempDirGuard::new("reuse_strong");
    let data = vec![0x42u8; 512];
    let path = dir.write_file("strong.esm", &data);
    let gen_counter = SourceGenerationCounter::default();

    let mem = MemorySource::from_vec(data.clone(), gen_counter.allocate().unwrap());
    let mem_reused = prepare_reusable_source(
        &mem,
        ReusePolicy::RequireGuaranteeOrFailClosed,
        gen_counter.allocate().unwrap(),
        None,
    )
    .unwrap();
    assert!(matches!(mem_reused, ReusableSource::Borrowed(_)));

    let file = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();
    #[cfg(windows)]
    {
        let file_reused = prepare_reusable_source(
            &file,
            ReusePolicy::RequireGuaranteeOrFailClosed,
            gen_counter.allocate().unwrap(),
            None,
        )
        .unwrap();
        assert!(matches!(file_reused, ReusableSource::Borrowed(_)));

        let forced_snap = prepare_reusable_source(
            &file,
            ReusePolicy::AlwaysBoundedSnapshot {
                max_snapshot_bytes: 1024,
            },
            gen_counter.allocate().unwrap(),
            None,
        )
        .unwrap();
        assert!(matches!(forced_snap, ReusableSource::OwnedSnapshot(_)));
    }
}

#[test]
fn concurrent_reads_writer_exclusion_cancellation_and_budget_race_semantics() {
    let dir = TempDirGuard::new("races");
    let data: Vec<u8> = (0..131_072usize)
        .map(|i| ((i * 131 + 17) & 0xFF) as u8)
        .collect();
    let path = dir.write_file("concurrent.esm", &data);

    let file = Arc::new(FileSource::open_autonomous(&path, SourceGeneration::new(1)).unwrap());
    let mem = Arc::new(MemorySource::from_vec(
        data.clone(),
        SourceGeneration::new(2),
    ));
    let expected = Arc::new(data);
    let done = Arc::new(AtomicBool::new(false));

    let writer_path = path.clone();
    let writer_done = Arc::clone(&done);
    let writer_thread = thread::spawn(move || {
        let mut rejected = 0u32;
        while !writer_done.load(Ordering::Acquire) {
            if OpenOptions::new().write(true).open(&writer_path).is_err() {
                rejected += 1;
            }
            thread::yield_now();
        }
        rejected
    });

    let mut handles = Vec::new();
    for tid in 0..4usize {
        let f = Arc::clone(&file);
        let m = Arc::clone(&mem);
        let exp = Arc::clone(&expected);
        handles.push(thread::spawn(move || {
            let budget = WindowBudget::new(4096, 4096);
            let mut f_win = ReadWindow::new(4096, &budget).unwrap();
            let mut m_win = ReadWindow::new(4096, &budget).unwrap();
            for step in 0..64usize {
                let off = ((tid * 19_997 + step * 1_973) % (exp.len() - 512)) as u64;
                let len = 512u64;
                let fb = f_win.load_exact(f.as_ref(), off, len, None).unwrap();
                let mb = m_win.load_exact(m.as_ref(), off, len, None).unwrap();
                let start = off as usize;
                assert_eq!(fb, &exp[start..start + 512]);
                assert_eq!(mb, &exp[start..start + 512]);
            }
        }));
    }

    for h in handles {
        h.join().expect("reader thread clean");
    }
    done.store(true, Ordering::Release);
    let writer_rejections = writer_thread.join().expect("writer thread clean");
    #[cfg(windows)]
    {
        assert!(writer_rejections > 0);
        validate_for_publication(file.as_ref()).expect("still valid after concurrent reads");
    }
    #[cfg(not(windows))]
    {
        let _ = writer_rejections;
        assert!(matches!(
            validate_for_publication(file.as_ref()),
            Err(SourceError::ImmutabilityUnproven { .. })
        ));
    }

    let tracker = WindowBudgetTracker::new(256);
    let mut budget_threads = Vec::new();
    for _ in 0..8 {
        let tr = tracker.clone();
        budget_threads.push(thread::spawn(move || {
            for _ in 0..100 {
                if let Ok(lease) = tr.try_reserve(64) {
                    assert!(tr.in_use_bytes() <= tr.limit_bytes());
                    thread::yield_now();
                    drop(lease);
                }
            }
        }));
    }
    for h in budget_threads {
        h.join().expect("budget thread clean");
    }
    assert_eq!(tracker.in_use_bytes(), 0);

    let cancel = CancelToken::new();
    let cancel_trigger = cancel.clone();
    let slow_mock = MockByteSource::new(vec![0x99u8; 8192], SourceGeneration::new(9))
        .with_max_chunk(1)
        .with_cancel_on_call(25, cancel_trigger);
    let mut dst = vec![0u8; 8192];
    let res = read_exact_at(&slow_mock, 0, &mut dst, Some(&cancel));
    assert!(matches!(res, Err(SourceError::Cancelled { .. })));
}

#[test]
fn close_downgrades_guarantee_to_handle_released() {
    let dir = TempDirGuard::new("close_downgrade");
    let path = dir.write_file("close_me.esm", &[0x55u8; 256]);
    let mut source = FileSource::open_autonomous(&path, SourceGeneration::new(1)).unwrap();

    #[cfg(windows)]
    {
        assert_eq!(
            source.guarantee(),
            ImmutabilityGuarantee::StableHandleExcludedWriters
        );
        assert!(source.guarantee().is_strong_for_reuse());
    }

    source.close();
    assert!(!source.is_open());
    assert_eq!(
        source.guarantee(),
        ImmutabilityGuarantee::MetadataOnlyUnproven {
            reason: UnprovenReason::HandleReleased,
        }
    );
    assert!(!source.guarantee().is_strong_for_reuse());
    assert!(matches!(
        source.validate_publication_coherence(),
        Err(SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::HandleReleased,
            ..
        })
    ));
}

#[test]
fn non_local_and_unknown_storage_downgrade_even_with_file_id_info() {
    let base_snap = DescriptorSnapshot {
        identity: FileIdentity {
            volume_serial: 0xABCD_EF01_2345_6789,
            volume_serial_32: 0x2345_6789,
            file_index_64: 0x0000_0001_0000_0042,
            file_id_128: Some([0x7Fu8; 16]),
        },
        byte_len: 1024,
        modified: FileTimestamp::WindowsFileTime100ns(133_000_000_000_000_000),
        file_attributes: 0x20,
        link_count: 1,
        is_regular_disk_file: true,
        storage_locality: StorageLocality::LocalFixedDisk,
        is_reparse_point: false,
        is_readonly_attr: false,
    };

    assert_eq!(
        ImmutabilityGuarantee::classify_open_file(&base_snap, ShareMode::AutonomousReadOnly),
        ImmutabilityGuarantee::StableHandleExcludedWriters
    );

    for locality in [
        StorageLocality::Remote,
        StorageLocality::RemovableOrOther,
        StorageLocality::Unknown,
    ] {
        let mut snap = base_snap;
        snap.storage_locality = locality;
        let guarantee =
            ImmutabilityGuarantee::classify_open_file(&snap, ShareMode::AutonomousReadOnly);
        assert_eq!(
            guarantee,
            ImmutabilityGuarantee::MetadataOnlyUnproven {
                reason: UnprovenReason::NonLocalOrUnknownStorage { locality },
            }
        );
        assert!(!guarantee.is_strong_for_reuse());
    }

    let mut non_disk = base_snap;
    non_disk.is_regular_disk_file = false;
    assert_eq!(
        ImmutabilityGuarantee::classify_open_file(&non_disk, ShareMode::AutonomousReadOnly),
        ImmutabilityGuarantee::MetadataOnlyUnproven {
            reason: UnprovenReason::NotRegularDiskFile,
        }
    );
}

#[test]
fn shared_writer_snapshot_marks_unproven_coherence_and_fails_closed_for_publication() {
    let dir = TempDirGuard::new("snapshot_coherence");
    let plugin = build_rich_plugin(false, false);
    let path = dir.write_file("coherence.esm", &plugin);
    let gen_counter = SourceGenerationCounter::default();

    let shared = FileSource::open_with_share_mode(
        &path,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();

    let coherent_err = snapshot_coherent_within_budget(
        &shared,
        plugin.len() as u64,
        gen_counter.allocate().unwrap(),
        None,
    )
    .unwrap_err();
    assert!(matches!(
        coherent_err,
        SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::NonExclusiveSharing,
            ..
        }
    ));

    let shared_snap = snapshot_source_within_budget(
        &shared,
        plugin.len() as u64,
        gen_counter.allocate().unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(
        shared_snap.guarantee(),
        ImmutabilityGuarantee::OwnedImmutableMemory
    );
    assert_eq!(
        shared_snap.snapshot_coherence(),
        SnapshotCoherence::UnprovenOrigin {
            reason: UnprovenReason::NonExclusiveSharing,
        }
    );
    assert!(!shared_snap.snapshot_coherence().is_coherent());

    assert!(matches!(
        prepare_reusable_source(
            &shared_snap,
            ReusePolicy::RequireGuaranteeOrFailClosed,
            gen_counter.allocate().unwrap(),
            None,
        ),
        Err(SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::NonExclusiveSharing,
            ..
        })
    ));

    let mut win = ReadWindow::new(1024, &WindowBudget::new(1024, 1024)).unwrap();
    let pub_err = walk_source_for_publication(
        &shared_snap,
        &mut win,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        None,
        |_, _, _| Ok(()),
    )
    .unwrap_err();
    assert!(matches!(
        pub_err,
        SourceWalkError::Source(SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::NonExclusiveSharing,
            ..
        })
    ));
    drop(shared);

    let auto = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();
    #[cfg(windows)]
    {
        let coherent_snap = snapshot_coherent_within_budget(
            &auto,
            plugin.len() as u64,
            gen_counter.allocate().unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(
            coherent_snap.snapshot_coherence(),
            SnapshotCoherence::CoherentSource
        );
        let sum = walk_source_for_publication(
            &coherent_snap,
            &mut win,
            Limits::load_lab_default(),
            SubrecordPolicy::Deferred,
            None,
            |_, _, _| Ok(()),
        )
        .unwrap();
        assert_eq!(sum.input_bytes, plugin.len() as u64);
    }
}
