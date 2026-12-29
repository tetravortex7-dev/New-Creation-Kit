use std::io::Write;
use std::mem::size_of;

use ck_format::{
    parse_record_header, ByteSpan, FourCc, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE,
};
use ck_io::{MemorySource, SourceGeneration};
use flate2::write::ZlibEncoder;
use flate2::Compression;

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
        b"STAT".as_slice(),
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

fn compress_body(body: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(body).unwrap();
    let stream = encoder.finish().unwrap();
    [&(body.len() as u32).to_le_bytes(), stream.as_slice()].concat()
}

fn inspect_stat(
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

fn valid_stat_body(edid: &[u8], seed: u8, extra: usize) -> Vec<u8> {
    [
        sub(b"EDID", edid),
        sub(b"VMAD", &[]).repeat(extra),
        sub(b"OBND", &[seed; 12]),
        sub(b"MODL", b"\xff\0"),
        sub(b"DNAM", &[seed; 16]),
    ]
    .concat()
}
fn inspect(body: &[u8]) -> Result<TypedRecordInspectOutput, TypedInspectError> {
    inspect_stat(build_record(0x810, 0, 131, body), Default::default())
}
#[test]
fn stat_framing_and_opaque_truncation() {
    let body = valid_stat_body(b"X\0", 5, MAX_TYPED_OPAQUE_FIELDS + 1);
    for compressed in [false, true] {
        let out = if compressed {
            inspect_stat(
                build_record(0x810, RECORD_FLAG_COMPRESSED, 131, &compress_body(&body)),
                Default::default(),
            )
        } else {
            inspect(&body)
        }
        .unwrap();
        assert_eq!(out.is_compressed, compressed);
        assert_eq!(out.total_opaque_fields, 257);
        assert!(out.opaque_fields_truncated);
        assert_eq!(out.opaque_fields.len(), 256);
        let TypedRecordKind::StatV131(fields) = out.fields else {
            panic!()
        };
        let space = |off| {
            if compressed {
                TypedFieldOffset::DecodedBody(off)
            } else {
                TypedFieldOffset::SourceFile(RECORD_HEADER_SIZE + off)
            }
        };
        assert_eq!(fields.edid().unwrap().framing.offset, space(6));
        let start = 8 + 257 * 6;
        assert_eq!(fields.obnd().framing.offset, space(start + 6));
        assert_eq!(fields.modl().unwrap().framing.offset, space(start + 24));
        assert_eq!(fields.modl().unwrap().raw_bytes(), b"\xff\0");
        assert_eq!(fields.dnam().framing.offset, space(start + 32));
    }
    let mut model = vec![0xff; u16::MAX as usize];
    *model.last_mut().unwrap() = 0;
    inspect(
        &[
            sub(b"OBND", &[0; 12]),
            sub(b"MODL", &model),
            xxxx_sub(b"VMAD", &[0; 5]),
            sub(b"DNAM", &[0; 16]),
        ]
        .concat(),
    )
    .unwrap();
}
#[test]
fn stat_only_131_before_decode() {
    assert_eq!(supported_internal_versions(FOURCC_STAT), &[131]);
    for version in [0, 109, 125, 130, 132, u16::MAX] {
        let err = inspect_stat(
            build_record(0x810, RECORD_FLAG_COMPRESSED, version, b"bad"),
            Default::default(),
        )
        .unwrap_err();
        assert_eq!(
            err.kind,
            TypedInspectErrorKind::UnsupportedInternalVersion {
                record_type: FOURCC_STAT,
                internal_version: version,
                supported_version: 131,
                supported_versions: &[131]
            }
        );
    }
}
#[test]
fn stat_strict_layout() {
    let tags = [b"EDID", b"OBND", b"MODL", b"DNAM"];
    let data: [&[u8]; 4] = [b"E\0", &[0; 12], b"M\0", &[0; 16]];
    let parts = std::array::from_fn::<_, 4, _>(|i| sub(tags[i], data[i]));
    let error = |parts: &[Vec<u8>]| inspect(&parts.concat()).unwrap_err().kind;
    let layout = |parts: &[Vec<u8>], expected: &[u8; 4], why: &str| {
        assert!(
            matches!(error(parts),TypedInspectErrorKind::UnsupportedStatLayout{tag,reason,..} if tag==FourCc(*expected)&&reason==why)
        );
    };
    for i in 0..4 {
        let mut bad = parts.to_vec();
        bad.insert(i, parts[i].clone());
        assert!(
            matches!(error(&bad),TypedInspectErrorKind::DuplicateField{tag,subrecord_index,..} if tag==FourCc(*tags[i])&&subrecord_index==i+1)
        );
        let mut bad = parts.clone();
        bad[i] = xxxx_sub(tags[i], data[i]);
        layout(&bad, tags[i], "extended_size_not_supported");
        if i % 2 == 0 {
            for bytes in [b"".as_slice(), b"X", b"A\0B\0", b"A\0\0"] {
                bad[i] = sub(tags[i], bytes);
                layout(
                    &bad,
                    tags[i],
                    if i == 0 {
                        "invalid_edid_termination"
                    } else {
                        "invalid_modl_termination"
                    },
                );
            }
        } else {
            let n = data[i].len();
            for len in [0, n - 1, n + 1] {
                bad[i] = sub(tags[i], &vec![0; len]);
                assert!(
                    matches!(error(&bad),TypedInspectErrorKind::WrongFieldWidth{tag,expected,actual,..} if tag==FourCc(*tags[i])&&expected==n as u64&&actual==len as u64)
                );
            }
            let mut missing = parts.to_vec();
            missing.remove(i);
            layout(&missing, tags[i], "missing_required_field");
        }
    }
    for (i, j) in [(0, 1), (1, 2), (2, 3), (1, 3)] {
        let mut bad = parts.clone();
        bad.swap(i, j);
        assert!(matches!(
            error(&bad),
            TypedInspectErrorKind::UnsupportedStatLayout {
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
    }
    let mut bad = parts.to_vec();
    bad.insert(0, sub(b"VMAD", &[]));
    layout(&bad, b"EDID", "unexpected_subrecord_order");
    assert!(matches!(
        inspect(b"EDI").unwrap_err().kind,
        TypedInspectErrorKind::MalformedSubrecordFraming { .. }
    ));
}
#[test]
fn stat_budgets_remain_bounded() {
    let body = valid_stat_body(b"BudgetStat\0", 9, 2);
    let out = inspect_stat(
        build_record(0x810, 0, 131, &body),
        TypedInspectLimits::default(),
    )
    .unwrap();
    let TypedRecordKind::StatV131(fields) = out.fields else {
        panic!()
    };
    let exact =
        fields.allocated_bytes() + out.opaque_fields.capacity() * size_of::<TypedOpaqueField>();

    let mut exact_limits = TypedInspectLimits::default();
    exact_limits.max_result_bytes = exact;
    inspect_stat(build_record(0x810, 0, 131, &body), exact_limits).unwrap();

    exact_limits.max_result_bytes = exact - 1;
    let err = inspect_stat(build_record(0x810, 0, 131, &body), exact_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::ResultBudgetExceeded {
            requested_bytes: exact,
            budget_bytes: exact - 1,
        }
    );

    let mut edid_limits = TypedInspectLimits::default();
    edid_limits.max_edid_bytes = 10;
    let err = inspect_stat(build_record(0x810, 0, 131, &body), edid_limits).unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::EdidBudgetExceeded {
            requested_bytes: 11,
            budget_bytes: 10,
        }
    );

    let mut at_cap = body.clone();
    at_cap.extend(xxxx_sub(
        b"VMAD",
        &vec![0; MAX_TYPED_BODY_BYTES as usize - body.len() - 16],
    ));
    assert_eq!(
        inspect(&at_cap).unwrap().decoded_body_bytes,
        MAX_TYPED_BODY_BYTES
    );
    inspect_stat(
        build_record(0x810, RECORD_FLAG_COMPRESSED, 131, &compress_body(&at_cap)),
        Default::default(),
    )
    .unwrap();
    let over_1m_plain = xxxx_sub(b"VMAD", &vec![0u8; MAX_TYPED_BODY_BYTES as usize - 15]);
    assert_eq!(over_1m_plain.len() as u64, MAX_TYPED_BODY_BYTES + 1);
    let err = inspect_stat(
        build_record(0x811, 0, 131, &over_1m_plain),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: MAX_TYPED_BODY_BYTES + 1,
            budget_bytes: MAX_TYPED_BODY_BYTES,
        }
    );

    let over_1m_comp = compress_body(&over_1m_plain);
    assert!((over_1m_comp.len() as u64) < MAX_TYPED_BODY_BYTES);
    let err = inspect_stat(
        build_record(0x812, RECORD_FLAG_COMPRESSED, 131, &over_1m_comp),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::BodyBudgetExceeded {
            requested_bytes: MAX_TYPED_BODY_BYTES + 1,
            budget_bytes: MAX_TYPED_BODY_BYTES,
        }
    );

    let mut too_many = valid_stat_body(b"Many\0", 1, 0);
    let need = MAX_TYPED_SUBRECORDS - 4;
    too_many.extend(sub(b"FULL", &[]).repeat(need));
    assert_eq!(
        inspect(&too_many).unwrap().total_subrecords,
        MAX_TYPED_SUBRECORDS
    );
    too_many.extend(sub(b"FULL", &[]));
    let err = inspect_stat(
        build_record(0x813, 0, 131, &too_many),
        TypedInspectLimits::default(),
    )
    .unwrap_err();
    assert_eq!(
        err.kind,
        TypedInspectErrorKind::SubrecordCountLimitExceeded {
            limit: MAX_TYPED_SUBRECORDS,
        }
    );
}
