use crate::catalog_tests::{group, record, sub, tes4};
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use std::fs;

fn body() -> Vec<u8> {
    [sub(b"EDID", b"Scalar\0"), sub(b"FLTV", &[0; 4])].concat()
}
fn plugin() -> Vec<u8> {
    [
        tes4(0, 3, &[]),
        group(
            b"GLOB",
            &[
                record(b"GLOB", 0x801, 0, &body()),
                record(b"GLOB", 0x802, 0, &body()),
            ],
        ),
        group(
            b"FLST",
            &[record(
                b"FLST",
                0x803,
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
fn set(doc: &mut Document, form: FormHandle, bits: u32) -> Result<CommandOutput, Error> {
    doc.execute(Command::SetGlobFltv {
        revision: doc.revision(),
        form,
        bits,
    })
}
fn active(bytes: Vec<u8>) -> Document {
    open_doc(vec![PluginInput::from_memory("Test.esp", bytes, true)])
}
fn original(d: &Document, f: FormHandle) -> u32 {
    let TypedInspectionPayload::GlobV131 { fields, .. } =
        d.inspect_typed_form(&d.revision(), f).unwrap().payload
    else {
        panic!()
    };
    fields.fltv.unwrap().raw_bits()
}
#[test]
fn glob_mixed() {
    let bytes = plugin();
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("target/glob-{}", std::process::id()));
    fs::create_dir_all(root.parent().unwrap()).unwrap();
    fs::create_dir(&root).unwrap();
    let path = root.join("Test.esp");
    fs::write(&path, &bytes).unwrap();
    let mut d = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let g = d.find_form("Test.esp", 0x801).unwrap();
    let l = d.find_form("Test.esp", 0x803).unwrap();
    let stale = d.revision();
    let nan = 0x7fc01234;
    set(&mut d, g, 0x80000000).unwrap();
    assert_eq!(d.status().change_count, 1);
    assert!(d.changes().is_empty());
    assert!(matches!(
        d.execute(Command::SetGlobFltv {
            revision: stale,
            form: g,
            bits: 0
        }),
        Err(Error::StaleRevision)
    ));
    assert!(set(&mut d, l, 2).is_err());
    let foreign = active(plugin()).find_form("Test.esp", 0x801).unwrap();
    assert!(set(&mut d, foreign, 1).is_err());
    d.copy_current_list_slot(&d.revision(), l, 0, 1).unwrap();
    set(&mut d, g, nan).unwrap();
    d.undo_steps(&d.revision(), 2).unwrap();
    d.select_handle(&d.revision(), g).unwrap();
    let rev = d.revision();
    set(&mut d, g, 0x80000000).unwrap();
    assert!(d.current_selection().unwrap().is_some());
    assert_eq!(d.redo_depth(), 2);
    assert_eq!(d.projected_glob_fltv(&rev, g).unwrap(), 0x80000000);
    assert_eq!(d.redo_steps(&rev, 2).unwrap().change_count, 2);
    assert_eq!(original(&d, g), 0);
    assert_eq!(d.projected_glob_fltv(&d.revision(), g).unwrap(), nan);
    d.revert_form_changes(&d.revision(), g).unwrap();
    assert_eq!(d.status().change_count, 1);
    d.undo_steps(&d.revision(), 1).unwrap();
    d.set_group_history_budget_for_test(REVERT_ALL_GROUP_HISTORY_SLOT_BYTES);
    assert!(matches!(
        d.revert_all_changes(&d.revision()),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    d.set_group_history_budget_for_test(DEFAULT_GROUP_HISTORY_BUDGET_BYTES);
    d.revert_all_changes(&d.revision()).unwrap();
    assert!(!d.is_dirty());
    d.undo_steps(&d.revision(), 4).unwrap();
    assert!(!d.is_dirty());
    d.redo_steps(&d.revision(), 3).unwrap();
    let req = SaveAsRequest::new(root.clone(), "out");
    let rev = d.revision();
    let mut expected = bytes.clone();
    let off = bytes.windows(4).position(|b| b == b"FLTV").unwrap() + 6;
    expected[off..off + 4].copy_from_slice(&nan.to_le_bytes());
    let last = expected.len() - 4;
    expected[last..].copy_from_slice(&0x801u32.to_le_bytes());
    fs::write(&path, &expected).unwrap();
    assert!(matches!(
        d.save_as(&rev, &req),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("out").exists());
    fs::write(&path, &bytes).unwrap();
    let report = d.save_as(&rev, &req).unwrap();
    assert_eq!((report.changed_slots, report.changed_globs), (1, 1));
    assert_eq!(fs::read(report.output).unwrap(), expected);
    assert!(d.save_as(&rev, &req).is_err());
    assert_eq!(d.status().change_count, 2);
    let r = d
        .save_as_and_reopen(
            &rev,
            &SaveAsRequest::new(root.clone(), "again"),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(fs::read(r.save.output).unwrap(), expected);
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(original(&d, d.find_form("Test.esp", 0x801).unwrap()), nan);
    assert!(d.glob_changes().is_empty() && !d.is_dirty());
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn glob_refusals() {
    let ed = sub(b"EDID", b"Scalar\0");
    let fl = sub(b"FLTV", &[0; 4]);
    for (flags, v, b) in [
        (0, 131, ed.clone()),
        (0, 131, fl.clone()),
        (0, 131, [ed.clone(), sub(b"FLTV", &[0; 3])].concat()),
        (0, 131, [body(), fl.clone()].concat()),
        (0, 131, [body(), sub(b"FNAM", b"f")].concat()),
        (
            0,
            131,
            [
                ed,
                sub(b"XXXX", &4u32.to_le_bytes()),
                b"FLTV\0\0\0\0\0\0".to_vec(),
            ]
            .concat(),
        ),
        (0, 130, body()),
        (0x400, 131, body()),
    ] {
        let mut d = active(
            [
                tes4(0, 1, &[]),
                group(b"GLOB", &[record_ver(b"GLOB", 0x801, flags, v, &b)]),
            ]
            .concat(),
        );
        let g = d.find_form("Test.esp", 0x801).unwrap();
        assert!(set(&mut d, g, 1).is_err());
        assert_eq!(d.undo_depth(), 0);
    }
}
#[test]
#[ignore = "requires CK_CLI_DATA"]
fn glob_installed() {
    let base =
        std::path::PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap()).join("Fallout4.esm");
    let own = [
        tes4(0, 1, &[b"Fallout4.esm\0"]),
        group(b"GLOB", &[record(b"GLOB", 0x01000801, 0, &body())]),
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
    let g = d.find_form("Fallout4.esm", 0x24a3c7).unwrap();
    let old = original(&d, g);
    assert!(matches!(
        set(&mut d, g, !old),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    let local = d.find_form("Test.esp", 0x801).unwrap();
    set(&mut d, local, 0x80000000).unwrap();
    assert_eq!(
        d.projected_glob_fltv(&d.revision(), local).unwrap(),
        0x80000000
    );
    assert_eq!(original(&d, g), old);
}

#[test]
fn glob_override_and_inactive() {
    let rec = record(b"GLOB", 0x801, 0, &body());
    let base = [tes4(1, 1, &[]), group(b"GLOB", &[rec.clone()])].concat();
    let patch = [tes4(0, 1, &[b"Base.esm\0"]), group(b"GLOB", &[rec])].concat();
    let mut d = open_doc(vec![
        PluginInput::from_memory("Base.esm", base, false),
        PluginInput::from_memory("Patch.esp", patch, true),
    ]);
    let f = d.find_form("Base.esm", 0x801).unwrap();
    assert!(matches!(
        set(&mut d, f, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    let mut d = open_doc(vec![PluginInput::from_memory("Test.esp", plugin(), false)]);
    let f = d.find_form("Test.esp", 0x801).unwrap();
    assert!(matches!(
        set(&mut d, f, 1),
        Err(Error::Edit(ck_edit::Error::NoActiveFile))
    ));
}

#[test]
fn glob_base_branch_and_reopen_mismatch() {
    let mut d = active(plugin());
    let f = d.find_form("Test.esp", 0x801).unwrap();
    set(&mut d, f, 0x80000000).unwrap();
    set(&mut d, f, 0).unwrap();
    assert!(!d.is_dirty());
    d.execute(Command::Undo {
        revision: d.revision(),
    })
    .unwrap();
    assert_eq!(d.glob_changes()[0].after, 0x80000000);
    d.execute(Command::Redo {
        revision: d.revision(),
    })
    .unwrap();
    d.execute(Command::Undo {
        revision: d.revision(),
    })
    .unwrap();
    set(&mut d, f, 0x7fa00001).unwrap();
    assert_eq!(d.redo_depth(), 0);
    let mut other = active(plugin());
    assert!(matches!(
        d.state
            .as_ref()
            .unwrap()
            .verify_reopen(&other.state.take().unwrap().pinned),
        Err(Error::Save(ck_save::Error::Mismatch))
    ));
    let rev = d.revision();
    d.set_edit_sequence_for_test(u64::MAX);
    set(&mut d, f, 0x7fa00001).unwrap();
    assert!(matches!(set(&mut d, f, 0), Err(Error::RevisionExhausted)));
    assert!(d.check_revision(&rev).is_err());
    assert_eq!(d.glob_changes()[0].after, 0x7fa00001);
}

#[test]
fn glob_source_binding() {
    let d = active(plugin());
    let form = d.find_form("Test.esp", 0x801).unwrap();
    let state = d.state.as_ref().unwrap();
    let pinned = &state.pinned[0];
    let row = crate::selection::canonical_row_for_handle(&state.view, form).unwrap();
    let foreign = ck_io::MemorySource::from_vec(plugin(), ck_io::SourceGeneration::new(1));
    for (source, revision) in [
        (&foreign, pinned.revision),
        (&pinned.source, ck_masters::SourceRevision(99)),
    ] {
        assert!(matches!(
            ck_edit::prove_glob(&state.view, row, form, source, revision),
            Err(ck_edit::Error::IncompleteSchema)
        ));
    }
}

#[test]
fn glob_depth_and_atomic_redo() {
    let mut d = active(plugin());
    let form = d.find_form("Test.esp", 0x801).unwrap();
    let second = d.find_form("Test.esp", 0x802).unwrap();
    d.config.history_limit = 2;
    set(&mut d, form, 1).unwrap();
    d.revert_all_changes(&d.revision()).unwrap();
    assert!(matches!(
        set(&mut d, second, 2),
        Err(Error::Edit(ck_edit::Error::HistoryLimit))
    ));
    set(&mut d, form, 0).unwrap();
    d.undo_steps(&d.revision(), 2).unwrap();
    d.set_group_history_budget_for_test(0);
    let rev = d.revision();
    d.select_handle(&rev, form).unwrap();
    assert!(matches!(
        d.redo_steps(&rev, 2),
        Err(Error::Edit(ck_edit::Error::HistoryBudgetExceeded { .. }))
    ));
    assert_eq!((d.undo_depth(), d.redo_depth()), (0, 2));
    assert!(!d.is_dirty());
    assert_eq!(d.projected_glob_fltv(&rev, form).unwrap(), 0);
    assert!(d.current_selection().unwrap().is_some());
}
