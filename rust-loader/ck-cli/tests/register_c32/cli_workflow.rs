fn run_cli(root: &Path, script: &str, code: i32) -> String {
    fs::write(root.join("commands.txt"), script).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(root)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap()
    );
    assert_eq!(output.status.code(), Some(code), "{text}");
    assert_eq!(text.contains("status=complete coverage=partial"), code == 0);
    text
}

#[test]
fn cli_memory_create_and_refusals() {
    let root = Scratch::new("cli-mem");
    let script = concat!(
        "new-esp Probe.esp Seed 3F800000\n",
        "expect_err create-flst 1:0\n",
        "expect_err create-flst 1:0 Probe.esp:800 Probe.esp:800\n",
        "expect_err create-flst 1:0 Probe.esp:800 cancel=Publish\n",
        "expect_err create-flst 1:0 Probe.esp:800 cancel=Validate\n",
        "expect_err create-flst 1:1 Probe.esp:800\n",
        "expect_err create-flst 1:0 Probe.esp:999\n",
        "expect_err insert-flst-slot 1:0 Probe.esp:800 0 Probe.esp:800\n",
        "create-flst 1:0 Probe.esp:800\n",
        "expect_err create-flst 2:1 Probe.esp:800\n",
        "validate 2:1 Probe.esp:801\n",
        "slots Probe.esp:801\n",
        "changes-all 2:1 scope=flst\n",
        "undo 2:1\n",
        "status\n",
        "redo 3:2\n",
        "validate 4:3 Probe.esp:801\n",
        "status"
    );
    let text = run_cli(&root.0, script, 0);
    for token in [
        "error=FlstEdit reason=EmptyList",
        "error=FlstEdit reason=DuplicateTarget",
        "error=Cancelled phase=Publish",
        "error=InvalidSelection",
        "error=StaleRevision",
        "error=FormNotFound",
        "error=FlstEdit reason=UnsupportedLayout",
        "cmd=create-flst status=ok generation=2 edit_sequence=1 form=probe.esp:000801 raw=00000801 published=00000801 slots=1 dirty=true changes=1",
        "error=FlstEdit reason=DraftNotClean",
        "current=checked_lnam slots=1",
        "cmd=slots form=Probe.esp:801 count=1 raw=[00000800]",
        "kind=FLST.CREATE source_row=",
        "dirty=false changes=0 undo_depth=0",
        "dirty=true changes=1 undo_depth=1",
    ] {
        assert!(text.contains(token), "missing {token} in:\n{text}");
    }
}

fn write_files(root: &Path, child: &[u8]) {
    for name in FIRST {
        let bytes = if name == C {
            child.to_vec()
        } else {
            master_glob(name)
        };
        fs::write(root.join(name), bytes).unwrap();
    }
}

fn check_originals(root: &Path, child: &[u8]) {
    for name in FIRST {
        let expected = if name == C {
            child.to_vec()
        } else {
            master_glob(name)
        };
        assert_eq!(fs::read(root.join(name)).unwrap(), expected);
    }
}

#[test]
#[cfg(not(windows))]
fn linux_strict_source_refusal() {
    let root = Scratch::new("linux-strict");
    let seed = child_image(&[], false, [0, 0]);
    write_files(&root.0, &seed);
    let text = run_cli(
        &root.0,
        &format!(
            "open active={C} {Z} {X} {A} {C}\ncreate-flst 1:0 {Z}:800 {A}:800\nsave_as 2:1 . out"
        ),
        1,
    );
    assert!(text.contains("line=1 error=SourceLoad") && text.contains("NonLocalOrUnknownStorage"));
    check_originals(&root.0, &seed);
    assert!(!root.0.join("out").exists());
}

