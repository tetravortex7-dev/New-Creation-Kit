use std::io::Write;
use std::mem::size_of;

use ck_format::{parse_record_header, ByteSpan, RECORD_FLAG_COMPRESSED, RECORD_HEADER_SIZE};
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
        b"ACTI".as_slice(),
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

fn inspect_acti(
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

const TAGS: [&[u8; 4]; 7] = [
    b"EDID", b"OBND", b"MODL", b"PNAM", b"SNAM", b"VNAM", b"FNAM",
];
const BYTES: [&[u8]; 7] = [
    b"X\0", &[1; 12], b"\xff\0", &[2; 4], &[3; 4], &[4; 4], &[5; 2],
];
#[test]
fn acti_physical_header_gate_precedes_decompression() {
    let expected = [
        54, 55, 63, 76, 77, 78, 81, 86, 99, 100, 105, 106, 109, 110, 111, 112, 116, 118, 119, 120,
        122, 124, 126, 127, 128, 129, 130, 131,
    ];
    assert_eq!(supported_internal_versions(FOURCC_ACTI), &expected);
    for v in 0..=u16::MAX {
        assert_eq!(
            unsupported_version_reason(FOURCC_ACTI, v).is_none(),
            expected.contains(&v)
        );
    }
    for v in [0, 53, 56, 80, 101, 115, 121, 123, 125, 132, u16::MAX] {
        assert!(
            matches!(inspect_acti(build_record(1,RECORD_FLAG_COMPRESSED,v,&[]),Default::default()).unwrap_err().kind, TypedInspectErrorKind::UnsupportedInternalVersion{record_type:FOURCC_ACTI,internal_version,supported_versions,..} if internal_version==v && supported_versions==expected)
        );
    }
}
#[test]
fn acti_invalid_individual_tags_width_order_cardinality_termination_and_extended() {
    for version in [54, 126, 130, 131] {
        let inspect =
            |body: &[u8]| inspect_acti(build_record(0x810, 0, version, body), Default::default());
        for opt in [4, 5] {
            let indices = [0, 1, 2, 3, opt, 6];
            let full = || indices.map(|i| sub(TAGS[i], BYTES[i])).to_vec();
            for (n, i) in indices.into_iter().enumerate() {
                let tag = TAGS[i];
                let mut p = full();
                p.insert(n + 1, sub(tag, BYTES[i]));
                assert!(
                    matches!(inspect(&p.concat()).unwrap_err().kind,TypedInspectErrorKind::DuplicateField{tag:t,subrecord_index,..} if t.0==*tag && subrecord_index==n+1)
                );
                let mut p = full();
                p[n] = xxxx_sub(tag, BYTES[i]);
                assert!(
                    matches!(inspect(&p.concat()).unwrap_err().kind,TypedInspectErrorKind::UnsupportedActiLayout{tag:t,reason:"extended_size_not_supported",subrecord_index:Some(ix),..} if t.0==*tag && ix==n)
                );
                if matches!(i, 0 | 2) {
                    for bad in [&[][..], b"ab", b"a\0b\0"] {
                        let mut p = full();
                        p[n] = sub(tag, bad);
                        assert!(
                            matches!(inspect(&p.concat()).unwrap_err().kind,TypedInspectErrorKind::UnsupportedActiLayout{tag:t,reason,..} if t.0==*tag && reason==if i==0 {"invalid_edid_termination"}else{"invalid_modl_termination"})
                        );
                    }
                } else {
                    for len in [BYTES[i].len() - 1, BYTES[i].len() + 1] {
                        let mut p = full();
                        p[n] = sub(tag, &vec![0; len]);
                        assert!(
                            matches!(inspect(&p.concat()).unwrap_err().kind,TypedInspectErrorKind::WrongFieldWidth{tag:t,expected,actual,..} if t.0==*tag && actual==len as u64 && expected==BYTES[i].len() as u64)
                        );
                    }
                }
                if n < 5 {
                    let mut p = full();
                    p.swap(n, n + 1);
                    assert!(matches!(
                        inspect(&p.concat()).unwrap_err().kind,
                        TypedInspectErrorKind::UnsupportedActiLayout {
                            reason: "unexpected_subrecord_order",
                            ..
                        }
                    ));
                }
                if matches!(i, 1 | 3 | 6) || (version != 131 && i == 0) {
                    let mut p = full();
                    p.remove(n);
                    assert!(
                        matches!(inspect(&p.concat()).unwrap_err().kind,TypedInspectErrorKind::UnsupportedActiLayout{tag:t,subrecord_index:None,offset:None,reason:"missing_required_field"} if t.0==*tag)
                    );
                }
            }
            let mut p = full();
            p.insert(5, sub(TAGS[9 - opt], BYTES[9 - opt]));
            assert!(matches!(
                inspect(&p.concat()).unwrap_err().kind,
                TypedInspectErrorKind::UnsupportedActiLayout {
                    reason: "unobserved_snam_vnam_combination",
                    ..
                }
            ));
            let mut p = full();
            p.insert(0, sub(b"FULL", b""));
            assert!(matches!(
                inspect(&p.concat()).unwrap_err().kind,
                TypedInspectErrorKind::UnsupportedActiLayout {
                    tag: FOURCC_EDID,
                    reason: "unexpected_subrecord_order",
                    ..
                }
            ));
            let mut b = full().concat();
            b.pop();
            assert!(inspect(&b).is_err());
        }
    }
}
#[test]
fn acti_optional_inputs_opaque_framing_and_exact_allocation() {
    for mask in 0u32..16 {
        if mask & 12 == 12 {
            continue;
        }
        let keep = [
            mask & 1 != 0,
            true,
            mask & 2 != 0,
            true,
            mask & 4 != 0,
            mask & 8 != 0,
            true,
        ];
        let mut p: Vec<_> = (0..7)
            .filter(|&i| keep[i])
            .map(|i| sub(TAGS[i], BYTES[i]))
            .collect();
        p.insert(1, xxxx_sub(b"FULL", b"abc"));
        p.push(sub(b"VMAD", b"x"));
        let body = p.concat();
        for compressed in [false, true] {
            let record = build_record(
                1,
                if compressed {
                    RECORD_FLAG_COMPRESSED
                } else {
                    0
                },
                131,
                &if compressed {
                    compress_body(&body)
                } else {
                    body.clone()
                },
            );
            let limits = TypedInspectLimits {
                max_opaque_fields: 1,
                ..Default::default()
            };
            let out = inspect_acti(record.clone(), limits).unwrap();
            let TypedRecordKind::ActiV131(f) = out.fields else {
                panic!()
            };
            let parts = [
                f.edid().map(|x| (x.framing, x.raw_bytes())),
                Some((f.obnd().framing, f.obnd().raw_bytes())),
                f.modl().map(|x| (x.framing, x.raw_bytes())),
                Some((f.pnam().framing, f.pnam().raw_bytes())),
                f.snam().map(|x| (x.framing, x.raw_bytes())),
                f.vnam().map(|x| (x.framing, x.raw_bytes())),
                Some((f.fnam().framing, f.fnam().raw_bytes())),
            ];
            for (i, part) in parts.into_iter().enumerate() {
                assert_eq!(part.is_some(), keep[i]);
                if let Some((framing, bytes)) = part {
                    assert_eq!(bytes, BYTES[i]);
                    let o = p[..framing.subrecord_index]
                        .iter()
                        .map(Vec::len)
                        .sum::<usize>() as u64
                        + 6;
                    assert_eq!(
                        framing.offset,
                        if compressed {
                            TypedFieldOffset::DecodedBody(o)
                        } else {
                            TypedFieldOffset::SourceFile(o + 24)
                        }
                    );
                }
            }
            assert_eq!(out.total_opaque_fields, 2);
            assert!(out.opaque_fields_truncated && out.opaque_fields[0].framing.extended_size);
            let exact =
                f.allocated_bytes() + out.opaque_fields.capacity() * size_of::<TypedOpaqueField>();
            inspect_acti(
                record.clone(),
                TypedInspectLimits {
                    max_result_bytes: exact,
                    ..limits
                },
            )
            .unwrap();
            assert!(
                matches!(inspect_acti(record,TypedInspectLimits{max_result_bytes:exact-1,..limits}).unwrap_err().kind,TypedInspectErrorKind::ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==exact && budget_bytes==exact-1)
            );
        }
    }
}
#[test]
fn acti_budgets_body_count_edid_and_long_normal_model() {
    let mut parts = [0, 1, 2, 3, 4, 6].map(|i| sub(TAGS[i], BYTES[i]));
    let mut long = vec![0xff; u16::MAX as usize];
    *long.last_mut().unwrap() = 0;
    parts[2] = sub(b"MODL", &long);
    let rec = build_record(1, 0, 131, &parts.concat());
    let limits = TypedInspectLimits::default();
    let out = inspect_acti(rec.clone(), limits).unwrap();
    assert_eq!(out.total_subrecords, 6);
    for (l, n) in [
        (
            TypedInspectLimits {
                max_edid_bytes: 1,
                ..limits
            },
            0,
        ),
        (
            TypedInspectLimits {
                max_subrecords: 5,
                ..limits
            },
            1,
        ),
        (
            TypedInspectLimits {
                max_body_bytes: 100,
                ..limits
            },
            2,
        ),
    ] {
        let err = inspect_acti(rec.clone(), l).unwrap_err().kind;
        assert!(matches!(
            (err, n),
            (
                TypedInspectErrorKind::EdidBudgetExceeded {
                    requested_bytes: 2,
                    budget_bytes: 1
                },
                0
            ) | (
                TypedInspectErrorKind::SubrecordCountLimitExceeded { limit: 5 },
                1
            ) | (
                TypedInspectErrorKind::BodyBudgetExceeded {
                    budget_bytes: 100,
                    ..
                },
                2
            )
        ));
    }
}

#[test]
fn acti_legacy_physical_gate_and_required_edid_four_shapes_exact_budget() {
    for &v in &ACTI_SUPPORTED_INTERNAL_VERSIONS[..27] {
        for optional in [vec![], vec![2], vec![2, 4], vec![2, 5], vec![4], vec![5]] {
            let p: Vec<u8> = (0..7)
                .filter(|i| matches!(i, 0 | 1 | 3 | 6) || optional.contains(i))
                .flat_map(|i| sub(TAGS[i], BYTES[i]))
                .collect();
            let rec = build_record(1, 0, v, &p);
            let out = inspect_acti(rec.clone(), Default::default());
            if matches!(optional.as_slice(), [4] | [5]) {
                assert!(matches!(
                    out.unwrap_err().kind,
                    TypedInspectErrorKind::UnsupportedActiLayout {
                        reason: "legacy_snam_vnam_without_modl",
                        ..
                    }
                ));
                continue;
            }
            let out = out.unwrap();
            assert_eq!(out.internal_version, v);
            let TypedRecordKind::ActiLegacy(f) = out.fields else {
                panic!()
            };
            assert_eq!(f.edid().unwrap().raw_bytes(), BYTES[0]);
            let exact = f.allocated_bytes();
            inspect_acti(
                rec.clone(),
                TypedInspectLimits {
                    max_result_bytes: exact,
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(
                matches!(inspect_acti(rec,TypedInspectLimits{max_result_bytes:exact-1,..Default::default()}).unwrap_err().kind,TypedInspectErrorKind::ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==exact && budget_bytes==exact-1)
            );
        }
    }
}
