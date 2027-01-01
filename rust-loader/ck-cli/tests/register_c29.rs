#[path = "c29/fixture.rs"]
mod fixture;

use std::{fs, path::PathBuf, process::Command};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn run(label: &str, script: &str, installed: bool) -> (bool, String, String) {
    let dir = std::env::temp_dir().join(format!("nck-c29-{label}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let root = Scratch(dir);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ck-cli"));
    if installed {
        cmd.args(["--profile", "full-ck-1.11.246"]);
    } else {
        for (name, data) in fixture::files() {
            fs::write(root.0.join(name), data).unwrap();
        }
    }
    fs::write(root.0.join("script.txt"), script).unwrap();
    let out = cmd
        .current_dir(&root.0)
        .args(["--document-script", "script.txt"])
        .output()
        .unwrap();
    if !installed {
        for (name, data) in fixture::files() {
            assert_eq!(fs::read(root.0.join(name)).unwrap(), data);
        }
    }
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    println!("{stdout}{stderr}");
    (out.status.success(), stdout, stderr)
}

#[test]
fn standalone_catalog_two_masters() {
    let script = format!(
        "open active=M29.esp Z29.esm A29.esm M29.esp\n{}",
        fixture::SCRIPT
    );
    let (ok, out, err) = run("masters", &script, false);
    if cfg!(target_os = "linux") {
        assert!(
            !ok && err.contains("line=1 error=SourceLoad")
                && err.contains("NonLocalOrUnknownStorage")
        );
        assert!(!out.contains("cmd=catalog"));
        return;
    }
    assert!(ok && err.is_empty());
    assert_eq!(out.matches("error=CursorFilterMismatch").count(), 2);
    assert_eq!(out.matches("error=InvalidQuery").count(), 2);
    let lines = out
        .lines()
        .filter(|l| l.contains(" cmd=") && !l.contains("cmd=open "))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    fixture::verify(&lines);
}

#[test]
#[ignore = "requires installed Fallout4.esm via CK_CLI_DATA"]
fn installed_c29_catalog_read_only() {
    let path = std::env::current_dir()
        .unwrap()
        .join(std::env::var_os("CK_CLI_DATA").unwrap())
        .join("Fallout4.esm");
    let filter = "ns=Fallout4.esm winner=Fallout4.esm local=876 type=FLST scope=partial_flst";
    let script = format!(
        "open \"{}\"\ncatalog {filter}\ncatalog {filter} mode=exact edid=HC_Rules\nstatus",
        path.display()
    );
    let (ok, out, err) = run("base", &script, true);
    assert!(ok && err.is_empty());
    assert!(out.contains("form=fallout4.esm:000876") && out.contains("winner_plugin=fallout4.esm"));
    assert!(out.contains("scanned=1 returned=0 cumulative=0 has_more=false edid_availability=unavailable_no_proven_edids edid_unavailable_skipped=1"));
    assert!(out.contains("dirty=false changes=0"));
}
