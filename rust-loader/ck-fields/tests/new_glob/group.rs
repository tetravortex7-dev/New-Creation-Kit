use super::*;
use ck_fields::{build_glob_v131_group_candidate as build, GlobGroupCandidate};
use ck_format::{
    parse_group_header, walk_plugin, GroupLabelKind, GroupType, SubrecordPolicy, WalkEvent,
    FOURCC_TES4,
};

fn walk(
    f: &Fixture,
    group: GlobGroupCandidate,
    masters: &[(&[u8], Option<u64>)],
    edid: &str,
    bits: u32,
) {
    let mut input = tes4_record(0, default_hedr(0, 0x800), masters, &[]);
    let start = input.len() as u64;
    let size = group.bytes.len() as u64;
    let header = parse_group_header(&group.bytes[..24], start).unwrap();
    assert_eq!(u64::from(header.size), size);
    assert_eq!(header.group_type(), GroupType::Top);
    assert_eq!(
        header.typed_label(),
        GroupLabelKind::RecordType(FOURCC_GLOB)
    );
    assert_eq!(header.tail, [0; 8]);
    input.extend_from_slice(&group.bytes);
    let mut events = Vec::new();
    let summary = walk_plugin(
        &input,
        Limits::load_lab_default(),
        SubrecordPolicy::Strict,
        |event| {
            events.push(event.clone());
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(summary.input_bytes, start + size);
    assert_eq!(summary.group_count, 1);
    assert_eq!(summary.record_count, 2);
    assert_eq!(summary.max_group_depth_seen, 1);
    let [WalkEvent::Record(tes4), WalkEvent::BeginGroup(begin), WalkEvent::Record(child), WalkEvent::EndGroup(end)] =
        events.as_slice()
    else {
        panic!("unexpected traversal {events:?}")
    };
    assert_eq!(tes4.header.record_type, FOURCC_TES4);
    assert_eq!(tes4.payload_span.checked_end(), Some(start));
    assert_eq!(begin.header, header);
    assert_eq!((begin.parent_group_id, begin.depth), (None, 0));
    assert_eq!(begin.header_span, ByteSpan::new(start, 24));
    assert_eq!(begin.total_span, ByteSpan::new(start, size));
    assert_eq!(end.group_id, begin.group_id);
    assert_eq!(end.header, header);
    assert_eq!(end.total_span, begin.total_span);
    assert_eq!(end.total_span.checked_end(), Some(input.len() as u64));
    assert_eq!(child.seq, 1);
    assert_eq!(child.parent_group_id, Some(begin.group_id));
    assert_eq!(child.depth, 1);
    assert_eq!(child.header_span, ByteSpan::new(start + 24, 24));
    assert_eq!(
        child.payload_span,
        ByteSpan::new(start + 48, edid.len() as u64 + 17)
    );
    assert_eq!(
        child.payload_span.checked_end(),
        end.total_span.checked_end()
    );
    let resolved = f
        .session
        .plugin_resolver(f.own().plugin_key())
        .unwrap()
        .resolve_u32(
            child.header.form_id,
            RawFormContext::record_definition(Some(FOURCC_GLOB), None),
        )
        .unwrap();
    assert_eq!(resolved.stable_key(), Some(&group.key));
    let output = inspect_typed_record_from_memory_source(
        &memory_source(input, 2),
        child.seq,
        child.parent_group_id,
        child.depth,
        child.header_span,
        child.payload_span,
        child.header,
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(output.record_type, FOURCC_GLOB);
    assert_eq!(output.internal_version, 131);
    assert_eq!(output.total_subrecords, 2);
    assert_eq!(output.total_opaque_fields, 0);
    let TypedRecordKind::GlobV131(fields) = output.fields else {
        panic!("expected GLOB v131")
    };
    let id = fields.edid.unwrap();
    assert_eq!(id.text_utf8(), Some(edid));
    assert_eq!(id.framing.offset, TypedFieldOffset::SourceFile(start + 54));
    assert_eq!(id.raw_bytes().len(), edid.len() + 1);
    let value = fields.fltv.unwrap();
    assert_eq!(
        value.framing.offset,
        TypedFieldOffset::SourceFile(start + size - 4)
    );
    assert_eq!(value.raw_bits(), bits);
}

#[test]
fn masterless_minimum_literal() {
    let f = Fixture::new(0, false);
    let group = build(f.own(), 0x123456, EMPTY, "A", -0.0).unwrap();
    assert_eq!(group.key, key(f.own(), 0x123456));
    assert_eq!(
        &group.bytes[..24],
        b"GRUP\x42\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0"
    );
    assert_eq!(
        &group.bytes[24..],
        b"GLOB\x12\0\0\0\0\0\0\0\x56\x34\x12\0\0\0\0\0\x83\0\0\0EDID\x02\0A\0FLTV\x04\0\0\0\0\x80"
    );
    walk(&f, group, &[], "A", 0x80000000);
}

#[test]
fn ordered_masters_maximum_literal_repeats_without_reservation() {
    let f = Fixture::new(0, true);
    let ctx = f.own();
    let before = f.session.plugins().to_vec();
    let active = [key(ctx, 0x800), key(f.context("Z.esm"), 0x803)];
    let deleted = [key(ctx, 0x801)];
    let reserved = [key(ctx, 0x802)];
    let snapshot = CompleteFormOccupancy {
        active: &active,
        deleted: &deleted,
        reserved: &reserved,
    };
    let id = "Z".repeat(255);
    let group = build(ctx, 0x800, snapshot, &id, 1.5).unwrap();
    assert_eq!(group, build(ctx, 0x800, snapshot, &id, 1.5).unwrap());
    assert_eq!(before, f.session.plugins());
    assert_eq!(reserved, [key(ctx, 0x802)]);
    assert_eq!(group.key, key(ctx, 0x803));
    assert_eq!(group.bytes.len(), 320);
    assert_eq!(
        &group.bytes[..24],
        b"GRUP\x40\x01\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0"
    );
    let expected = [
        b"GLOB\x10\x01\0\0\0\0\0\0\x03\x08\0\x02\0\0\0\0\x83\0\0\0EDID\0\x01".as_slice(),
        &[b'Z'; 255],
        b"\0FLTV\x04\0\0\0\xc0\x3f",
    ]
    .concat();
    assert_eq!(&group.bytes[24..], expected);
    walk(
        &f,
        group,
        &[(b"Z.esm\0", Some(0)), (b"A.esm\0", Some(0))],
        &id,
        0x3fc00000,
    );
}

#[test]
fn preserves_record_rejections_and_precedence() {
    let f = Fixture::new(0, false);
    let ctx = f.own();
    let before = f.session.plugins().to_vec();
    let last = [key(ctx, 0xffffff)];
    let occupied = CompleteFormOccupancy {
        deleted: &last,
        ..EMPTY
    };
    let duplicate = CompleteFormOccupancy {
        reserved: &last,
        ..occupied
    };
    let localized = Fixture::new(FILE_FLAG_LOCALIZED, false);
    for (context, start, occupancy, id, value) in [
        (ctx, 1, EMPTY, "bad id", 1.0),
        (ctx, 1, EMPTY, &"Z".repeat(256), 1.0),
        (ctx, 1, EMPTY, "A", f32::NAN),
        (ctx, 0, EMPTY, "A", 1.0),
        (ctx, 1, duplicate, "A", 1.0),
        (ctx, 0xffffff, occupied, "A", 1.0),
        (f.context("Other.esp"), 1, EMPTY, "A", 1.0),
        (localized.own(), 0, EMPTY, "", f32::NAN),
    ] {
        let cause = build_glob_v131_candidate(context, start, occupancy, id, value).unwrap_err();
        assert_eq!(build(context, start, occupancy, id, value), Err(cause));
    }
    assert_eq!(before, f.session.plugins());
}
