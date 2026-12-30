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
        b"TREE".as_slice(),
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

fn inspect_tree(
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

const TAGS: [&[u8; 4]; 6] = [b"EDID", b"OBND", b"MODL", b"MODT", b"PFPC", b"CNAM"];
fn parts() -> Vec<Vec<u8>> {
    let data: [&[u8]; 6] = [b"\xff\0", &[1; 12], b"model\0", &[2; 16], &[3; 4], &[4; 48]];
    TAGS.into_iter().zip(data).map(|(t, b)| sub(t, b)).collect()
}
fn reject(body: &[u8]) -> TypedInspectErrorKind {
    inspect_tree(build_record(1, 0, 126, body), Default::default())
        .unwrap_err()
        .kind
}

#[test]
fn tree_dispatch_and_header_precedence() {
    assert!(is_supported_typed_record_type(FOURCC_TREE));
    assert_eq!(supported_internal_versions(FOURCC_TREE), [126]);
    for v in 0..=u16::MAX {
        assert_eq!(
            unsupported_version_reason(FOURCC_TREE, v),
            (v != 126).then_some("tree_internal_version_not_observed")
        );
    }
    for v in [0, 125, 127, 130, 131, 132, u16::MAX] {
        assert!(
            matches!(inspect_tree(build_record(1,RECORD_FLAG_COMPRESSED,v,&[]),Default::default()).unwrap_err().kind,UnsupportedInternalVersion{record_type:FOURCC_TREE,internal_version,supported_version:126,supported_versions} if internal_version==v && supported_versions==[126])
        );
    }
    for bit in 0..32 {
        let flags = 1u32 << bit;
        let expected = if flags == RECORD_FLAG_COMPRESSED {
            "compressed_tree_not_supported"
        } else {
            "unobserved_tree_flags"
        };
        assert!(
            matches!(inspect_tree(build_record(1,flags,126,&[]),Default::default()).unwrap_err().kind,UnsupportedTreeLayout{tag:FOURCC_TREE,subrecord_index:None,offset:None,reason} if reason==expected)
        );
    }
}

#[test]
fn tree_exact_sequence_and_framing() {
    let p = parts();
    for (i, t) in TAGS.iter().enumerate() {
        let mut bad = p.clone();
        bad.remove(i);
        assert!(matches!(
            reject(&bad.concat()),
            UnsupportedTreeLayout { .. }
        ));
        assert!(
            matches!(reject(&p[..i].concat()),UnsupportedTreeLayout{tag,reason:"missing_required_field",offset:None,..} if tag.0==**t)
        );
        let mut bad = p.clone();
        bad.insert(i, p[i].clone());
        assert!(
            matches!(reject(&bad.concat()),DuplicateField{tag,subrecord_index,..} if tag.0==**t && subrecord_index==i+1)
        );
        let mut bad = p.clone();
        bad.swap(i, (i + 1) % 6);
        assert!(matches!(
            reject(&bad.concat()),
            UnsupportedTreeLayout {
                reason: "unexpected_subrecord_order",
                ..
            }
        ));
        let mut bad = p.clone();
        bad[i] = xxxx_sub(t, &p[i][6..]);
        assert!(
            matches!(reject(&bad.concat()),UnsupportedTreeLayout{reason:"extended_size_not_supported",subrecord_index:Some(j),..} if j==i)
        );
    }
    for i in 0..=6 {
        let mut bad = p.clone();
        bad.insert(i, sub(b"FULL", &[]));
        assert!(
            matches!(reject(&bad.concat()),UnsupportedTreeLayout{reason:"unexpected_subrecord_order",subrecord_index:Some(j),..} if j==i)
        );
    }
    let b = p.concat();
    for n in [1, 5, b.len() - 1] {
        assert!(matches!(reject(&b[..n]), MalformedSubrecordFraming { .. }));
    }
}
#[test]
fn tree_widths_termination_and_raw_provenance() {
    for (i, width) in [(1, 12), (3, 16), (4, 4), (5, 48)] {
        for n in [0, width - 1, width + 1] {
            let mut p = parts();
            p[i] = sub(TAGS[i], &vec![0; n]);
            assert!(
                matches!(reject(&p.concat()),WrongFieldWidth{tag,subrecord_index,expected,actual,offset} if tag.0==*TAGS[i] && subrecord_index==i && expected==width as u64 && actual==n as u64 && offset==30+p[..i].concat().len() as u64)
            );
        }
    }
    for i in [0, 2] {
        for b in [b"".as_slice(), b"x", b"x\0y\0", b"\0\0"] {
            let mut p = parts();
            p[i] = sub(TAGS[i], b);
            assert!(
                matches!(reject(&p.concat()),UnsupportedTreeLayout{tag,reason, ..} if tag.0==*TAGS[i] && reason==if i==0 {"invalid_edid_termination"}else{"invalid_modl_termination"})
            );
        }
    }
    for len in [1, 2, 65535] {
        let mut p = parts();
        let mut bytes = vec![0xff; len];
        bytes[len - 1] = 0;
        for i in [0, 2] {
            p[i] = sub(TAGS[i], &bytes);
        }
        let out = inspect_tree(build_record(1, 0, 126, &p.concat()), Default::default()).unwrap();
        assert_eq!((out.total_subrecords, out.total_opaque_fields), (6, 0));
        let TypedRecordKind::TreeV126(f) = out.fields else {
            panic!()
        };
        let mut offset = 30;
        for (i, (frame, b)) in f.raw_fields().into_iter().enumerate() {
            assert_eq!(b, &p[i][6..]);
            assert_eq!(
                frame,
                TypedFieldFraming {
                    tag: ck_format::FourCc(*TAGS[i]),
                    subrecord_index: i,
                    offset: TypedFieldOffset::SourceFile(offset),
                    data_len: b.len() as u64,
                    extended_size: false
                }
            );
            offset += p[i].len() as u64;
        }
    }
}

#[test]
fn tree_exact_input_and_result_limits() {
    let b = parts().concat();
    let run = |limits| inspect_tree(build_record(1, 0, 126, &b), limits);
    let TypedRecordKind::TreeV126(f) = run(Default::default()).unwrap().fields else {
        panic!()
    };
    use std::mem::size_of;
    let n = size_of::<TypedEditorId>()
        + size_of::<TreeRaw<[u8; 12]>>()
        + size_of::<TreeRaw<Vec<u8>>>()
        + size_of::<TreeRaw<[u8; 16]>>()
        + size_of::<TreeRaw<[u8; 4]>>()
        + size_of::<TreeRaw<[u8; 48]>>()
        + 2
        + 6;
    assert_eq!(f.allocated_bytes(), n);
    let len = b.len() as u64;
    let exact = TypedInspectLimits {
        max_body_bytes: len,
        max_edid_bytes: 2,
        max_subrecords: 6,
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
            max_subrecords: 5,
            ..exact
        })
        .unwrap_err()
        .kind,
        SubrecordCountLimitExceeded { limit: 5, .. }
    ));
    assert!(
        matches!(run(TypedInspectLimits{max_result_bytes:n-1,..exact}).unwrap_err().kind,ResultBudgetExceeded{requested_bytes,budget_bytes} if requested_bytes==n && budget_bytes==n-1)
    );
}
