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
        b"SCOL".as_slice(),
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

fn inspect_scol(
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

fn parts() -> Vec<Vec<u8>> {
    vec![
        sub(b"EDID", b"E\0"),
        sub(b"OBND", &[1; 12]),
        sub(b"MODL", b"M\0"),
        sub(b"ONAM", &[2; 4]),
        sub(b"DATA", &[3; 28]),
    ]
}
fn inspect(b: &[u8]) -> Result<TypedRecordInspectOutput, TypedInspectErrorKind> {
    inspect_scol(build_record(1, 0, 131, b), Default::default()).map_err(|e| e.kind)
}
#[test]
fn scol_malformed_layouts() {
    let p = parts();
    for i in 0..5 {
        let mut q = p.clone();
        q.remove(i);
        assert!(inspect(&q.concat()).is_err());
        let mut q = p.clone();
        q.insert(i, p[i].clone());
        assert!(inspect(&q.concat()).is_err());
        let mut q = p.clone();
        q.swap(i, (i + 1) % 5);
        assert!(inspect(&q.concat()).is_err());
        let mut q = p.clone();
        q[i] = xxxx_sub(p[i][..4].try_into().unwrap(), &p[i][6..]);
        assert!(inspect(&q.concat()).is_err());
    }
    for (i, tag) in [(0, b"EDID"), (2, b"MODL")] {
        for b in [b"".as_slice(), b"x", b"a\0b\0", b"x\0\0"] {
            let mut q = p.clone();
            q[i] = sub(tag, b);
            assert!(inspect(&q.concat()).is_err());
        }
    }
    for (i, t, n) in [
        (1, b"OBND", 11),
        (3, b"ONAM", 5),
        (4, b"DATA", 0),
        (4, b"DATA", 27),
        (4, b"DATA", 29),
    ] {
        let mut q = p.clone();
        q[i] = sub(t, &vec![0; n]);
        assert!(inspect(&q.concat()).is_err());
    }
    for (i, b) in [
        (0, sub(b"FULL", &[])),
        (4, sub(b"FULL", &[])),
        (5, xxxx_sub(b"FULL", &[])),
    ] {
        let mut q = p.clone();
        q.insert(i, b);
        assert!(inspect(&q.concat()).is_err());
    }
    let mut b = p.concat();
    b.pop();
    assert!(inspect(&b).is_err());
}

#[test]
fn scol_header_limits_raw_pairs_and_budget() {
    let p = parts();
    for f in [0, 0x400, 0x10, 0x4000000, 0x8000000, 0x8000010, 0x2000000] {
        let o = inspect_scol(
            build_record(1, f, 131, &p[..3].concat()),
            Default::default(),
        )
        .unwrap();
        assert!(matches!(o.fields,TypedRecordKind::ScolV131(v) if v.pairs().is_empty()));
    }
    for v in [71, 126, 130, 132] {
        assert!(matches!(
            inspect_scol(
                build_record(1, RECORD_FLAG_COMPRESSED, v, &[]),
                Default::default()
            )
            .unwrap_err()
            .kind,
            TypedInspectErrorKind::UnsupportedInternalVersion { .. }
        ));
    }
    for f in [RECORD_FLAG_COMPRESSED, 0x410, 0x8000400] {
        assert!(matches!(
            inspect_scol(build_record(1, f, 131, &[]), Default::default())
                .unwrap_err()
                .kind,
            TypedInspectErrorKind::UnsupportedScolLayout { .. }
        ));
    }
    let b = [
        p[..3].concat(),
        sub(b"FULL", &[]),
        p[3..].concat().repeat(371),
    ]
    .concat();
    let out = inspect(&b).unwrap();
    let TypedRecordKind::ScolV131(v) = out.fields else {
        panic!()
    };
    assert_eq!(v.pairs().len(), 371);
    assert_eq!(v.pairs()[370].data.raw_bytes(), &[3; 28]);
    assert_eq!(
        v.pairs()[0].onam.framing.offset,
        TypedFieldOffset::SourceFile(24 + 34 + 6 + 6)
    );
    let n = v.allocated_bytes() + std::mem::size_of::<TypedOpaqueField>();
    let run = |max_result_bytes| {
        inspect_scol(
            build_record(1, 0, 131, &b),
            TypedInspectLimits {
                max_result_bytes,
                ..Default::default()
            },
        )
    };
    run(n).unwrap();
    assert!(
        matches!(run(n-1).unwrap_err().kind,TypedInspectErrorKind::ResultBudgetExceeded{requested_bytes,..} if requested_bytes==n)
    );
}

#[test]
fn scol_body_edid_subrecord_and_opaque_limits() {
    let b = [
        parts().concat(),
        sub(b"FULL", &[]).repeat(MAX_TYPED_OPAQUE_FIELDS + 1),
    ]
    .concat();
    let exact = TypedInspectLimits {
        max_body_bytes: b.len() as u64,
        max_subrecords: 5 + MAX_TYPED_OPAQUE_FIELDS + 1,
        max_edid_bytes: 2,
        ..Default::default()
    };
    let run = |limits| inspect_scol(build_record(1, 0, 131, &b), limits);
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
            max_edid_bytes: 1,
            ..exact
        },
    ] {
        assert!(run(limits).is_err());
    }
}
