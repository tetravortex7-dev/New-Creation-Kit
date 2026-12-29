use std::io::Write;

use ck_format::{
    parse_record_header, ByteSpan, FourCc, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE,
};
use ck_io::{MemorySource, SourceGeneration};
use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::{
    inspect_typed_record_from_memory_source, TypedFieldOffset, TypedInspectErrorKind,
    TypedInspectLimits, TypedRecordKind, FOURCC_CNAM, FOURCC_EDID, FOURCC_FLTV, FOURCC_GLOB,
    FOURCC_KYWD, FOURCC_TNAM,
};

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + data.len());
    out.extend_from_slice(tag);
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out
}

fn xxxx_sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + data.len());
    out.extend_from_slice(b"XXXX");
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(data);
    out
}

fn build_record(
    tag: &[u8; 4],
    form_id: u32,
    flags: u32,
    internal_version: u16,
    payload: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + payload.len());
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&form_id.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&internal_version.to_le_bytes());
    out.extend_from_slice(&[0u8; 2]);
    out.extend_from_slice(payload);
    out
}

fn compress_body(body: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(body).unwrap();
    let stream = encoder.finish().unwrap();
    let mut payload = Vec::with_capacity(4 + stream.len());
    payload.extend_from_slice(&(body.len() as u32).to_le_bytes());
    payload.extend_from_slice(&stream);
    payload
}

fn inspect_single(
    raw_record: Vec<u8>,
    limits: TypedInspectLimits,
) -> Result<crate::TypedRecordInspectOutput, crate::TypedInspectError> {
    let header = parse_record_header(&raw_record[..24], 0).unwrap();
    let payload_len = (raw_record.len() as u64) - RECORD_HEADER_SIZE;
    let source = MemorySource::from_vec(raw_record, SourceGeneration::new(1));
    inspect_typed_record_from_memory_source(
        &source,
        1,
        None,
        0,
        ByteSpan::new(0, RECORD_HEADER_SIZE),
        ByteSpan::new(RECORD_HEADER_SIZE, payload_len),
        header,
        limits,
    )
}

#[test]
fn glob_v131_exact_fltv_bits_and_edid() {
    let body = [
        sub(b"EDID", b"VRWorkshopShared_IsInstalled\0"),
        sub(b"FLTV", &[0x00, 0x00, 0x00, 0x00]),
    ]
    .concat();
    let rec = build_record(b"GLOB", 0x0024A3C7, 0, 131, &body);
    let out = inspect_single(rec, TypedInspectLimits::default()).unwrap();
    assert_eq!(out.record_type, FOURCC_GLOB);
    assert_eq!(out.internal_version, 131);
    assert!(!out.is_compressed);
    assert_eq!(out.total_subrecords, 2);
    assert_eq!(out.total_opaque_fields, 0);
    assert!(out.opaque_fields.is_empty());
    let TypedRecordKind::GlobV131(fields) = out.fields else {
        panic!("expected GlobV131");
    };
    let edid = fields.edid.unwrap();
    assert_eq!(edid.raw_bytes(), b"VRWorkshopShared_IsInstalled\0");
    assert_eq!(edid.text_utf8(), Some("VRWorkshopShared_IsInstalled"));
    assert!(edid.nul_terminated());
    assert!(!edid.has_interior_nul());
    assert_eq!(edid.framing.offset, TypedFieldOffset::SourceFile(30));
    let fltv = fields.fltv.unwrap();
    assert_eq!(fltv.raw_bits(), 0x0000_0000);
    assert_eq!(fltv.raw_bytes(), [0, 0, 0, 0]);
    assert_eq!(fltv.as_f32().to_bits(), 0x0000_0000);

    let nan_bits: u32 = 0x7FC0_1234;
    let body_nan = [
        sub(b"EDID", b"NanGlob\0"),
        sub(b"FNAM", b"f"),
        sub(b"FLTV", &nan_bits.to_le_bytes()),
    ]
    .concat();
    let rec_nan = build_record(b"GLOB", 0x00000801, 0, 131, &body_nan);
    let out_nan = inspect_single(rec_nan, TypedInspectLimits::default()).unwrap();
    assert_eq!(out_nan.total_opaque_fields, 1);
    assert_eq!(out_nan.opaque_fields[0].framing.tag, FourCc(*b"FNAM"));
    assert_eq!(out_nan.opaque_fields[0].framing.data_len, 1);
    let TypedRecordKind::GlobV131(fields_nan) = out_nan.fields else {
        panic!("expected GlobV131");
    };
    let fltv_nan = fields_nan.fltv.unwrap();
    assert_eq!(fltv_nan.raw_bits(), nan_bits);
    assert_eq!(fltv_nan.as_f32().to_bits(), nan_bits);
}

