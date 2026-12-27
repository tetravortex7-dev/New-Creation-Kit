use std::path::PathBuf;
use std::process::Command;

#[test]
#[ignore = "requires the documented local plugin versions and hash-checked SimSettlements copy"]
fn full_selection_reports_both_blocked_lists_without_publication() {
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").unwrap());
    let copy = PathBuf::from(std::env::var_os("CK_CLI_SIM_COPY").unwrap());
    let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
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
