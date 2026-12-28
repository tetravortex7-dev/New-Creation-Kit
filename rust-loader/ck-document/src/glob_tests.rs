use crate::catalog_tests::{group, record, sub, tes4};
use crate::glob::verify_patched_bytes;
use crate::typed_inspector_regression_tests::zlib_stored_payload;
use crate::typed_inspector_tests::{open_doc, record_ver};
use crate::*;
use ck_format::RECORD_FLAG_COMPRESSED;
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_root(label: &str) -> PathBuf {
    let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("target/glob-{label}-{}-{seq}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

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
    let root = temp_root("mixed");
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
    let mut d_mut = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let g_mut = d_mut.find_form("Test.esp", 0x801).unwrap();
    set(&mut d_mut, g_mut, nan).unwrap();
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
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(original(&d, d.find_form("Test.esp", 0x801).unwrap()), nan);
    assert!(d.glob_changes().is_empty() && !d.is_dirty());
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
fn glob_refusals() {
    let ed = sub(b"EDID", b"Scalar\0");
    let fl = sub(b"FLTV", &[0; 4]);
    let compressed_body = zlib_stored_payload(&body());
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
                ed.clone(),
                sub(b"XXXX", &4u32.to_le_bytes()),
                b"FLTV\0\0\0\0\0\0".to_vec(),
            ]
            .concat(),
        ),
        (0, 130, body()),
        (0x400, 131, body()),
        (RECORD_FLAG_COMPRESSED, 131, compressed_body),
        (0, 131, [sub(b"EDID", b""), fl.clone()].concat()),
        (0, 131, [sub(b"EDID", b"\0"), fl.clone()].concat()),
        (0, 131, [sub(b"EDID", b"Scalar"), fl.clone()].concat()),
        (0, 131, [sub(b"EDID", b"Sca\0lar\0"), fl.clone()].concat()),
        (0, 131, [fl, ed].concat()),
    ] {
        let mut d = active(
            [
                tes4(0, 1, &[]),
                group(b"GLOB", &[record_ver(b"GLOB", 0x801, flags, v, &b)]),
            ]
            .concat(),
        );
        let g = d.find_form("Test.esp", 0x801).unwrap();
        let rev = d.revision();
        assert!(matches!(
            set(&mut d, g, 1),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
        assert_eq!(d.undo_depth(), 0);
        assert!(!d.is_dirty());
        assert!(d.glob_changes().is_empty());
        assert!(d.check_revision(&rev).is_ok());
    }
    let light_esp = [
        tes4(0x200, 1, &[]),
        group(b"GLOB", &[record(b"GLOB", 0x801, 0, &body())]),
    ]
    .concat();
    let mut d = open_doc(vec![PluginInput::from_memory("Light.esp", light_esp, true)]);
    let g = d.find_form("Light.esp", 0x801).unwrap();
    let rev = d.revision();
    assert!(matches!(
        set(&mut d, g, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert_eq!(d.undo_depth(), 0);
    assert!(!d.is_dirty());
    assert!(d.glob_changes().is_empty());
    assert!(d.check_revision(&rev).is_ok());

    let light_esl = [
        tes4(0x201, 1, &[]),
        group(b"GLOB", &[record(b"GLOB", 0x801, 0, &body())]),
    ]
    .concat();
    let mut d = open_doc(vec![
        PluginInput::from_memory("Light.esl", light_esl, false),
        PluginInput::from_memory("Test.esp", plugin(), true),
    ]);
    let g = d.find_form("Light.esl", 0x801).unwrap();
    let rev = d.revision();
    assert!(matches!(
        set(&mut d, g, 1),
        Err(Error::Edit(ck_edit::Error::NotActiveOwnDefinition))
    ));
    assert_eq!(d.undo_depth(), 0);
    assert!(!d.is_dirty());
    assert!(d.glob_changes().is_empty());
    assert!(d.check_revision(&rev).is_ok());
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

#[test]
fn save_as_rejects_identical_copy_replacement_modified_source_and_unverifiable_identity() {
    let bytes = plugin();
    let root = temp_root("identity");
    let path = root.join("Test.esp");
    fs::write(&path, &bytes).unwrap();
    let orig_mtime = fs::metadata(&path).unwrap().modified().unwrap();

    let mut d_glob = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    assert!(d_glob.load_order()[0].path.as_ref().unwrap().is_absolute());
    let g = d_glob.find_form("Test.esp", 0x801).unwrap();
    let nan = 0x7fc01234u32;
    set(&mut d_glob, g, nan).unwrap();
    let rev_glob = d_glob.revision();
    d_glob.select_handle(&rev_glob, g).unwrap();

    let mut d_flst = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let l = d_flst.find_form("Test.esp", 0x803).unwrap();
    d_flst
        .copy_current_list_slot(&d_flst.revision(), l, 0, 1)
        .unwrap();
    let rev_flst = d_flst.revision();
    d_flst.select_handle(&rev_flst, l).unwrap();

    let replacement = root.join("replacement.esp");
    fs::write(&replacement, &bytes).unwrap();
    OpenOptions::new()
        .write(true)
        .open(&replacement)
        .unwrap()
        .set_modified(orig_mtime)
        .unwrap();
    fs::remove_file(&path).unwrap();
    fs::rename(&replacement, &path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), orig_mtime);

    assert!(matches!(
        d_glob.save_as(&rev_glob, &SaveAsRequest::new(root.clone(), "out-rep-g")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("out-rep-g").exists());
    assert!(d_glob.is_dirty());
    assert_eq!(d_glob.status().change_count, 1);
    assert_eq!((d_glob.undo_depth(), d_glob.redo_depth()), (1, 0));
    assert!(d_glob.check_revision(&rev_glob).is_ok());
    assert!(d_glob.current_selection().unwrap().is_some());
    assert_eq!(d_glob.projected_glob_fltv(&rev_glob, g).unwrap(), nan);

    assert!(matches!(
        d_flst.save_as(&rev_flst, &SaveAsRequest::new(root.clone(), "out-rep-l")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("out-rep-l").exists());
    assert!(d_flst.is_dirty());
    assert_eq!(d_flst.status().change_count, 1);
    assert_eq!((d_flst.undo_depth(), d_flst.redo_depth()), (1, 0));
    assert!(d_flst.check_revision(&rev_flst).is_ok());
    assert!(d_flst.current_selection().unwrap().is_some());

    let path_mod = root.join("Modified.esp");
    fs::write(&path_mod, &bytes).unwrap();
    let mut d_mod = open_doc(vec![PluginInput::from_file(path_mod.clone(), true).unwrap()]);
    let gm = d_mod.find_form("Modified.esp", 0x801).unwrap();
    set(&mut d_mod, gm, nan).unwrap();
    let rev_mod = d_mod.revision();
    d_mod.select_handle(&rev_mod, gm).unwrap();
    let mut changed = bytes.clone();
    changed[0] ^= 0xff;
    fs::write(&path_mod, &changed).unwrap();
    assert!(matches!(
        d_mod.save_as(&rev_mod, &SaveAsRequest::new(root.clone(), "out-mod")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("out-mod").exists());
    assert!(d_mod.is_dirty());
    assert!(d_mod.check_revision(&rev_mod).is_ok());
    assert!(d_mod.current_selection().unwrap().is_some());
    assert_eq!(d_mod.projected_glob_fltv(&rev_mod, gm).unwrap(), nan);

    fs::write(&path_mod, &bytes).unwrap();
    OpenOptions::new()
        .write(true)
        .open(&path_mod)
        .unwrap()
        .set_modified(orig_mtime + std::time::Duration::from_secs(2))
        .unwrap();
    assert!(matches!(
        d_mod.save_as(&rev_mod, &SaveAsRequest::new(root.clone(), "out-mtime")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("out-mtime").exists());
    assert!(d_mod.is_dirty());
    assert!(d_mod.check_revision(&rev_mod).is_ok());

    let path_link = root.join("Linked.esp");
    fs::write(&path_link, &bytes).unwrap();
    let mut d_link = open_doc(vec![
        PluginInput::from_file(path_link.clone(), true).unwrap()
    ]);
    let gl = d_link.find_form("Linked.esp", 0x801).unwrap();
    set(&mut d_link, gl, nan).unwrap();
    let rev_link = d_link.revision();
    let hardlink = root.join("LinkedCopy.esp");
    if fs::hard_link(&path_link, &hardlink).is_ok() {
        assert!(matches!(
            d_link.save_as(&rev_link, &SaveAsRequest::new(root.clone(), "out-link")),
            Err(Error::Save(ck_save::Error::Binding))
        ));
        assert!(!root.join("out-link").exists());
        assert!(d_link.is_dirty());
        assert!(d_link.check_revision(&rev_link).is_ok());
    }

    let mut d_unpinned = active(bytes.clone());
    let gu = d_unpinned.find_form("Test.esp", 0x801).unwrap();
    set(&mut d_unpinned, gu, nan).unwrap();
    let rev_u = d_unpinned.revision();
    d_unpinned.state.as_mut().unwrap().pinned[0].path = Some(PathBuf::from("Test.esp"));
    assert!(matches!(
        d_unpinned.save_as(&rev_u, &SaveAsRequest::new(root.clone(), "out-unpinned")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("out-unpinned").exists());
    assert!(d_unpinned.is_dirty());
    assert!(d_unpinned.check_revision(&rev_u).is_ok());

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn glob_relative_path_and_cwd_change_isolated() {
    let root = temp_root("cwd-parent");
    let dir_a = root.join("dir_a");
    let dir_b = root.join("dir_b");
    let ws = root.join("ws");
    fs::create_dir_all(&dir_a).unwrap();
    fs::create_dir_all(&dir_b).unwrap();
    fs::create_dir_all(&ws).unwrap();

    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("glob_tests::glob_relative_path_and_cwd_change_worker")
        .arg("--ignored")
        .arg("--nocapture")
        .env("CK_GLOB_CWD_ROOT", &root)
        .current_dir(&dir_a)
        .output()
        .unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert!(
        status.status.success(),
        "isolated cwd worker failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );
}

#[test]
#[ignore = "isolated child worker invoked by glob_relative_path_and_cwd_change_isolated"]
fn glob_relative_path_and_cwd_change_worker() {
    let Some(root_os) = std::env::var_os("CK_GLOB_CWD_ROOT") else {
        return;
    };
    let root = PathBuf::from(root_os);
    let dir_a = root.join("dir_a");
    let dir_b = root.join("dir_b");
    let ws = root.join("ws");

    let bytes = plugin();
    let base_bytes = [
        tes4(1, 1, &[]),
        group(
            b"KYWD",
            &[record(b"KYWD", 0x801, 0, &sub(b"EDID", b"Base\0"))],
        ),
    ]
    .concat();
    let child_bytes = [
        tes4(0, 1, &[b"Base.esm\0"]),
        group(b"GLOB", &[record(b"GLOB", 0x01000801, 0, &body())]),
    ]
    .concat();

    fs::write(dir_a.join("Test.esp"), &bytes).unwrap();
    fs::write(dir_b.join("Test.esp"), &bytes).unwrap();
    fs::write(dir_a.join("Base.esm"), &base_bytes).unwrap();
    fs::write(dir_a.join("Child.esp"), &child_bytes).unwrap();

    let mut d = open_doc(vec![PluginInput::from_file(
        PathBuf::from("Test.esp"),
        true,
    )
    .unwrap()]);
    assert!(d.load_order()[0].path.as_ref().unwrap().is_absolute());
    let g = d.find_form("Test.esp", 0x801).unwrap();
    let l = d.find_form("Test.esp", 0x803).unwrap();
    let nan = 0x7fc01234u32;
    set(&mut d, g, nan).unwrap();
    d.copy_current_list_slot(&d.revision(), l, 0, 1).unwrap();
    let rev = d.revision();
    d.select_handle(&rev, g).unwrap();

    let mut d_reopen = open_doc(vec![
        PluginInput::from_file(PathBuf::from("Base.esm"), false).unwrap(),
        PluginInput::from_file(PathBuf::from("Child.esp"), true).unwrap(),
    ]);
    assert!(d_reopen.load_order()[0]
        .path
        .as_ref()
        .unwrap()
        .is_absolute());
    assert!(d_reopen.load_order()[1]
        .path
        .as_ref()
        .unwrap()
        .is_absolute());
    let gc = d_reopen.find_form("Child.esp", 0x801).unwrap();
    set(&mut d_reopen, gc, nan).unwrap();
    let rev_reopen = d_reopen.revision();

    std::env::set_current_dir(&dir_b).unwrap();

    let mut decoy = bytes.clone();
    decoy[0] ^= 0xff;
    fs::write(dir_b.join("Test.esp"), &decoy).unwrap();

    let mut expected = bytes.clone();
    let off = bytes.windows(4).position(|b| b == b"FLTV").unwrap() + 6;
    expected[off..off + 4].copy_from_slice(&nan.to_le_bytes());
    let last = expected.len() - 4;
    expected[last..].copy_from_slice(&0x801u32.to_le_bytes());

    let rep = d
        .save_as(&rev, &SaveAsRequest::new(ws.clone(), "ok-after-cwd"))
        .unwrap();
    assert_eq!((rep.changed_slots, rep.changed_globs), (1, 1));
    assert_eq!(fs::read(&rep.output).unwrap(), expected);
    assert_eq!(fs::read(dir_a.join("Test.esp")).unwrap(), bytes);

    fs::write(dir_b.join("Test.esp"), &bytes).unwrap();
    fs::write(dir_a.join("Test.esp"), &decoy).unwrap();
    assert!(matches!(
        d.save_as(&rev, &SaveAsRequest::new(ws.clone(), "reject-after-cwd")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!ws.join("reject-after-cwd").exists());
    assert!(d.is_dirty());
    assert_eq!(d.status().change_count, 2);
    assert_eq!((d.undo_depth(), d.redo_depth()), (2, 0));
    assert!(d.check_revision(&rev).is_ok());
    assert!(d.current_selection().unwrap().is_some());
    assert_eq!(d.projected_glob_fltv(&rev, g).unwrap(), nan);

    let reopened = d_reopen
        .save_as_and_reopen(
            &rev_reopen,
            &SaveAsRequest::new(ws.clone(), "reopen-after-cwd"),
            CancelControl::none(),
        )
        .unwrap();
    assert_eq!(reopened.open.generation, 2);
    assert!(!d_reopen.is_dirty());
    assert_eq!(
        original(&d_reopen, d_reopen.find_form("Child.esp", 0x801).unwrap()),
        nan
    );
    assert_eq!(fs::read(dir_a.join("Base.esm")).unwrap(), base_bytes);
    assert_eq!(fs::read(dir_a.join("Child.esp")).unwrap(), child_bytes);
}

#[test]
fn verify_patched_bytes_rejects_wrong_bits_offset_and_overlap() {
    let old = vec![0u8; 32];
    let mut new = old.clone();
    new[8..12].copy_from_slice(&0x11223344u32.to_le_bytes());
    new[12..16].copy_from_slice(&0x55667788u32.to_le_bytes());
    assert!(verify_patched_bytes(&old, &new, &mut [(8, 0x11223344), (12, 0x55667788)]).is_ok());
    assert!(matches!(
        verify_patched_bytes(&old, &new, &mut [(8, 0x11223345), (12, 0x55667788)]),
        Err(Error::Save(ck_save::Error::Mismatch))
    ));
    assert!(matches!(
        verify_patched_bytes(&old, &new, &mut [(30, 0x11223344)]),
        Err(Error::Save(ck_save::Error::Mismatch))
    ));
    assert!(matches!(
        verify_patched_bytes(&old, &new, &mut [(8, 0x11223344), (10, 0x55667788)]),
        Err(Error::Save(ck_save::Error::Mismatch))
    ));
}
