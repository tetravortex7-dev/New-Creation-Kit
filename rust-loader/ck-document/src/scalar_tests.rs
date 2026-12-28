use crate::catalog_tests::{group, record, sub, tes4};
use crate::kywd_tests::mixed_plugin;
use crate::typed_inspector_tests::open_doc;
use crate::*;
use KywdField::{Cnam, Tnam};
use ScalarField::{GlobFltv, Kywd};

fn doc(bytes: Vec<u8>) -> Document {
    open_doc(vec![PluginInput::from_memory("Test.esp", bytes, true)])
}

fn key(local_id: u32, field: ScalarField, bits: u32) -> ScalarEdit {
    ScalarEdit {
        target: ScalarTarget::Key {
            namespace: "TEST.esp".into(),
            local_id,
        },
        field,
        bits,
    }
}

fn mixed() -> [ScalarEdit; 3] {
    [
        key(0x801, Kywd(Tnam), u32::MAX),
        key(0x805, GlobFltv, 0x7fc01234),
        key(0x801, Kywd(Cnam), 0xffffff),
    ]
}

#[test]
fn atomic_failures_and_noops_retain_branch_and_selection() {
    let mut d = doc(mixed_plugin());
    let initial = d.revision();
    let k = d.find_form("Test.esp", 0x801).unwrap();
    let mut entries = mixed();
    entries[0].target = ScalarTarget::Handle(k);
    assert!(matches!(
        d.execute(Command::BatchSetScalars {
            revision: initial.clone(),
            entries: entries.to_vec()
        }),
        Ok(CommandOutput::BatchEdited {
            changed_destinations: 2,
            change_count: 2,
            is_dirty: true,
            ..
        })
    ));
    assert_eq!(d.revision().edit_sequence(), 1);
    d.revert_all_changes(&d.revision()).unwrap();
    d.undo_steps(&d.revision(), 1).unwrap();
    let rev = d.revision();
    d.select_handle(&rev, k).unwrap();
    let q = AllPendingChangesQuery {
        page_size: 1,
        ..Default::default()
    };
    let cursor = d
        .all_pending_changes(&rev, &q, None)
        .unwrap()
        .next_cursor
        .unwrap();
    let before = (d.glob_changes().to_vec(), d.kywd_changes().to_vec());
    let change = key(0x805, GlobFltv, 0);
    for count in [0, 257] {
        assert!(
            matches!(d.batch_set_scalars(&rev,&vec![change.clone();count]),Err(Error::Edit(ck_edit::Error::InvalidBatchCount{requested,maximum:256})) if requested==count)
        );
    }
    assert!(matches!(
        d.batch_set_scalars(&initial, &entries),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.batch_set_scalars(&rev, &[entries[0].clone(), mixed()[0].clone()]),
        Err(Error::Edit(ck_edit::Error::DuplicateScalar { index: 1 }))
    ));
    for invalid in [
        key(0x802, Kywd(Tnam), 0),
        key(0x806, GlobFltv, 0),
        key(0x805, Kywd(Cnam), 0),
    ] {
        assert!(matches!(
            d.batch_set_scalars(&rev, &[change.clone(), invalid]),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
    }
    assert!(matches!(
        d.batch_set_scalars(&rev, &[change.clone(), key(0x999, GlobFltv, 1)]),
        Err(Error::FormNotFound)
    ));
    let foreign = doc(mixed_plugin()).find_form("test.esp", 0x801).unwrap();
    let stale = ScalarEdit {
        target: ScalarTarget::Handle(foreign),
        field: Kywd(Tnam),
        bits: 1,
    };
    assert!(matches!(
        d.batch_set_scalars(&rev, &[change.clone(), stale]),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));
    d.config.history_limit = 1;
    assert!(matches!(
        d.batch_set_scalars(&rev, std::slice::from_ref(&change)),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    assert!(matches!(
        d.batch_set_scalars(&rev, &entries),
        Ok(CommandOutput::BatchEdited {
            changed_destinations: 0,
            ..
        })
    ));
    assert_eq!((d.undo_depth(), d.redo_depth()), (1, 1));
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), k);
    assert_eq!(d.glob_changes(), before.0);
    assert_eq!(d.kywd_changes(), before.1);
    let tail = d.all_pending_changes(&rev, &q, Some(&cursor)).unwrap();
    assert!(matches!(&tail.changes[..],[PendingChange::Kywd{change,..}] if *change==before.1[0]));
    d.config.history_limit = 64;
    d.redo_steps(&rev, 1).unwrap();
    assert!(!d.is_dirty());
    d.undo_steps(&d.revision(), 1).unwrap();
    d.set_edit_sequence_for_test(u64::MAX);
    assert!(matches!(
        d.batch_set_scalars(&d.revision(), &[change]),
        Err(Error::RevisionExhausted)
    ));
    d.batch_set_scalars(&d.revision(), &entries).unwrap();
    assert_eq!((d.undo_depth(), d.redo_depth()), (1, 1));
}

#[test]
fn shared_history_and_replay_charge_only_effective_scalars() {
    let mut d = doc(mixed_plugin());
    let list = d.find_form("Test.esp", 0x806).unwrap();
    let copies = SlotCopies::new(&[(0, 1)]).unwrap();
    let replay = copies.replay_bytes() + 2 * SCALAR_REPLAY_BYTES;
    let group = BATCH_HISTORY_SLOT_BYTES + 2 * SCALAR_HISTORY_BYTES;
    d.batch_copy_list_slots(&d.revision(), list, copies.clone())
        .unwrap();
    let rev = d.revision();
    d.group_history_budget = group - 1;
    assert!(
        matches!(d.batch_set_scalars(&rev,&mixed()),Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded{requested_bytes,budget_bytes})) if requested_bytes==group && budget_bytes==group-1)
    );
    d.group_history_budget = group;
    d.batch_replay_budget = replay - 1;
    assert!(
        matches!(d.batch_set_scalars(&rev,&mixed()),Err(Error::BatchReplayBudgetExceeded{requested_bytes,budget_bytes}) if requested_bytes==replay && budget_bytes==replay-1)
    );
    assert_eq!((d.status().change_count, d.undo_depth()), (1, 1));
    d.batch_replay_budget = replay;
    d.batch_set_scalars(&rev, &mixed()).unwrap();
    d.batch_set_scalars(&d.revision(), &mixed()).unwrap();
    let full = d.revision();
    let ops = d.state.as_ref().unwrap().history.applied_ops();
    assert_eq!(ops.iter().map(|o| o.replay_bytes()).sum::<usize>(), replay);
    let mut editor = crate::history::build_replayed_editor(&mut d.session, 64, group, ops).unwrap();
    assert_eq!(editor.group_history_bytes(), group);
    editor.undo(&editor.revision()).unwrap();
    assert_eq!(editor.group_history_bytes(), BATCH_HISTORY_SLOT_BYTES);
    drop(editor);
    d.undo_steps(&full, 2).unwrap();
    let clean = d.revision();
    d.group_history_budget = group - 1;
    assert!(matches!(
        d.redo_steps(&clean, 2),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    assert_eq!((d.status().change_count, d.redo_depth()), (0, 2));
    d.group_history_budget = group;
    d.redo_steps(&clean, 2).unwrap();
    assert_eq!(d.status().change_count, 3);
    d.undo_steps(&d.revision(), 2).unwrap();
    d.batch_set_scalars(&d.revision(), &mixed()).unwrap();
    assert_eq!(d.redo_depth(), 0);
    d.batch_replay_budget = replay - 1;
    assert!(matches!(
        d.batch_copy_list_slots(&d.revision(),list,copies.clone()),
        Err(Error::BatchReplayBudgetExceeded {requested_bytes,..}) if requested_bytes==replay
    ));
    d.batch_replay_budget = replay;
    d.batch_copy_list_slots(&d.revision(), list, copies.clone())
        .unwrap();
    d.group_history_budget = usize::MAX;
    assert!(matches!(
        d.batch_copy_list_slots(
            &d.revision(),
            list,
            SlotCopies::new(&[(1, 0), (0, 1)]).unwrap()
        ),
        Ok(CommandOutput::BatchEdited {
            changed_destinations: 0,
            ..
        })
    ));
    assert!(
        matches!(d.batch_set_scalars(&d.revision(),&[key(0x805,GlobFltv,1)]),Err(Error::BatchReplayBudgetExceeded{requested_bytes,..}) if requested_bytes==replay+SCALAR_REPLAY_BYTES)
    );
}

#[test]
fn full_batch_and_exact_page_boundary() {
    let records: Vec<_> = (0..257u32)
        .map(|i| {
            record(
                b"GLOB",
                0x800 + i,
                0,
                &[
                    sub(b"EDID", format!("G{i:03}\0").as_bytes()),
                    sub(b"FLTV", &i.to_le_bytes()),
                ]
                .concat(),
            )
        })
        .collect();
    let bytes = [tes4(0, 257, &[]), group(b"GLOB", &records)].concat();
    let mut d = doc(bytes.clone());
    let entries: Vec<_> = (0..256)
        .rev()
        .map(|i| key(0x800 + i, GlobFltv, !i))
        .collect();
    d.batch_set_scalars(&d.revision(), &entries).unwrap();
    assert_eq!((d.undo_depth(), d.status().change_count), (1, 256));
    let q = AllPendingChangesQuery {
        page_size: 256,
        ..Default::default()
    };
    assert!(d
        .all_pending_changes(&d.revision(), &q, None)
        .unwrap()
        .next_cursor
        .is_none());
    d.batch_set_scalars(&d.revision(), &[key(0x900, GlobFltv, !256u32)])
        .unwrap();
    let page = d.all_pending_changes(&d.revision(), &q, None).unwrap();
    assert_eq!(
        (
            page.start_index,
            page.next_index,
            page.changes.len(),
            page.matching_changes
        ),
        (0, 256, 256, 257)
    );
    assert_eq!(
        page.result_bytes,
        std::mem::size_of::<AllPendingChangesPage>() + 256 * std::mem::size_of::<PendingChange>()
    );
    let tail = d
        .all_pending_changes(&d.revision(), &q, page.next_cursor.as_ref())
        .unwrap();
    assert_eq!(
        (tail.start_index, tail.next_index, tail.changes.len()),
        (256, 257, 1)
    );
    assert!(tail.next_cursor.is_none());
    for (i, row) in page.changes.iter().chain(&tail.changes).enumerate() {
        let PendingChange::GlobFltv { source, change } = row else {
            panic!()
        };
        let offset = bytes.len() - (256 - i) * records[0].len() - 4;
        assert_eq!(
            (
                source.local_id(),
                change.file_offset,
                change.before,
                change.after
            ),
            (0x800 + i as u32, offset as u64, i as u32, !(i as u32))
        );
    }
}

#[test]
fn oversized_pending_page_can_be_retried_with_smaller_limit() {
    let mut d = doc(mixed_plugin());
    let list = d.find_form("Test.esp", 0x806).unwrap();
    d.swap_list_slots(&d.revision(), list, 0, 1).unwrap();
    d.batch_set_scalars(&d.revision(), &mixed()).unwrap();
    let rev = d.revision();
    let mut q = AllPendingChangesQuery {
        page_size: 1,
        namespace: Some("test.esp".into()),
        ..Default::default()
    };
    let first = d.all_pending_changes(&rev, &q, None).unwrap();
    let cursor = first.next_cursor.as_ref();
    q.page_size = 2;
    let page = d.all_pending_changes(&rev, &q, cursor).unwrap();
    let exact = page.result_bytes;
    assert_eq!(
        exact,
        std::mem::size_of::<AllPendingChangesPage>()
            + 2 * std::mem::size_of::<PendingChange>()
            + std::mem::size_of::<PendingSlotChange>()
            + "test.esp".len()
    );
    assert!(
        matches!(d.all_pending_changes_with_budget(&rev,&q,cursor,exact-1),Err(Error::ResultBudgetExceeded{requested_bytes,budget_bytes}) if requested_bytes==exact && budget_bytes==exact-1)
    );
    let retry = d
        .all_pending_changes_with_budget(&rev, &q, cursor, exact)
        .unwrap();
    assert_eq!(
        (retry.start_index, retry.next_index, retry.result_bytes),
        (1, 3, exact)
    );
    q.page_size = 1;
    assert_eq!(
        d.all_pending_changes_with_budget(&rev, &q, cursor, exact - 1)
            .unwrap()
            .next_index,
        2
    );
}

#[test]
fn overlapping_batches_revert_restore_prior_and_drop_redo() {
    let mut d = doc(mixed_plugin());
    let k = d.find_form("Test.esp", 0x801).unwrap();
    d.batch_set_scalars(&d.revision(), &mixed()).unwrap();
    let old = (d.glob_changes().to_vec(), d.kywd_changes().to_vec());
    let entries = [
        key(0x801, Kywd(Tnam), 0),
        key(0x801, Kywd(Cnam), 1),
        key(0x805, GlobFltv, 0x80000000),
    ];
    d.select_handle(&d.revision(), k).unwrap();
    d.batch_set_scalars(&d.revision(), &entries).unwrap();
    assert!(d.current_selection().unwrap().is_none());
    assert_eq!(d.kywd_changes().len(), 1);
    assert_eq!(d.kywd_changes()[0].after, 1);
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(d.glob_changes(), old.0);
    assert_eq!(d.kywd_changes(), old.1);
    d.batch_set_scalars(
        &d.revision(),
        &[key(0x801, Kywd(Tnam), 0), key(0x805, GlobFltv, 0)],
    )
    .unwrap();
    assert_eq!(
        (d.status().change_count, d.undo_depth(), d.redo_depth()),
        (0, 2, 0)
    );
    d.undo_steps(&d.revision(), 2).unwrap();
    assert!(!d.is_dirty());
    d.redo_steps(&d.revision(), 2).unwrap();
    assert!(!d.is_dirty());
}

#[test]
fn later_inactive_owner_rejects_earlier_valid_write() {
    let body = [sub(b"EDID", b"Active\0"), sub(b"FLTV", &[0; 4])].concat();
    let plugin = [
        tes4(0, 1, &[b"Base.esm\0"]),
        group(b"GLOB", &[record(b"GLOB", 0x01000805, 0, &body)]),
    ]
    .concat();
    let mut d = open_doc(vec![
        PluginInput::from_memory("Base.esm", crate::catalog_tests::base_esm_rich(), false),
        PluginInput::from_memory("Test.esp", plugin, true),
    ]);
    let rev = d.revision();
    let g = d.find_form("Test.esp", 0x805).unwrap();
    assert_eq!(d.projected_glob_fltv(&rev, g).unwrap(), 0);
    d.select_handle(&rev, g).unwrap();
    let inactive = d.find_form("Base.esm", 0x801).unwrap();
    let entries = [
        key(0x805, GlobFltv, 1),
        ScalarEdit {
            target: ScalarTarget::Handle(inactive),
            field: Kywd(Cnam),
            bits: 2,
        },
    ];
    assert!(matches!(
        d.batch_set_scalars(&rev, &entries),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert_eq!(d.projected_glob_fltv(&rev, g).unwrap(), 0);
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), g);
    assert_eq!((d.undo_depth(), d.status().change_count), (0, 0));
}

#[test]
fn mixed_batch_rejects_replaced_physical_source_before_export() {
    use std::fs;
    let root = crate::kywd_tests::temp_root("batch-identity");
    let path = root.join("Test.esp");
    let bytes = mixed_plugin();
    fs::write(&path, &bytes).unwrap();
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let mut d = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    d.batch_set_scalars(&d.revision(), &mixed()).unwrap();
    let rev = d.revision();
    fs::rename(&path, root.join("original.esp")).unwrap();
    fs::write(&path, &bytes).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), mtime);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let request = SaveAsRequest::new(root.clone(), "export");
    assert!(matches!(
        d.save_as(&rev, &request),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(matches!(
        d.save_as_and_reopen(&rev, &request, CancelControl::none()),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("export").exists());
    d.check_revision(&rev).unwrap();
    assert_eq!(
        (
            d.undo_depth(),
            d.glob_changes().len(),
            d.kywd_changes().len()
        ),
        (1, 1, 1)
    );
    fs::remove_dir_all(root).unwrap();
}
