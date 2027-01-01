use super::*;

fn files(root: &Path) {
    for n in FIRST {
        fs::write(root.join(n), image(n, ORIGINAL)).unwrap();
    }
}
fn originals(root: &Path) {
    for n in FIRST {
        assert_eq!(fs::read(root.join(n)).unwrap(), image(n, ORIGINAL));
    }
}
fn from_disk(root: &Path) -> Document {
    open(
        FIRST
            .map(|n| PluginInput::from_file(root.join(n), n == C).unwrap())
            .into(),
    )
}
const SCRIPT: &str = "open active=NckC26.esp Z26.esm X26.esm A26.esm NckC26.esp
remap 1:0 NckC26.esp:801 1 A26.esm:800
batch-set-scalars 1:1 NckC26.esp:800:FLTV=41480000 NckC26.esp:802:CNAM=00112233 NckC26.esp:803:DATA=0000000B NckC26.esp:804:AVFL=00000001 NckC26.esp:805:FACT.DATA=00000002
set-glob-fltv 1:2 NckC26.esp:800 41800000
undo 1:3
expect_err save_as 1:4 . cancel cancel=Publish
save_as 1:4 . out
expect_err save_as_reopen 1:4 . kept cancel=Publish
status
save_as_reopen 1:4 . reopened
expect_err save_as 1:4 . stale
set-glob-fltv 2:0 NckC26.esp:800 41800000
save_as 2:1 . next";

#[test]
#[cfg(not(windows))]
fn linux_strict_source_refusal() {
    let root = Scratch::new("strict");
    files(&root.0);
    let text = run(&root.0, SCRIPT, 1);
    assert!(text.contains("line=1 error=SourceLoad") && text.contains("NonLocalOrUnknownStorage"));
    originals(&root.0);
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 5);
}

