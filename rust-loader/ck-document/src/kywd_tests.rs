use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_regression_tests::zlib_stored_payload;
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use ck_format::{FILE_FLAG_ESM, FILE_FLAG_LOCALIZED, RECORD_FLAG_COMPRESSED};
use ck_store::{RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

pub(crate) fn temp_root(label: &str) -> PathBuf {
    let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("target/kywd-{label}-{}-{seq}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

fn kywd_both(edid: &[u8], cnam: u32, tnam: u32) -> Vec<u8> {
    [
        sub(b"EDID", edid),
        sub(b"CNAM", &cnam.to_le_bytes()),
        sub(b"TNAM", &tnam.to_le_bytes()),
    ]
    .concat()
}

fn kywd_cnam(edid: &[u8], cnam: u32) -> Vec<u8> {
    [sub(b"EDID", edid), sub(b"CNAM", &cnam.to_le_bytes())].concat()
}

fn kywd_tnam(edid: &[u8], tnam: u32) -> Vec<u8> {
    [sub(b"EDID", edid), sub(b"TNAM", &tnam.to_le_bytes())].concat()
}

fn glob_body() -> Vec<u8> {
    [sub(b"EDID", b"Scalar\0"), sub(b"FLTV", &[0; 4])].concat()
}

pub(crate) fn mixed_plugin() -> Vec<u8> {
    [
        tes4(0, 6, &[]),
        group(
            b"KYWD",
            &[
                record(
                    b"KYWD",
                    0x801,
                    0,
                    &kywd_both(b"KwDual\0", 0x00ff_ffff, 0x0000_0000),
                ),
                record(b"KYWD", 0x802, 0, &kywd_cnam(b"KwCnam\0", 0x0011_2233)),
                record(b"KYWD", 0x803, 0, &kywd_tnam(b"KwTnam\0", 0x0000_0005)),
                record(b"KYWD", 0x804, 0, &kywd_both(b"KwClean\0", 0x1020_3040, 2)),
            ],
        ),
        group(b"GLOB", &[record(b"GLOB", 0x805, 0, &glob_body())]),
        group(
            b"FLST",
            &[record(
                b"FLST",
                0x806,
                0,
                &[
                    sub(b"LNAM", &0x801u32.to_le_bytes()),
                    sub(b"LNAM", &0x802u32.to_le_bytes()),
                ]
                .concat(),
            )],
        ),
    ]
    .concat()
}

pub(crate) fn set_kywd(
    doc: &mut Document,
    form: FormHandle,
    field: KywdField,
    value: u32,
) -> Result<CommandOutput, Error> {
    doc.execute(Command::SetKywdScalar {
        revision: doc.revision(),
        form,
        field,
        value,
    })
}

fn active(bytes: Vec<u8>) -> Document {
    open_doc(vec![PluginInput::from_memory("Test.esp", bytes, true)])
}

fn original_kywd(d: &Document, f: FormHandle) -> (Option<u32>, Option<u32>) {
    let TypedInspectionPayload::KywdV131 { fields, .. } =
        d.inspect_typed_form(&d.revision(), f).unwrap().payload
    else {
        panic!("expected KywdV131");
    };
    (
        fields.cnam.map(|v| v.raw_u32()),
        fields.tnam.map(|v| v.raw_u32()),
    )
}

#[test]
fn kywd_mixed_history_revert_and_byte_exact_save() {
    let bytes = mixed_plugin();
    let root = temp_root("mixed");
    let path = root.join("Test.esp");
    fs::write(&path, &bytes).unwrap();
    let mut d = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let k_dual = d.find_form("Test.esp", 0x801).unwrap();
    let k_cnam = d.find_form("Test.esp", 0x802).unwrap();
    let k_tnam = d.find_form("Test.esp", 0x803).unwrap();
    let k_clean = d.find_form("Test.esp", 0x804).unwrap();
    let g = d.find_form("Test.esp", 0x805).unwrap();
    let l = d.find_form("Test.esp", 0x806).unwrap();

    let stale = d.revision();
    set_kywd(&mut d, k_dual, KywdField::Cnam, 0xdead_beef).unwrap();
    set_kywd(&mut d, k_dual, KywdField::Tnam, 0xffff_ffff).unwrap();
    set_kywd(&mut d, k_cnam, KywdField::Cnam, 0x0000_0000).unwrap();
    set_kywd(&mut d, k_tnam, KywdField::Tnam, 0x8000_0001).unwrap();
    assert_eq!(d.status().change_count, 4);
    assert_eq!(d.kywd_changes().len(), 4);
    assert!(d.changes().is_empty());
    assert!(d.glob_changes().is_empty());
    assert_eq!(
        d.kywd_changes()
            .iter()
            .map(|c| (c.form, c.field, c.before, c.after))
            .collect::<Vec<_>>(),
        vec![
            (k_dual, KywdField::Cnam, 0x00ff_ffff, 0xdead_beef),
            (k_dual, KywdField::Tnam, 0x0000_0000, 0xffff_ffff),
            (k_cnam, KywdField::Cnam, 0x0011_2233, 0x0000_0000),
            (k_tnam, KywdField::Tnam, 0x0000_0005, 0x8000_0001),
        ]
    );
    let pending_page = d
        .pending_changes(&d.revision(), &PendingChangesQuery::default(), None)
        .unwrap();
    assert!(pending_page.is_dirty);
    assert_eq!(pending_page.total_changed_forms, 0);
    assert_eq!(pending_page.total_changed_slots, 0);
    assert_eq!(original_kywd(&d, k_dual), (Some(0x00ff_ffff), Some(0)));
    assert_eq!(
        d.projected_kywd_scalar(&d.revision(), k_dual, KywdField::Cnam)
            .unwrap(),
        0xdead_beef
    );
    assert_eq!(
        d.projected_kywd_scalar(&d.revision(), k_dual, KywdField::Tnam)
            .unwrap(),
        0xffff_ffff
    );

    assert!(matches!(
        d.execute(Command::SetKywdScalar {
            revision: stale,
            form: k_dual,
            field: KywdField::Cnam,
            value: 1,
        }),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        set_kywd(&mut d, g, KywdField::Cnam, 1),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(matches!(
        set_kywd(&mut d, l, KywdField::Tnam, 1),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    let foreign = active(mixed_plugin()).find_form("Test.esp", 0x801).unwrap();
    assert!(matches!(
        set_kywd(&mut d, foreign, KywdField::Cnam, 1),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));

    let nan = 0x7fc0_1234u32;
    d.execute(Command::SetGlobFltv {
        revision: d.revision(),
        form: g,
        bits: nan,
    })
    .unwrap();
    d.copy_current_list_slot(&d.revision(), l, 0, 1).unwrap();
    assert_eq!(d.status().change_count, 6);
    assert_eq!(d.undo_depth(), 6);

    d.undo_steps(&d.revision(), 2).unwrap();
    d.select_handle(&d.revision(), k_dual).unwrap();
    let rev_keep = d.revision();
    set_kywd(&mut d, k_dual, KywdField::Cnam, 0xdead_beef).unwrap();
    d.revert_form_changes(&rev_keep, k_clean).unwrap();
    assert!(d.check_revision(&rev_keep).is_ok());
    assert!(d.current_selection().unwrap().is_some());
    assert_eq!(d.redo_depth(), 2);

    assert_eq!(d.redo_steps(&rev_keep, 2).unwrap().change_count, 6);
    assert_eq!(d.redo_depth(), 0);

    d.revert_form_changes(&d.revision(), k_dual).unwrap();
    assert_eq!(d.status().change_count, 4);
    assert_eq!(d.kywd_changes().len(), 2);
    assert_eq!(
        d.projected_kywd_scalar(&d.revision(), k_dual, KywdField::Cnam)
            .unwrap(),
        0x00ff_ffff
    );
    assert_eq!(
        d.projected_kywd_scalar(&d.revision(), k_dual, KywdField::Tnam)
            .unwrap(),
        0x0000_0000
    );
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(d.status().change_count, 6);
    assert_eq!(d.kywd_changes().len(), 4);
    assert_eq!(
        d.projected_kywd_scalar(&d.revision(), k_dual, KywdField::Cnam)
            .unwrap(),
        0xdead_beef
    );
    assert_eq!(
        d.projected_kywd_scalar(&d.revision(), k_dual, KywdField::Tnam)
            .unwrap(),
        0xffff_ffff
    );
    d.redo_steps(&d.revision(), 1).unwrap();
    assert_eq!(d.kywd_changes().len(), 2);
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(d.kywd_changes().len(), 4);

    let tight_budget = REVERT_ALL_GROUP_HISTORY_SLOT_BYTES;
    d.set_group_history_budget_for_test(tight_budget);
    assert!(matches!(
        d.revert_all_changes(&d.revision()),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    assert_eq!(d.status().change_count, 6);
    d.set_group_history_budget_for_test(DEFAULT_GROUP_HISTORY_BUDGET_BYTES);
    d.revert_all_changes(&d.revision()).unwrap();
    assert!(!d.is_dirty());
    assert_eq!(d.status().change_count, 0);
    assert!(d.kywd_changes().is_empty());
    d.undo_steps(&d.revision(), 1).unwrap();
    assert_eq!(d.status().change_count, 6);
    assert_eq!(d.kywd_changes().len(), 4);

    let mut expected = bytes.clone();
    for c in d.kywd_changes() {
        let off = c.file_offset as usize;
        expected[off..off + 4].copy_from_slice(&c.after.to_le_bytes());
    }
    for c in d.glob_changes() {
        let off = c.file_offset as usize;
        expected[off..off + 4].copy_from_slice(&c.after.to_le_bytes());
    }
    for c in d.changes() {
        let off = c.file_offset as usize;
        expected[off..off + 4].copy_from_slice(&c.after.raw.to_le_bytes());
    }

    let mut d_mut = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let km = d_mut.find_form("Test.esp", 0x801).unwrap();
    set_kywd(&mut d_mut, km, KywdField::Cnam, 0xdead_beef).unwrap();

    let rev = d.revision();
    let req = SaveAsRequest::new(root.clone(), "out");
    let report = d.save_as(&rev, &req).unwrap();
    assert_eq!(
        (
            report.changed_slots,
            report.changed_globs,
            report.changed_kywds
        ),
        (1, 1, 4)
    );
    assert_eq!(fs::read(&report.output).unwrap(), expected);
    assert!(d.save_as(&rev, &req).is_err());
    assert_eq!(d.status().change_count, 6);

    let reopened = d
        .save_as_and_reopen(
            &rev,
            &SaveAsRequest::new(root.clone(), "reopen"),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(fs::read(&reopened.save.output).unwrap(), expected);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(!d.is_dirty());
    assert!(d.kywd_changes().is_empty());
    assert_eq!(
        original_kywd(&d, d.find_form("Test.esp", 0x801).unwrap()),
        (Some(0xdead_beef), Some(0xffff_ffff))
    );
    assert_eq!(
        original_kywd(&d, d.find_form("Test.esp", 0x802).unwrap()),
        (Some(0x0000_0000), None)
    );
    assert_eq!(
        original_kywd(&d, d.find_form("Test.esp", 0x803).unwrap()),
        (None, Some(0x8000_0001))
    );

    fs::write(&path, &expected).unwrap();
    let mut_rev = d_mut.revision();
    assert!(matches!(
        d_mut.save_as(&mut_rev, &SaveAsRequest::new(root.clone(), "out-mut")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("out-mut").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn kywd_refusals_missing_duplicate_invalid_and_ownership() {
    let ed = sub(b"EDID", b"Kw01\0");
    let cn = sub(b"CNAM", &0x0011_2233u32.to_le_bytes());
    let tn = sub(b"TNAM", &0x0000_0005u32.to_le_bytes());
    let both = [ed.clone(), cn.clone(), tn.clone()].concat();
    let compressed_body = zlib_stored_payload(&both);

    for (flags, ver, body) in [
        (0, 131, ed.clone()),
        (0, 131, cn.clone()),
        (0, 131, tn.clone()),
        (0, 131, [cn.clone(), tn.clone()].concat()),
        (0, 131, [ed.clone(), sub(b"CNAM", &[0; 3])].concat()),
        (0, 131, [ed.clone(), sub(b"TNAM", &[0; 8])].concat()),
        (
            0,
            131,
            [ed.clone(), cn.clone(), sub(b"TNAM", &[0; 2])].concat(),
        ),
        (
            0,
            131,
            [ed.clone(), sub(b"CNAM", &[0; 5]), tn.clone()].concat(),
        ),
        (0, 131, [ed.clone(), cn.clone(), cn.clone()].concat()),
        (0, 131, [ed.clone(), tn.clone(), tn.clone()].concat()),
        (0, 131, [ed.clone(), ed.clone(), cn.clone()].concat()),
        (0, 131, [both.clone(), sub(b"FULL", &[1, 2, 3, 4])].concat()),
        (
            0,
            131,
            [ed.clone(), cn.clone(), sub(b"DNAM", b"x\0")].concat(),
        ),
        (
            0,
            131,
            [ed.clone(), tn.clone(), sub(b"DATA", &[0; 4])].concat(),
        ),
        (
            0,
            131,
            [
                ed.clone(),
                sub(b"XXXX", &4u32.to_le_bytes()),
                b"CNAM\0\0\0\0\0\0".to_vec(),
            ]
            .concat(),
        ),
        (
            0,
            131,
            [
                ed.clone(),
                sub(b"XXXX", &4u32.to_le_bytes()),
                b"TNAM\0\0\0\0\0\0".to_vec(),
            ]
            .concat(),
        ),
        (
            0,
            131,
            [
                sub(b"XXXX", &5u32.to_le_bytes()),
                b"EDID\0\0Kw01\0".to_vec(),
                cn.clone(),
            ]
            .concat(),
        ),
        (0, 130, both.clone()),
        (0, 132, both.clone()),
        (0x400, 131, both.clone()),
        (RECORD_FLAG_COMPRESSED, 131, compressed_body),
        (0, 131, [sub(b"EDID", b""), cn.clone()].concat()),
        (0, 131, [sub(b"EDID", b"\0"), cn.clone()].concat()),
        (0, 131, [sub(b"EDID", b"Kw01"), cn.clone()].concat()),
        (0, 131, [sub(b"EDID", b"Kw\001\0"), cn.clone()].concat()),
        (0, 131, [cn.clone(), ed.clone()].concat()),
        (0, 131, [tn.clone(), ed.clone()].concat()),
        (0, 131, [ed.clone(), tn.clone(), cn.clone()].concat()),
        (
            0,
            131,
            [ed.clone(), b"CNAM\x04\0\x01\x02".to_vec()].concat(),
        ),
    ] {
        let mut d = active(
            [
                tes4(0, 1, &[]),
                group(b"KYWD", &[record_ver(b"KYWD", 0x801, flags, ver, &body)]),
            ]
            .concat(),
        );
        let k = d.find_form("Test.esp", 0x801).unwrap();
        let rev = d.revision();
        for field in [KywdField::Cnam, KywdField::Tnam] {
            assert!(
                matches!(
                    set_kywd(&mut d, k, field, 1),
                    Err(Error::Edit(ck_edit::Error::IncompleteSchema))
                ),
                "expected IncompleteSchema for flags={flags:#x} ver={ver} field={field:?}"
            );
            assert!(matches!(
                d.projected_kywd_scalar(&rev, k, field),
                Err(Error::Edit(ck_edit::Error::IncompleteSchema))
            ));
        }
        assert!(matches!(
            d.revert_form_changes(&rev, k),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
        assert_eq!(d.undo_depth(), 0);
        assert!(!d.is_dirty());
        assert!(d.kywd_changes().is_empty());
        assert!(d.check_revision(&rev).is_ok());
    }

    let mut d_single = active(mixed_plugin());
    let k_cnam = d_single.find_form("Test.esp", 0x802).unwrap();
    let k_tnam = d_single.find_form("Test.esp", 0x803).unwrap();
    let rev = d_single.revision();
    assert!(matches!(
        set_kywd(&mut d_single, k_cnam, KywdField::Tnam, 1),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(matches!(
        set_kywd(&mut d_single, k_tnam, KywdField::Cnam, 1),
        Err(Error::Edit(ck_edit::Error::IncompleteSchema))
    ));
    assert!(d_single.check_revision(&rev).is_ok());

    for (name, header_flags) in [("Light.esp", 0x200u32), ("Local.esp", FILE_FLAG_LOCALIZED)] {
        let bytes = [
            tes4(header_flags, 1, &[]),
            group(b"KYWD", &[record(b"KYWD", 0x801, 0, &both)]),
        ]
        .concat();
        let mut d = open_doc(vec![PluginInput::from_memory(name, bytes, true)]);
        let k = d.find_form(name, 0x801).unwrap();
        let rev = d.revision();
        assert!(matches!(
            set_kywd(&mut d, k, KywdField::Cnam, 1),
            Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
        ));
        assert!(d.check_revision(&rev).is_ok());
    }

    let light_esl = [
        tes4(0x201, 1, &[]),
        group(b"KYWD", &[record(b"KYWD", 0x801, 0, &both)]),
    ]
    .concat();
    let mut d_esl = open_doc(vec![
        PluginInput::from_memory("Light.esl", light_esl, false),
        PluginInput::from_memory("Test.esp", mixed_plugin(), true),
    ]);
    let k_esl = d_esl.find_form("Light.esl", 0x801).unwrap();
    assert!(matches!(
        set_kywd(&mut d_esl, k_esl, KywdField::Cnam, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));

    let dup_same_plugin = [
        tes4(0, 2, &[]),
        group(
            b"KYWD",
            &[
                record(b"KYWD", 0x801, 0, &both),
                record(b"KYWD", 0x801, 0, &both),
            ],
        ),
    ]
    .concat();
    let mut d_dup = active(dup_same_plugin);
    let k_dup = d_dup.find_form("Test.esp", 0x801).unwrap();
    assert!(matches!(
        set_kywd(&mut d_dup, k_dup, KywdField::Cnam, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));

    let rec = record(b"KYWD", 0x801, 0, &both);
    let base = [tes4(FILE_FLAG_ESM, 1, &[]), group(b"KYWD", &[rec.clone()])].concat();
    let patch = [tes4(0, 1, &[b"Base.esm\0"]), group(b"KYWD", &[rec])].concat();
    let mut d_ovr = open_doc(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, true),
    ]);
    let k_ovr = d_ovr.find_form("Base.esm", 0x801).unwrap();
    assert!(matches!(
        set_kywd(&mut d_ovr, k_ovr, KywdField::Cnam, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));

    for flag in [RECORD_FLAG_DELETED, RECORD_FLAG_IGNORED] {
        let mut d_inact = active(
            [
                tes4(0, 1, &[]),
                group(b"KYWD", &[record(b"KYWD", 0x801, flag, &both)]),
            ]
            .concat(),
        );
        let k = d_inact.find_form("Test.esp", 0x801).unwrap();
        assert!(matches!(
            set_kywd(&mut d_inact, k, KywdField::Cnam, 1),
            Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
        ));
    }

    let mut d_no_active = open_doc(vec![PluginInput::from_memory(
        "Test.esp",
        mixed_plugin(),
        false,
    )]);
    let k = d_no_active.find_form("Test.esp", 0x801).unwrap();
    assert!(matches!(
        set_kywd(&mut d_no_active, k, KywdField::Cnam, 1),
        Err(Error::Edit(ck_edit::Error::NoActiveFile))
    ));

    let mut d_usage = active(mixed_plugin());
    let k = d_usage.find_form("Test.esp", 0x801).unwrap();
    d_usage.set_has_usage_for_test(true);
    let rev = d_usage.revision();
    assert!(matches!(
        set_kywd(&mut d_usage, k, KywdField::Cnam, 1),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
    assert!(matches!(
        d_usage.projected_kywd_scalar(&rev, k, KywdField::Cnam),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
    assert!(matches!(
        d_usage.revert_form_changes(&rev, k),
        Err(Error::Edit(ck_edit::Error::UsageNotRebuildable))
    ));
}

#[test]
fn kywd_base_branch_bounds_source_binding_and_localized_master_save() {
    let mut d = active(mixed_plugin());
    let k = d.find_form("Test.esp", 0x801).unwrap();

    set_kywd(&mut d, k, KywdField::Cnam, 0x1234_5678).unwrap();
    assert!(d.is_dirty());
    set_kywd(&mut d, k, KywdField::Cnam, 0x00ff_ffff).unwrap();
    assert!(!d.is_dirty());
    assert!(d.kywd_changes().is_empty());
    assert_eq!(d.undo_depth(), 2);
    d.execute(Command::Undo {
        revision: d.revision(),
    })
    .unwrap();
    assert_eq!(d.kywd_changes()[0].after, 0x1234_5678);
    d.execute(Command::Redo {
        revision: d.revision(),
    })
    .unwrap();
    assert!(!d.is_dirty());
    d.execute(Command::Undo {
        revision: d.revision(),
    })
    .unwrap();
    set_kywd(&mut d, k, KywdField::Tnam, 0x9988_7766).unwrap();
    assert_eq!(d.redo_depth(), 0);
    assert_eq!(d.kywd_changes().len(), 2);

    let mut other = active(mixed_plugin());
    assert!(matches!(
        d.state
            .as_ref()
            .unwrap()
            .verify_reopen(&other.state.take().unwrap().pinned),
        Err(Error::Save(ck_save::Error::Mismatch))
    ));

    d.set_edit_sequence_for_test(u64::MAX);
    let rev_max = d.revision();
    set_kywd(&mut d, k, KywdField::Cnam, 0x1234_5678).unwrap();
    assert!(d.check_revision(&rev_max).is_ok());
    assert!(matches!(
        set_kywd(&mut d, k, KywdField::Cnam, 0x0000_0001),
        Err(Error::RevisionExhausted)
    ));
    assert_eq!(d.kywd_changes().len(), 2);

    let state = d.state.as_ref().unwrap();
    let pinned = &state.pinned[0];
    let row = crate::selection::canonical_row_for_handle(&state.view, k).unwrap();
    let foreign = ck_io::MemorySource::from_vec(mixed_plugin(), ck_io::SourceGeneration::new(1));
    for (source, revision) in [
        (&foreign, pinned.revision),
        (&pinned.source, ck_masters::SourceRevision(99)),
    ] {
        assert!(matches!(
            ck_edit::prove_kywd(&state.view, row, k, KywdField::Cnam, source, revision),
            Err(ck_edit::Error::IncompleteSchema)
        ));
        assert!(matches!(
            ck_edit::prove_kywd_form(&state.view, row, k, source, revision),
            Err(ck_edit::Error::IncompleteSchema)
        ));
    }

    let mut d_lim = active(mixed_plugin());
    let kl = d_lim.find_form("Test.esp", 0x801).unwrap();
    let kl2 = d_lim.find_form("Test.esp", 0x802).unwrap();
    d_lim.config.history_limit = 2;
    set_kywd(&mut d_lim, kl, KywdField::Cnam, 1).unwrap();
    d_lim.revert_all_changes(&d_lim.revision()).unwrap();
    assert!(matches!(
        set_kywd(&mut d_lim, kl2, KywdField::Cnam, 2),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    set_kywd(&mut d_lim, kl, KywdField::Cnam, 0x00ff_ffff).unwrap();
    d_lim.undo_steps(&d_lim.revision(), 2).unwrap();
    d_lim.set_group_history_budget_for_test(0);
    let rev_lim = d_lim.revision();
    d_lim.select_handle(&rev_lim, kl).unwrap();
    assert!(matches!(
        d_lim.redo_steps(&rev_lim, 2),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    assert_eq!((d_lim.undo_depth(), d_lim.redo_depth()), (0, 2));
    assert!(!d_lim.is_dirty());
    assert!(d_lim.current_selection().unwrap().is_some());
    assert_eq!(
        d_lim
            .projected_kywd_scalar(&rev_lim, kl, KywdField::Cnam)
            .unwrap(),
        0x00ff_ffff
    );

    let root = temp_root("loc-master");
    let loc_master = [
        tes4(FILE_FLAG_ESM | FILE_FLAG_LOCALIZED, 1, &[]),
        group(b"KYWD", &[record(b"KYWD", 0x801, 0, &kywd_cnam(b"M\0", 1))]),
    ]
    .concat();
    let child = [
        tes4(0, 1, &[b"LocMaster.esm\0"]),
        group(
            b"KYWD",
            &[record(
                b"KYWD",
                0x0100_0801,
                0,
                &kywd_both(b"OwnKw\0", 1, 2),
            )],
        ),
    ]
    .concat();
    let mut d_loc = open_doc(vec![
        PluginInput::from_memory("LocMaster.esm", loc_master, false),
        PluginInput::from_memory("Child.esp", child, true),
    ]);
    let kc = d_loc.find_form("Child.esp", 0x801).unwrap();
    set_kywd(&mut d_loc, kc, KywdField::Cnam, 0xabcd_ef01).unwrap();
    let rev_loc = d_loc.revision();
    assert!(matches!(
        d_loc.save_as(&rev_loc, &SaveAsRequest::new(root.clone(), "out-loc")),
        Err(Error::Save(ck_save::Error::Unsupported))
    ));
    assert!(!root.join("out-loc").exists());
    fs::remove_dir_all(root).unwrap();
}
