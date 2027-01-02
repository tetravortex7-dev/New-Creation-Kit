fn run_cli(dir: &Path, script: &str, code: i32) -> String {
    fs::write(dir.join("commands.txt"), script).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(dir)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(code), "{stdout}\n{stderr}");
    assert_eq!(
        stdout.contains("status=complete coverage=partial"),
        code == 0
    );
    assert_eq!(stderr.is_empty(), code == 0);
    format!("{stdout}{stderr}")
}

#[test]
fn cli_memory_regression_glob_preserved() {
    let root = Scratch::new("glob-reg");
    let out = run_cli(
        &root.0,
        "new-esp Probe.esp Old 80000000\n\
         set-edid 1:0 Probe.esp:800 Updated\n\
         undo 2:1\n\
         set-glob-edid 3:2 Probe.esp:800 Again\n\
         validate-glob 4:3 Probe.esp:800 Again 80000000",
        0,
    );
    assert!(out.contains("type=GLOB"), "{out}");
    assert!(out.contains("changed=true"), "{out}");
}

#[cfg(not(windows))]
#[test]
fn linux_strict_source_refusal() {
    let root = Scratch::new("linux");
    let path = root.0.join(FILE);
    fs::write(&path, NATIVE_ORIGINAL_ESP).unwrap();
    let out = run_cli(
        &root.0,
        "open active=NckC33Native.esp NckC33Native.esp\n\
         set-edid 1:0 NckC33Native.esp:800 NckC33RenamedLonger\n\
         save_as 2:1 . longer",
        1,
    );
    assert!(out.contains("line=1 error=SourceLoad") && out.contains("NonLocalOrUnknownStorage"));
    assert_eq!(fs::read(path).unwrap(), NATIVE_ORIGINAL_ESP.as_slice());
    assert!(!root.0.join("longer").exists());
}

