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
        b"SOUN".as_slice(),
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

fn inspect_soun(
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

#[path = "soun_legacy_evidence.rs"]
mod legacy;
use legacy::{MATRIX, VERSIONS};
use TypedInspectErrorKind::*;

#[test]
fn soun_dispatch_and_header_precedence() {
    assert!(is_supported_typed_record_type(FOURCC_SOUN));
    assert_eq!(supported_internal_versions(FOURCC_SOUN), VERSIONS);
    assert_eq!(VERSIONS.len(), 27);
    assert_eq!(MATRIX.len(), 34);
    assert_eq!(MATRIX.iter().map(|&(_, _, c)| c).sum::<usize>(), 217);
    for v in 0..=u16::MAX {
        assert_eq!(
            unsupported_version_reason(FOURCC_SOUN, v),
            (!VERSIONS.contains(&v)).then_some("soun_internal_version_not_observed")
        );
    }
    for v in [0, 56, 58, 60, 110, 114, 115, 117, 121, 125, 132, u16::MAX] {
        assert!(
            matches!(inspect_soun(build_record(1,RECORD_FLAG_COMPRESSED,v,&[]),Default::default()).unwrap_err().kind,UnsupportedInternalVersion{record_type:FOURCC_SOUN,internal_version,supported_version:131,supported_versions} if internal_version==v && supported_versions==VERSIONS)
        );
    }
    for v in VERSIONS {
        for bit in 0..32 {
            let flags = 1u32 << bit;
            let expected = if flags == RECORD_FLAG_COMPRESSED {
                "compressed_soun_not_supported"
            } else {
                "unobserved_soun_flags"
            };
            assert!(
                matches!(inspect_soun(build_record(1,flags,v,&[]),Default::default()).unwrap_err().kind,UnsupportedSounLayout{tag:FOURCC_SOUN,subrecord_index:None,offset:None,reason} if reason==expected)
            );
        }
    }
}

const LAYOUTS: [&str; 2] = ["EDID OBND SDSC", "EDID OBND SDSC REPT"];
fn parts_rept(order: &str, rept_len: usize) -> Vec<Vec<u8>> {
    order
        .split_whitespace()
        .map(|t| {
            let data = match t {
                "OBND" => vec![1; 12],
                "REPT" => vec![2; rept_len],
                "SDSC" => vec![0; 4],
                _ => b"\xff\0".to_vec(),
            };
            sub(t.as_bytes().try_into().unwrap(), &data)
        })
        .collect()
}
fn parts(order: &str) -> Vec<Vec<u8>> {
    parts_rept(order, 9)
}
fn verified_pairs() -> Vec<(u16, Option<u64>)> {
    [(131, None), (131, Some(9))]
        .into_iter()
        .chain(MATRIX.iter().map(|&(v, r, _)| (v, r)))
        .collect()
}
fn reject(body: &[u8]) -> TypedInspectErrorKind {
    inspect_soun(build_record(1, 0, 131, body), Default::default())
        .unwrap_err()
        .kind
}
#[test]
fn soun_layouts_and_absolute_framing() {
    for (version, rept) in verified_pairs() {
        let p = match rept {
            None => parts_rept(LAYOUTS[0], 9),
            Some(w) => parts_rept(LAYOUTS[1], w as usize),
        };
        for len in [1, 2, 65535] {
            let mut fields = p.clone();
            for field in &mut fields {
                let tag: &[u8; 4] = field[..4].try_into().unwrap();
                if matches!(tag, b"EDID") {
                    let mut raw = vec![0xfe; len];
                    raw[len - 1] = 0;
                    *field = sub(tag, &raw);
                }
            }
            let out = inspect_soun(
                build_record(1, 0, version, &fields.concat()),
                Default::default(),
            )
            .unwrap();
            assert_eq!(out.internal_version, version);
            assert_eq!(
                (out.total_subrecords, out.total_opaque_fields),
                (p.len(), 0)
            );
            let f = match out.fields {
                TypedRecordKind::SounV131(f) if version == 131 => f,
                TypedRecordKind::SounLegacy(f) if version != 131 => f,
                _ => panic!(),
            };
            assert_eq!(f.raw_fields().len(), p.len());
            assert_eq!(f.raw(b"REPT").map(|b| b.len() as u64), rept);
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
fn soun_rejects_non_observed_order_missing_and_bad_framing() {
    for order in [
        "REPT",
        "OBND SDSC",
        "EDID SDSC",
        "EDID OBND REPT",
        "EDID OBND FULL",
        "EDID OBND SDSC FULL",
        "EDID OBND SDSC REPT FULL",
    ] {
        assert!(matches!(
            reject(&parts(order).concat()),
            UnsupportedSounLayout {
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
    }
    for (order, expected) in [
        ("", FOURCC_EDID),
        ("EDID", FOURCC_OBND),
        ("EDID OBND", ck_format::FourCc(*b"SDSC")),
    ] {
        assert!(
            matches!(reject(&parts(order).concat()),UnsupportedSounLayout{tag,reason:"missing_required_field",offset:None,subrecord_index:None} if tag==expected)
        );
    }
    let b = parts(LAYOUTS[0]).concat();
    assert!(matches!(
        reject(&b[..b.len() - 1]),
        MalformedSubrecordFraming { .. }
    ));
}
#[test]
fn soun_repeats_extensions_widths_and_termination() {
    for (version, rept) in verified_pairs() {
        let p = match rept {
            None => parts_rept(LAYOUTS[0], 9),
            Some(w) => parts_rept(LAYOUTS[1], w as usize),
        };
        let reject_ver = |body: &[u8]| {
            inspect_soun(build_record(1, 0, version, body), Default::default())
                .unwrap_err()
                .kind
        };
        for (i, field) in p.iter().enumerate() {
            let t: &[u8; 4] = field[..4].try_into().unwrap();
            let h = 24 + p[..i].concat().len() as u64;
            let mut bad = p.clone();
            bad.insert(i, field.clone());
            assert!(
                matches!(reject_ver(&bad.concat()),DuplicateField{tag,subrecord_index,offset} if tag.0==*t && subrecord_index==i+1 && offset==h+field.len() as u64)
            );
            let mut bad = p.clone();
            bad[i] = xxxx_sub(t, &field[6..]);
            assert!(
                matches!(reject_ver(&bad.concat()),UnsupportedSounLayout{tag,subrecord_index:Some(j),offset:Some(o),reason:"extended_size_not_supported"} if tag.0==*t && j==i && o==h+10)
            );
            if !matches!(t, b"EDID") {
                let width = field.len() - 6;
                for n in [0, width - 1, width + 1] {
                    bad[i] = sub(t, &vec![0; n]);
                    assert!(
                        matches!(reject_ver(&bad.concat()),WrongFieldWidth{tag,subrecord_index,offset,expected,actual} if tag.0==*t && subrecord_index==i && offset==h+6 && expected==width as u64 && actual==n as u64)
                    );
                }
            } else {
                let why = "invalid_edid_termination";
                for bytes in [b"".as_slice(), b"x", b"x\0y\0", b"\0\0"] {
                    bad[i] = sub(t, bytes);
                    assert!(
                        matches!(reject_ver(&bad.concat()),UnsupportedSounLayout{tag,subrecord_index:Some(j),offset:Some(o),reason} if tag.0==*t && j==i && o==h && reason==why)
                    );
                }
            }
        }
    }
}
#[test]
fn soun_rejects_all_unobserved_version_layout_and_rept_width_pairs() {
    let allowed: std::collections::BTreeSet<_> = verified_pairs().into_iter().collect();
    assert_eq!(allowed.len(), 36);
    for version in VERSIONS {
        for rept in [None, Some(8u64), Some(9u64), Some(7u64), Some(10u64)] {
            let body = match rept {
                None => parts_rept(LAYOUTS[0], 9).concat(),
                Some(w) => parts_rept(LAYOUTS[1], w as usize).concat(),
            };
            let out = inspect_soun(build_record(1, 0, version, &body), Default::default());
            if allowed.contains(&(version, rept)) {
                assert!(out.is_ok(), "v{version} rept={rept:?}");
            } else {
                let kind = out.unwrap_err().kind;
                match rept {
                    None => {
                        assert_eq!(version, 113);
                        assert!(matches!(
                            kind,
                            UnsupportedSounLayout {
                                tag,
                                subrecord_index: None,
                                offset: None,
                                reason: "missing_required_field",
                            } if tag.0 == *b"REPT"
                        ));
                    }
                    Some(actual_w) => {
                        if let Some(expected_w) = allowed
                            .iter()
                            .find_map(|&(v, r)| (v == version).then_some(r).flatten())
                        {
                            assert!(matches!(
                                kind,
                                WrongFieldWidth {
                                    tag,
                                    subrecord_index: 3,
                                    expected,
                                    actual,
                                    ..
                                } if tag.0 == *b"REPT" && expected == expected_w && actual == actual_w
                            ));
                        } else {
                            assert!(matches!(
                                kind,
                                UnsupportedSounLayout {
                                    tag,
                                    subrecord_index: Some(3),
                                    offset: Some(_),
                                    reason: "unexpected_subrecord_order",
                                } if tag.0 == *b"REPT"
                            ));
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn soun_legacy_incomplete_and_corrupt_payloads() {
    for &(version, rept, _) in MATRIX {
        let p = match rept {
            None => parts_rept(LAYOUTS[0], 9),
            Some(w) => parts_rept(LAYOUTS[1], w as usize),
        };
        let complete = p.concat();
        assert!(matches!(
            inspect_soun(
                build_record(1, 0, version, &complete[..complete.len() - 1]),
                Default::default()
            )
            .unwrap_err()
            .kind,
            MalformedSubrecordFraming { .. }
        ));
        let min_len = if version == 113 { 4 } else { 3 };
        let expected_tags = [
            FOURCC_EDID,
            FOURCC_OBND,
            ck_format::FourCc(*b"SDSC"),
            ck_format::FourCc(*b"REPT"),
        ];
        for len in 0..min_len {
            let err = inspect_soun(
                build_record(1, 0, version, &p[..len].concat()),
                Default::default(),
            )
            .unwrap_err()
            .kind;
            assert!(matches!(
                err,
                UnsupportedSounLayout {
                    tag,
                    subrecord_index: None,
                    offset: None,
                    reason: "missing_required_field",
                } if tag == expected_tags[len]
            ));
        }
    }
}
#[test]
fn soun_exact_input_and_result_limits() {
    let b = parts(LAYOUTS[0]).concat();
    let run = |limits| inspect_soun(build_record(1, 0, 131, &b), limits);
    let TypedRecordKind::SounV131(f) = run(Default::default()).unwrap().fields else {
        panic!()
    };
    use std::mem::size_of;
    let n = 3 * size_of::<(TypedFieldFraming, Vec<u8>)>() + 2 + 12 + 4;
    assert_eq!(f.allocated_bytes(), n);
    let len = b.len() as u64;
    let exact = TypedInspectLimits {
        max_body_bytes: len,
        max_edid_bytes: 2,
        max_subrecords: 3,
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
            max_subrecords: 2,
            ..exact
        })
        .unwrap_err()
        .kind,
        SubrecordCountLimitExceeded { limit: 2, .. }
    ));
    assert!(
        matches!(run(TypedInspectLimits{max_result_bytes:n-1,..exact}).unwrap_err().kind,ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==n && budget_bytes==n-1)
    );
    for (version, rept_len) in [(112u16, 8usize), (113u16, 9usize)] {
        let legacy_b = parts_rept(LAYOUTS[1], rept_len).concat();
        let legacy_run = |limits| inspect_soun(build_record(1, 0, version, &legacy_b), limits);
        let TypedRecordKind::SounLegacy(lf) = legacy_run(Default::default()).unwrap().fields else {
            panic!()
        };
        let ln = 4 * size_of::<(TypedFieldFraming, Vec<u8>)>() + 2 + 12 + 4 + rept_len;
        assert_eq!(lf.allocated_bytes(), ln);
        let llen = legacy_b.len() as u64;
        let lexact = TypedInspectLimits {
            max_body_bytes: llen,
            max_edid_bytes: 2,
            max_subrecords: 4,
            max_opaque_fields: 0,
            max_result_bytes: ln,
        };
        legacy_run(lexact).unwrap();
        assert!(
            matches!(legacy_run(TypedInspectLimits{max_result_bytes:ln-1,..lexact}).unwrap_err().kind,ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==ln && budget_bytes==ln-1)
        );
        assert!(matches!(
            legacy_run(TypedInspectLimits {
                max_subrecords: 3,
                ..lexact
            })
            .unwrap_err()
            .kind,
            SubrecordCountLimitExceeded { limit: 3, .. }
        ));
    }
}
