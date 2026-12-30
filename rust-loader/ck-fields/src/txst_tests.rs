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
        b"TXST".as_slice(),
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

fn inspect_txst(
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

use TypedInspectErrorKind::*;
#[path = "txst_legacy_evidence.rs"]
mod evidence;
use evidence::{MATRIX, VERSIONS};

#[test]
fn txst_dispatch_and_header_precedence() {
    assert!(is_supported_typed_record_type(FOURCC_TXST));
    assert_eq!(supported_internal_versions(FOURCC_TXST), VERSIONS);
    for v in 0..=u16::MAX {
        assert_eq!(
            unsupported_version_reason(FOURCC_TXST, v),
            (!VERSIONS.contains(&v)).then_some("txst_internal_version_not_observed")
        );
    }
    for v in [0, 59, 61, 65, 125, 132, u16::MAX] {
        assert!(
            matches!(inspect_txst(build_record(1,RECORD_FLAG_COMPRESSED,v,&[]),Default::default()).unwrap_err().kind,UnsupportedInternalVersion{record_type:FOURCC_TXST,internal_version,supported_version:131,supported_versions} if internal_version==v && supported_versions==VERSIONS)
        );
    }
    for v in VERSIONS {
        for bit in 0..32 {
            let flags = 1u32 << bit;
            let expected = if flags == RECORD_FLAG_COMPRESSED {
                "compressed_txst_not_supported"
            } else {
                "unobserved_txst_flags"
            };
            assert!(
                matches!(inspect_txst(build_record(1,flags,v,&[]),Default::default()).unwrap_err().kind,UnsupportedTxstLayout{tag:FOURCC_TXST,subrecord_index:None,offset:None,reason} if reason==expected)
            );
        }
    }
}

const LAYOUTS: [&str; 16] = [
    "EDID OBND TX00 TX01 TX07 DODT DNAM",
    "EDID OBND DODT DNAM MNAM",
    "EDID OBND TX00 TX01 DODT DNAM",
    "EDID OBND TX00 TX01 TX07 DNAM",
    "EDID OBND TX00 TX07 DODT DNAM",
    "EDID OBND TX00 TX01 TX03 TX07 DODT DNAM",
    "EDID OBND DNAM MNAM",
    "EDID OBND TX00 TX01 TX03 DODT DNAM",
    "EDID OBND TX00 TX01 TX04 DODT DNAM",
    "EDID OBND DNAM",
    "EDID OBND TX00 TX01 TX04 TX07 DODT DNAM",
    "EDID OBND TX00 TX01 TX04 TX02 TX07 DNAM",
    "EDID OBND TX00 DODT DNAM",
    "EDID OBND DODT DNAM",
    "EDID OBND TX00 TX01 TX05 TX07 DODT DNAM",
    "EDID OBND TX00 TX01 TX03 TX07 DNAM",
];
fn parts(order: &str) -> Vec<Vec<u8>> {
    order
        .split_whitespace()
        .map(|t| {
            sub(
                t.as_bytes().try_into().unwrap(),
                match t {
                    "OBND" => &[1; 12],
                    "DNAM" => &[0; 2],
                    "DODT" => &[2; 36],
                    _ => b"\xff\0",
                },
            )
        })
        .collect()
}
fn reject(body: &[u8]) -> TypedInspectErrorKind {
    inspect_txst(build_record(1, 0, 131, body), Default::default())
        .unwrap_err()
        .kind
}
#[test]
fn txst_layouts_and_absolute_framing() {
    for (version, order) in verified_layouts() {
        let p = parts(&order);
        for len in [1, 2, 65535] {
            let mut fields = p.clone();
            for field in &mut fields {
                let tag: &[u8; 4] = field[..4].try_into().unwrap();
                if !matches!(tag, b"OBND" | b"DNAM" | b"DODT") {
                    let mut raw = vec![0xfe; len];
                    raw[len - 1] = 0;
                    *field = sub(tag, &raw);
                }
            }
            let out = inspect_txst(
                build_record(1, 0, version, &fields.concat()),
                Default::default(),
            )
            .unwrap();
            assert_eq!(
                (out.total_subrecords, out.total_opaque_fields),
                (p.len(), 0)
            );
            let f = match out.fields {
                TypedRecordKind::TxstV131(f) if version == 131 => f,
                TypedRecordKind::TxstLegacy(f) if version != 131 => f,
                _ => panic!(),
            };
            assert_eq!(out.internal_version, version);
            assert_eq!(f.raw_fields().len(), p.len());
            let mut offset = 30;
            for (i, (frame, b)) in f.raw_fields().enumerate() {
                assert_eq!(b, &fields[i][6..]);
                assert_eq!(
                    frame,
                    TypedFieldFraming {
                        tag: ck_format::FourCc(fields[i][..4].try_into().unwrap()),
                        offset: TypedFieldOffset::SourceFile(offset),
                        subrecord_index: i,
                        data_len: b.len() as u64,
                        extended_size: false
                    }
                );
                offset += fields[i].len() as u64;
            }
        }
    }
}
#[test]
fn txst_rejects_non_observed_order_missing_and_bad_framing() {
    for order in [
        "OBND DNAM",
        "EDID DNAM",
        "EDID OBND TX06 DNAM",
        "EDID OBND TX00 TX01 TX02 TX04 TX07 DNAM",
        "EDID OBND TX00 TX01 DNAM",
        "EDID OBND DNAM FULL",
        "EDID OBND TX00 DNAM MNAM",
        "EDID OBND TX00 TX01 TX03 TX04 DODT DNAM",
    ] {
        assert!(matches!(
            reject(&parts(order).concat()),
            UnsupportedTxstLayout {
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
    }
    for (order, expected) in [
        ("", FOURCC_EDID),
        ("EDID", FOURCC_OBND),
        ("EDID OBND DODT", FOURCC_DNAM),
    ] {
        assert!(
            matches!(reject(&parts(order).concat()),UnsupportedTxstLayout{tag,reason:"missing_required_field",offset:None,subrecord_index:None} if tag==expected)
        );
    }
    let b = parts(LAYOUTS[0]).concat();
    assert!(matches!(
        reject(&b[..b.len() - 1]),
        MalformedSubrecordFraming { .. }
    ));
}
#[test]
fn txst_repeats_extensions_widths_and_termination() {
    for (version, order) in verified_layouts() {
        let p = parts(&order);
        let reject = |b: &[u8]| {
            inspect_txst(build_record(1, 0, version, b), Default::default())
                .unwrap_err()
                .kind
        };
        for (i, field) in p.iter().enumerate() {
            let t: &[u8; 4] = field[..4].try_into().unwrap();
            let h = 24 + p[..i].concat().len() as u64;
            let mut bad = p.clone();
            bad.insert(i, field.clone());
            assert!(
                matches!(reject(&bad.concat()),DuplicateField{tag,subrecord_index,offset} if tag.0==*t && subrecord_index==i+1 && offset==h+field.len() as u64)
            );
            let mut bad = p.clone();
            bad[i] = xxxx_sub(t, &field[6..]);
            assert!(
                matches!(reject(&bad.concat()),UnsupportedTxstLayout{tag,subrecord_index:Some(j),offset:Some(o),reason:"extended_size_not_supported"} if tag.0==*t && j==i && o==h+10)
            );
            if matches!(t, b"OBND" | b"DNAM" | b"DODT") {
                let width = field.len() - 6;
                for n in [0, width - 1, width + 1] {
                    bad[i] = sub(t, &vec![0; n]);
                    assert!(
                        matches!(reject(&bad.concat()),WrongFieldWidth{tag,subrecord_index,offset,expected,actual} if tag.0==*t && subrecord_index==i && offset==h+6 && expected==width as u64 && actual==n as u64)
                    );
                }
            } else {
                let why = match t {
                    b"EDID" => "invalid_edid_termination",
                    b"MNAM" => "invalid_mnam_termination",
                    _ => "invalid_tx_termination",
                };
                for bytes in [b"".as_slice(), b"x", b"x\0y\0", b"\0\0"] {
                    bad[i] = sub(t, bytes);
                    assert!(
                        matches!(reject(&bad.concat()),UnsupportedTxstLayout{tag,subrecord_index:Some(j),offset:Some(o),reason} if tag.0==*t && j==i && o==h && reason==why)
                    );
                }
            }
        }
    }
}
#[test]
fn txst_exact_input_and_result_limits() {
    let b = parts(LAYOUTS[0]).concat();
    let run = |limits| inspect_txst(build_record(1, 0, 131, &b), limits);
    let TypedRecordKind::TxstV131(f) = run(Default::default()).unwrap().fields else {
        panic!()
    };
    use std::mem::size_of;
    let n = 7 * size_of::<(TypedFieldFraming, Vec<u8>)>() + 2 + 12 + 6 + 36 + 2;
    assert_eq!(f.allocated_bytes(), n);
    let len = b.len() as u64;
    let exact = TypedInspectLimits {
        max_body_bytes: len,
        max_edid_bytes: 2,
        max_subrecords: 7,
        max_opaque_fields: 0,
        max_result_bytes: n,
    };
    run(exact).unwrap();
    assert!(
        matches!(run(TypedInspectLimits{max_body_bytes:len-1,..exact}).unwrap_err().kind,BodyBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==len && budget_bytes==len-1)
    );
    assert!(matches!(
        run(TypedInspectLimits {
            max_edid_bytes: 1,
            ..exact
        })
        .unwrap_err()
        .kind,
        EdidBudgetExceeded {
            requested_bytes: 2,
            budget_bytes: 1
        }
    ));
    assert!(matches!(
        run(TypedInspectLimits {
            max_subrecords: 6,
            ..exact
        })
        .unwrap_err()
        .kind,
        SubrecordCountLimitExceeded { limit: 6, .. }
    ));
    assert!(
        matches!(run(TypedInspectLimits{max_result_bytes:n-1,..exact}).unwrap_err().kind,ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==n && budget_bytes==n-1)
    );
}

fn verified_layouts() -> impl Iterator<Item = (u16, String)> {
    LAYOUTS.into_iter().map(|s| (131, s.to_owned())).chain(
        MATRIX
            .iter()
            .map(|&(v, s, _)| (v, format!("EDID OBND {s}"))),
    )
}
#[test]
fn txst_rejects_all_unobserved_version_layout_combinations() {
    let all: std::collections::BTreeSet<_> = verified_layouts().collect();
    assert_eq!(all.len(), 16 + 43);
    for version in VERSIONS {
        for (_, order) in &all {
            let input = parts(order).concat();
            let out = inspect_txst(build_record(1, 0, version, &input), Default::default());
            if all.contains(&(version, order.clone())) {
                assert!(out.is_ok(), "{version} {order}");
            } else {
                assert!(
                    matches!(out.unwrap_err().kind, UnsupportedTxstLayout { .. }),
                    "{version} {order}"
                );
            }
        }
    }
}
#[test]
fn txst_dodt_presence_is_version_specific() {
    let string = |n: usize, byte: u8| {
        let mut bytes = vec![byte; n];
        bytes[n - 1] = 0;
        bytes
    };
    let fields = [
        sub(b"EDID", &string(18, b'e')),
        sub(b"OBND", &[1; 12]),
        sub(b"TX00", &string(28, b'a')),
        sub(b"TX01", &string(29, b'b')),
        sub(b"TX07", &string(27, b'c')),
        sub(b"DODT", &[2; 36]),
        sub(b"DNAM", &[0; 2]),
    ];
    let complete = fields.concat();
    assert_eq!(complete.len(), 194);
    let mut short = fields.to_vec();
    short.remove(5);
    let short = short.concat();
    for version in [127, 128, 129, 130] {
        let inspect = |b: &[u8]| inspect_txst(build_record(1, 0, version, b), Default::default());
        let TypedRecordKind::TxstLegacy(decoded) = inspect(&complete).unwrap().fields else {
            panic!()
        };
        let mut offset = 24;
        assert_eq!(decoded.raw_fields().len(), 7);
        for ((framing, raw), field) in decoded.raw_fields().zip(&fields) {
            assert_eq!(framing.tag.0.as_slice(), &field[..4]);
            assert_eq!(framing.offset, TypedFieldOffset::SourceFile(offset + 6));
            assert_eq!(raw, &field[6..]);
            offset += field.len() as u64;
        }
        assert_eq!(decoded.raw(b"DODT"), Some([2; 36].as_slice()));
        if matches!(version, 127 | 129) {
            assert!(matches!(
                inspect(&short).unwrap_err().kind,
                UnsupportedTxstLayout {
                    tag: FOURCC_DNAM,
                    subrecord_index: Some(5),
                    reason: "unexpected_subrecord_order",
                    ..
                }
            ));
        } else {
            let TypedRecordKind::TxstLegacy(decoded) = inspect(&short).unwrap().fields else {
                panic!()
            };
            assert_eq!(decoded.raw_fields().len(), 6);
            assert_eq!(decoded.raw(b"DODT"), None);
        }
    }
}
#[test]
fn txst_nine_field_legacy_exact_result_budget() {
    let b = parts("EDID OBND TX00 TX01 TX03 TX04 TX05 TX07 DNAM").concat();
    let run = |limits| inspect_txst(build_record(1, 0, 126, &b), limits);
    let TypedRecordKind::TxstLegacy(fields) = run(Default::default()).unwrap().fields else {
        panic!()
    };
    let needed = 9 * std::mem::size_of::<(TypedFieldFraming, Vec<u8>)>() + 28;
    assert_eq!(fields.allocated_bytes(), needed);
    let exact = TypedInspectLimits {
        max_result_bytes: needed,
        max_subrecords: 9,
        ..Default::default()
    };
    run(exact).unwrap();
    assert!(
        matches!(run(TypedInspectLimits{max_result_bytes:needed-1,..exact}).unwrap_err().kind,ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==needed && budget_bytes==needed-1)
    );
    assert!(matches!(
        run(TypedInspectLimits {
            max_subrecords: 8,
            ..exact
        })
        .unwrap_err()
        .kind,
        SubrecordCountLimitExceeded { limit: 8, .. }
    ));
}

#[test]
fn txst_legacy_incomplete_and_corrupt_payloads() {
    for &(version, suffix, _) in MATRIX {
        let order = format!("EDID OBND {suffix}");
        let parts = parts(&order);
        let complete = parts.concat();
        assert!(matches!(
            inspect_txst(
                build_record(1, 0, version, &complete[..complete.len() - 1]),
                Default::default()
            )
            .unwrap_err()
            .kind,
            MalformedSubrecordFraming { .. }
        ));
        for len in 0..parts.len() {
            let prefix = order
                .split_whitespace()
                .take(len)
                .collect::<Vec<_>>()
                .join(" ");
            if MATRIX
                .iter()
                .any(|&(v, s, _)| v == version && format!("EDID OBND {s}") == prefix)
            {
                continue;
            }
            let e = inspect_txst(
                build_record(1, 0, version, &parts[..len].concat()),
                Default::default(),
            )
            .unwrap_err();
            let UnsupportedTxstLayout {
                tag,
                subrecord_index: None,
                offset: None,
                reason: "missing_required_field",
            } = e.kind
            else {
                panic!("{e:?}")
            };
            assert!(MATRIX
                .iter()
                .filter(|&&(v, _, _)| v == version)
                .any(|&(_, s, _)| {
                    let order = format!("EDID OBND {s}");
                    let tags = order.split_whitespace().collect::<Vec<_>>();
                    tags.iter().take(len).copied().collect::<Vec<_>>().join(" ") == prefix
                        && tags.get(len).is_some_and(|t| t.as_bytes() == tag.0)
                }));
        }
    }
}
