use ck_document::{
    AllPendingChangesQuery, CancelControl, Document, DocumentConfig, Error, GmstNumericKind,
    KywdField, OpenRequest, PendingChange, PluginInput, SaveAsRequest, ScalarValue,
    TypedScalarField,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "gmst_cli/scratch.rs"]
mod scratch;
use scratch::{line, run, ScratchDir};

const FILE: &str = "C31.esp";
const INITIAL: [u32; 6] = [0, 0x3f800000, 0xffffffff, 0, 0xa5112233, 1];
const FINAL: [u32; 6] = [
    0x80000000, 0x3dcccccd, 0x80000000, 0xffffffff, 0xa5ff8000, 0xffffffff,
];

fn record(tag: &[u8; 4], id: u32, name: &[u8], fields: &[(&[u8; 4], u32)]) -> Vec<u8> {
    let mut bytes = tag.to_vec();
    bytes.extend(((7 + name.len() + 10 * fields.len()) as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(id.to_le_bytes());
    bytes.extend([0, 0, 0, 0, 131, 0, 0, 0]);
    bytes.extend(b"EDID");
    bytes.extend((name.len() as u16 + 1).to_le_bytes());
    bytes.extend(name);
    bytes.push(0);
    for &(field, bits) in fields {
        bytes.extend(field);
        bytes.extend([4, 0]);
        bytes.extend(bits.to_le_bytes());
    }
    bytes
}

fn image([g, f, i, u, c, t]: [u32; 6]) -> Vec<u8> {
    let mut esp = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0HEDR\x0c\0\0\0\x80\x3f\x0b\0\0\0\x08\x08\0\0".to_vec();
    for (tag, body) in [
        (
            b"GMST",
            [
                record(b"GMST", 0x801, b"fTest", &[(b"DATA", f)]),
                record(b"GMST", 0x802, b"iTest", &[(b"DATA", i)]),
                record(b"GMST", 0x803, b"uTest", &[(b"DATA", u)]),
                record(b"GMST", 0x805, b"sText", &[(b"DATA", 0x410000)]),
                record(b"GMST", 0x806, b"iBad\xff", &[(b"DATA", 12)]),
            ]
            .concat(),
        ),
        (
            b"KYWD",
            [
                record(b"KYWD", 0x804, b"Color", &[(b"CNAM", c), (b"TNAM", t)]),
                record(b"KYWD", 0x807, b"OnlyT", &[(b"TNAM", 7)]),
            ]
            .concat(),
        ),
        (b"GLOB", record(b"GLOB", 0x800, b"Probe", &[(b"FLTV", g)])),
    ] {
        esp.extend(b"GRUP");
        esp.extend(((24 + body.len()) as u32).to_le_bytes());
        esp.extend(tag);
        esp.extend([0; 12]);
        esp.extend(body);
    }
    esp
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows physical pin")]
fn mixed_save_and_fresh_process() {
    let dir = ScratchDir::new("c31");
    fs::write(dir.path().join(FILE), image(INITIAL)).unwrap();
    let out = run(
        &dir,
        "strict",
        "open active=C31.esp C31.esp
scalar 1:0 C31.esp:802 DATA
set-scalar 1:0 C31.esp:800 FLTV f32 -0
set-scalar 1:1 C31.esp:801 DATA f32 0.100000001
set-scalar 1:2 C31.esp:802 DATA i32 -2147483648
set-scalar 1:3 C31.esp:803 DATA u32 4294967295
set-scalar 1:4 C31.esp:804 CNAM rgb 0,128,255
set-scalar 1:5 C31.esp:804 TNAM u32 4294967295
undo 1:6 6
save_as 1:7 . original
set-scalar 1:7 C31.esp:800 FLTV f32 0
expect_err set-scalar 1:7 C31.esp:802 DATA u32 10
redo 1:7 6
save_as 1:8 . saved",
        &[
            "kind=i32 value=-1 bits=FFFFFFFF",
            "scalar kind mismatch",
            "retained_undo_depth=0 retained_redo_depth=6",
            "status=complete",
        ],
    );
    assert!(line(&out, "line=11 ").contains("dirty=false changes=0 undo_depth=0 redo_depth=6"));
    for path in ["original/C31.esp", FILE] {
        assert_eq!(fs::read(dir.path().join(path)).unwrap(), image(INITIAL));
    }
    assert_eq!(
        fs::read(dir.path().join("saved/C31.esp")).unwrap(),
        image(FINAL)
    );
    let fresh = run(
        &dir,
        "strict",
        "open active=C31.esp saved/C31.esp
scalar 1:0 C31.esp:800 FLTV
scalar 1:0 C31.esp:801 DATA
scalar 1:0 C31.esp:802 DATA
scalar 1:0 C31.esp:803 DATA
scalar 1:0 C31.esp:804 CNAM
scalar 1:0 C31.esp:804 TNAM",
        &["status=complete"],
    );
    for (index, expected) in [
        "FLTV kind=f32 value=-0 bits=80000000",
        "DATA kind=f32 value=0.1 bits=3DCCCCCD",
        "DATA kind=i32 value=-2147483648 bits=80000000",
        "DATA kind=u32 value=4294967295 bits=FFFFFFFF",
        "CNAM kind=rgb value=0,128,255 bits=A5FF8000",
        "TNAM kind=u32 value=4294967295 bits=FFFFFFFF",
    ]
    .iter()
    .enumerate()
    {
        assert!(line(&out, &format!("line={} ", index + 3)).contains(expected));
        assert!(
            line(&fresh, &format!("line={} ", index + 2)).contains(&format!(
                "{expected} dirty=false changes=0 undo_depth=0 redo_depth=0"
            ))
        );
    }
}

fn open(bytes: Vec<u8>) -> Document {
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![PluginInput::from_memory(FILE, bytes, true)]),
        CancelControl::none(),
    )
    .unwrap();
    doc
}

fn verify(doc: &Document, bits: [u32; 6]) {
    use TypedScalarField::*;
    for ((id, field), expected) in [
        (0x800, GlobFltv),
        (0x801, GmstData),
        (0x802, GmstData),
        (0x803, GmstData),
        (0x804, KywdCnam),
        (0x804, KywdTnam),
    ]
    .into_iter()
    .zip(bits)
    {
        let scalar = doc
            .projected_typed_scalar(&doc.revision(), doc.find_form(FILE, id).unwrap(), field)
            .unwrap();
        assert_eq!(scalar.bits, expected);
        let value = match scalar.value.unwrap() {
            ScalarValue::Float(n) => n.to_bits(),
            ScalarValue::Signed(n) => n as u32,
            ScalarValue::Unsigned(n) => n,
            ScalarValue::Rgb([r, g, b]) => u32::from_le_bytes([r, g, b, 0xa5]),
        };
        assert_eq!(value, expected);
    }
}

#[test]
fn memory_exact_history_save_and_reopen() {
    use ScalarValue::*;
    use TypedScalarField::*;
    let dir = ScratchDir::new("c31-memory");
    let mut doc = open(image(INITIAL));
    verify(&doc, INITIAL);
    let initial = doc.revision();
    for (id, field, value) in [
        (0x800, GlobFltv, Float(-0.0)),
        (0x801, GmstData, Float(0.1)),
        (0x802, GmstData, Signed(i32::MIN)),
        (0x803, GmstData, Unsigned(u32::MAX)),
        (0x804, KywdCnam, Rgb([0, 128, 255])),
        (0x804, KywdTnam, Unsigned(u32::MAX)),
    ] {
        let form = doc.find_form(FILE, id).unwrap();
        doc.set_typed_scalar(&doc.revision(), form, field, value)
            .unwrap();
        let before = doc.status();
        doc.set_typed_scalar(&doc.revision(), form, field, value)
            .unwrap();
        assert_eq!(doc.status(), before);
    }
    verify(&doc, FINAL);
    assert_eq!(doc.undo_depth(), 6);
    doc.undo_steps(&doc.revision(), 6).unwrap();
    verify(&doc, INITIAL);
    let form = doc.find_form(FILE, 0x800).unwrap();
    let foreign_doc = open(image(INITIAL));
    let foreign = foreign_doc.find_form(FILE, 0x800).unwrap();
    let rev = doc.revision();
    let foreign_rev = foreign_doc.revision_for_coordinates(rev.generation(), rev.edit_sequence());
    doc.select_handle(&rev, form).unwrap();
    let before = doc.status();
    for bad_rev in [&initial, &foreign_rev] {
        assert!(matches!(
            doc.projected_typed_scalar(bad_rev, form, GlobFltv),
            Err(Error::StaleRevision)
        ));
        assert!(matches!(
            doc.set_typed_scalar(bad_rev, form, GlobFltv, Float(1.0)),
            Err(Error::StaleRevision)
        ));
    }
    assert!(matches!(
        doc.projected_typed_scalar(&rev, foreign, GlobFltv),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));
    assert!(matches!(
        doc.set_typed_scalar(&rev, foreign, GlobFltv, Float(1.0)),
        Err(Error::Edit(ck_edit::Error::UnknownForm))
    ));
    for (id, field, bad) in [
        (0x800, GlobFltv, Float(f32::NAN)),
        (0x800, GlobFltv, Float(f32::NEG_INFINITY)),
        (0x801, GmstData, Float(f32::INFINITY)),
        (0x801, GmstData, Signed(1)),
        (0x802, GmstData, Unsigned(1)),
        (0x803, GmstData, Signed(-1)),
        (0x804, KywdCnam, Unsigned(0)),
        (0x804, KywdTnam, Rgb([1; 3])),
    ] {
        assert!(matches!(
            doc.set_typed_scalar(&rev, doc.find_form(FILE, id).unwrap(), field, bad),
            Err(Error::InvalidSelection(_))
        ));
    }
    for (id, field, bad) in [
        (0x805, GmstData, Float(2.0)),
        (0x806, GmstData, Signed(1)),
        (0x807, KywdCnam, Rgb([1; 3])),
        (0x800, GmstData, Float(1.0)),
    ] {
        let target = doc.find_form(FILE, id).unwrap();
        assert!(matches!(
            doc.projected_typed_scalar(&rev, target, field),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
        assert!(matches!(
            doc.set_typed_scalar(&rev, target, field, bad),
            Err(Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
    }
    doc.set_typed_scalar(&rev, form, GlobFltv, Float(0.0))
        .unwrap();
    assert_eq!(before, doc.status());
    assert_eq!(doc.current_selection().unwrap().unwrap().handle(), form);
    doc.redo_steps(&rev, 6).unwrap();
    assert!(doc.current_selection().unwrap().is_none());
    verify(&doc, FINAL);
    let pending = doc
        .all_pending_changes(&doc.revision(), &AllPendingChangesQuery::default(), None)
        .unwrap();
    assert_eq!((pending.total_changes, pending.changes.len()), (6, 6));
    assert!(matches!(
        &pending.changes[0],
        PendingChange::GlobFltv { change, .. } if change.before == INITIAL[0] && change.after == FINAL[0]
    ));
    assert!(matches!(
        &pending.changes[1],
        PendingChange::Kywd { change, .. } if change.field == KywdField::Cnam && change.before == INITIAL[4] && change.after == FINAL[4]
    ));
    assert!(matches!(
        &pending.changes[2],
        PendingChange::Kywd { change, .. } if change.field == KywdField::Tnam && change.before == INITIAL[5] && change.after == FINAL[5]
    ));
    assert!(matches!(
        &pending.changes[3],
        PendingChange::GmstData { change, .. } if change.kind == GmstNumericKind::Float && change.before == INITIAL[1] && change.after == FINAL[1]
    ));
    assert!(matches!(
        &pending.changes[4],
        PendingChange::GmstData { change, .. } if change.kind == GmstNumericKind::IntegerI && change.before == INITIAL[2] && change.after == FINAL[2]
    ));
    assert!(matches!(
        &pending.changes[5],
        PendingChange::GmstData { change, .. } if change.kind == GmstNumericKind::IntegerU && change.before == INITIAL[3] && change.after == FINAL[3]
    ));
    let report = doc
        .save_as(
            &doc.revision(),
            &SaveAsRequest::new(dir.path().to_owned(), "copy"),
        )
        .unwrap();
    assert_eq!(
        (
            report.changed_slots,
            report.changed_globs,
            report.changed_kywds,
            report.changed_gmsts
        ),
        (0, 1, 2, 3)
    );
    let saved = fs::read(&report.output).unwrap();
    assert_eq!(saved, image(FINAL));
    let before_occupied = doc.status();
    assert!(matches!(
        doc.save_as(
            &doc.revision(),
            &SaveAsRequest::new(dir.path().to_owned(), "copy"),
        ),
        Err(Error::Save(_))
    ));
    assert_eq!(doc.status(), before_occupied);
    assert_eq!(fs::read(&report.output).unwrap(), image(FINAL));
    verify(&open(saved), FINAL);
}

#[test]
fn cli_roundtrip_refusals_and_redo() {
    let dir = ScratchDir::new("c31-glob");
    let out = run(
        &dir,
        "strict",
        "new-esp C31.esp Probe 00000000
set-scalar 1:0 C31.esp:800 FLTV f32 16777217
undo 1:1
expect_err set-scalar 1:1 C31.esp:800 FLTV f32 2
expect_err set-scalar 1:2 C31.esp:800 FLTV f32 NaN
expect_err set-scalar 1:2 C31.esp:800 FLTV f32 -inf
expect_err set-scalar 1:2 C31.esp:800 FLTV f32 1e39
expect_err set-scalar 1:2 C31.esp:800 FLTV f32 0x1
expect_err set-scalar 1:2 C31.esp:800 FLTV i32 2147483648
expect_err set-scalar 1:2 C31.esp:800 FLTV i32 -2147483649
expect_err set-scalar 1:2 C31.esp:800 FLTV u32 -1
expect_err set-scalar 1:2 C31.esp:800 FLTV u32 4294967296
expect_err set-scalar 1:2 C31.esp:800 FLTV rgb 1,256,2
expect_err set-scalar 1:2 C31.esp:800 FLTV rgb 1,2
expect_err set-scalar 1:2 C31.esp:800 FLTV rgb 1,2,3,4
expect_err set-scalar 1:2 C31.esp:800 FLTV rgb 1,-1,3
expect_err scalar 1:2 C31.esp:800 EDID
expect_err set-scalar 1:2 C31.esp:800 FLTV i32 2147483647
set-scalar 1:2 C31.esp:800 FLTV f32 0
redo 1:2
scalar 1:3 C31.esp:800 FLTV
set-scalar 1:3 C31.esp:800 FLTV f32 -0
glob-fltv 1:4 C31.esp:800
set-glob-fltv 1:4 C31.esp:800 7FC01234
scalar 1:5 C31.esp:800 FLTV
expect_err set-scalar 1:5 C31.esp:800 FLTV f32 1",
        &[
            "StaleRevision",
            "unsupported scalar field",
            "scalar kind mismatch",
            "value=-0 bits=80000000",
            "value=unavailable reason=nonfinite bits=7FC01234",
            "requires finite",
            "status=complete",
        ],
    );
    assert_eq!(out.matches("expected finite f32").count(), 12);
    assert_eq!(
        out.matches("retained_undo_depth=0 retained_redo_depth=1")
            .count(),
        15
    );
    assert!(line(&out, "line=21 ").contains("value=16777216 bits=4B800000"));
    assert!(line(&out, "line=23 ").contains("80000000"));
}

#[test]
fn effective_raw_overlay_and_float_boundaries() {
    use ck_document::{KywdField, ScalarEdit, ScalarField, ScalarTarget};
    use TypedScalarField::*;
    let mut doc = open(image(INITIAL));
    let k = doc.find_form(FILE, 0x804).unwrap();
    let f = doc.find_form(FILE, 0x801).unwrap();
    doc.batch_set_scalars(
        &doc.revision(),
        &[
            ScalarEdit {
                target: ScalarTarget::Handle(k),
                field: ScalarField::Kywd(KywdField::Cnam),
                bits: 0xde111111,
            },
            ScalarEdit {
                target: ScalarTarget::Handle(f),
                field: ScalarField::GmstData,
                bits: 0xff800000,
            },
        ],
    )
    .unwrap();
    let rev = doc.revision();
    let raw = doc.projected_typed_scalar(&rev, f, GmstData).unwrap();
    assert_eq!((raw.bits, raw.value), (0xff800000, None));
    assert!(matches!(
        doc.set_typed_scalar(&rev, f, GmstData, ScalarValue::Float(2.0)),
        Err(Error::InvalidSelection(_))
    ));
    doc.set_typed_scalar(&rev, k, KywdCnam, ScalarValue::Rgb([1, 2, 3]))
        .unwrap();
    assert_eq!(
        doc.projected_kywd_scalar(&doc.revision(), k, KywdField::Cnam)
            .unwrap(),
        0xde030201
    );
    doc.undo_steps(&doc.revision(), 2).unwrap();
    verify(&doc, INITIAL);
    for (id, field) in [(0x800, GlobFltv), (0x801, GmstData)] {
        let form = doc.find_form(FILE, id).unwrap();
        for bits in [1, 0x7f7fffff, 0xff7fffff, 0x80000000, 0] {
            doc.set_typed_scalar(
                &doc.revision(),
                form,
                field,
                ScalarValue::Float(f32::from_bits(bits)),
            )
            .unwrap();
            assert_eq!(
                doc.projected_typed_scalar(&doc.revision(), form, field)
                    .unwrap()
                    .bits,
                bits
            );
        }
    }
    let i = doc.find_form(FILE, 0x802).unwrap();
    doc.set_typed_scalar(&doc.revision(), i, GmstData, ScalarValue::Signed(i32::MAX))
        .unwrap();
    assert_eq!(
        doc.projected_gmst_data(&doc.revision(), i).unwrap(),
        0x7fffffff
    );
}

#[test]
fn cli_finite_display_reparses_exactly() {
    let dir = ScratchDir::new("c31-finite");
    for bits in [
        "00000001", "80000001", "7F7FFFFF", "FF7FFFFF", "80000000", "3EAAAAAB",
    ] {
        let seed = format!("new-esp C31.esp Probe {bits}\nscalar 1:0 C31.esp:800 FLTV");
        let result = run(&dir, "strict", &seed, &["status=complete"]);
        let value = line(&result, "line=2 ")
            .split_whitespace()
            .find_map(|s| s.strip_prefix("value="))
            .unwrap();
        let script = format!("{seed}\nset-scalar 1:0 C31.esp:800 FLTV f32 {value}");
        let out = run(&dir, "strict", &script, &["status=complete"]);
        assert!(line(&out, "line=3 ").contains(&format!(
            "bits={bits} dirty=false changes=0 undo_depth=0 redo_depth=0"
        )));
    }
}

#[test]
fn cli_case_sensitivity_underflow_closed_and_nonfinite_interop() {
    let dir = ScratchDir::new("c31-edges");
    let out = run(
        &dir,
        "strict",
        "expect_err scalar 0:0 C31.esp:800 FLTV
expect_err set-scalar 0:0 C31.esp:800 FLTV f32 1
new-esp C31.esp Probe 00000000
expect_err scalar 1:0 C31.esp:800
expect_err set-scalar 1:0 C31.esp:800 FLTV f32
expect_err scalar 1:0 C31.esp:800 fltv
expect_err set-scalar 1:0 C31.esp:800 FLTV F32 1
expect_err set-scalar 1:0 C31.esp:800 FLTV f32 -1e39
expect_err set-scalar 1:0 C31.esp:800 FLTV f32 3.4028236e38
expect_err set-scalar 1:0 C31.esp:800 FLTV f32 +inf
expect_err set-scalar 1:0 C31.esp:800 FLTV f32 infinity
expect_err set-scalar 1:0 C31.esp:800 FLTV f32 -NaN
expect_err set-scalar 1:0 C31.esp:800 FLTV u32 +1
expect_err set-scalar 1:0 C31.esp:800 FLTV rgb +1,2,3
expect_err set-scalar 1:0 C31.esp:800 FLTV rgb \"1, 2, 3\"
expect_err scalar 1:0 C31.esp:999 FLTV
set-scalar 1:0 C31.esp:800 FLTV f32 -1e-50
set-scalar 1:1 C31.esp:800 FLTV f32 1e-50
set-glob-fltv 1:2 C31.esp:800 FF800000
scalar 1:3 C31.esp:800 FLTV
expect_err set-scalar 1:3 C31.esp:800 FLTV f32 0
expect_err set-scalar 1:3 C31.esp:800 FLTV i32 0
close discard
new-esp Empty.esp
create-glob 2:0 NewOne 3F800000
expect_err scalar 3:1 Empty.esp:800 FLTV
expect_err set-scalar 3:1 Empty.esp:800 FLTV f32 2",
        &[
            "error=NoDocument",
            "usage: scalar",
            "unsupported scalar field",
            "error=FormNotFound",
            "value=-0 bits=80000000 dirty=true changes=1 undo_depth=1 redo_depth=0",
            "value=0 bits=00000000 dirty=false changes=0 undo_depth=2 redo_depth=0",
            "kind=f32 value=unavailable reason=nonfinite bits=FF800000",
            "requires finite",
            "scalar kind mismatch",
            "DraftNotClean",
            "status=complete",
        ],
    );
    assert_eq!(out.matches("error=NoDocument").count(), 2);
    assert_eq!(out.matches("expected finite f32").count(), 9);
    assert_eq!(out.matches("DraftNotClean").count(), 2);
}

#[test]
#[cfg_attr(not(windows), ignore = "strict Windows physical pin")]
fn windows_raw_interop_reopen_and_pin_replacement() {
    let dir = ScratchDir::new("c31-win-pin");
    let path = dir.path().join(FILE);
    let initial_bytes = image(INITIAL);
    fs::write(&path, &initial_bytes).unwrap();
    let out = run(
        &dir,
        "strict",
        "open active=C31.esp C31.esp
expect_err scalar 1:0 C31.esp:805 DATA
expect_err scalar 1:0 C31.esp:806 DATA
expect_err scalar 1:0 C31.esp:807 CNAM
set-kywd-cnam 1:0 C31.esp:804 DE112233
set-scalar 1:1 C31.esp:804 CNAM rgb 255,0,128
kywd-cnam 1:2 C31.esp:804
set-gmst-data 1:2 C31.esp:801 FF800000
scalar 1:3 C31.esp:801 DATA
expect_err set-scalar 1:3 C31.esp:801 DATA f32 1
expect_err set-scalar 1:3 C31.esp:801 DATA i32 1
batch-set-scalars 1:3 C31.esp:801:DATA=3DCCCCCD C31.esp:802:DATA=7FFFFFFF C31.esp:803:DATA=00000000
scalar 1:4 C31.esp:801 DATA
scalar 1:4 C31.esp:802 DATA
scalar 1:4 C31.esp:803 DATA
changes-all 1:4
save_as_reopen 1:4 . reopened
scalar 2:0 C31.esp:804 CNAM
scalar 2:0 C31.esp:802 DATA",
        &[
            "IncompleteSchema",
            "CNAM kind=rgb value=255,0,128 bits=DE8000FF",
            "effective_u32=DE8000FF",
            "DATA kind=f32 value=unavailable reason=nonfinite bits=FF800000",
            "requires finite",
            "scalar kind mismatch",
            "DATA kind=f32 value=0.1 bits=3DCCCCCD",
            "DATA kind=i32 value=2147483647 bits=7FFFFFFF",
            "DATA kind=u32 value=0 bits=00000000",
            "cmd=save_as_reopen status=ok",
            "generation=2 edit_sequence=0 form=c31.esp:000804 field=CNAM kind=rgb value=255,0,128 bits=DE8000FF dirty=false changes=0",
            "generation=2 edit_sequence=0 form=c31.esp:000802 field=DATA kind=i32 value=2147483647 bits=7FFFFFFF dirty=false changes=0",
            "status=complete",
        ],
    );
    assert_eq!(out.matches("IncompleteSchema").count(), 3);
    assert_eq!(fs::read(&path).unwrap(), initial_bytes);
    let expected = image([
        INITIAL[0], 0x3DCCCCCD, 0x7FFFFFFF, 0, 0xDE8000FF, INITIAL[5],
    ]);
    assert_eq!(
        fs::read(dir.path().join("reopened").join(FILE)).unwrap(),
        expected
    );

    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let mut doc = Document::new(DocumentConfig::default());
    doc.open(
        OpenRequest::new(vec![PluginInput::from_file(path.clone(), true).unwrap()]),
        CancelControl::none(),
    )
    .unwrap();
    let form = doc.find_form(FILE, 0x800).unwrap();
    doc.set_typed_scalar(
        &doc.revision(),
        form,
        TypedScalarField::GlobFltv,
        ScalarValue::Float(-0.0),
    )
    .unwrap();
    let before = doc.status();
    fs::rename(&path, dir.path().join("replaced_original.esp")).unwrap();
    fs::write(&path, &initial_bytes).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert!(matches!(
        doc.save_as(
            &doc.revision(),
            &SaveAsRequest::new(dir.path().to_owned(), "blocked")
        ),
        Err(Error::Save(ck_save::Error::Binding))
    ));
    assert_eq!(doc.status(), before);
    assert!(!dir.path().join("blocked").exists());
}