fn file_workflow(root: &Path, source_bytes: &[u8]) {
    let src_path = root.join(FILE);
    fs::write(&src_path, source_bytes).unwrap();
    let out_longer = run_cli(
        root,
        "open active=NckC33Native.esp NckC33Native.esp\n\
         expect_err set-glob-edid 1:0 NckC33Native.esp:800 Wrong\n\
         expect_err set-edid 1:0 NckC33Native.esp:800 Bad-Name\n\
         expect_err set-edid 1:0 NckC33Native.esp:800 NckC33RenamedLonger cancel=Publish\n\
         set-edid 1:0 NckC33Native.esp:800 NckC33Original\n\
         set-edid 1:0 NckC33Native.esp:800 NckC33RenamedLonger\n\
         undo 2:1\n\
         redo 3:2\n\
         changes-all 4:3 scope=misc\n\
         save_as_reopen 4:3 . longer\n\
         inspect-typed NckC33Native.esp:800",
        0,
    );
    for token in [
        "type=MISC",
        "changed=false",
        "changed=true",
        "raw=00000800 published=00000800",
        "kind=MISC.EDID",
        "changed_miscs=1",
        "InvalidReplacement",
        "Cancelled phase=Publish",
        "NckC33RenamedLonger",
        "raw_hex=000000000000000000000000",
        "raw_hex=110000000000A03F",
    ] {
        assert!(out_longer.contains(token), "missing {token} in:\n{out_longer}");
    }
    assert_eq!(
        fs::read(root.join("longer").join(FILE)).unwrap(),
        NATIVE_LONGER_ESP.as_slice()
    );

    let fresh_longer = run_cli(
        root,
        "open active=NckC33Native.esp longer/NckC33Native.esp\n\
         inspect-typed NckC33Native.esp:800\n\
         status",
        0,
    );
    for token in [
        "NckC33RenamedLonger",
        "raw_hex=000000000000000000000000",
        "raw_hex=110000000000A03F",
        "dirty=false changes=0",
    ] {
        assert!(
            fresh_longer.contains(token),
            "missing {token} in:\n{fresh_longer}"
        );
    }

    let out_shorter = run_cli(
        root,
        "open active=NckC33Native.esp NckC33Native.esp\n\
         set-edid 1:0 NckC33Native.esp:800 NckC33Short\n\
         save_as 2:1 . shorter",
        0,
    );
    for token in ["type=MISC", "changed=true", "changed_miscs=1"] {
        assert!(
            out_shorter.contains(token),
            "missing {token} in:\n{out_shorter}"
        );
    }
    assert_eq!(
        fs::read(root.join("shorter").join(FILE)).unwrap(),
        NATIVE_SHORTER_ESP.as_slice()
    );

    let fresh_shorter = run_cli(
        root,
        "open active=NckC33Native.esp shorter/NckC33Native.esp\n\
         inspect-typed NckC33Native.esp:800\n\
         status",
        0,
    );
    for token in [
        "NckC33Short",
        "raw_hex=000000000000000000000000",
        "raw_hex=110000000000A03F",
        "dirty=false changes=0",
    ] {
        assert!(
            fresh_shorter.contains(token),
            "missing {token} in:\n{fresh_shorter}"
        );
    }

    assert_eq!(fs::read(&src_path).unwrap(), NATIVE_ORIGINAL_ESP.as_slice());
    fs::remove_file(root.join("commands.txt")).unwrap();
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows physical pin")]
fn windows_cli_fresh_process() {
    let root = Scratch::new("windows");
    file_workflow(&root.0, NATIVE_ORIGINAL_ESP);
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows physical pin")]
fn windows_pin_replacement_before_edit_or_save() {
    for staged in [false, true] {
        let root = Scratch::new(if staged { "pin-save" } else { "pin-edit" });
        let path = root.0.join(FILE);
        fs::write(&path, NATIVE_ORIGINAL_ESP).unwrap();
        let mut d = Document::new(Default::default());
        d.open(
            OpenRequest::new(vec![PluginInput::from_file(path.clone(), true).unwrap()]),
            CancelControl::none(),
        )
        .unwrap();
        let h = d.find_form(FILE, 0x800).unwrap();
        if staged {
            d.set_edid(&d.revision(), h, LONGER_EDID, CancelControl::none())
                .unwrap();
        }
        let prior = d.status();
        fs::write(&path, NATIVE_SHORTER_ESP).unwrap();
        let error = if staged {
            d.save_as(&d.revision(), &SaveAsRequest::new(root.0.clone(), "out"))
                .unwrap_err()
        } else {
            d.set_edid(&d.revision(), h, LONGER_EDID, CancelControl::none())
                .unwrap_err()
        };
        assert!(matches!(error, Error::Save(ck_save::Error::Binding)));
        assert_eq!(prior, d.status());
        assert!(!root.0.join("out").exists());
        assert_eq!(fs::read(path).unwrap(), NATIVE_SHORTER_ESP.as_slice());
    }
}

#[test]
#[ignore = "requires a new absolute Windows NCK_C33_NATIVE_DIR"]
fn prepare_stock_observation() {
    assert!(cfg!(windows));
    let dir = PathBuf::from(std::env::var_os("NCK_C33_NATIVE_DIR").unwrap());
    assert!(dir.is_absolute());
    fs::create_dir(&dir).unwrap();
    let source_path = std::env::var_os("NCK_C33_SOURCE_ESP").map(PathBuf::from);
    let source_bytes = match &source_path {
        Some(path) => {
            let raw = fs::read(path).unwrap();
            assert_eq!(raw.as_slice(), NATIVE_ORIGINAL_ESP.as_slice());
            raw
        }
        None => NATIVE_ORIGINAL_ESP.to_vec(),
    };
    file_workflow(&dir, &source_bytes);
    if let Some(path) = source_path {
        assert_eq!(
            fs::read(path).unwrap().as_slice(),
            NATIVE_ORIGINAL_ESP.as_slice()
        );
    }
}