fn sequence(root: &Path) {
    files(root);
    let text = run(root, SCRIPT, 0);
    for token in [
        "error=Save reason=Cancelled",
        "cmd=save_as status=ok",
        "changed_slots=1 edit_sequence=4 changed_globs=1 changed_kywds=1 changed_gmsts=1 changed_avifs=1 changed_facts=1",
    "error=ReopenFailedAfterSave",
        "inner=(error=Cancelled phase=Publish",
        "cmd=status open=true generation=1 edit_sequence=4 dirty=true changes=6 undo_depth=2",
        "retained_undo_depth=2 retained_redo_depth=1",
    "changed_slots=1 generation=2 edit_sequence=0 dirty=false",
        "error=StaleRevision",
        "changed_slots=0 edit_sequence=1 changed_globs=1",
    ] {
        assert!(text.contains(token),"{text}");
    }
    for leaf in ["cancel", "stale"] {
        assert!(!root.join(leaf).exists());
    }
    let fresh = run(
        root,
        "open active=NckC26.esp X26.esm Z26.esm A26.esm out/NckC26.esp
slots NckC26.esp:801
outgoing NckC26.esp:801
incoming A26.esm:800
glob-fltv 1:0 NckC26.esp:800
kywd-cnam 1:0 NckC26.esp:802
gmst-data 1:0 NckC26.esp:803
avif-avfl 1:0 NckC26.esp:804
fact-data 1:0 NckC26.esp:805
status
set-glob-fltv 1:0 NckC26.esp:800 41800000
save_as 1:1 . fresh",
        0,
    );
    for token in [
        "raw=[00000800,01000800,02000800]",
        "target=z26.esm:000800",
        "target=a26.esm:000800",
        "target=nckc26.esp:000800",
        "slot=1 raw=01000800 original_raw=01000800 modified=false",
        "original_bits=41480000 effective_bits=41480000 pending=false",
        "original_u32=00112233 effective_u32=00112233 pending=false",
        "original_u32=0000000B effective_u32=0000000B pending=false",
        "original_u32=00000001 effective_u32=00000001 pending=false",
        "original_u32=00000002 effective_u32=00000002 pending=false",
        "generation=1 edit_sequence=0 dirty=false changes=0 undo_depth=0",
    ] {
        assert!(fresh.contains(token), "{fresh}");
    }
    for leaf in ["out", "kept", "reopened"] {
        assert_eq!(fs::read(root.join(leaf).join(C)).unwrap(), image(C, EDITED));
    }
    for leaf in ["next", "fresh"] {
        assert_eq!(fs::read(root.join(leaf).join(C)).unwrap(), image(C, NEXT));
    }
    originals(root);
    fs::remove_file(root.join("commands.txt")).unwrap();
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows CLI")]
fn windows_fresh_process() {
    sequence(&Scratch::new("process").0)
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows document")]
fn windows_clean_generation() {
    let root = Scratch::new("generation");
    files(&root.0);
    let mut d = from_disk(&root.0);
    draft(&mut d);
    let before = Draft::capture(&mut d);
    let r = d
        .save_as_and_reopen(
            &before.rev,
            &SaveAsRequest::new(root.0.clone(), "out"),
            CancelControl::none(),
        )
        .unwrap();
    saved(&r.save, &root.0, "out");
    assert!(matches!(
        d.check_revision(&before.rev),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        d.resolve_selection_by_handle(&d.revision(), before.form),
        Err(Error::StaleHandle)
    ));
    clean(&mut d, 2, &root.0);
    saved(&r.save, &root.0, "out");
    originals(&root.0);
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows identity")]
fn windows_source_substitution() {
    for n in FIRST {
        for same in [true, false] {
            let root = Scratch::new("identity");
            files(&root.0);
            let mut d = from_disk(&root.0);
            draft(&mut d);
            let before = Draft::capture(&mut d);
            let prior = d
                .save_as(&before.rev, &SaveAsRequest::new(root.0.clone(), "prior"))
                .unwrap();
            let path = root.0.join(n);
            let old = root.0.join("old");
            let stamp = fs::metadata(&path).unwrap().modified().unwrap();
            let mut replacement = image(n, ORIGINAL);
            if same {
                fs::rename(&path, &old).unwrap();
            } else {
                replacement[16] ^= 1;
            }
            fs::write(&path, &replacement).unwrap();
            fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(stamp)
                .unwrap();
            assert!(matches!(
                d.save_as(&before.rev, &SaveAsRequest::new(root.0.clone(), "fail")),
                Err(Error::Save(ck_save::Error::Binding))
            ));
            before.unchanged(&mut d);
            saved(&prior, &root.0, "prior");
            assert!(!root.0.join("fail").exists());
            assert_eq!(fs::read(&path).unwrap(), replacement);
            if same {
                assert_eq!(fs::read(&old).unwrap(), image(n, ORIGINAL));
            }
            for other in FIRST {
                if other != n {
                    assert_eq!(
                        fs::read(root.0.join(other)).unwrap(),
                        image(other, ORIGINAL)
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "new absolute NCK_C26_NATIVE_DIR on Windows"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let path = PathBuf::from(std::env::var_os("NCK_C26_NATIVE_DIR").unwrap());
    assert!(path.is_absolute());
    fs::create_dir(&path).unwrap();
    sequence(&path);
}

#[test]
#[ignore = "new absolute NCK_C26_ORACLE_DIR for expected bytes only"]
fn emit_expected_images() {
    let path = PathBuf::from(std::env::var_os("NCK_C26_ORACLE_DIR").unwrap());
    assert!(path.is_absolute());
    fs::create_dir(&path).unwrap();
    files(&path);
    for (leaf, glob) in [("out", EDITED), ("next", NEXT)] {
        fs::create_dir(path.join(leaf)).unwrap();
        fs::write(path.join(leaf).join(C), image(C, glob)).unwrap();
    }
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows clean pinned copy")]
fn windows_clean_copy_uses_pin() {
    let root = Scratch::new("pinned");
    files(&root.0);
    let mut d = from_disk(&root.0);
    let before = d.status();
    fs::rename(root.0.join(C), root.0.join("original")).unwrap();
    fs::write(root.0.join(C), image(C, NEXT)).unwrap();
    let report = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "clean"))
        .unwrap();
    assert_eq!(d.status(), before);
    assert_eq!(fs::read(report.output).unwrap(), image(C, ORIGINAL));
    assert_eq!(
        fs::read(root.0.join("original")).unwrap(),
        image(C, ORIGINAL)
    );
    assert_eq!(fs::read(root.0.join(C)).unwrap(), image(C, NEXT));
}
