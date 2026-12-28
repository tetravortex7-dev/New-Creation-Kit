use crate::kywd_tests::{mixed_plugin, set_kywd, temp_root};
use crate::typed_inspector_tests::open_doc;
use crate::*;
use std::fs::{self, OpenOptions};
use std::path::PathBuf;

#[test]
fn kywd_save_as_rejects_identical_copy_replacement_and_cwd_substitution() {
    let bytes = mixed_plugin();
    let root = temp_root("identity");
    let path = root.join("Test.esp");
    fs::write(&path, &bytes).unwrap();
    let orig_mtime = fs::metadata(&path).unwrap().modified().unwrap();

    let mut d = open_doc(vec![PluginInput::from_file(path.clone(), true).unwrap()]);
    let k = d.find_form("Test.esp", 0x801).unwrap();
    set_kywd(&mut d, k, KywdField::Cnam, 0x1122_3344).unwrap();
    set_kywd(&mut d, k, KywdField::Tnam, 0x5566_7788).unwrap();
    let rev = d.revision();
    d.select_handle(&rev, k).unwrap();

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
        d.save_as(&rev, &SaveAsRequest::new(root.clone(), "out-rep")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!root.join("out-rep").exists());
    assert!(d.is_dirty());
    assert_eq!(d.status().change_count, 2);
    assert!(d.check_revision(&rev).is_ok());
    assert!(d.current_selection().unwrap().is_some());

    let dir_a = root.join("dir_a");
    let dir_b = root.join("dir_b");
    let ws = root.join("ws");
    fs::create_dir_all(&dir_a).unwrap();
    fs::create_dir_all(&dir_b).unwrap();
    fs::create_dir_all(&ws).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("kywd_save_tests::kywd_cwd_worker")
        .arg("--ignored")
        .arg("--nocapture")
        .env("CK_KYWD_CWD_ROOT", &root)
        .current_dir(&dir_a)
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(
        status.status.success()
            && String::from_utf8_lossy(&status.stdout).contains("kywd cwd checks completed"),
        "isolated cwd worker failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );
}

#[test]
#[ignore = "isolated child worker invoked by kywd_save_as_rejects_identical_copy_replacement_and_cwd_substitution"]
fn kywd_cwd_worker() {
    let Some(root_os) = std::env::var_os("CK_KYWD_CWD_ROOT") else {
        return;
    };
    let root = PathBuf::from(root_os);
    let dir_a = root.join("dir_a");
    let dir_b = root.join("dir_b");
    let ws = root.join("ws");
    let bytes = mixed_plugin();
    fs::write(dir_a.join("Test.esp"), &bytes).unwrap();
    fs::write(dir_b.join("Test.esp"), &bytes).unwrap();

    let mut d = open_doc(vec![PluginInput::from_file(
        PathBuf::from("Test.esp"),
        true,
    )
    .unwrap()]);
    let k = d.find_form("Test.esp", 0x801).unwrap();
    set_kywd(&mut d, k, KywdField::Cnam, 0xaabb_ccdd).unwrap();
    set_kywd(&mut d, k, KywdField::Tnam, 0x0102_0304).unwrap();
    let rev = d.revision();

    let mut expected = bytes.clone();
    for c in d.kywd_changes() {
        let off = c.file_offset as usize;
        expected[off..off + 4].copy_from_slice(&c.after.to_le_bytes());
    }

    std::env::set_current_dir(&dir_b).unwrap();
    let mut decoy = bytes.clone();
    decoy[0] ^= 0xff;
    fs::write(dir_b.join("Test.esp"), &decoy).unwrap();

    let rep = d
        .save_as(&rev, &SaveAsRequest::new(ws.clone(), "ok-cwd"))
        .unwrap();
    assert_eq!(
        (rep.changed_slots, rep.changed_globs, rep.changed_kywds),
        (0, 0, 2)
    );
    assert_eq!(fs::read(&rep.output).unwrap(), expected);
    assert_eq!(fs::read(dir_a.join("Test.esp")).unwrap(), bytes);

    fs::write(dir_b.join("Test.esp"), &bytes).unwrap();
    fs::write(dir_a.join("Test.esp"), &decoy).unwrap();
    assert!(matches!(
        d.save_as(&rev, &SaveAsRequest::new(ws.clone(), "reject-cwd")),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert!(!ws.join("reject-cwd").exists());
    println!("kywd cwd checks completed");
}
