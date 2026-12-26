mod common;

use ck_format::{
    reconstruct_from_bytes, walk_plugin, FourCc, HedrFields, Limits, RecordHeader, SubrecordPolicy,
    WalkEvent, WalkSummary, FOURCC_HEDR, FOURCC_TES4,
};
use ck_io::{
    reconstruct_source_bytes, walk_source, walk_source_for_publication, ByteSource, CancelToken,
    FileSource, ImmutabilityGuarantee, MemorySource, ReadWindow, ShareMode, SourceError,
    SourceGenerationCounter, SourceWalkError, StaleReason, UnprovenReason, WindowBudget,
};
use common::{
    append_subrecord, build_rich_plugin, make_group, make_record, MockByteSource, TempDirGuard,
};

fn collect_events_from_source<S: ByteSource>(
    source: &S,
    window_cap: u64,
    limits: Limits,
    policy: SubrecordPolicy,
) -> (Vec<WalkEvent>, WalkSummary) {
    let budget = WindowBudget::new(window_cap as usize, window_cap);
    let mut window = ReadWindow::new(window_cap, &budget).expect("window");
    let mut events = Vec::new();
    let summary = walk_source(source, &mut window, limits, policy, None, |ev, _, _| {
        events.push(ev.clone());
        Ok(())
    })
    .expect("walk_source");
    (events, summary)
}

#[test]
fn memory_file_snapshot_and_short_read_equivalence_across_window_sizes() {
    let dir = TempDirGuard::new("equiv");
    let plugin_strict = build_rich_plugin(true, false);
    let plugin_opaque = build_rich_plugin(false, true);
    let limits = Limits::load_lab_default();
    let gen_counter = SourceGenerationCounter::default();

    let mut oracle_deferred_events = Vec::new();
    let oracle_deferred_summary =
        walk_plugin(&plugin_strict, limits, SubrecordPolicy::Deferred, |ev| {
            oracle_deferred_events.push(ev.clone());
            Ok(())
        })
        .expect("oracle deferred");
    let (oracle_reconstructed, _) =
        reconstruct_from_bytes(&plugin_strict, limits, SubrecordPolicy::Deferred)
            .expect("oracle reconstruct");
    assert_eq!(oracle_reconstructed, plugin_strict);

    let path = dir.write_file("rich.esm", &plugin_strict);
    let mem = MemorySource::from_vec(plugin_strict.clone(), gen_counter.allocate().unwrap());
    let file = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();
    let snap = FileSource::open_bounded_snapshot(
        &path,
        ShareMode::AutonomousReadOnly,
        plugin_strict.len() as u64,
        gen_counter.allocate().unwrap(),
        gen_counter.allocate().unwrap(),
        None,
    )
    .unwrap();
    let short_mock = MockByteSource::new(plugin_strict.clone(), gen_counter.allocate().unwrap())
        .with_max_chunk(7)
        .with_interrupt_every(11);

    for &win_cap in &[24u64, 25, 31, 64, 256, 4096, plugin_strict.len() as u64] {
        let min_tes4_cap = 128u64;
        if win_cap >= min_tes4_cap {
            let (m_ev, m_sum) =
                collect_events_from_source(&mem, win_cap, limits, SubrecordPolicy::Deferred);
            let (f_ev, f_sum) =
                collect_events_from_source(&file, win_cap, limits, SubrecordPolicy::Deferred);
            let (s_ev, s_sum) =
                collect_events_from_source(&snap, win_cap, limits, SubrecordPolicy::Deferred);
            let (k_ev, k_sum) =
                collect_events_from_source(&short_mock, win_cap, limits, SubrecordPolicy::Deferred);

            assert_eq!(m_ev, oracle_deferred_events);
            assert_eq!(f_ev, oracle_deferred_events);
            assert_eq!(s_ev, oracle_deferred_events);
            assert_eq!(k_ev, oracle_deferred_events);
            assert_eq!(m_sum, oracle_deferred_summary);
            assert_eq!(f_sum, oracle_deferred_summary);
            assert_eq!(s_sum, oracle_deferred_summary);
            assert_eq!(k_sum, oracle_deferred_summary);

            let budget = WindowBudget::new(win_cap as usize, win_cap);
            let mut f_win = ReadWindow::new(win_cap, &budget).unwrap();
            let (rebuilt, rebuilt_sum, _) = reconstruct_source_bytes(
                &file,
                &mut f_win,
                limits,
                SubrecordPolicy::Deferred,
                None,
                plugin_strict.len() as u64,
            )
            .expect("reconstruct file deferred");
            assert_eq!(rebuilt, plugin_strict);
            assert_eq!(rebuilt_sum, oracle_deferred_summary);
        }
    }

    let mut oracle_strict_events = Vec::new();
    let oracle_strict_summary =
        walk_plugin(&plugin_strict, limits, SubrecordPolicy::Strict, |ev| {
            oracle_strict_events.push(ev.clone());
            Ok(())
        })
        .expect("oracle strict");

    let strict_cap = 128 * 1024u64;
    let (m_ev, m_sum) =
        collect_events_from_source(&mem, strict_cap, limits, SubrecordPolicy::Strict);
    let (f_ev, f_sum) =
        collect_events_from_source(&file, strict_cap, limits, SubrecordPolicy::Strict);
    assert_eq!(m_ev, oracle_strict_events);
    assert_eq!(f_ev, oracle_strict_events);
    assert_eq!(m_sum, oracle_strict_summary);
    assert_eq!(f_sum, oracle_strict_summary);

    let budget = WindowBudget::new(strict_cap as usize, strict_cap);
    let mut f_win = ReadWindow::new(strict_cap, &budget).unwrap();
    let (rebuilt_strict, _, stats) = reconstruct_source_bytes(
        &file,
        &mut f_win,
        limits,
        SubrecordPolicy::Strict,
        None,
        plugin_strict.len() as u64,
    )
    .expect("reconstruct strict");
    assert_eq!(rebuilt_strict, plugin_strict);
    assert_eq!(stats.xxxx_markers_emitted, 1);
    assert_eq!(stats.compressed_envelopes_emitted, 1);

    let opaque_path = dir.write_file("opaque.esp", &plugin_opaque);
    let opaque_file =
        FileSource::open_autonomous(&opaque_path, gen_counter.allocate().unwrap()).unwrap();
    let mut oracle_opaque_events = Vec::new();
    let oracle_opaque_summary =
        walk_plugin(&plugin_opaque, limits, SubrecordPolicy::AllowOpaque, |ev| {
            oracle_opaque_events.push(ev.clone());
            Ok(())
        })
        .expect("oracle opaque");

    let (of_ev, of_sum) =
        collect_events_from_source(&opaque_file, 1024, limits, SubrecordPolicy::AllowOpaque);
    assert_eq!(of_ev, oracle_opaque_events);
    assert_eq!(of_sum, oracle_opaque_summary);
    let mut o_win = ReadWindow::new(1024, &WindowBudget::new(1024, 1024)).unwrap();
    let (rebuilt_opaque, _, _) = reconstruct_source_bytes(
        &opaque_file,
        &mut o_win,
        limits,
        SubrecordPolicy::AllowOpaque,
        None,
        plugin_opaque.len() as u64,
    )
    .unwrap();
    assert_eq!(rebuilt_opaque, plugin_opaque);
}

