mod support;

use ck_fields::{build_single_glob_esp, GlobCandidateError, SingleGlobEspError};
use ck_save::{export_single_glob_esp as export, Error, SingleGlobExportError::*};
use ck_session::Session;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use support::*;

const BUDGET: u64 = 32 << 20;

fn entries(path: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(path)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn expected(edid: &str, value: f32) -> Vec<u8> {
    let header = sub(b"HEDR", b"\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0");
    let mut bytes = rec(b"TES4", 0, &header);
    let mut fields = sub(b"EDID", format!("{edid}\0").as_bytes());
    fields.extend(sub(b"FLTV", &value.to_le_bytes()));
    let child = rec(b"GLOB", 0x800, &fields);
    bytes.extend(b"GRUP");
    bytes.extend((24 + child.len() as u32).to_le_bytes());
    bytes.extend(b"GLOB");
    bytes.extend([0; 12]);
    bytes.extend(child);
    bytes
}

#[test]
fn exact_limits_publish_only_the_oracle_and_reopen_with_fresh_identity() {
    for (name, edid, value, size) in [
        ("Own.EsP", "A".to_owned(), -0.0, 108),
        ("Maximum.esp", "x_9".repeat(85), f32::MAX, 362),
    ] {
        let t = Temp::new();
        let oracle = build_single_glob_esp(name, &edid, value, size).unwrap();
        let report = export(&t.0, "new", name, &edid, value, size, BUDGET).unwrap();
        let dir = t.0.join("new");
        assert_eq!(entries(&t.0), ["new"]);
        assert_eq!(entries(&dir), [name]);
        assert_eq!(report.output, dir.canonicalize().unwrap().join(name));
        assert_eq!(
            (report.bytes, report.changed_globs, report.edit_sequence),
            (size, 0, 0)
        );
        let written = fs::read(&report.output).unwrap();
        assert_eq!(written, oracle.bytes);
        assert_eq!(written, expected(&edid, value));

        let source = src(written);
        let reopened = input(name.as_bytes(), &source, true);
        let view = Session::new(1, BUDGET).load(&[reopened.plugin()]).unwrap();
        let [plugin] = view.registry().plugins() else {
            panic!("expected one plugin")
        };
        assert!(plugin.role.is_active && !plugin.role.is_effective_master);
        assert_eq!(plugin.header_flags.raw, 0);
        assert_eq!(
            (plugin.hedr.num_records, plugin.hedr.next_form_id),
            (2, 0x801)
        );
        assert_eq!(plugin.root_groups.len(), 1);
        assert_eq!(view.forms().len(), 1);
        let handle = find(&view, 0x800);
        assert_eq!(view.registry().form(handle).unwrap().stable_key, oracle.key);
        let proof = ck_edit::prove_glob(&view, 0, handle, &source, reopened.revision).unwrap();
        assert_eq!(proof.original(), value.to_bits());
        assert_eq!(fs::read(report.output).unwrap(), oracle.bytes);
    }
}

#[test]
fn existing_output_and_foreign_stage_are_untouched() {
    let t = Temp::new();
    let path = export(&t.0, "out", "Own.esp", "A", 1.0, 108, BUDGET)
        .unwrap()
        .output;
    let dir = t.0.join("out");
    let marker = dir.join(".ck-save-part");
    fs::write(&marker, b"foreign").unwrap();
    assert!(matches!(
        export(&t.0, "out", "Own.esp", "B", 2.0, 108, BUDGET),
        Err(Save(Error::Io(e))) if e.kind() == ErrorKind::AlreadyExists
    ));
    assert_eq!(entries(&t.0), ["out"]);
    assert_eq!(entries(&dir), [".ck-save-part", "Own.esp"]);
    assert_eq!(fs::read(path).unwrap(), expected("A", 1.0));
    assert_eq!(fs::read(marker).unwrap(), b"foreign");
}

#[test]
fn non_directory_workspace_and_unsafe_leaves_refuse_without_writes() {
    let t = Temp::new();
    let file = t.0.join("prior");
    fs::write(&file, b"prior bytes").unwrap();
    let long = format!("{}.esp", "a".repeat(125));
    for (workspace, dir, name) in [
        (&file, "new", "Own.esp"),
        (&t.0, "../outside", "Own.esp"),
        (&t.0, "new", "NUL.esp"),
        (&t.0, "new", long.as_str()),
    ] {
        assert!(matches!(
            export(workspace, dir, name, "A", 1.0, 108, BUDGET),
            Err(Save(Error::Output))
        ));
        assert_eq!(entries(&t.0), ["prior"]);
        assert_eq!(fs::read(&file).unwrap(), b"prior bytes");
    }
}

#[test]
fn builder_and_load_refusals_leave_destination_available_for_retry() {
    let t = Temp::new();
    let attempt =
        |name, id, value, limit, budget| export(&t.0, "retry", name, id, value, limit, budget);
    assert!(matches!(
        attempt("Own.esm", "A", 1.0, 108, BUDGET),
        Err(Build(SingleGlobEspError::Header(_)))
    ));
    assert!(matches!(
        attempt("Own.esp", "", 1.0, 108, BUDGET),
        Err(Build(SingleGlobEspError::Group(
            GlobCandidateError::InvalidEdid
        )))
    ));
    assert!(matches!(
        attempt("Own.esp", "A", f32::NAN, 108, BUDGET),
        Err(Build(SingleGlobEspError::Group(
            GlobCandidateError::NonFiniteFltv
        )))
    ));
    assert!(matches!(
        attempt("Own.esp", "A", 1.0, 107, BUDGET),
        Err(Build(SingleGlobEspError::OutputLimit {
            required: 108,
            limit: 107
        }))
    ));
    assert!(matches!(attempt("Own.esp", "A", 1.0, 108, 1), Err(Load(_))));
    assert!(entries(&t.0).is_empty());
    let saved = attempt("Own.esp", "A", 1.0, 108, BUDGET).unwrap();
    assert_eq!(fs::read(saved.output).unwrap(), expected("A", 1.0));
    assert_eq!(entries(&t.0.join("retry")), ["Own.esp"]);
}

#[cfg(unix)]
#[test]
#[ignore = "requires an unprivileged account and a filesystem enforcing Unix mode bits"]
fn unwritable_workspace_preserves_prior_bytes_and_leaves_no_directory() {
    use std::os::unix::fs::PermissionsExt;

    let t = Temp::new();
    let marker = t.0.join("prior");
    fs::write(&marker, b"original").unwrap();
    let permissions = fs::metadata(&t.0).unwrap().permissions();
    fs::set_permissions(&t.0, fs::Permissions::from_mode(0o500)).unwrap();
    let result = export(&t.0, "new", "Own.esp", "A", 1.0, 108, BUDGET);
    fs::set_permissions(&t.0, permissions).unwrap();
    assert!(matches!(result, Err(Save(Error::Io(e))) if e.kind() == ErrorKind::PermissionDenied));
    assert_eq!(entries(&t.0), ["prior"]);
    assert_eq!(fs::read(marker).unwrap(), b"original");
}
