use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use ck_format::{verify_roundtrip, Limits, SubrecordPolicy};

const ENV_TALKING10MM: &str = "CK_FORMAT_TEST_FIXTURE_TALKING10MM";
const ENV_FALLOUT4: &str = "CK_FORMAT_TEST_FIXTURE_FALLOUT4";
const RETIRED_TALKING10MM_PATH: &str = r"C:\Users\Almas\Documents\CKPE-Load-Review\usage-index-experiment-v4\retired-installation\CKBenchUsage.esp";

#[derive(Debug, PartialEq, Eq)]
enum FixtureResolution {
    Configured(PathBuf),
    DefaultAvailable(PathBuf),
    SkippedUnavailable,
}

fn resolve_fixture_path(
    env_name: &str,
    env_value: Option<OsString>,
    default_path: Option<&str>,
) -> Result<FixtureResolution, String> {
    if let Some(raw) = env_value {
        if raw.is_empty() {
            return Err(format!("{} is explicitly set but empty", env_name));
        }
        let path = PathBuf::from(raw);
        if !path.is_file() {
            return Err(format!(
                "{} is explicitly set to {:?}, but no readable file exists there",
                env_name, path
            ));
        }
        return Ok(FixtureResolution::Configured(path));
    }

    if let Some(default_str) = default_path {
        let path = Path::new(default_str);
        if path.is_file() {
            return Ok(FixtureResolution::DefaultAvailable(path.to_path_buf()));
        }
    }

    Ok(FixtureResolution::SkippedUnavailable)
}

#[test]
fn real_fixture_talking10mm_readonly_copy_if_available() {
    let resolution = resolve_fixture_path(
        ENV_TALKING10MM,
        env::var_os(ENV_TALKING10MM),
        Some(RETIRED_TALKING10MM_PATH),
    )
    .unwrap_or_else(|msg| panic!("{}", msg));

    let path = match resolution {
        FixtureResolution::Configured(p) | FixtureResolution::DefaultAvailable(p) => p,
        FixtureResolution::SkippedUnavailable => {
            eprintln!(
                "SKIPPED {}: default copy unavailable and env not set",
                ENV_TALKING10MM
            );
            return;
        }
    };

    let bytes = fs::read(&path).expect("read-only fixture open failed");
    let report = verify_roundtrip(&bytes, Limits::load_lab_default(), SubrecordPolicy::Strict)
        .expect("real Talking10mm.esp fixture must parse and roundtrip byte-exact");

    assert_eq!(report.summary.input_bytes, 63_471);
    assert_eq!(report.summary.record_count, 264);
    assert_eq!(report.summary.group_count, 117);
    assert_eq!(report.summary.compressed_record_count, 3);
    assert_eq!(report.summary.opaque_record_count, 0);
    assert_eq!(report.summary.unknown_group_type_count, 0);
    assert_eq!(report.summary.tes4.masters.len(), 2);
    assert_eq!(
        report.summary.tes4.masters[0]
            .data_span
            .slice(0, &bytes)
            .unwrap(),
        b"Fallout4.esm\0"
    );
    assert_eq!(
        report.summary.tes4.masters[1]
            .data_span
            .slice(0, &bytes)
            .unwrap(),
        b"XDI.esm\0"
    );
}

#[test]
fn real_fixture_fallout4_readonly_copy_if_configured() {
    let resolution = resolve_fixture_path(ENV_FALLOUT4, env::var_os(ENV_FALLOUT4), None)
        .unwrap_or_else(|msg| panic!("{}", msg));

    let path = match resolution {
        FixtureResolution::Configured(p) | FixtureResolution::DefaultAvailable(p) => p,
        FixtureResolution::SkippedUnavailable => {
            eprintln!("SKIPPED {}: env not set", ENV_FALLOUT4);
            return;
        }
    };

    let bytes = fs::read(&path).expect("read-only Fallout4.esm open failed");
    let report = verify_roundtrip(&bytes, Limits::load_lab_default(), SubrecordPolicy::Strict)
        .expect("real Fallout4.esm fixture must parse and roundtrip byte-exact");

    assert_eq!(report.summary.input_bytes, 330_776_576);
    assert_eq!(report.summary.record_count, 1_549_277);
    assert_eq!(report.summary.group_count, 112_381);
    assert_eq!(report.summary.compressed_record_count, 56_399);
}

#[test]
fn explicit_env_missing_or_invalid_path_fails_clearly() {
    let missing = PathBuf::from(r"C:\nonexistent_ck_format_fixture_20261226.esm");
    let err_missing =
        resolve_fixture_path(ENV_FALLOUT4, Some(missing.into_os_string()), None).unwrap_err();
    assert!(err_missing.contains(ENV_FALLOUT4));

    let err_empty = resolve_fixture_path(ENV_TALKING10MM, Some(OsString::new()), None).unwrap_err();
    assert!(err_empty.contains(ENV_TALKING10MM));

    let dir_path = env::current_dir().unwrap();
    let err_dir =
        resolve_fixture_path(ENV_FALLOUT4, Some(dir_path.into_os_string()), None).unwrap_err();
    assert!(err_dir.contains(ENV_FALLOUT4));
}

#[test]
fn unconfigured_fixture_is_explicitly_skipped_unavailable() {
    assert_eq!(
        resolve_fixture_path(ENV_FALLOUT4, None, None).unwrap(),
        FixtureResolution::SkippedUnavailable
    );
    assert_eq!(
        resolve_fixture_path(
            ENV_TALKING10MM,
            None,
            Some(r"C:\nonexistent_default_talking10mm_20261226.esp")
        )
        .unwrap(),
        FixtureResolution::SkippedUnavailable
    );
}