#[test]
fn tiny_window_budget_exceeded_cancel_and_publication_gates() {
    let dir = TempDirGuard::new("gates");
    let plugin = build_rich_plugin(true, false);
    let limits = Limits::load_lab_default();
    let gen_counter = SourceGenerationCounter::default();

    let mem = MemorySource::from_vec(plugin.clone(), gen_counter.allocate().unwrap());
    let mut tiny_win = ReadWindow::new(256, &WindowBudget::new(256, 256)).unwrap();
    let err = walk_source(
        &mem,
        &mut tiny_win,
        limits,
        SubrecordPolicy::Strict,
        None,
        |_, _, _| Ok(()),
    )
    .unwrap_err();
    assert!(matches!(
        err,
        SourceWalkError::Source(SourceError::BudgetExceeded { limit: 256, .. })
    ));

    let cancel = CancelToken::new();
    let mut count = 0u64;
    let mut win = ReadWindow::new(1024, &WindowBudget::new(1024, 1024)).unwrap();
    let cancel_err = walk_source(
        &mem,
        &mut win,
        limits,
        SubrecordPolicy::Deferred,
        Some(&cancel),
        |_, _, _| {
            count += 1;
            if count == 2 {
                cancel.cancel();
            }
            Ok(())
        },
    )
    .unwrap_err();
    assert!(matches!(
        cancel_err,
        SourceWalkError::Source(SourceError::Cancelled { .. })
    ));
    assert_eq!(count, 2);

    let path = dir.write_file("pub.esm", &plugin);
    let shared_file = FileSource::open_with_share_mode(
        &path,
        ShareMode::SharedAll,
        gen_counter.allocate().unwrap(),
    )
    .unwrap();
    let err = walk_source_for_publication(
        &shared_file,
        &mut win,
        limits,
        SubrecordPolicy::Deferred,
        None,
        |_, _, _| Ok(()),
    )
    .unwrap_err();
    assert!(matches!(
        err,
        SourceWalkError::Source(SourceError::ImmutabilityUnproven {
            reason: UnprovenReason::NonExclusiveSharing,
            ..
        })
    ));
    drop(shared_file);

    let auto_file = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();
    #[cfg(windows)]
    {
        let pub_sum = walk_source_for_publication(
            &auto_file,
            &mut win,
            limits,
            SubrecordPolicy::Deferred,
            None,
            |_, _, _| Ok(()),
        )
        .expect("autonomous file passes publication walk");
        assert_eq!(pub_sum.input_bytes, plugin.len() as u64);
    }

    let stale_mock = MockByteSource::new(plugin, gen_counter.allocate().unwrap())
        .with_guarantee(ImmutabilityGuarantee::StableHandleExcludedWriters);
    let stale_flag = stale_mock.stale_path_flag();
    let mid_err = walk_source_for_publication(
        &stale_mock,
        &mut win,
        limits,
        SubrecordPolicy::Deferred,
        None,
        |_, _, _| {
            stale_flag.store(true, std::sync::atomic::Ordering::Release);
            Ok(())
        },
    )
    .unwrap_err();
    assert!(matches!(
        mid_err,
        SourceWalkError::Source(SourceError::StaleSource {
            reason: StaleReason::PathTargetReplaced,
            ..
        })
    ));
}

