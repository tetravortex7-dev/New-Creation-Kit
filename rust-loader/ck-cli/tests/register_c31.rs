use ck_document::{
    CancelControl, Document, DocumentConfig, Error, OpenRequest, PluginInput, ScalarValue,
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
    let foreign = open(image(INITIAL)).find_form(FILE, 0x800).unwrap();
    let rev = doc.revision();
    doc.select_handle(&rev, form).unwrap();
    let before = doc.status();
    for (revision, target) in [(&initial, form), (&rev, foreign)] {
        assert!(matches!(
            doc.projected_typed_scalar(revision, target, GlobFltv),
            Err(Error::StaleRevision | Error::Edit(ck_edit::Error::UnknownForm))
        ));
        assert!(matches!(
            doc.set_typed_scalar(revision, target, GlobFltv, Float(1.0)),
            Err(Error::StaleRevision | Error::Edit(ck_edit::Error::UnknownForm))
        ));
    }
    for (id, field, bad) in [
        (0x800, GlobFltv, Float(f32::NAN)),
        (0x801, GmstData, Float(f32::INFINITY)),
        (0x801, GmstData, Signed(1)),
        (0x802, GmstData, Unsigned(1)),
        (0x803, GmstData, Signed(-1)),
        (0x804, KywdCnam, Unsigned(0)),
        (0x804, KywdTnam, Rgb([1; 3])),
        (0x805, GmstData, Float(2.0)),
        (0x806, GmstData, Signed(1)),
        (0x807, KywdCnam, Rgb([1; 3])),
        (0x800, GmstData, Float(1.0)),
    ] {
        assert!(matches!(
            doc.set_typed_scalar(&rev, doc.find_form(FILE, id).unwrap(), field, bad),
            Err(Error::InvalidSelection(_) | Error::Edit(ck_edit::Error::IncompleteSchema))
        ));
    }
    doc.set_typed_scalar(&rev, form, GlobFltv, Float(0.0))
        .unwrap();
    assert_eq!(before, doc.status());
    doc.redo_steps(&rev, 6).unwrap();
    verify(&doc, FINAL);
    let report = doc
        .save_as(
            &doc.revision(),
            &ck_document::SaveAsRequest::new(dir.path().to_owned(), "copy"),
        )
        .unwrap();
    let saved = fs::read(report.output).unwrap();
    assert_eq!(saved, image(FINAL));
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
    for bits in ["00000001", "7F7FFFFF", "FF7FFFFF", "80000000", "3EAAAAAB"] {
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