#[test]
fn kywd_v131_exact_cnam_tnam_and_opaque_full_and_compressed() {
    let body = [
        sub(b"EDID", b"BypassDestroyedExplosionTest\0"),
        sub(b"CNAM", &[0xFF, 0xFF, 0xFF, 0x00]),
        sub(b"TNAM", &[0x00, 0x00, 0x00, 0x00]),
        sub(b"FULL", &[0x34, 0x12, 0x00, 0x00]),
    ]
    .concat();
    let compressed = compress_body(&body);
    let rec = build_record(
        b"KYWD",
        0x0024A4C2,
        RECORD_FLAG_COMPRESSED,
        131,
        &compressed,
    );
    let out = inspect_single(rec, TypedInspectLimits::default()).unwrap();
    assert_eq!(out.record_type, FOURCC_KYWD);
    assert!(out.is_compressed);
    assert_eq!(out.decoded_body_bytes, body.len() as u64);
    assert_eq!(out.total_subrecords, 4);
    assert_eq!(out.total_opaque_fields, 1);
    assert_eq!(out.opaque_fields[0].framing.tag, FourCc(*b"FULL"));
    assert_eq!(out.opaque_fields[0].framing.data_len, 4);
    assert!(matches!(
        out.opaque_fields[0].framing.offset,
        TypedFieldOffset::DecodedBody(_)
    ));
    let TypedRecordKind::KywdV131(fields) = out.fields else {
        panic!("expected KywdV131");
    };
    let edid = fields.edid.unwrap();
    assert_eq!(edid.raw_bytes(), b"BypassDestroyedExplosionTest\0");
    assert_eq!(edid.framing.offset, TypedFieldOffset::DecodedBody(6));
    let cnam = fields.cnam.unwrap();
    assert_eq!(cnam.raw_u32(), 0x00FF_FFFF);
    assert_eq!(cnam.raw_bytes(), [0xFF, 0xFF, 0xFF, 0x00]);
    let tnam = fields.tnam.unwrap();
    assert_eq!(tnam.raw_u32(), 0x0000_0000);
}