#[test]
fn minimal_tes4_walks_and_reconstructs_on_24_25_31_byte_windows() {
    let dir = TempDirGuard::new("tiny_win");
    let mut tes4_payload = Vec::new();
    let mut hedr_bytes = Vec::new();
    HedrFields {
        version_bits: 1.0f32.to_bits(),
        num_records: 2,
        next_form_id: 0x802,
    }
    .write_to(&mut hedr_bytes);
    append_subrecord(&mut tes4_payload, FOURCC_HEDR.0, &hedr_bytes);
    let tes4 = make_record(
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
        &tes4_payload,
    );
    let mut rec_payload = Vec::new();
    append_subrecord(&mut rec_payload, *b"EDID", b"BoundaryRecord\0");
    let rec = make_record(
        RecordHeader {
            record_type: FourCc(*b"MISC"),
            data_size: 0,
            flags: 0,
            form_id: 0x0000_0801,
            timestamp: 1,
            version_control_info: 2,
            internal_version: 131,
            unknown: 0,
        },
        &rec_payload,
    );
    let grp = make_group(*b"MISC", 0, [0; 8], &rec);
    let mut plugin = Vec::new();
    plugin.extend_from_slice(&tes4);
    plugin.extend_from_slice(&grp);

    let limits = Limits::load_lab_default();
    let mut oracle_events = Vec::new();
    let oracle_summary = walk_plugin(&plugin, limits, SubrecordPolicy::Deferred, |ev| {
        oracle_events.push(ev.clone());
        Ok(())
    })
    .unwrap();

    let path = dir.write_file("tiny.esp", &plugin);
    let gen_counter = SourceGenerationCounter::default();
    let mem = MemorySource::from_vec(plugin.clone(), gen_counter.allocate().unwrap());
    let file = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();

    for &win_cap in &[24u64, 25, 27, 31, 32] {
        let (m_ev, m_sum) =
            collect_events_from_source(&mem, win_cap, limits, SubrecordPolicy::Deferred);
        let (f_ev, f_sum) =
            collect_events_from_source(&file, win_cap, limits, SubrecordPolicy::Deferred);
        assert_eq!(m_ev, oracle_events);
        assert_eq!(f_ev, oracle_events);
        assert_eq!(m_sum, oracle_summary);
        assert_eq!(f_sum, oracle_summary);

        let budget = WindowBudget::new(win_cap as usize, win_cap);
        let mut f_win = ReadWindow::new(win_cap, &budget).unwrap();
        let (rebuilt, _, _) = reconstruct_source_bytes(
            &file,
            &mut f_win,
            limits,
            SubrecordPolicy::Deferred,
            None,
            plugin.len() as u64,
        )
        .unwrap();
        assert_eq!(rebuilt, plugin);
    }
}

#[test]
fn sliding_window_avoids_redundant_rereads_on_sequential_walk() {
    let dir = TempDirGuard::new("slide_stats");
    let plugin = build_rich_plugin(false, false);
    let path = dir.write_file("slide.esm", &plugin);
    let gen_counter = SourceGenerationCounter::default();
    let file = FileSource::open_autonomous(&path, gen_counter.allocate().unwrap()).unwrap();

    let win_cap = 128u64;
    let mut win = ReadWindow::new(win_cap, &WindowBudget::new(128, 128)).unwrap();
    let summary = walk_source(
        &file,
        &mut win,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        None,
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(summary.input_bytes, plugin.len() as u64);
    #[cfg(windows)]
    {
        let stats = win.stats();
        assert!(stats.bytes_fetched <= plugin.len() as u64);
        assert!(stats.read_ops <= (plugin.len() as u64).div_ceil(win_cap) + 1);
    }

    let mem = MemorySource::from_vec(plugin.clone(), gen_counter.allocate().unwrap());
    let mut mem_win = ReadWindow::new(win_cap, &WindowBudget::new(128, 128)).unwrap();
    let mem_summary = walk_source(
        &mem,
        &mut mem_win,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        None,
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(mem_summary.input_bytes, plugin.len() as u64);
    let mem_stats = mem_win.stats();
    assert!(mem_stats.bytes_fetched <= plugin.len() as u64);
    assert!(mem_stats.read_ops <= (plugin.len() as u64).div_ceil(win_cap) + 1);
}
