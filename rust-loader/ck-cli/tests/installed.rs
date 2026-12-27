use std::path::PathBuf;
use std::process::Command;

fn command() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_ck-cli"));
    if let Some(b) = std::env::var_os("CK_CLI_BATCH") {
        c.arg("--batch").arg(b);
    }
    if let Some(w) = std::env::var_os("CK_CLI_WORKERS") {
        c.arg("--workers").arg(w);
    }
    c
}

#[test]
#[ignore = "requires the documented local plugin versions and hash-checked SimSettlements copy"]
fn full_selection_reports_both_blocked_lists_without_publication() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let copy = PathBuf::from(std::env::var_os("CK_CLI_SIM_COPY").unwrap());
    let output = command()
        .args(["--full", "--english-tables"])
        .arg(&data)
        .arg(data.join("Fallout4.esm"))
        .arg(data.join("DLCCoast.esm"))
        .arg(data.join("DLCNukaWorld.esm"))
        .arg(copy)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    println!("{stdout}{stderr}");
    assert_eq!(output.status.code(), Some(1));
    for marker in [
        "forms=2169344 versions=2171199",
        "raw=0100080D UnresolvedId reason=MasterIndexOutOfRange { raw_index: 1, master_count: 0 }",
        "raw=00000310 AbsentFromRegistry namespace=fallout4.esm local=000310",
        "tables: 9, entries: 156658",
        "file=fallout4.esm record=1514811 offset=324660886 kind=FLST id=00000876 diagnostics=9",
        "file=simsettlements.esm record=40767 offset=24755663 kind=FLST id=01006349 diagnostics=164",
        "partial_flst=929 native_only=2167900 inactive=513 blocked=2 diagnostics=173",
    ]{assert!(stdout.contains(marker),"{marker}");}
    assert!(stderr.contains("phase=Validate"));
    assert!(!stdout.contains("phase=Publish"));
    assert!(!stdout.contains("status=published"));
}

