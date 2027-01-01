#[path = "support/c28.rs"]
mod c28;
use std::{fs, process::Command};

fn run(label: &str, script: &str, plugin: Option<&[u8]>, code: i32) -> String {
    let dir = std::env::temp_dir().join(format!("nck-c28-{}-{label}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    if let Some(bytes) = plugin {
        fs::write(dir.join("Probe.esp"), bytes).unwrap()
    }
    fs::write(dir.join("commands.txt"), script).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
        .current_dir(&dir)
        .args(["--document-script", "commands.txt"])
        .output()
        .unwrap();
    if let Some(bytes) = plugin {
        assert_eq!(fs::read(dir.join("Probe.esp")).unwrap(), bytes)
    }
    fs::remove_dir_all(dir).unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap()
    );
    println!("{text}");
    assert_eq!(out.status.code(), Some(code), "{text}");
    assert!(!text.contains("current=checked_lnam") || code == 0);
    text
}

#[test]
fn explicit_native_refusal() {
    let seed = "new-esp Probe.esp Test 3F800000\ndiagnose 1:0 Probe.esp:800";
    let script=format!("{seed}\nexpect_err validate 1:0 Probe.esp:800\nexpect_err diagnose 1:1 Probe.esp:800\nexpect_err validate 1:0 Probe.esp:801\nexpect_err diagnose 1:0 800\nstatus");
    let text = run("native", &script, None, 0);
    fn stable_output(s: &str) -> &str {
        let (body, elapsed) = s.trim_end().rsplit_once(" elapsed_ms=").unwrap();
        elapsed.parse::<u64>().unwrap();
        assert!(body.ends_with("status=complete coverage=partial"));
        body
    }
    assert_eq!(
        stable_output(&text),
        stable_output(&run("repeat", &script, None, 0))
    );
    for token in [
        "current=unsupported_native_only",
        "error=InvalidQuery",
        "error=StaleRevision",
        "error=FormNotFound",
        "error=InvalidSelection",
        "dirty=false changes=0 undo_depth=0",
    ] {
        assert!(text.contains(token), "{text}")
    }
    assert!(!text.contains("current=checked_lnam"));
    let text = run(
        "fail",
        &format!("{seed}\nvalidate 1:0 Probe.esp:800"),
        None,
        1,
    );
    assert!(text.contains("line=3 error=InvalidQuery") && text.contains("unsupported_native_only"));
}

#[test]
fn file_projection() {
    let bytes = c28::IMAGE;
    let text=run("file","open active=Probe.esp Probe.esp\ndiagnose 1:0 Probe.esp:800\nvalidate 1:0 Probe.esp:800\nstatus",Some(bytes),if cfg!(windows){0}else{1});
    if cfg!(windows) {
        assert_eq!(text.matches("current=checked_lnam slots=1").count(), 2);
        assert_eq!(
            text.matches("loaded=\"probe.esp\":000800 raw=00000800")
                .count(),
            2
        );
        assert_eq!(
            text.matches("current=\"probe.esp\":000800 raw=00000800")
                .count(),
            2
        );
        assert!(text.contains("dirty=false changes=0 undo_depth=0"));
    } else {
        assert!(
            text.contains("line=1 error=SourceLoad") && text.contains("NonLocalOrUnknownStorage")
        );
    }
}
