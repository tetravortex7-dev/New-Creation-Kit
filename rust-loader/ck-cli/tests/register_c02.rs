#[path = "support/c02.rs"]
mod c02;

use c02::{CORRUPTIONS, DETAILS, EXPECTED};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!("nck-c02-{label}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let fixture = Self(root);
        let report = ck_save::export_single_glob_esp(
            &fixture.0,
            "new",
            "Probe.esp",
            "C02_Probe",
            -13.25,
            116,
            32 << 20,
        )
        .unwrap();
        assert_eq!(fs::read(report.output).unwrap(), EXPECTED);
        fs::write(
            fixture.0.join("read.txt"),
            "open active=Probe.esp new/Probe.esp\ninspect-typed 1:0 Probe.esp:800\n",
        )
        .unwrap();
        fixture
    }

    fn run(&self, args: &[&str], code: i32) -> (String, String) {
        let original = self.0.join("new/Probe.esp");
        assert_eq!(fs::read(&original).unwrap(), EXPECTED);
        let out = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(fs::read(original).unwrap(), EXPECTED);
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SCRIPT: &[&str] = &["--document-script", "read.txt"];

#[test]
#[cfg_attr(not(windows), ignore = "requires proven local storage")]
fn generated_esp_framing_and_typed_readback() {
    let fixture = Fixture::new("valid");
    let (stdout, stderr) = fixture.run(&["new/Probe.esp"], 0);
    assert!(stderr.is_empty(), "{stderr}");
    let frames: Vec<_> = stdout
        .lines()
        .filter(|l| l.starts_with("phase=Framing "))
        .collect();
    assert_eq!(frames.len(), 1, "{stdout}");
    assert!(frames[0].ends_with(&format!(" input=1 file=\"Probe.esp\" flags=00000000 bytes=116 records=2 groups=1 compressed=0 decoded_bytes=44 depth=1 localized=false masters=[] {DETAILS}")), "{stdout}");
    assert!(
        stdout.contains("phase=Publish status=published "),
        "{stdout}"
    );
    assert!(
        stdout.contains("status=complete coverage=partial "),
        "{stdout}"
    );

    let (stdout, stderr) = fixture.run(SCRIPT, 0);
    assert!(stderr.is_empty(), "{stderr}");
    let lines: Vec<_> = stdout.lines().filter(|l| l.starts_with("line=")).collect();
    assert_eq!(lines.len(), 6, "{stdout}");
    assert!(lines[0].starts_with("line=1 cmd=open status=ok generation=1 edit_sequence=0 active=Some(\"Probe.esp\") plugins=[\"probe.esp\"] forms=1 partial_flst=0 native_only=1 inactive=0 blocked=0 diagnostics=0 retained_bytes="), "{stdout}");
    assert_eq!(&lines[1..], c02::TYPED.map(|line| format!("line=2 {line}")));
    assert!(
        stdout.contains("status=complete coverage=partial "),
        "{stdout}"
    );
}

fn assert_input_failure(stdout: &str, stderr: &str, reason: &str) {
    assert_eq!(stdout.lines().count(), 2, "{stdout}");
    assert!(stdout.starts_with("mode=standalone "), "{stdout}");
    assert!(
        stdout
            .lines()
            .nth(1)
            .unwrap()
            .starts_with("status=warning "),
        "{stdout}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(
        stderr.starts_with("status=error elapsed_ms=")
            && stderr.contains(" phase=Input ")
            && stderr.contains(reason),
        "{stderr}"
    );
}

#[test]
#[cfg_attr(not(windows), ignore = "requires proven local storage")]
fn corrupt_sizes_fail_before_framing_or_publication() {
    let fixture = Fixture::new("corrupt");
    let path = fixture.0.join("bad.esp");
    for (offset, size, reason) in CORRUPTIONS {
        let mut bytes = fs::read(fixture.0.join("new/Probe.esp")).unwrap();
        bytes[offset..offset + 4].copy_from_slice(&size.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        let (stdout, stderr) = fixture.run(&["bad.esp"], 1);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_input_failure(
            &stdout,
            &stderr,
            &format!("reason=format FormatError {{ category: Malformed, kind: {reason}"),
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn strict_locality_refuses_generated_input_before_readback() {
    let fixture = Fixture::new("refused");
    let refusal = "snapshot ImmutabilityUnproven { reason: NonLocalOrUnknownStorage { locality: Unknown }, generation: SourceGeneration(1) }";
    let (stdout, stderr) = fixture.run(&["new/Probe.esp"], 1);
    assert_input_failure(&stdout, &stderr, refusal);
    let (stdout, stderr) = fixture.run(SCRIPT, 1);
    assert!(
        stderr.contains(&format!(
            "phase=DocumentScript line=1 error=SourceLoad plugin=\"Probe.esp\" detail={refusal:?}"
        )),
        "{stderr}"
    );
    assert!(
        stdout.starts_with("cmd=config ") && stdout.lines().count() == 1,
        "{stdout}"
    );
}
