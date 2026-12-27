use std::{fs, process::Command};

#[test]
fn cli_no_op_save_is_an_exclusive_verified_copy() {
    let root = std::env::temp_dir().join(format!("ck-cli-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("Test.esp");
    let mut bytes = b"TES4".to_vec();
    bytes.extend(18u32.to_le_bytes());
    bytes.extend([0u8; 16]);
    bytes.extend(b"HEDR");
    bytes.extend(12u16.to_le_bytes());
    bytes.extend(0.95f32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(0x800u32.to_le_bytes());
    fs::write(&input, &bytes).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .env("TMP", &root)
        .env("TEMP", &root)
        .env("TMPDIR", &root)
        .arg("--save-copy")
        .arg(&input)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let out_dir = root.join(format!("ck-cli-{}", child.id()));
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("phase=Save status=verified"));
    assert_eq!(fs::read(&input).unwrap(), bytes);
    let copy = out_dir.join("Test.esp");
    assert_eq!(fs::read(&copy).unwrap(), bytes);
    fs::remove_file(copy).unwrap();
    fs::remove_dir(out_dir).unwrap();
    fs::remove_file(input).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn missing_input_is_a_failure() {
    let out = Command::new(env!("CARGO_BIN_EXE_ck-cli")).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("phase=Arguments"));
}
