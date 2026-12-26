use std::env;
use std::fs;
use std::path::PathBuf;

use ck_format::{verify_roundtrip, Limits, SubrecordPolicy};

const RETIRED_TALKING10MM_PATH: &str = r"C:\Users\Almas\Documents\CKPE-Load-Review\usage-index-experiment-v4\retired-installation\CKBenchUsage.esp";

#[test]
fn real_fixture_talking10mm_readonly_copy_if_available() {
    let path = env::var_os("CK_FORMAT_TEST_FIXTURE_TALKING10MM")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(RETIRED_TALKING10MM_PATH));

    if !path.is_file() {
        return;
    }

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
    let Some(path) = env::var_os("CK_FORMAT_TEST_FIXTURE_FALLOUT4").map(PathBuf::from) else {
        return;
    };

    if !path.is_file() {
        return;
    }

    let bytes = fs::read(&path).expect("read-only Fallout4.esm open failed");
    let report = verify_roundtrip(&bytes, Limits::load_lab_default(), SubrecordPolicy::Strict)
        .expect("real Fallout4.esm fixture must parse and roundtrip byte-exact");

    assert_eq!(report.summary.input_bytes, 330_776_576);
    assert_eq!(report.summary.record_count, 1_549_277);
    assert_eq!(report.summary.group_count, 112_381);
    assert_eq!(report.summary.compressed_record_count, 56_399);
}