#[test]
#[ignore = "requires documented physical files"]
fn compatible_profile_matches_all_native_slots_base_then_four() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let copy = PathBuf::from(std::env::var_os("CK_CLI_SIM_COPY").unwrap());
    for four in [false, true] {
        let mut cmd = command();
        cmd.args(["--full", "--english-tables"])
            .arg(&data)
            .args(["--ck-1.11.246", "--list-bindings"])
            .arg(data.join("Fallout4.esm"));
        if four {
            cmd.arg(data.join("DLCCoast.esm"))
                .arg(data.join("DLCNukaWorld.esm"))
                .arg(&copy);
        }
        let output = cmd.output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        println!(
            "four={four} {}",
            text.lines()
                .filter(|l| l.contains("phase=Validate elapsed_ms=")
                    || l.starts_with("phase=Publish status=")
                    || l.starts_with("status=complete"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert!(
            output.status.success(),
            "{} {}",
            text.lines().rev().take(4).collect::<Vec<_>>().join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(text.contains("blocked=0 diagnostics=0") && text.contains("status=published"));
        let mut counts = (0, 0, 0);
        for owner in ["HC_Rules", "kgSIM_AVTester"] {
            if !four && owner != "HC_Rules" {
                continue;
            }
            let hc = owner == "HC_Rules";
            let prefix = if hc {
                "binding fallout4.esm:000876 "
            } else {
                "binding simsettlements.esm:006349 "
            };
            let actual = text.lines().filter_map(|l| l.strip_prefix(prefix));
            let obs = include_str!("ck-1.11.246.tsv")
                .lines()
                .skip(1)
                .map(|l| l.split_ascii_whitespace().collect::<Vec<_>>())
                .filter(|x| x[0] == owner)
                .collect::<Vec<_>>();
            let actual = actual.collect::<Vec<_>>();
            assert_eq!(actual.len(), obs.len());
            for (line, row) in actual.iter().zip(obs) {
                let id = u32::from_str_radix(row[3], 16).unwrap();
                let raw = if hc { 0x01000000 | id } else { id };
                let (value, kind) = line.rsplit_once(' ').unwrap();
                assert_eq!(
                    value,
                    format!("{} {raw:08X} fallout4.esm:{id:06X} {}", row[1], row[2])
                );
                if kind == "builtin" {
                    assert!(!hc && row[5] != "-");
                    counts.0 += 1;
                } else {
                    assert_eq!(kind, "physical");
                    if !hc && row[5] != "-" {
                        counts.1 += 1;
                    }
                }
                counts.2 += 1;
            }
        }
        assert_eq!(counts, if four { (164, 40, 532) } else { (0, 0, 9) });
    }
}

fn fixture(id: u32) -> Vec<u8> {
    fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
    }
    fn record(tag: &[u8; 4], id: u32, body: &[u8]) -> Vec<u8> {
        [
            tag.as_slice(),
            &(body.len() as u32).to_le_bytes(),
            &[0; 4],
            &id.to_le_bytes(),
            &[0; 4],
            &131u16.to_le_bytes(),
            &[0; 2],
            body,
        ]
        .concat()
    }
    let hedr = [
        0.95f32.to_le_bytes(),
        2u32.to_le_bytes(),
        0x802u32.to_le_bytes(),
    ]
    .concat();
    let header = record(
        b"TES4",
        0,
        &[
            sub(b"HEDR", &hedr),
            sub(b"MAST", b"Fallout4.esm\0"),
            sub(b"DATA", &[0; 8]),
        ]
        .concat(),
    );
    let list = record(
        b"FLST",
        0x01000801,
        &[
            sub(b"LNAM", &id.to_le_bytes()),
            sub(b"LNAM", &0x2d5u32.to_le_bytes()),
        ]
        .concat(),
    );
    [
        header.as_slice(),
        b"GRUP",
        &((24 + list.len()) as u32).to_le_bytes(),
        b"FLST",
        &[0; 12],
        list.as_slice(),
    ]
    .concat()
}

#[test]
#[ignore = "requires the documented base file"]
fn builtin_slots_save_byte_identically_and_unknown_id_writes_nothing() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let samples = PathBuf::from(std::env::var_os("CK_CLI_SIM_COPY").unwrap());
    let sandbox = samples
        .parent()
        .unwrap()
        .join(format!("native-save-{}", std::process::id()));
    std::fs::create_dir(&sandbox).unwrap();
    let original = sandbox.join("Review.esp");
    let mut freed = 0;
    for valid in [false, true] {
        let bytes = fixture(if valid { 0x310 } else { 0xfffeef });
        std::fs::write(&original, &bytes).unwrap();
        let child = command()
            .args(["--full", "--ck-1.11.246", "--save-copy"])
            .env("TMP", &sandbox)
            .env("TEMP", &sandbox)
            .env("TMPDIR", &sandbox)
            .arg(data.join("Fallout4.esm"))
            .arg(&original)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let dir = sandbox.join(format!("ck-cli-{}", child.id()));
        let out = child.wait_with_output().unwrap();
        let result = String::from_utf8(out.stdout).unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        let copy = dir.join("Review.esp");
        let had_output = dir.exists();
        let mut exact = false;
        if copy.exists() {
            let written = std::fs::read(&copy).unwrap();
            exact = written == bytes;
            freed += written.len();
            std::fs::remove_file(copy).unwrap();
        }
        if had_output {
            std::fs::remove_dir(dir).unwrap();
        }
        assert_eq!(std::fs::read(&original).unwrap(), bytes);
        std::fs::remove_file(&original).unwrap();
        freed += bytes.len();
        if valid {
            assert!(
                out.status.success()
                    && result.contains("phase=Save status=verified")
                    && result.contains("changed_slots=0")
                    && exact,
                "{} {err}",
                result.lines().rev().take(3).collect::<Vec<_>>().join(" ")
            );
        } else {
            assert!(
                !out.status.success()
                    && !had_output
                    && !result.contains("status=published")
                    && err.contains("AbsentFromRegistry"),
                "{err}"
            );
        }
    }
    std::fs::remove_dir(sandbox).unwrap();
    println!("isolated_save exact=true unknown_refused=true cleaned_bytes={freed}");
}

#[test]
#[ignore = "requires the documented base file"]
fn native_save_only_accepts_localized_effective_masters_and_active_esp() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let samples = PathBuf::from(std::env::var_os("CK_CLI_SIM_COPY").unwrap());
    let root = samples
        .parent()
        .unwrap()
        .join(format!("native-role-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let original = fixture(0x310);
    let active = root.join("Review.esp");
    let unknown = root.join("Review.bin");
    let dependency = root.join("Localized.esp");
    std::fs::write(&active, &original).unwrap();
    std::fs::write(&unknown, &original).unwrap();
    let body = [
        b"HEDR".as_slice(),
        &12u16.to_le_bytes(),
        &0.95f32.to_le_bytes(),
        &0u32.to_le_bytes(),
        &0x800u32.to_le_bytes(),
    ]
    .concat();
    let mut bytes = [
        b"TES4".as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &0x80u32.to_le_bytes(),
        &[0; 12],
        body.as_slice(),
    ]
    .concat();
    let mut freed = 0;
    for (master, invalid_active, success) in [
        (false, false, false),
        (true, false, true),
        (true, true, false),
    ] {
        bytes[8] = if master { 0x81 } else { 0x80 };
        std::fs::write(&dependency, &bytes).unwrap();
        let file = if invalid_active { &unknown } else { &active };
        let child = command()
            .args(["--full", "--ck-1.11.246", "--save-copy"])
            .env("TMP", &root)
            .env("TEMP", &root)
            .env("TMPDIR", &root)
            .arg(data.join("Fallout4.esm"))
            .arg(&dependency)
            .arg(file)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let dir = root.join(format!("ck-cli-{}", child.id()));
        let out = child.wait_with_output().unwrap();
        let had_output = dir.exists();
        let copy = dir.join(file.file_name().unwrap());
        let exact = if copy.exists() {
            let output = std::fs::read(&copy).unwrap();
            freed += output.len();
            std::fs::remove_file(copy).unwrap();
            output == original
        } else {
            false
        };
        if had_output {
            std::fs::remove_dir(dir).unwrap();
        }
        println!(
            "localized master={master} unknown active={invalid_active} status={} exact={exact}",
            out.status
        );
        if success {
            assert!(
                out.status.success() && exact,
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        } else {
            assert!(
                !out.status.success() && !had_output,
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(String::from_utf8_lossy(&out.stderr).contains("phase=Save"));
        }
        std::fs::remove_file(&dependency).unwrap();
        freed += bytes.len();
    }
    for f in [&active, &unknown] {
        assert_eq!(std::fs::read(f).unwrap(), original);
        freed += original.len();
        std::fs::remove_file(f).unwrap();
    }
    std::fs::remove_dir(root).unwrap();
    println!("localized role save cases cleaned_bytes={freed}");
}
