use std::env;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use ck_format::{HedrFields, Limits, FILE_FLAG_ESM, RECORD_HEADER_SIZE};
use ck_masters::{
    extract_plugin_metadata_from_bytes, resolve_standalone, validate_supplied_order_strs,
    CatalogCandidate, MasterPolicy, NamePolicyVersion, OrderProvenance, PluginCatalog,
    PluginMetadata, PluginSelection, SelectionEntry,
};

const ENV_TALKING10MM: &str = "CK_MASTERS_TEST_FIXTURE_TALKING10MM";
const ENV_FALLOUT4: &str = "CK_MASTERS_TEST_FIXTURE_FALLOUT4";
const ENV_FORMAT_TALKING10MM: &str = "CK_FORMAT_TEST_FIXTURE_TALKING10MM";
const ENV_FORMAT_FALLOUT4: &str = "CK_FORMAT_TEST_FIXTURE_FALLOUT4";
const RETIRED_TALKING10MM_PATH: &str = r"C:\Users\Almas\Documents\CKPE-Load-Review\usage-index-experiment-v4\retired-installation\CKBenchUsage.esp";

#[derive(Debug, PartialEq, Eq)]
enum FixtureResolution {
    Configured(PathBuf),
    DefaultAvailable(PathBuf),
    SkippedUnavailable,
}

fn resolve_fixture_path(
    primary_env: &str,
    primary_val: Option<OsString>,
    fallback_env: Option<(&str, Option<OsString>)>,
    default_path: Option<&str>,
) -> Result<FixtureResolution, String> {
    if let Some(raw) = primary_val {
        if raw.is_empty() {
            return Err(format!("{} is explicitly set but empty", primary_env));
        }
        let path = PathBuf::from(raw);
        if !path.is_file() {
            return Err(format!(
                "{} is explicitly set to {:?}, but no readable file exists there",
                primary_env, path
            ));
        }
        return Ok(FixtureResolution::Configured(path));
    }

    if let Some((fb_name, Some(raw))) = fallback_env {
        if raw.is_empty() {
            return Err(format!("{} is explicitly set but empty", fb_name));
        }
        let path = PathBuf::from(raw);
        if !path.is_file() {
            return Err(format!(
                "{} is explicitly set to {:?}, but no readable file exists there",
                fb_name, path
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

fn read_tes4_prefix(path: &Path) -> Vec<u8> {
    let mut file = File::open(path).expect("read-only fixture open failed");
    let mut hdr = [0u8; RECORD_HEADER_SIZE as usize];
    file.read_exact(&mut hdr)
        .expect("fixture TES4 header read failed");
    let payload_size = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
    let mut buf = vec![0u8; RECORD_HEADER_SIZE as usize + payload_size];
    buf[..RECORD_HEADER_SIZE as usize].copy_from_slice(&hdr);
    file.read_exact(&mut buf[RECORD_HEADER_SIZE as usize..])
        .expect("fixture TES4 payload read failed");
    buf
}

#[test]
fn real_fixture_talking10mm_masters_if_available() {
    let resolution = resolve_fixture_path(
        ENV_TALKING10MM,
        env::var_os(ENV_TALKING10MM),
        Some((ENV_FORMAT_TALKING10MM, env::var_os(ENV_FORMAT_TALKING10MM))),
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

    let prefix = read_tes4_prefix(&path);
    let talking_meta =
        extract_plugin_metadata_from_bytes(&prefix, Limits::load_lab_default()).unwrap();

    assert_eq!(talking_meta.masters.len(), 2);
    assert_eq!(
        talking_meta.masters[0].raw_name.raw_bytes(),
        b"Fallout4.esm\0"
    );
    assert_eq!(talking_meta.masters[1].raw_name.raw_bytes(), b"XDI.esm\0");

    let stub_hedr = HedrFields {
        version_bits: 1.0_f32.to_bits(),
        num_records: 0,
        next_form_id: 0x0800,
    };
    let catalog = PluginCatalog::build(
        vec![
            CatalogCandidate::new(
                b"Fallout4.esm",
                PluginMetadata::synthetic(FILE_FLAG_ESM, stub_hedr, &[]),
            ),
            CatalogCandidate::new(
                b"XDI.esm",
                PluginMetadata::synthetic(
                    FILE_FLAG_ESM,
                    stub_hedr,
                    &[(b"Fallout4.esm\0", Some(0))],
                ),
            ),
            CatalogCandidate::new(b"Talking10mm.esp", talking_meta),
        ],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();

    let sel = PluginSelection::new(vec![SelectionEntry::active("Talking10mm.esp")]);
    let policy = MasterPolicy::fallout4_default();
    let standalone = resolve_standalone(&catalog, &sel, &policy).unwrap();
    let names: Vec<&str> = standalone
        .ordered_plugins
        .iter()
        .map(|p| p.key.raw_name())
        .collect();
    assert_eq!(names, vec!["Fallout4.esm", "XDI.esm", "Talking10mm.esp"]);

    let validated = validate_supplied_order_strs(
        &catalog,
        &sel,
        &["Fallout4.esm", "XDI.esm", "Talking10mm.esp"],
        &policy,
    )
    .unwrap();
    assert_eq!(
        validated.provenance,
        OrderProvenance::ValidatedSuppliedCkOrder
    );
}

#[test]
fn real_fixture_fallout4_header_only_if_configured() {
    let resolution = resolve_fixture_path(
        ENV_FALLOUT4,
        env::var_os(ENV_FALLOUT4),
        Some((ENV_FORMAT_FALLOUT4, env::var_os(ENV_FORMAT_FALLOUT4))),
        None,
    )
    .unwrap_or_else(|msg| panic!("{}", msg));

    let path = match resolution {
        FixtureResolution::Configured(p) | FixtureResolution::DefaultAvailable(p) => p,
        FixtureResolution::SkippedUnavailable => {
            eprintln!("SKIPPED {}: env not set", ENV_FALLOUT4);
            return;
        }
    };

    let prefix = read_tes4_prefix(&path);
    let meta = extract_plugin_metadata_from_bytes(&prefix, Limits::load_lab_default()).unwrap();
    assert!(meta.flags.is_esm());
    assert!(meta.masters.is_empty());

    let catalog = PluginCatalog::build(
        vec![CatalogCandidate::new(b"Fallout4.esm", meta)],
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let plan = resolve_standalone(
        &catalog,
        &PluginSelection::from_names(["Fallout4.esm"]),
        &MasterPolicy::fallout4_default(),
    )
    .unwrap();
    assert_eq!(plan.len(), 1);
    assert!(plan.ordered_plugins[0].role.is_base_master);
}

#[test]
fn fixture_path_resolution_errors_and_skips_are_explicit() {
    let missing = PathBuf::from(r"C:\nonexistent_ck_masters_fixture_20261226.esm");
    let err =
        resolve_fixture_path(ENV_FALLOUT4, Some(missing.into_os_string()), None, None).unwrap_err();
    assert!(err.contains(ENV_FALLOUT4));

    let empty_err =
        resolve_fixture_path(ENV_TALKING10MM, Some(OsString::new()), None, None).unwrap_err();
    assert!(empty_err.contains(ENV_TALKING10MM));

    assert_eq!(
        resolve_fixture_path(
            ENV_TALKING10MM,
            None,
            None,
            Some(r"C:\nonexistent_default_talking10mm_20261226.esp")
        )
        .unwrap(),
        FixtureResolution::SkippedUnavailable
    );
}