#[test]
fn negative_wrong_version_type_duplicates_widths_truncation_and_budgets() {
    let wrong_ver = build_record(b"GLOB", 0x801, 0, 130, &sub(b"EDID", b"Old\0"));
    assert!(matches!(
        inspect_single(wrong_ver, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::UnsupportedInternalVersion {
            record_type,
            internal_version: 130,
            supported_version: 131,
            supported_versions: &[131],
        } if record_type == FOURCC_GLOB
    ));

    let wrong_type = build_record(b"LCTN", 0x801, 0, 131, &sub(b"EDID", b"Loc\0"));
    assert!(matches!(
        inspect_single(wrong_type, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::UnsupportedRecordType {
            internal_version: 131,
            ..
        }
    ));

    let dup_edid = build_record(
        b"GLOB",
        0x801,
        0,
        131,
        &[sub(b"EDID", b"A\0"), sub(b"EDID", b"B\0")].concat(),
    );
    assert!(matches!(
        inspect_single(dup_edid, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::DuplicateField {
            tag,
            subrecord_index: 1,
            ..
        } if tag == FOURCC_EDID
    ));

    let dup_fltv = build_record(
        b"GLOB",
        0x801,
        0,
        131,
        &[sub(b"FLTV", &[0; 4]), sub(b"FLTV", &[1, 0, 0, 0])].concat(),
    );
    assert!(matches!(
        inspect_single(dup_fltv, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::DuplicateField {
            tag,
            subrecord_index: 1,
            ..
        } if tag == FOURCC_FLTV
    ));

    let dup_cnam = build_record(
        b"KYWD",
        0x801,
        0,
        131,
        &[sub(b"CNAM", &[0; 4]), sub(b"CNAM", &[0; 4])].concat(),
    );
    assert!(matches!(
        inspect_single(dup_cnam, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::DuplicateField {
            tag,
            subrecord_index: 1,
            ..
        } if tag == FOURCC_CNAM
    ));

    let bad_fltv_width = build_record(b"GLOB", 0x801, 0, 131, &sub(b"FLTV", &[0; 2]));
    assert!(matches!(
        inspect_single(bad_fltv_width, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::WrongFieldWidth {
            tag,
            expected: 4,
            actual: 2,
            ..
        } if tag == FOURCC_FLTV
    ));

    let bad_tnam_width = build_record(b"KYWD", 0x801, 0, 131, &sub(b"TNAM", &[0; 8]));
    assert!(matches!(
        inspect_single(bad_tnam_width, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::WrongFieldWidth {
            tag,
            expected: 4,
            actual: 8,
            ..
        } if tag == FOURCC_TNAM
    ));

    let truncated_sub = build_record(b"GLOB", 0x801, 0, 131, b"FLTV\x04\x00\x01\x02");
    assert!(matches!(
        inspect_single(truncated_sub, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::MalformedSubrecordFraming { .. }
    ));

    let corrupt_zlib = build_record(
        b"KYWD",
        0x801,
        RECORD_FLAG_COMPRESSED,
        131,
        &[10, 0, 0, 0, 0xFF, 0xFF, 0x00],
    );
    assert!(matches!(
        inspect_single(corrupt_zlib, TypedInspectLimits::default())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::DecodeFailed { .. }
    ));

    let oversized_edid = build_record(b"GLOB", 0x801, 0, 131, &xxxx_sub(b"EDID", &vec![b'a'; 128]));
    let tight = TypedInspectLimits {
        max_edid_bytes: 64,
        ..TypedInspectLimits::default()
    };
    assert!(matches!(
        inspect_single(oversized_edid, tight).unwrap_err().kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 128,
            budget_bytes: 64
        }
    ));

    let many_opaque = build_record(b"KYWD", 0x801, 0, 131, &sub(b"ZZZZ", &[]).repeat(5));
    let small_opaque = TypedInspectLimits {
        max_opaque_fields: 2,
        ..TypedInspectLimits::default()
    };
    let out_opaque = inspect_single(many_opaque, small_opaque).unwrap();
    assert_eq!(out_opaque.total_opaque_fields, 5);
    assert_eq!(out_opaque.opaque_fields.len(), 2);
    assert!(out_opaque.opaque_fields_truncated);

    let too_many_subs = build_record(b"KYWD", 0x801, 0, 131, &sub(b"ZZZZ", &[]).repeat(5));
    let small_sub = TypedInspectLimits {
        max_subrecords: 3,
        ..TypedInspectLimits::default()
    };
    assert!(matches!(
        inspect_single(too_many_subs, small_sub).unwrap_err().kind,
        TypedInspectErrorKind::SubrecordCountLimitExceeded { limit: 3 }
    ));
}

#[test]
fn scan_cap_precedes_unread_malformed_suffix_and_accepts_exact_limit() {
    let limits = TypedInspectLimits {
        max_subrecords: 3,
        ..TypedInspectLimits::default()
    };
    let body = sub(b"ZZZZ", &[]).repeat(3);
    let exact = build_record(b"KYWD", 0x801, 0, 131, &body);
    assert_eq!(inspect_single(exact, limits).unwrap().total_subrecords, 3);
    for suffix in [sub(b"ZZZZ", &[]), b"BAD".to_vec()] {
        let overflow = [body.clone(), suffix].concat();
        let rec = build_record(b"KYWD", 0x801, 0, 131, &overflow);
        assert!(matches!(
            inspect_single(rec, limits).unwrap_err().kind,
            TypedInspectErrorKind::SubrecordCountLimitExceeded { limit: 3 }
        ));
    }
    let zero = TypedInspectLimits {
        max_subrecords: 0,
        ..limits
    };
    let empty = build_record(b"KYWD", 0x801, 0, 131, &[]);
    assert_eq!(inspect_single(empty, zero).unwrap().total_subrecords, 0);
    let nonempty = build_record(b"KYWD", 0x801, 0, 131, b"BAD");
    assert!(matches!(
        inspect_single(nonempty, zero).unwrap_err().kind,
        TypedInspectErrorKind::SubrecordCountLimitExceeded { limit: 0 }
    ));
}

#[test]
fn gmst_raw_unsupported_exact_budget_and_absence() {
    use crate::GmstData;
    for name in [
        b"sX\0".as_slice(),
        b"bX\0",
        b"f",
        b"fX",
        b"f\0X\0",
        b"i\xff\0",
        b"\0",
        b"",
    ] {
        let mut body = xxxx_sub(b"DATA", b"\xff\0a");
        if !name.is_empty() {
            body.extend(sub(b"EDID", name));
        }
        let record = build_record(b"GMST", 1, 0, 131, &body);
        let mut limits = TypedInspectLimits {
            max_result_bytes: name.len() + 3,
            ..Default::default()
        };
        let out = inspect_single(record.clone(), limits).unwrap();
        let TypedRecordKind::GmstV131(fields) = out.fields else {
            panic!()
        };
        assert_eq!(fields.edid.is_some(), !name.is_empty());
        let Some(GmstData::Unsupported { raw, framing }) = fields.data else {
            panic!()
        };
        assert_eq!(raw, b"\xff\0a");
        assert!(framing.extended_size);
        limits.max_result_bytes -= 1;
        assert!(matches!(
            inspect_single(record, limits).unwrap_err().kind,
            TypedInspectErrorKind::ResultBudgetExceeded { .. }
        ));
    }
    let out = inspect_single(build_record(b"GMST", 1, 0, 131, &[]), Default::default()).unwrap();
    assert!(matches!(
        out.fields,
        TypedRecordKind::GmstV131(crate::GmstV131Fields {
            edid: None,
            data: None
        })
    ));
}

#[test]
fn gmst_strict_framing() {
    let fail = |v, body: &[u8]| {
        inspect_single(build_record(b"GMST", 1, 0, v, body), Default::default())
            .unwrap_err()
            .kind
    };
    assert!(matches!(
        fail(130, b"bad"),
        TypedInspectErrorKind::UnsupportedInternalVersion { .. }
    ));
    assert!(matches!(
        fail(131, b"DATA\x04\0a"),
        TypedInspectErrorKind::MalformedSubrecordFraming { .. }
    ));
    let data = sub(b"DATA", &[0; 4]);
    assert!(matches!(
        fail(131, &data.repeat(2)),
        TypedInspectErrorKind::DuplicateField {
            tag: crate::FOURCC_DATA,
            ..
        }
    ));
    for name in [b"iX\0", b"uX\0", b"fX\0"] {
        for width in [0, 3, 5] {
            let body = [sub(b"DATA", &vec![0; width]), sub(b"EDID", name)].concat();
            assert!(matches!(
                fail(131, &body),
                TypedInspectErrorKind::WrongFieldWidth {
                    tag: crate::FOURCC_DATA,
                    expected: 4,
                    ..
                }
            ));
        }
    }
}

#[test]
fn gmst_compressed_nan_keeps_bits_and_opaque_cap() {
    let decode = |bits: u32| {
        let body = [
            sub(b"EDID", b"fX\0"),
            xxxx_sub(b"DATA", &bits.to_le_bytes()),
            sub(b"FLTV", &[]).repeat(257),
        ]
        .concat();
        let out = inspect_single(
            build_record(
                b"GMST",
                1,
                RECORD_FLAG_COMPRESSED,
                131,
                &compress_body(&body),
            ),
            Default::default(),
        )
        .unwrap();
        assert!(out.opaque_fields_truncated);
        assert_eq!(out.opaque_fields.len(), 256);
        let TypedRecordKind::GmstV131(f) = out.fields else {
            panic!()
        };
        let data = f.data.unwrap();
        let crate::GmstData::Float(value) = &data else {
            panic!()
        };
        assert!(matches!(
            value.framing.offset,
            TypedFieldOffset::DecodedBody(_)
        ));
        assert_eq!(value.raw_bits(), bits);
        data
    };
    let a = decode(0x7fc00001);
    assert!(a.same_value(&decode(0x7fc00001)));
    assert!(!a.same_value(&decode(0x7fc00002)));
}

#[test]
fn dobj_extended_compressed_binary_codes_and_invalid_entries() {
    let inspect = |body: &[u8]| {
        inspect_single(
            build_record(
                b"DOBJ",
                0x800,
                RECORD_FLAG_COMPRESSED,
                131,
                &compress_body(body),
            ),
            TypedInspectLimits::default(),
        )
    };
    let out = inspect(&xxxx_sub(b"DNAM", b"\xff\0\x80\x01\x78\x56\x34\x12")).unwrap();
    let TypedRecordKind::DobjV131(fields) = out.fields else {
        panic!()
    };
    let d = fields.dnam.unwrap();
    assert!(d.framing.extended_size);
    assert_eq!(d.framing.offset, TypedFieldOffset::DecodedBody(16));
    assert_eq!(
        d.entries[0],
        crate::DobjEntry {
            code: [255, 0, 128, 1],
            raw_u32: 0x12345678
        }
    );
    for tail in 1..8 {
        assert!(
            matches!(inspect(&sub(b"DNAM",&vec![0;8+tail])).unwrap_err().kind,TypedInspectErrorKind::WrongFieldWidth{expected:8,actual,offset:14,..} if actual==tail as u64)
        );
    }
    assert!(matches!(
        inspect(&sub(b"DNAM", &[0; 8]).repeat(2)).unwrap_err().kind,
        TypedInspectErrorKind::DuplicateField {
            tag: crate::FOURCC_DNAM,
            subrecord_index: 1,
            offset: 14
        }
    ));
}

#[test]
fn avif_compressed_extended_and_malformed_fields() {
    let limits = TypedInspectLimits::default();
    let body = xxxx_sub(b"AVFL", &[1, 2, 3, 4]);
    let raw = build_record(
        b"AVIF",
        0x800,
        RECORD_FLAG_COMPRESSED,
        131,
        &compress_body(&body),
    );
    let TypedRecordKind::AvifV131(fields) = inspect_single(raw, limits).unwrap().fields else {
        panic!()
    };
    let avfl = fields.avfl.unwrap();
    assert_eq!(avfl.framing.offset, TypedFieldOffset::DecodedBody(16));
    assert!(avfl.framing.extended_size);
    assert_eq!(avfl.raw_u32(), 0x04030201);
    for name in [b"NAM0", b"AVFL", b"NAM1", b"EDID"] {
        let raw = build_record(b"AVIF", 0x800, 0, 131, &sub(name, &[0; 4]).repeat(2));
        assert!(matches!(
            inspect_single(raw, limits).unwrap_err().kind,
            TypedInspectErrorKind::DuplicateField { tag, subrecord_index: 1, offset: 34 }
                if tag.0 == *name
        ));
        if name == b"EDID" {
            continue;
        }
        for n in [0, 3, 5] {
            let raw = build_record(
                b"AVIF",
                0x800,
                RECORD_FLAG_COMPRESSED,
                131,
                &compress_body(&sub(name, &vec![0; n])),
            );
            assert!(matches!(
                inspect_single(raw, limits).unwrap_err().kind,
                TypedInspectErrorKind::WrongFieldWidth {
                    tag, subrecord_index: 0, expected: 4, actual, offset: 6
                } if tag.0 == *name && actual as usize == n
            ));
        }
    }
}

#[test]
fn avif_edid_bound_and_dobj_opaque_edid() {
    let limits = TypedInspectLimits::default();
    for n in [65536, 65537] {
        let body = xxxx_sub(b"EDID", &vec![0; n]);
        let avif = inspect_single(build_record(b"AVIF", 0x800, 0, 131, &body), limits);
        if n == 65536 {
            assert!(avif.is_ok());
        } else {
            assert!(matches!(
                avif.unwrap_err().kind,
                TypedInspectErrorKind::EdidBudgetExceeded {
                    requested_bytes: 65537,
                    budget_bytes: 65536
                }
            ));
        }
        let dobj = inspect_single(
            build_record(b"DOBJ", 0x800, 0, 131, &body.repeat(2)),
            TypedInspectLimits {
                max_edid_bytes: 0,
                ..limits
            },
        )
        .unwrap();
        assert_eq!(dobj.total_opaque_fields, 2);
        assert_eq!(dobj.opaque_fields[1].framing.data_len as usize, n);
    }
}

#[test]
fn fact_singletons_and_framing() {
    let inspect = |body: &[u8]| {
        inspect_single(
            build_record(b"FACT", 0x800, 0, 131, body),
            TypedInspectLimits::default(),
        )
    };
    for tag in [b"EDID", b"DATA", b"CRGR", b"VEND", b"VENC"] {
        assert!(
            matches!(inspect(&sub(tag,&[0;4]).repeat(2)).unwrap_err().kind,
            TypedInspectErrorKind::DuplicateField{tag:t,subrecord_index:1,offset:34} if t.0==*tag)
        );
        if tag != b"EDID" {
            for n in [0, 3, 5] {
                assert!(matches!(inspect(&sub(tag,&vec![0;n])).unwrap_err().kind,
                    TypedInspectErrorKind::WrongFieldWidth{tag:t,expected:4,actual,offset:30,subrecord_index:0} if t.0==*tag && actual==n as u64));
            }
        }
    }
    assert!(matches!(
        inspect(b"DATA\x04\0x").unwrap_err().kind,
        TypedInspectErrorKind::MalformedSubrecordFraming { .. }
    ));
    let raw = build_record(
        b"FACT",
        0x800,
        RECORD_FLAG_COMPRESSED,
        131,
        &compress_body(&xxxx_sub(b"DATA", &[1, 2, 3, 4])),
    );
    let TypedRecordKind::FactV131(fields) = inspect_single(raw, TypedInspectLimits::default())
        .unwrap()
        .fields
    else {
        panic!()
    };
    let data = fields.data.unwrap();
    assert_eq!(data.raw_u32(), 0x04030201);
    assert!(data.framing.extended_size);
    assert_eq!(data.framing.offset, TypedFieldOffset::DecodedBody(16));
    assert!(
        fields.edid.is_none()
            && fields.crgr.is_none()
            && fields.vend.is_none()
            && fields.venc.is_none()
    );
}

#[test]
fn fact_opaque_prefix_and_exact_budget() {
    let body = [
        sub(b"EDID", b"F\0"),
        xxxx_sub(b"FULL", &vec![0; 100_000]),
        sub(b"XNAM", &[0; 12]).repeat(256),
        sub(b"VEND", &[255; 4]),
    ]
    .concat();
    let inspect = |max_result_bytes| {
        inspect_single(
            build_record(b"FACT", 0x800, 0, 131, &body),
            TypedInspectLimits {
                max_result_bytes,
                ..Default::default()
            },
        )
    };
    let exact = 2 + 256 * std::mem::size_of::<crate::TypedOpaqueField>();
    assert!(
        matches!(inspect(exact-1).unwrap_err().kind,TypedInspectErrorKind::ResultBudgetExceeded{requested_bytes,..} if requested_bytes==exact)
    );
    let out = inspect(exact).unwrap();
    assert_eq!(out.total_opaque_fields, 257);
    assert!(out.opaque_fields_truncated);
    assert_eq!(out.opaque_fields.len(), 256);
    assert_eq!(out.opaque_fields[0].framing.data_len, 100_000);
    assert_eq!(out.opaque_fields[255].framing.subrecord_index, 256);
    let TypedRecordKind::FactV131(fields) = out.fields else {
        panic!()
    };
    assert_eq!(fields.vend.unwrap().raw_u32(), u32::MAX);
}

#[test]
fn fact_legacy_allowlist_and_layout() {
    let observed = [
        40, 45, 47, 53, 54, 55, 56, 57, 58, 59, 60, 63, 67, 71, 73, 74, 75, 76, 77, 81, 83, 84, 87,
        88, 89, 90, 93, 94, 95, 97, 98, 99, 100, 101, 102, 103, 106, 109, 110, 111, 112, 116, 117,
        118, 119, 120, 121, 122, 123, 125, 126, 127, 128, 129, 130,
    ];
    let inspect = |v, body: &[u8]| {
        inspect_single(
            build_record(b"FACT", 0x800, 0, v, body),
            TypedInspectLimits::default(),
        )
    };
    let edid = sub(b"EDID", b"F\0");
    let data = sub(b"DATA", &[0; 4]);
    let core = [edid.clone(), data.clone()].concat();
    for v in 0..=u16::MAX {
        assert_eq!(
            crate::unsupported_version_reason(FourCc(*b"FACT"), v).is_none(),
            v == 131 || observed.contains(&v)
        );
    }
    for v in observed {
        let out = inspect(v, &core).unwrap();
        assert_eq!(out.internal_version, v);
        assert!(matches!(out.fields, TypedRecordKind::FactLegacy(_)));
        for (tag, allowed) in [
            (b"CRGR", v == 126),
            (b"VEND", matches!(v, 111 | 112 | 129)),
            (b"VENC", matches!(v, 127 | 129)),
        ] {
            let result = inspect(v, &[core.clone(), sub(tag, &[1; 4])].concat());
            if allowed {
                result.unwrap();
            } else {
                assert!(
                    matches!(result.unwrap_err().kind,TypedInspectErrorKind::UnsupportedFactLayout{internal_version,tag:t,missing:false} if internal_version==v && t.0==*tag)
                );
            }
        }
    }
    for body in [edid, data] {
        assert!(matches!(
            inspect(40, &body).unwrap_err().kind,
            TypedInspectErrorKind::UnsupportedFactLayout { missing: true, .. }
        ));
    }
    assert!(matches!(
        inspect(124, b"broken").unwrap_err().kind,
        TypedInspectErrorKind::UnsupportedInternalVersion {
            internal_version: 124,
            supported_version: 131,
            supported_versions,
            ..
        } if supported_versions.len() == 56 && supported_versions.contains(&40) && supported_versions.contains(&131) && !supported_versions.contains(&124)
    ));
    assert!(matches!(
        inspect(129, &core.repeat(2)).unwrap_err().kind,
        TypedInspectErrorKind::DuplicateField { .. }
    ));
    assert!(matches!(
        inspect(129, &[core, sub(b"VEND", &[0; 5])].concat())
            .unwrap_err()
            .kind,
        TypedInspectErrorKind::WrongFieldWidth { .. }
    ));
}
