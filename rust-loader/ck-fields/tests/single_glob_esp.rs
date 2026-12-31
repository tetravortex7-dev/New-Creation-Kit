use ck_fields::{
    build_single_glob_esp as build, inspect_plugin_source, inspect_typed_record_from_memory_source,
    GlobCandidateError, SingleGlobEsp, SingleGlobEspError::*, TrustedPlanSnapshot,
    TypedFieldOffset, TypedInspectLimits, TypedRecordKind, FOURCC_GLOB,
};
use ck_format::{
    walk_plugin, ByteSpan, GroupType, Limits, SubrecordPolicy, WalkEvent, FOURCC_TES4,
};
use ck_io::{MemorySource, SourceGeneration};
use ck_keys::{KeyProfile, KeySession, RawFormContext, SessionGeneration};
use ck_masters::{
    parse_plugin_key, resolve_standalone, MasterPolicy, PluginCatalog, PluginSelection,
};

fn reopen(esp: SingleGlobEsp, name: &str, edid: &str, bits: u32) {
    let len = esp.bytes.len() as u64;
    assert_eq!(len, 107 + edid.len() as u64);
    let mut events = Vec::new();
    let summary = walk_plugin(
        &esp.bytes,
        Limits::load_lab_default(),
        SubrecordPolicy::Strict,
        |event| {
            events.push(event.clone());
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(summary.input_bytes, len);
    assert_eq!((summary.record_count, summary.group_count), (2, 1));
    let [WalkEvent::Record(header), WalkEvent::BeginGroup(group), WalkEvent::Record(child), WalkEvent::EndGroup(end)] =
        events.as_slice()
    else {
        panic!("unexpected traversal {events:?}")
    };
    assert_eq!(header.header.record_type, FOURCC_TES4);
    assert_eq!(header.header_span, ByteSpan::new(0, 24));
    assert_eq!(header.payload_span, ByteSpan::new(24, 18));
    assert_eq!(header.header.internal_version, 131);
    assert_eq!(header.header.flags, 0);
    assert_eq!(group.header.group_type(), GroupType::Top);
    assert_eq!(group.header.label, *b"GLOB");
    assert_eq!(group.header_span, ByteSpan::new(42, 24));
    assert_eq!(group.total_span, ByteSpan::new(42, len - 42));
    assert_eq!((group.parent_group_id, group.depth), (None, 0));
    assert_eq!(end.group_id, group.group_id);
    assert_eq!(end.total_span, group.total_span);
    assert_eq!(child.parent_group_id, Some(group.group_id));
    assert_eq!(child.header_span, ByteSpan::new(66, 24));
    assert_eq!(child.payload_span, ByteSpan::new(90, len - 90));
    assert_eq!(child.header.record_type, FOURCC_GLOB);
    assert_eq!(child.header.internal_version, 131);
    assert_eq!(child.header.flags, 0);
    assert_eq!(child.header.form_id, 0x800);

    let source = MemorySource::from_vec(esp.bytes, SourceGeneration::new(9));
    let plugin =
        inspect_plugin_source(&source, name.as_bytes(), None, Limits::load_lab_default()).unwrap();
    let meta = plugin.metadata();
    assert!(meta.masters.is_empty());
    assert_eq!(meta.subrecord_count, 1);
    assert_eq!(meta.hedr.version_bits, 0x3f800000);
    assert_eq!(meta.hedr.num_records, 2);
    assert_eq!(
        u64::from(meta.hedr.num_records),
        summary.record_count + summary.group_count - 1
    );
    assert_eq!(meta.hedr.next_form_id, 0x801);
    let policy = MasterPolicy::default();
    let key = parse_plugin_key(name.as_bytes(), policy.name_policy).unwrap();
    assert_eq!(esp.key.namespace(), &key);
    assert_eq!(esp.key.local().raw(), 0x800);
    let catalog =
        PluginCatalog::build(vec![plugin.to_catalog_candidate()], policy.name_policy).unwrap();
    let plan = resolve_standalone(
        &catalog,
        &PluginSelection::new(vec![]).with_active(name),
        &policy,
    )
    .unwrap();
    let session = KeySession::build(
        &plan,
        SessionGeneration::new(7),
        KeyProfile::fallout4_candidate_conservative(),
    )
    .unwrap();
    let trusted =
        TrustedPlanSnapshot::build(&plan, &session, policy.mast_nul_policy, &[plugin]).unwrap();
    let binding = trusted.bind_source(&session, &key, &source).unwrap();
    let resolved = session
        .plugin_resolver(binding.context().plugin_key())
        .unwrap()
        .resolve_u32(
            child.header.form_id,
            RawFormContext::record_definition(Some(FOURCC_GLOB), None),
        )
        .unwrap();
    assert_eq!(resolved.stable_key(), Some(&esp.key));
    let output = inspect_typed_record_from_memory_source(
        &source,
        child.seq,
        child.parent_group_id,
        child.depth,
        child.header_span,
        child.payload_span,
        child.header,
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(
        (output.total_subrecords, output.total_opaque_fields),
        (2, 0)
    );
    let TypedRecordKind::GlobV131(fields) = output.fields else {
        panic!("expected GLOB v131")
    };
    let id = fields.edid.unwrap();
    assert_eq!(id.text_utf8(), Some(edid));
    assert!(id.nul_terminated() && !id.has_interior_nul());
    assert_eq!(id.framing.offset, TypedFieldOffset::SourceFile(96));
    let value = fields.fltv.unwrap();
    assert_eq!(value.framing.offset, TypedFieldOffset::SourceFile(len - 4));
    assert_eq!(value.raw_bits(), bits);
}

#[test]
fn minimum_literal_and_exact_budget() {
    let esp = build("Own.EsP", "A", -0.0, 108).unwrap();
    let expected: &[u8; 108] = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0\
        HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0\
        GRUP\x42\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0\
        GLOB\x12\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0\
        EDID\x02\0A\0FLTV\x04\0\0\0\0\x80";
    assert_eq!(esp.bytes.as_slice(), expected);
    for limit in [0, 107] {
        assert_eq!(
            build("Own.EsP", "A", -0.0, limit),
            Err(OutputLimit {
                required: 108,
                limit
            })
        );
    }
    reopen(esp, "Own.EsP", "A", 0x80000000);
}

#[test]
fn maximum_repeats_without_reservation() {
    let name = format!("{}.esp", "N".repeat(251));
    let id = "x_9".repeat(85);
    let esp = build(&name, &id, f32::MAX, 362).unwrap();
    assert_eq!(esp.bytes.len(), 362);
    assert_eq!(build(&name, &id, f32::MAX, usize::MAX).unwrap(), esp);
    assert_eq!(
        build(&name, &id, f32::MAX, 361),
        Err(OutputLimit {
            required: 362,
            limit: 361
        })
    );
    reopen(esp, &name, &id, 0x7f7fffff);
}

#[test]
fn rejects_ineligible_names_and_values() {
    for name in [
        "",
        "A.esm",
        "A.esl",
        "A.esp\0",
        " A.esp",
        "a?.esp",
        "../A.esp",
        "a\\B.esp",
        &format!("{}.esp", "A".repeat(252)),
    ] {
        assert!(
            matches!(build(name, "A", 1.0, 362), Err(Header(_))),
            "{name:?}"
        );
    }
    for id in ["", "a\0", "a b", "é", &"A".repeat(256)] {
        assert_eq!(
            build("A.esp", id, 1.0, 362),
            Err(Group(GlobCandidateError::InvalidEdid))
        );
    }
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            build("A.esp", "A", value, 362),
            Err(Group(GlobCandidateError::NonFiniteFltv))
        );
    }
}
