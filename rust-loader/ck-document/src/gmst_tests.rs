use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_regression_tests::zlib_stored_payload;
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use ck_format::{FILE_FLAG_ESM, FILE_FLAG_LOCALIZED, RECORD_FLAG_COMPRESSED};
use ck_store::{RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED};
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_root(label: &str) -> PathBuf {
    let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("target/gmst-{label}-{}-{seq}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

fn gmst_body(edid: &[u8], raw: u32) -> Vec<u8> {
    [sub(b"EDID", edid), sub(b"DATA", &raw.to_le_bytes())].concat()
}

fn mixed_gmst_plugin() -> Vec<u8> {
    [
        tes4(0, 7, &[]),
        group(
            b"GMST",
            &[
                record(b"GMST", 0x801, 0, &gmst_body(b"fRate\0", 0x3f80_0000)),
                record(b"GMST", 0x802, 0, &gmst_body(b"iLimit\0", 0x0000_000a)),
                record(b"GMST", 0x803, 0, &gmst_body(b"uMask\0", 0x0000_00ff)),
                record(
                    b"GMST",
                    0x804,
                    0,
                    &[sub(b"EDID", b"sLabel\0"), sub(b"DATA", &[1, 2, 3, 4])].concat(),
                ),
            ],
        ),
        group(
            b"GLOB",
            &[record(
                b"GLOB",
                0x805,
                0,
                &[sub(b"EDID", b"gVal\0"), sub(b"FLTV", &[0; 4])].concat(),
            )],
        ),
        group(
            b"KYWD",
            &[record(
                b"KYWD",
                0x806,
                0,
                &[
                    sub(b"EDID", b"kVal\0"),
                    sub(b"CNAM", &0x0011_2233u32.to_le_bytes()),
                    sub(b"TNAM", &0x0000_0005u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
        group(
            b"FLST",
            &[record(
                b"FLST",
                0x807,
                0,
                &[
                    sub(b"LNAM", &0x805u32.to_le_bytes()),
                    sub(b"LNAM", &0x806u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
    ]
    .concat()
}

fn set_gmst(doc: &mut Document, form: FormHandle, bits: u32) -> Result<CommandOutput, Error> {
    doc.execute(Command::SetGmstData {
        revision: doc.revision(),
        form,
        bits,
    })
}

fn active(bytes: Vec<u8>) -> Document {
    open_doc(vec![PluginInput::from_memory("Test.esp", bytes, true)])
}

fn loaded_gmst_bits(doc: &Document, form: FormHandle) -> (GmstNumericKind, u32) {
    let TypedInspectionPayload::GmstV131 { fields, .. } = doc
        .inspect_typed_form(&doc.revision(), form)
        .unwrap()
        .payload
    else {
        panic!("expected GmstV131");
    };
    match fields.data.unwrap() {
        GmstData::Float(v) => (GmstNumericKind::Float, v.raw_bits()),
        GmstData::IntegerI(v) => (GmstNumericKind::IntegerI, v.raw_u32()),
        GmstData::IntegerU(v) => (GmstNumericKind::IntegerU, v.raw_u32()),
        GmstData::Unsupported { .. } => panic!("unexpected unsupported gmst"),
    }
}

#[test]
fn gmst_mixed_history_pending_revert_and_byte_exact_save_reopen() {
    let bytes = mixed_gmst_plugin();
    let root = temp_root("mixed");
    let path = root.join("Test.esp");
    fs::write(&path, &bytes).unwrap();
    let mut d = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let gf = d.find_form("Test.esp", 0x801).unwrap();
    let gi = d.find_form("Test.esp", 0x802).unwrap();
    let gu = d.find_form("Test.esp", 0x803).unwrap();
    let gs = d.find_form("Test.esp", 0x804).unwrap();
    let gl = d.find_form("Test.esp", 0x805).unwrap();
    let kw = d.find_form("Test.esp", 0x806).unwrap();
    let fl = d.find_form("Test.esp", 0x807).unwrap();

    let stale = d.revision();
    set_gmst(&mut d, gf, 0x8000_0000).unwrap();
    set_gmst(&mut d, gi, 0xffff_ffff).unwrap();
    set_gmst(&mut d, gu, 0x8000_0001).unwrap();
    assert_eq!(d.status().change_count, 3);
    assert_eq!(d.gmst_changes().len(), 3);
    assert!(d.changes().is_empty());
    assert!(d.glob_changes().is_empty());
    assert!(d.kywd_changes().is_empty());
    assert_eq!(
        d.gmst_changes()
            .iter()
            .map(|c| (c.form, c.kind, c.before, c.after))
            .collect::<Vec<_>>(),
        vec![
            (gf, GmstNumericKind::Float, 0x3f80_0000, 0x8000_0000),
            (gi, GmstNumericKind::IntegerI, 0x0000_000a, 0xffff_ffff),
            (gu, GmstNumericKind::IntegerU, 0x0000_00ff, 0x8000_0001),
        ]
    );
    assert_eq!(
        loaded_gmst_bits(&d, gf),
        (GmstNumericKind::Float, 0x3f80_0000)
    );
    assert_eq!(
        d.projected_gmst_data(&d.revision(), gf).unwrap(),
        0x8000_0000
    );
    assert_eq!(
        d.projected_gmst_data(&d.revision(), gi).unwrap(),
        0xffff_ffff
    );
    assert_eq!(
        d.projected_gmst_data(&d.revision(), gu).unwrap(),
        0x8000_0001
    );

    let legacy_pending = d
        .pending_changes(&d.revision(), &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(legacy_pending.is_dirty);
    assert_eq!(legacy_pending.total_changed_forms, 0);
    assert_eq!(legacy_pending.total_changed_slots, 0);

    assert!(matches!(
        d.execute(Command::SetGmstData {
            revision: stale,
            form: gf,
            bits: 0,
        }),
        Err(Error::StaleRevision)
    ));
    for bad in [gs, gl, kw, fl] {
        assert!(matches!(
            set_gmst(&mut d, bad, 1),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
    }
    let foreign = active(mixed_gmst_plugin())
        .find_form("Test.esp", 0x801)
        .unwrap();
    assert!(matches!(
        set_gmst(&mut d, foreign, 1),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));

    d.execute(Command::SetGlobFltv {
        revision: d.revision(),
        form: gl,
        bits: 0x7fc0_1234,
    })
    .unwrap();
    d.execute(Command::SetKywdScalar {
        revision: d.revision(),
        form: kw,
        field: KywdField::Cnam,
        value: 0xdead_beef,
    })
    .unwrap();
    d.copy_current_list_slot(&d.revision(), fl, 0, 1).unwrap();
    assert_eq!(d.status().change_count, 6);
    assert_eq!(d.undo_depth(), 6);

    let rev_all = d.revision();
    let gmst_only = d
        .all_pending_changes(
            &rev_all,
            &AllPendingChangesQuery {
                scope: PendingScope::Gmst,
                page_size: 2,
                ..Default::default()
            },
            None,
        )
        .unwrap();
    assert_eq!(
        (
            gmst_only.total_changes,
            gmst_only.matching_changes,
            gmst_only.changes.len()
        ),
        (6, 3, 2)
    );
    let cursor = gmst_only.next_cursor.as_ref().unwrap();
    d.select_handle(&rev_all, gf).unwrap();
    d.undo_steps(&rev_all, 1).unwrap();
    d.redo_steps(&d.revision(), 1).unwrap();
    assert!(matches!(
        d.all_pending_changes(
            &d.revision(),
            &AllPendingChangesQuery {
                scope: PendingScope::Gmst,
                page_size: 2,
                ..Default::default()
            },
            Some(cursor),
        ),
        Err(Error::StaleCursor)
    ));

    let rev_keep = d.revision();
    let q_gmst = AllPendingChangesQuery {
        scope: PendingScope::Gmst,
        page_size: 2,
        ..Default::default()
    };
    let page1 = d.all_pending_changes(&rev_keep, &q_gmst, None).unwrap();
    let cur_keep = page1.next_cursor.as_ref().unwrap();
    d.select_handle(&rev_keep, gi).unwrap();
    set_gmst(&mut d, gf, 0x8000_0000).unwrap();
    assert!(d.check_revision(&rev_keep).is_ok());
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), gi);
    let page2 = d
        .all_pending_changes(&rev_keep, &q_gmst, Some(cur_keep))
        .unwrap();
    assert_eq!(page2.changes.len(), 1);
    assert!(matches!(
        page2.changes[0],
        PendingChange::GmstData { change, .. }
            if change.form == gu && change.kind == GmstNumericKind::IntegerU && change.after == 0x8000_0001
    ));

    d.revert_form_changes(&d.revision(), gf).unwrap();
    assert_eq!(d.status().change_count, 5);
    assert_eq!(d.gmst_changes().len(), 2);
    assert_eq!(
        d.projected_gmst_data(&d.revision(), gf).unwrap(),
        0x3f80_0000
    );
    let rev_clean_gf = d.revision();
    d.revert_form_changes(&rev_clean_gf, gf).unwrap();
    assert!(d.check_revision(&rev_clean_gf).is_ok());
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(d.gmst_changes().len(), 3);
    assert_eq!(
        d.projected_gmst_data(&d.revision(), gf).unwrap(),
        0x8000_0000
    );

    let tight = ck_edit::mixed_revert_bytes(1, 1, 1).unwrap();
    d.set_group_history_budget_for_test(tight);
    assert!(matches!(
        d.revert_all_changes(&d.revision()),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    assert_eq!(d.status().change_count, 6);
    d.set_group_history_budget_for_test(DEFAULT_GROUP_HISTORY_BUDGET_BYTES);
    d.revert_all_changes(&d.revision()).unwrap();
    assert!(!d.is_dirty());
    assert!(d.gmst_changes().is_empty());
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(d.status().change_count, 6);
    assert_eq!(d.gmst_changes().len(), 3);

    let mut expected = bytes.clone();
    for c in d.gmst_changes() {
        let off = c.file_offset as usize;
        expected[off..off + 4].copy_from_slice(&c.after.to_le_bytes());
    }
    for c in d.glob_changes() {
        let off = c.file_offset as usize;
        expected[off..off + 4].copy_from_slice(&c.after.to_le_bytes());
    }
    for c in d.kywd_changes() {
        let off = c.file_offset as usize;
        expected[off..off + 4].copy_from_slice(&c.after.to_le_bytes());
    }
    for c in d.changes() {
        let off = c.file_offset as usize;
        expected[off..off + 4].copy_from_slice(&c.after.raw.to_le_bytes());
    }

    let rev = d.revision();
    let req = SaveAsRequest::new(root.clone(), "saved");
    let report = d.save_as(&rev, &req).unwrap();
    assert_eq!(
        (
            report.changed_slots,
            report.changed_globs,
            report.changed_kywds,
            report.changed_gmsts,
        ),
        (1, 1, 1, 3)
    );
    assert_eq!(fs::read(&report.output).unwrap(), expected);
    assert!(d.save_as(&rev, &req).is_err());

    let reopened = d
        .save_as_and_reopen(
            &rev,
            &SaveAsRequest::new(root.clone(), "reopened"),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(reopened.open.generation, 2);
    assert_eq!(fs::read(&reopened.save.output).unwrap(), expected);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(!d.is_dirty());
    assert!(d.gmst_changes().is_empty());
    assert!(matches!(
        set_gmst(&mut d, gf, 0),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));
    assert_eq!(
        loaded_gmst_bits(&d, d.find_form("Test.esp", 0x801).unwrap()),
        (GmstNumericKind::Float, 0x8000_0000)
    );
    assert_eq!(
        loaded_gmst_bits(&d, d.find_form("Test.esp", 0x802).unwrap()),
        (GmstNumericKind::IntegerI, 0xffff_ffff)
    );
    assert_eq!(
        loaded_gmst_bits(&d, d.find_form("Test.esp", 0x803).unwrap()),
        (GmstNumericKind::IntegerU, 0x8000_0001)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn gmst_refusals_prefixes_framing_flags_and_ownership() {
    let valid_f = gmst_body(b"fVal\0", 0x3f80_0000);
    let ed = sub(b"EDID", b"fVal\0");
    let data = sub(b"DATA", &0x3f80_0000u32.to_le_bytes());
    let compressed = zlib_stored_payload(&valid_f);

    for (flags, ver, body) in [
        (0, 131, gmst_body(b"sText\0", 0)),
        (
            0,
            131,
            [sub(b"EDID", b"sText\0"), sub(b"DATA", b"hi\0")].concat(),
        ),
        (0, 131, gmst_body(b"FVal\0", 0)),
        (0, 131, gmst_body(b"IVal\0", 0)),
        (0, 131, gmst_body(b"UVal\0", 0)),
        (0, 131, gmst_body(b"bVal\0", 0)),
        (0, 131, gmst_body(b"xVal\0", 0)),
        (0, 131, gmst_body(b"f\0", 0)),
        (0, 131, gmst_body(b"i\0", 0)),
        (0, 131, gmst_body(b"u\0", 0)),
        (0, 131, gmst_body(b"\0", 0)),
        (0, 131, gmst_body(b"", 0)),
        (0, 131, gmst_body(b"fVal", 0)),
        (0, 131, gmst_body(b"fA\0B\0", 0)),
        (0, 131, gmst_body(b"f\x80\0", 0)),
        (0, 131, ed.clone()),
        (0, 131, data.clone()),
        (0, 131, Vec::new()),
        (0, 131, [data.clone(), ed.clone()].concat()),
        (0, 131, [ed.clone(), ed.clone(), data.clone()].concat()),
        (0, 131, [ed.clone(), data.clone(), data.clone()].concat()),
        (0, 131, [ed.clone(), sub(b"DATA", &[])].concat()),
        (0, 131, [ed.clone(), sub(b"DATA", &[0; 3])].concat()),
        (0, 131, [ed.clone(), sub(b"DATA", &[0; 5])].concat()),
        (0, 131, [ed.clone(), sub(b"DATA", &[0; 8])].concat()),
        (0, 131, [valid_f.clone(), sub(b"ZZZZ", &[1])].concat()),
        (
            0,
            131,
            [valid_f.clone(), sub(b"FULL", &[1, 2, 3, 4])].concat(),
        ),
        (
            0,
            131,
            [
                ed.clone(),
                sub(b"XXXX", &4u32.to_le_bytes()),
                b"DATA\0\0\0\0\0\0".to_vec(),
            ]
            .concat(),
        ),
        (
            0,
            131,
            [
                sub(b"XXXX", &5u32.to_le_bytes()),
                b"EDID\0\0fVal\0".to_vec(),
                data.clone(),
            ]
            .concat(),
        ),
        (
            0,
            131,
            [ed.clone(), b"DATA\x04\0\x01\x02".to_vec()].concat(),
        ),
        (0, 130, valid_f.clone()),
        (0, 132, valid_f.clone()),
        (0x400, 131, valid_f.clone()),
        (RECORD_FLAG_COMPRESSED, 131, compressed),
    ] {
        let mut d = active(
            [
                tes4(0, 1, &[]),
                group(b"GMST", &[record_ver(b"GMST", 0x801, flags, ver, &body)]),
            ]
            .concat(),
        );
        let f = d.find_form("Test.esp", 0x801).unwrap();
        let rev = d.revision();
        assert!(matches!(
            set_gmst(&mut d, f, 1),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
        assert!(matches!(
            d.projected_gmst_data(&rev, f),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
        assert!(matches!(
            d.revert_form_changes(&rev, f),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
        assert_eq!(d.undo_depth(), 0);
        assert!(!d.is_dirty());
        assert!(d.gmst_changes().is_empty());
        assert!(d.check_revision(&rev).is_ok());
    }

    for (name, header_flags) in [("Light.esp", 0x200u32), ("Local.esp", FILE_FLAG_LOCALIZED)] {
        let bytes = [
            tes4(header_flags, 1, &[]),
            group(b"GMST", &[record(b"GMST", 0x801, 0, &valid_f)]),
        ]
        .concat();
        let mut d = open_doc(vec![PluginInput::from_memory(name, bytes, true)]);
        let f = d.find_form(name, 0x801).unwrap();
        assert!(matches!(
            set_gmst(&mut d, f, 1),
            Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
        ));
    }

    let light_esl = [
        tes4(0x201, 1, &[]),
        group(b"GMST", &[record(b"GMST", 0x801, 0, &valid_f)]),
    ]
    .concat();
    let mut d_esl = open_doc(vec![
        PluginInput::from_memory("Light.esl", light_esl, false),
        PluginInput::from_memory("Test.esp", mixed_gmst_plugin(), true),
    ]);
    let f_esl = d_esl.find_form("Light.esl", 0x801).unwrap();
    assert!(matches!(
        set_gmst(&mut d_esl, f_esl, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));

    let dup_same = [
        tes4(0, 2, &[]),
        group(
            b"GMST",
            &[
                record(b"GMST", 0x801, 0, &valid_f),
                record(b"GMST", 0x801, 0, &valid_f),
            ],
        ),
    ]
    .concat();
    let mut d_dup = active(dup_same);
    let f_dup = d_dup.find_form("Test.esp", 0x801).unwrap();
    assert!(matches!(
        set_gmst(&mut d_dup, f_dup, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));

    let rec = record(b"GMST", 0x801, 0, &valid_f);
    let base = [tes4(FILE_FLAG_ESM, 1, &[]), group(b"GMST", &[rec.clone()])].concat();
    let patch = [tes4(0, 1, &[b"Base.esm\0"]), group(b"GMST", &[rec])].concat();
    let mut d_ovr = open_doc(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, true),
    ]);
    let f_ovr = d_ovr.find_form("Base.esm", 0x801).unwrap();
    assert!(matches!(
        set_gmst(&mut d_ovr, f_ovr, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));

    for flag in [RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED] {
        let mut d_inact = active(
            [
                tes4(0, 1, &[]),
                group(b"GMST", &[record(b"GMST", 0x801, flag, &valid_f)]),
            ]
            .concat(),
        );
        let f = d_inact.find_form("Test.esp", 0x801).unwrap();
        assert!(matches!(
            set_gmst(&mut d_inact, f, 1),
            Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
        ));
    }

    let mut d_no_active = open_doc(vec![PluginInput::from_memory(
        "Test.esp",
        mixed_gmst_plugin(),
        false,
    )]);
    let f = d_no_active.find_form("Test.esp", 0x801).unwrap();
    assert!(matches!(
        set_gmst(&mut d_no_active, f, 1),
        Err(Error::Edit(ck_edit::Error::NoActiveFile))
    ));

    let mut d_usage = active(mixed_gmst_plugin());
    let f = d_usage.find_form("Test.esp", 0x801).unwrap();
    d_usage.set_has_usage_for_test(true);
    assert!(matches!(
        set_gmst(&mut d_usage, f, 1),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
    assert!(matches!(
        d_usage.projected_gmst_data(&d_usage.revision(), f),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
}

#[test]
fn gmst_batch_budgets_source_binding_and_missing_or_replaced_source() {
    let bytes = mixed_gmst_plugin();
    let root = temp_root("batch-source");
    let path = root.join("Test.esp");
    fs::write(&path, &bytes).unwrap();
    let orig_mtime = fs::metadata(&path).unwrap().modified().unwrap();

    let mut d = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let gf = d.find_form("Test.esp", 0x801).unwrap();
    let gi = d.find_form("Test.esp", 0x802).unwrap();
    let gl = d.find_form("Test.esp", 0x805).unwrap();
    let kw = d.find_form("Test.esp", 0x806).unwrap();

    let mixed_entries = vec![
        ScalarEdit {
            target: ScalarTarget::Handle(gf),
            field: ScalarField::GmstData,
            bits: 0x7fc0_1234,
        },
        ScalarEdit {
            target: ScalarTarget::Key {
                namespace: "TEST.esp".into(),
                local_id: 0x802,
            },
            field: ScalarField::GmstData,
            bits: 0xffff_fffe,
        },
        ScalarEdit {
            target: ScalarTarget::Handle(gl),
            field: ScalarField::GlobFltv,
            bits: 0x8000_0000,
        },
        ScalarEdit {
            target: ScalarTarget::Handle(kw),
            field: ScalarField::Kywd(KywdField::Cnam),
            bits: 0xdead_beef,
        },
    ];

    let dup_entries = vec![
        mixed_entries[0].clone(),
        ScalarEdit {
            target: ScalarTarget::Key {
                namespace: "test.esp".into(),
                local_id: 0x801,
            },
            field: ScalarField::GmstData,
            bits: 0,
        },
    ];
    assert!(matches!(
        d.batch_set_scalars(&d.revision(), &dup_entries),
        Err(Error::Edit(ck_edit::Error::DuplicateScalar { index: 1 }))
    ));
    let bad_s = vec![
        mixed_entries[0].clone(),
        ScalarEdit {
            target: ScalarTarget::Key {
                namespace: "Test.esp".into(),
                local_id: 0x804,
            },
            field: ScalarField::GmstData,
            bits: 1,
        },
    ];
    assert!(matches!(
        d.batch_set_scalars(&d.revision(), &bad_s),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(!d.is_dirty());

    let group_exact = 4 * SCALAR_HISTORY_BYTES;
    let replay_exact = 4 * SCALAR_REPLAY_BYTES;
    d.group_history_budget = group_exact - 1;
    assert!(matches!(
        d.batch_set_scalars(&d.revision(), &mixed_entries),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    d.group_history_budget = group_exact;
    d.batch_replay_budget = replay_exact - 1;
    assert!(matches!(
        d.batch_set_scalars(&d.revision(), &mixed_entries),
        Err(Error::BatchReplayBudgetExceeded { .. })
    ));
    d.batch_replay_budget = replay_exact;
    assert!(matches!(
        d.batch_set_scalars(&d.revision(), &mixed_entries),
        Ok(CommandOutput::BatchEdited {
            changed_destinations: 4,
            change_count: 4,
            is_dirty: true,
            ..
        })
    ));
    assert!(matches!(
        d.batch_set_scalars(&d.revision(), &mixed_entries),
        Ok(CommandOutput::BatchEdited {
            changed_destinations: 0,
            change_count: 4,
            is_dirty: true,
            ..
        })
    ));
    assert_eq!(d.undo_depth(), 1);
    let gmsts = d.gmst_changes().to_vec();
    let globs = d.glob_changes().to_vec();
    let kywds = d.kywd_changes().to_vec();
    assert_eq!((gmsts.len(), globs.len(), kywds.len()), (2, 1, 1));
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!((d.undo_depth(), d.redo_depth()), (0, 1));
    assert!(!d.is_dirty());
    assert!(d.changes().is_empty() && d.glob_changes().is_empty());
    assert!(d.kywd_changes().is_empty() && d.gmst_changes().is_empty());
    let history = &d.state.as_ref().unwrap().history;
    assert!(history.applied_ops().is_empty());
    assert_eq!(history.peek_redo().unwrap().replay_bytes(), replay_exact);
    d.group_history_budget = group_exact - 1;
    assert!(matches!(
        d.redo_steps(&d.revision(), 1),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    d.group_history_budget = group_exact;
    d.redo_steps(&d.revision(), 1).unwrap();
    assert_eq!((d.undo_depth(), d.redo_depth()), (1, 0));
    assert!(d.changes().is_empty());
    assert_eq!(d.gmst_changes(), gmsts);
    assert_eq!(d.glob_changes(), globs);
    assert_eq!(d.kywd_changes(), kywds);

    let state = d.state.as_ref().unwrap();
    let pinned = &state.pinned[0];
    let row = crate::selection::canonical_row_for_handle(&state.view, gf).unwrap();
    let foreign =
        ck_io::MemorySource::from_vec(mixed_gmst_plugin(), ck_io::SourceGeneration::new(1));
    for (source, revision) in [
        (&foreign, pinned.revision),
        (&pinned.source, ck_masters::SourceRevision(99)),
    ] {
        assert!(matches!(
            ck_edit::prove_gmst(&state.view, row, gf, source, revision),
            Err(ck_edit::Error::IncompleteSchema)
        ));
    }

    let rev = d.revision();
    d.select_handle(&rev, gi).unwrap();
    let replacement = root.join("replacement.esp");
    fs::write(&replacement, &bytes).unwrap();
    OpenOptions::new()
        .write(true)
        .open(&replacement)
        .unwrap()
        .set_modified(orig_mtime)
        .unwrap();
    fs::remove_file(&path).unwrap();
    assert!(matches!(
        d.save_as(&rev, &SaveAsRequest::new(root.clone(), "missing")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("missing").exists());

    fs::rename(&replacement, &path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(matches!(
        d.save_as(&rev, &SaveAsRequest::new(root.clone(), "replaced")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("replaced").exists());
    assert!(d.check_revision(&rev).is_ok());
    assert_eq!(d.current_selection().unwrap().unwrap().handle(), gi);
    assert_eq!(d.status().change_count, 4);

    d.set_edit_sequence_for_test(u64::MAX);
    assert!(matches!(
        set_gmst(&mut d, gf, 0),
        Err(Error::RevisionExhausted)
    ));
    set_gmst(&mut d, gf, 0x7fc0_1234).unwrap();

    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires CK_CLI_DATA"]
fn gmst_installed_read_only_and_active_own_esp() {
    let base =
        std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let own = [
        tes4(0, 3, &[b"Fallout4.esm\0"]),
        group(
            b"GMST",
            &[
                record(b"GMST", 0x0100_0801, 0, &gmst_body(b"fOwn\0", 0x3f80_0000)),
                record(b"GMST", 0x0100_0802, 0, &gmst_body(b"iOwn\0", 1)),
                record(b"GMST", 0x0100_0803, 0, &gmst_body(b"uOwn\0", 2)),
            ],
        ),
    ]
    .concat();
    let mut d = Document::new(DocumentConfig::from_profile(
        LoadProfile::FullCompatibleCk111246,
    ));
    d.open(
        OpenRequest::new(vec![
            PluginInput::from_file(base, false).unwrap(),
            PluginInput::from_memory("Test.esp", own, true),
        ]),
        CancelControl::none(),
    )
    .unwrap();
    for master_id in [0x249f4bu32, 0x24a4d1, 0x23fc9d] {
        let master_gmst = d.find_form("Fallout4.esm", master_id).unwrap();
        assert!(matches!(
            set_gmst(&mut d, master_gmst, 0),
            Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
        ));
    }
    let own_f = d.find_form("Test.esp", 0x801).unwrap();
    let own_i = d.find_form("Test.esp", 0x802).unwrap();
    let own_u = d.find_form("Test.esp", 0x803).unwrap();
    set_gmst(&mut d, own_f, 0x8000_0000).unwrap();
    set_gmst(&mut d, own_i, 0xffff_ffff).unwrap();
    set_gmst(&mut d, own_u, 0x8000_0001).unwrap();
    assert_eq!(d.gmst_changes().len(), 3);
    assert_eq!(
        d.projected_gmst_data(&d.revision(), own_f).unwrap(),
        0x8000_0000
    );
    assert_eq!(
        d.projected_gmst_data(&d.revision(), own_i).unwrap(),
        0xffff_ffff
    );
    assert_eq!(
        d.projected_gmst_data(&d.revision(), own_u).unwrap(),
        0x8000_0001
    );
}
