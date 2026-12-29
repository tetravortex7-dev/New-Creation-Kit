use ck_format::{parse_record_header, ByteSpan, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE};
use ck_io::{MemorySource, SourceGeneration};

use crate::*;

fn sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(data.len() as u16).to_le_bytes(), data].concat()
}

fn xxxx_sub(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        b"XXXX".as_slice(),
        &4u16.to_le_bytes(),
        &(data.len() as u32).to_le_bytes(),
        tag.as_slice(),
        &0u16.to_le_bytes(),
        data,
    ]
    .concat()
}

fn build_record(form_id: u32, flags: u32, internal_version: u16, payload: &[u8]) -> Vec<u8> {
    [
        b"DEBR".as_slice(),
        &(payload.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &form_id.to_le_bytes(),
        &[0u8; 4],
        &internal_version.to_le_bytes(),
        &[0u8; 2],
        payload,
    ]
    .concat()
}

fn inspect_debr(
    raw_record: Vec<u8>,
    limits: TypedInspectLimits,
) -> Result<TypedRecordInspectOutput, TypedInspectError> {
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

fn parts_40_68() -> Vec<Vec<u8>> {
    vec![
        sub(b"EDID", b"DebrisTest01\0"),
        sub(b"DATA", &[1; DEBR_DATA_LEN_40]),
        sub(b"MODT", &[2; DEBR_MODT_LEN_68]),
    ]
}

fn inspect(b: &[u8]) -> Result<TypedRecordInspectOutput, TypedInspectErrorKind> {
    inspect_debr(build_record(1, 0, 131, b), Default::default()).map_err(|e| e.kind)
}

#[test]
fn debr_malformed_layouts() {
    let p = parts_40_68();
    assert!(matches!(
        inspect(&[]),
        Err(TypedInspectErrorKind::UnsupportedDebrLayout {
            tag: FOURCC_EDID,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        })
    ));
    assert!(matches!(
        inspect(&p[0]),
        Err(TypedInspectErrorKind::UnsupportedDebrLayout {
            tag: FOURCC_DATA,
            subrecord_index: None,
            offset: None,
            reason: "missing_required_field",
        })
    ));
    assert!(matches!(
        inspect(&[p[0].clone(), p[1].clone()].concat()),
        Err(TypedInspectErrorKind::UnsupportedDebrLayout {
            tag: FOURCC_DATA,
            subrecord_index: Some(1),
            offset: Some(_),
            reason: "expected_modt",
        })
    ));
    assert!(matches!(
        inspect(&[p[0].clone(), p[2].clone()].concat()),
        Err(TypedInspectErrorKind::UnsupportedDebrLayout {
            tag: FOURCC_MODT,
            subrecord_index: Some(1),
            offset: Some(_),
            reason: "expected_data",
        })
    ));
    for i in 0..3 {
        let mut q = p.clone();
        q.remove(i);
        assert!(inspect(&q.concat()).is_err());
        let mut q = p.clone();
        q.insert(i, p[i].clone());
        assert!(inspect(&q.concat()).is_err());
        let mut q = p.clone();
        q.swap(i, (i + 1) % 3);
        assert!(inspect(&q.concat()).is_err());
        let mut q = p.clone();
        q[i] = xxxx_sub(p[i][..4].try_into().unwrap(), &p[i][6..]);
        assert!(matches!(
            inspect(&q.concat()),
            Err(TypedInspectErrorKind::UnsupportedDebrLayout {
                reason: "extended_size_not_supported",
                ..
            })
        ));
    }
    assert!(matches!(
        inspect(&[p.concat(), sub(b"EDID", b"Dup\0")].concat()),
        Err(TypedInspectErrorKind::DuplicateField {
            tag: FOURCC_EDID,
            subrecord_index: 3,
            ..
        })
    ));
    for bad_edid in [b"".as_slice(), b"x", b"a\0b\0", b"x\0\0"] {
        let mut q = p.clone();
        q[0] = sub(b"EDID", bad_edid);
        assert!(matches!(
            inspect(&q.concat()),
            Err(TypedInspectErrorKind::UnsupportedDebrLayout {
                tag: FOURCC_EDID,
                subrecord_index: Some(0),
                reason: "invalid_edid_termination",
                ..
            })
        ));
    }
    for bad_data_len in [0, 1, 32, 34, 39, 41, 68, 80] {
        let mut q = p.clone();
        q[1] = sub(b"DATA", &vec![0; bad_data_len]);
        assert!(matches!(
            inspect(&q.concat()),
            Err(TypedInspectErrorKind::WrongFieldWidth {
                tag: FOURCC_DATA,
                subrecord_index: 1,
                expected: 33,
                actual,
                ..
            }) if actual == bad_data_len as u64
        ));
    }
    for (data_len, bad_modt_len, expected_modt) in [
        (DEBR_DATA_LEN_40, DEBR_MODT_LEN_80, DEBR_MODT_LEN_68),
        (DEBR_DATA_LEN_33, DEBR_MODT_LEN_68, DEBR_MODT_LEN_80),
        (DEBR_DATA_LEN_40, 0, DEBR_MODT_LEN_68),
        (DEBR_DATA_LEN_40, 67, DEBR_MODT_LEN_68),
        (DEBR_DATA_LEN_40, 69, DEBR_MODT_LEN_68),
        (DEBR_DATA_LEN_33, 79, DEBR_MODT_LEN_80),
        (DEBR_DATA_LEN_33, 81, DEBR_MODT_LEN_80),
    ] {
        let b = [
            sub(b"EDID", b"Mismatch\0"),
            sub(b"DATA", &vec![1; data_len]),
            sub(b"MODT", &vec![2; bad_modt_len]),
        ]
        .concat();
        assert!(matches!(
            inspect(&b),
            Err(TypedInspectErrorKind::WrongFieldWidth {
                tag: FOURCC_MODT,
                subrecord_index: 2,
                expected,
                actual,
                ..
            }) if expected == expected_modt as u64 && actual == bad_modt_len as u64
        ));
    }
    for (i, b) in [
        (0, sub(b"FULL", &[])),
        (2, sub(b"FULL", &[])),
        (3, xxxx_sub(b"FULL", &[])),
    ] {
        let mut q = p.clone();
        q.insert(i, b);
        assert!(inspect(&q.concat()).is_err());
    }
    let mut truncated = p.concat();
    truncated.pop();
    assert!(matches!(
        inspect(&truncated),
        Err(TypedInspectErrorKind::MalformedSubrecordFraming { .. })
    ));
}

#[test]
fn debr_header_limits_raw_pairs_and_budget() {
    assert_eq!(supported_internal_versions(FOURCC_DEBR), [131]);
    for v in [0, 71, 126, 130, 132, u16::MAX] {
        assert!(matches!(
            inspect_debr(
                build_record(1, RECORD_FLAG_COMPRESSED, v, &[]),
                Default::default()
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_DEBR,
                internal_version,
                supported_version: 131,
                supported_versions,
            } if internal_version == v && supported_versions == [131]
        ));
    }
    for (f, want) in [
        (RECORD_FLAG_COMPRESSED, "compressed_debr_not_supported"),
        (
            RECORD_FLAG_COMPRESSED | 0x10,
            "compressed_debr_not_supported",
        ),
        (1, "unobserved_debr_flags"),
        (0x10, "unobserved_debr_flags"),
        (0x400, "unobserved_debr_flags"),
        (0x4000000, "unobserved_debr_flags"),
    ] {
        assert!(matches!(
            inspect_debr(build_record(1, f, 131, &[]), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::UnsupportedDebrLayout {
                tag: FOURCC_DEBR,
                subrecord_index: None,
                offset: None,
                reason,
            } if reason == want
        ));
    }

    for edid in [
        b"\0".as_slice(),
        b"\xff\0".as_slice(),
        b"SyntheticLongDebrisEditorIdBeyondTwentyBytes\0".as_slice(),
    ] {
        let b = [
            sub(b"EDID", edid),
            sub(b"DATA", &[0x11; DEBR_DATA_LEN_33]),
            sub(b"MODT", &[0x22; DEBR_MODT_LEN_80]),
        ]
        .concat();
        let out = inspect(&b).unwrap();
        let TypedRecordKind::DebrV131(f) = out.fields else {
            panic!()
        };
        assert_eq!(f.edid().raw_bytes(), edid);
        assert_eq!(f.pairs().len(), 1);
        assert_eq!(f.pairs()[0].data.raw_bytes(), &[0x11; DEBR_DATA_LEN_33]);
        assert_eq!(f.pairs()[0].modt.raw_bytes(), &[0x22; DEBR_MODT_LEN_80]);
    }

    let pair_a = [
        sub(b"DATA", &[0xA1; DEBR_DATA_LEN_40]),
        sub(b"MODT", &[0xB2; DEBR_MODT_LEN_68]),
    ]
    .concat();
    let pair_b = [
        sub(b"DATA", &[0xC3; DEBR_DATA_LEN_33]),
        sub(b"MODT", &[0xD4; DEBR_MODT_LEN_80]),
    ]
    .concat();
    let mut b = [sub(b"EDID", b"E\0"), sub(b"FULL", &[9; 4])].concat();
    for i in 0..12 {
        b.extend(if i % 2 == 0 { &pair_a } else { &pair_b });
    }
    let out = inspect(&b).unwrap();
    let TypedRecordKind::DebrV131(v) = out.fields else {
        panic!()
    };
    assert_eq!(v.pairs().len(), 12);
    assert_eq!(v.pairs()[0].data.raw_bytes(), &[0xA1; DEBR_DATA_LEN_40]);
    assert_eq!(v.pairs()[0].modt.raw_bytes(), &[0xB2; DEBR_MODT_LEN_68]);
    assert_eq!(v.pairs()[11].data.raw_bytes(), &[0xC3; DEBR_DATA_LEN_33]);
    assert_eq!(v.pairs()[11].modt.raw_bytes(), &[0xD4; DEBR_MODT_LEN_80]);
    assert_eq!(
        v.pairs()[0].data.framing.offset,
        TypedFieldOffset::SourceFile(24 + 8 + 10 + 6)
    );
    assert_eq!(
        v.pairs()[0].modt.framing.offset,
        TypedFieldOffset::SourceFile(24 + 8 + 10 + 6 + 40 + 6)
    );

    let n = v.allocated_bytes() + std::mem::size_of::<TypedOpaqueField>();
    let run = |max_result_bytes| {
        inspect_debr(
            build_record(1, 0, 131, &b),
            TypedInspectLimits {
                max_result_bytes,
                ..Default::default()
            },
        )
    };
    run(n).unwrap();
    assert!(matches!(
        run(n - 1).unwrap_err().kind,
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes,
            budget_bytes,
        } if requested_bytes == n && budget_bytes == n - 1
    ));
}

#[test]
fn debr_body_edid_subrecord_and_opaque_limits() {
    let b = [
        parts_40_68().concat(),
        sub(b"FULL", &[]).repeat(MAX_TYPED_OPAQUE_FIELDS + 1),
    ]
    .concat();
    let exact = TypedInspectLimits {
        max_body_bytes: b.len() as u64,
        max_subrecords: 3 + MAX_TYPED_OPAQUE_FIELDS + 1,
        max_edid_bytes: 13,
        ..Default::default()
    };
    let run = |limits| inspect_debr(build_record(1, 0, 131, &b), limits);
    let out = run(exact).unwrap();
    assert!(out.opaque_fields_truncated);
    assert_eq!(out.total_opaque_fields, MAX_TYPED_OPAQUE_FIELDS + 1);
    assert_eq!(out.opaque_fields.len(), MAX_TYPED_OPAQUE_FIELDS);
    for limits in [
        TypedInspectLimits {
            max_body_bytes: exact.max_body_bytes - 1,
            ..exact
        },
        TypedInspectLimits {
            max_subrecords: exact.max_subrecords - 1,
            ..exact
        },
        TypedInspectLimits {
            max_edid_bytes: 12,
            ..exact
        },
    ] {
        assert!(run(limits).is_err());
    }
}