fn file_workflow(root: &Path) {
    let seed = child_image(&[], false, [0x5a, 0xa5]);
    let after_create = child_image(&[(OWN_FLST, &[ZID, AID])], false, [0x5a, 0xa5]);
    let after_insert_end = child_image(&[(OWN_FLST, &[ZID, AID, OWN_GLOB])], false, [0x5a, 0xa5]);
    let after_insert_start = child_image(
        &[(OWN_FLST, &[OWN_KYWD, ZID, AID, OWN_GLOB])],
        false,
        [0x5a, 0xa5],
    );
    let after_remove_mid = child_image(
        &[(OWN_FLST, &[OWN_KYWD, AID, OWN_GLOB])],
        false,
        [0x5a, 0xa5],
    );
    let after_set = child_image(&[(OWN_FLST, &[ZID, AID, OWN_GLOB])], false, [0x5a, 0xa5]);

    write_files(root, &seed);

    let s1 = format!(
        "open active={C} {Z} {X} {A} {C}\n\
expect_err create-flst 1:0 {Z}:800 {X}:800\n\
create-flst 1:0 {Z}:800 {A}:800\n\
validate 2:1 {C}:802\n\
undo 2:1\n\
redo 3:2\n\
changes-all 4:3 scope=flst\n\
save_as 4:3 . step1"
    );
    let out1 = run_cli(root, &s1, 0);
    assert!(out1.contains("kind=FLST.CREATE"));
    assert!(out1.contains("changed_slots=1"));
    assert_eq!(fs::read(root.join("step1").join(C)).unwrap(), after_create);

    let s2 = format!(
        "open active={C} {X} {Z} {A} step1/{C}\n\
insert-flst-slot 1:0 {C}:802 2 {C}:800\n\
validate 2:1 {C}:802\n\
save_as 2:1 . step2"
    );
    run_cli(root, &s2, 0);
    assert_eq!(
        fs::read(root.join("step2").join(C)).unwrap(),
        after_insert_end
    );

    let s3 = format!(
        "open active={C} {Z} {X} {A} step2/{C}\n\
insert-flst-slot 1:0 {C}:802 0 {C}:801\n\
save_as_reopen 2:1 . step3\n\
slots {C}:802\n\
remove-flst-slot 3:0 {C}:802 1\n\
save_as 4:1 . step4"
    );
    let out3 = run_cli(root, &s3, 0);
    assert!(out3.contains("raw=[02000801,00000800,01000800,02000800]"));
    assert_eq!(
        fs::read(root.join("step3").join(C)).unwrap(),
        after_insert_start
    );
    assert_eq!(
        fs::read(root.join("step4").join(C)).unwrap(),
        after_remove_mid
    );

    let s4 = format!(
        "open active={C} {X} {Z} {A} step4/{C}\n\
set-flst-slot 1:0 {C}:802 0 {C}:801\n\
set-flst-slot 1:0 {C}:802 0 {Z}:800\n\
validate 2:1 {C}:802\n\
save_as 2:1 . final"
    );
    let out4 = run_cli(root, &s4, 0);
    assert!(out4.contains("changed=false"));
    assert!(out4.contains("changed=true"));
    assert_eq!(fs::read(root.join("final").join(C)).unwrap(), after_set);

    let verify = run_cli(
        root,
        &format!(
            "open active={C} {Z} {X} {A} final/{C}\n\
validate 1:0 {C}:802\n\
slots {C}:802\n\
outgoing {C}:802\n\
incoming {C}:800"
        ),
        0,
    );
    for token in [
        "current=checked_lnam slots=3",
        "raw=[00000800,01000800,02000800]",
        "target=z32.esm:000800",
        "target=a32.esm:000800",
        "target=nckc32.esp:000800",
    ] {
        assert!(verify.contains(token), "{verify}");
    }
    check_originals(root, &seed);
    fs::remove_file(root.join("commands.txt")).unwrap();
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows CLI")]
fn windows_fresh_process_save_and_reopen() {
    file_workflow(&Scratch::new("win-e2e").0);
}

#[test]
#[ignore = "new absolute Windows NCK_C32_NATIVE_DIR"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let path = PathBuf::from(std::env::var_os("NCK_C32_NATIVE_DIR").unwrap());
    assert!(path.is_absolute());
    fs::create_dir(&path).unwrap();
    file_workflow(&path);
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows identity")]
fn same_bytes_replaced_source() {
    let seed = child_image(&[(OWN_FLST, &[ZID, AID])], false, [0, 0]);
    for name in [A, C] {
        let root = Scratch::new("identity");
        write_files(&root.0, &seed);
        let mut d = open(
            FIRST
                .map(|n| PluginInput::from_file(root.0.join(n), n == C).unwrap())
                .into(),
        );
        let flst = handle(&d, C, 0x802);
        let own = handle(&d, C, 0x800);
        let before = d.status();
        let path = root.0.join(name);
        let stamp = fs::metadata(&path).unwrap().modified().unwrap();
        fs::rename(&path, root.0.join("prior")).unwrap();
        let bytes = if name == C {
            seed.clone()
        } else {
            master_glob(name)
        };
        fs::write(&path, &bytes).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(stamp)
            .unwrap();
        assert!(matches!(
            d.insert_flst_slot(&d.revision(), flst, 0, own, CancelControl::none()),
            Err(Error::Save(ck_save::Error::Binding))
        ));
        assert!(matches!(
            d.create_flst(&d.revision(), &[own], CancelControl::none()),
            Err(Error::Save(ck_save::Error::Binding))
        ));
        assert_eq!(d.status(), before);
        check_originals(&root.0, &seed);
    }
}

#[test]
fn save_as_preserves_bytes_and_reopen_in_memory_workflow() {
    let root = Scratch::new("save-mem");
    let seed = child_image(&[], false, [0x5a, 0xa5]);
    let expected = child_image(&[(OWN_FLST, &[ZID, AID, OWN_GLOB])], false, [0x5a, 0xa5]);
    let mut d = open(inputs(FIRST, seed));
    let r = d.revision();
    d.create_flst(
        &r,
        &[
            handle(&d, Z, 0x800),
            handle(&d, A, 0x800),
            handle(&d, C, 0x800),
        ],
        CancelControl::none(),
    )
    .unwrap();
    let report = d
        .save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "out"))
        .unwrap();
    assert_eq!((report.changed_slots, report.changed_globs), (1, 0));
    assert_eq!(fs::read(report.output).unwrap(), expected);
}
