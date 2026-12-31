mod common;

use ck_fields::{
    build_glob_v131_candidate, inspect_plugin_source, inspect_typed_record_from_memory_source,
    BoundPluginContext, GlobCandidate, GlobCandidateError, TrustedPlanSnapshot, TypedFieldOffset,
    TypedInspectLimits, TypedRecordKind, FOURCC_GLOB,
};
use ck_format::{parse_record_header, ByteSpan, Limits, FILE_FLAG_LOCALIZED};
use ck_keys::{
    CompleteFormOccupancy, FreshFormError, KeyError, KeyProfile, KeySession, LocalFormNumber,
    RawFormContext, SessionGeneration, StableFormKey,
};
use ck_masters::{resolve_standalone, MasterPolicy, PluginCatalog, PluginSelection};
use common::{default_hedr, memory_source, tes4_record};

const EMPTY: CompleteFormOccupancy<'static> = CompleteFormOccupancy {
    active: &[],
    deleted: &[],
    reserved: &[],
};

struct Fixture {
    session: KeySession,
    trusted: TrustedPlanSnapshot,
}

impl Fixture {
    fn new(flags: u32, with_masters: bool) -> Self {
        let policy = MasterPolicy::default();
        let masters = [
            (b"Z.esm\0".as_slice(), Some(0)),
            (b"A.esm\0".as_slice(), Some(0)),
        ];
        let header = default_hedr(0, 0x800);
        let mut files = vec![("Other.esp", tes4_record(0, header, &[], &[]))];
        if with_masters {
            files.push(("A.esm", tes4_record(1, header, &[], &[])));
            files.push(("Z.esm", tes4_record(1, header, &[], &[])));
        }
        files.push((
            "Own.esp",
            tes4_record(
                flags,
                header,
                if with_masters { &masters } else { &[] },
                &[],
            ),
        ));
        let snapshots: Vec<_> = files
            .into_iter()
            .map(|(name, bytes)| {
                inspect_plugin_source(
                    &memory_source(bytes, 1),
                    name.as_bytes(),
                    None,
                    Limits::load_lab_default(),
                )
                .unwrap()
            })
            .collect();
        let catalog = PluginCatalog::build(
            snapshots.iter().map(|s| s.to_catalog_candidate()).collect(),
            policy.name_policy,
        )
        .unwrap();
        let selection = PluginSelection::from_names(["Other.esp"]).with_active("Own.esp");
        let plan = resolve_standalone(&catalog, &selection, &policy).unwrap();
        let session = KeySession::build(
            &plan,
            SessionGeneration::new(1),
            KeyProfile::fallout4_candidate_conservative(),
        )
        .unwrap();
        let trusted =
            TrustedPlanSnapshot::build(&plan, &session, policy.mast_nul_policy, &snapshots)
                .unwrap();
        Self { session, trusted }
    }

    fn context(&self, name: &str) -> BoundPluginContext<'_> {
        let key =
            ck_masters::parse_plugin_key(name.as_bytes(), self.session.name_policy()).unwrap();
        self.trusted.plugin_context(&self.session, &key).unwrap()
    }

    fn own(&self) -> BoundPluginContext<'_> {
        self.context("Own.esp")
    }
}

fn key(context: BoundPluginContext<'_>, local: u32) -> StableFormKey {
    StableFormKey::new(
        context.plugin_key().clone(),
        LocalFormNumber::from_regular_24(local).unwrap(),
    )
}

fn read_back(f: &Fixture, candidate: GlobCandidate, local: u32, edid: &str, bits: u32) {
    assert_eq!(candidate.key, key(f.own(), local));
    let header = parse_record_header(&candidate.bytes[..24], 0).unwrap();
    assert_eq!(header.flags, 0);
    assert_eq!(header.internal_version, 131);
    assert_eq!(header.record_type, FOURCC_GLOB);
    let payload = ByteSpan::new(24, u64::from(header.data_size));
    assert_eq!(payload.checked_end(), Some(candidate.bytes.len() as u64));
    let resolved = f
        .session
        .plugin_resolver(f.own().plugin_key())
        .unwrap()
        .resolve_u32(
            header.form_id,
            RawFormContext::record_definition(Some(FOURCC_GLOB), None),
        )
        .unwrap();
    assert_eq!(resolved.stable_key(), Some(&candidate.key));
    let source = memory_source(candidate.bytes, 2);
    let output = inspect_typed_record_from_memory_source(
        &source,
        1,
        None,
        0,
        ByteSpan::new(0, 24),
        payload,
        header,
        TypedInspectLimits::default(),
    )
    .unwrap();
    assert_eq!(output.total_subrecords, 2);
    assert_eq!(output.total_opaque_fields, 0);
    assert!(!output.is_compressed);
    let TypedRecordKind::GlobV131(fields) = output.fields else {
        panic!("expected GLOB v131")
    };
    let id = fields.edid.unwrap();
    assert_eq!(id.text_utf8(), Some(edid));
    assert!(id.nul_terminated() && !id.has_interior_nul());
    assert_eq!(id.framing.offset, TypedFieldOffset::SourceFile(30));
    assert_eq!(id.framing.subrecord_index, 0);
    assert!(!id.framing.extended_size);
    let value = fields.fltv.unwrap();
    let offset = 30 + id.raw_bytes().len() as u64 + 6;
    assert_eq!(value.framing.offset, TypedFieldOffset::SourceFile(offset));
    assert_eq!(value.framing.subrecord_index, 1);
    assert!(!value.framing.extended_size);
    assert_eq!(value.framing.data_len, 4);
    assert_eq!(Some(offset + 4), payload.checked_end());
    assert_eq!(value.raw_bits(), bits);
}

#[test]
fn masterless_literal_signed_zero() {
    let f = Fixture::new(0, false);
    let candidate = build_glob_v131_candidate(f.own(), 0x123456, EMPTY, "G_1", -0.0).unwrap();
    assert_eq!(candidate.bytes, b"GLOB\x14\0\0\0\0\0\0\0\x56\x34\x12\0\0\0\0\0\x83\0\0\0EDID\x04\0G_1\0FLTV\x04\0\0\0\0\x80");
    read_back(&f, candidate, 0x123456, "G_1", 0x80000000);
}

#[test]
fn ordered_masters_literal_skips_all_own_occupancy_without_reserving() {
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
    let build = || build_glob_v131_candidate(ctx, 0x800, snapshot, "XY", 1.5).unwrap();
    let candidate = build();
    assert_eq!(candidate.bytes, b"GLOB\x13\0\0\0\0\0\0\0\x03\x08\0\x02\0\0\0\0\x83\0\0\0EDID\x03\0XY\0FLTV\x04\0\0\0\xc0\x3f");
    assert_eq!(candidate, build());
    assert_eq!(f.session.plugins(), before);
    assert_eq!(reserved, [key(ctx, 0x802)]);
    read_back(&f, candidate, 0x803, "XY", 0x3fc00000);
}

#[test]
fn minimum_edid_has_exactly_42_bytes_and_reads_back() {
    let f = Fixture::new(0, false);
    let candidate = build_glob_v131_candidate(f.own(), 0x800, EMPTY, "A", 1.0).unwrap();
    assert_eq!(candidate.bytes.len(), 42);
    assert_eq!(
        candidate.bytes,
        b"GLOB\x12\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0EDID\x02\0A\0FLTV\x04\0\0\0\x80\x3f"
    );
    read_back(&f, candidate, 0x800, "A", 0x3f800000);
}

#[test]
fn exact_edid_limit_and_finite_extremes() {
    let f = Fixture::new(0, false);
    let id = "a".repeat(255);
    for bits in [1, 0x7f7fffff, 0xff7fffff] {
        let candidate =
            build_glob_v131_candidate(f.own(), 0xffffff, EMPTY, &id, f32::from_bits(bits)).unwrap();
        assert_eq!(&candidate.bytes[28..30], &[0, 1]);
        read_back(&f, candidate, 0xffffff, &id, bits);
    }
}

#[test]
fn rejects_bad_text_and_nonfinite_values() {
    let f = Fixture::new(0, false);
    for id in [
        "",
        "A\0B",
        "A\0",
        "é",
        "a b",
        "a-b",
        "a\n",
        &"A".repeat(256),
    ] {
        assert_eq!(
            build_glob_v131_candidate(f.own(), 1, EMPTY, id, 0.0),
            Err(GlobCandidateError::InvalidEdid)
        );
    }
    for value in [
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        f32::from_bits(0x7f800001),
    ] {
        assert_eq!(
            build_glob_v131_candidate(f.own(), 1, EMPTY, "A", value),
            Err(GlobCandidateError::NonFiniteFltv)
        );
    }
}

#[test]
fn rejects_inactive_localized_and_unknown_flags() {
    for flags in [FILE_FLAG_LOCALIZED, 0x40000000] {
        let f = Fixture::new(flags, false);
        assert_eq!(
            build_glob_v131_candidate(f.own(), 1, EMPTY, "A", 1.0),
            Err(GlobCandidateError::UnsupportedPluginFlags(flags))
        );
        assert_eq!(
            build_glob_v131_candidate(f.context("Other.esp"), 1, EMPTY, "A", 1.0),
            Err(GlobCandidateError::Proposal(FreshFormError::NotEditableEsp))
        );
    }
}

#[test]
fn cursor_and_full_snapshot_validation_before_returning_any_gap() {
    use GlobCandidateError::Proposal;
    let f = Fixture::new(0, false);
    let ctx = f.own();
    let before = f.session.plugins().to_vec();
    let build = |start, occupancy| build_glob_v131_candidate(ctx, start, occupancy, "A", 1.0);
    for start in [0, 0x1000000, u32::MAX] {
        assert!(matches!(
            build(start, EMPTY),
            Err(Proposal(FreshFormError::InvalidCursor { .. }))
        ));
    }
    let last = [key(ctx, 0xffffff)];
    let foreign = [key(f.context("Other.esp"), 5)];
    assert_eq!(
        build(
            1,
            CompleteFormOccupancy {
                deleted: &last,
                reserved: &last,
                ..EMPTY
            }
        ),
        Err(Proposal(FreshFormError::DuplicateOccupancy(
            last[0].clone()
        )))
    );
    assert_eq!(
        build(
            0xffffff,
            CompleteFormOccupancy {
                deleted: &last,
                ..EMPTY
            }
        ),
        Err(Proposal(FreshFormError::Exhausted))
    );
    assert_eq!(
        build(
            1,
            CompleteFormOccupancy {
                reserved: &foreign,
                ..EMPTY
            }
        ),
        Err(Proposal(FreshFormError::ForeignReservation(
            foreign[0].clone()
        )))
    );
    assert!(matches!(
        build(
            1,
            CompleteFormOccupancy {
                active: &foreign,
                ..EMPTY
            }
        ),
        Err(Proposal(FreshFormError::Key(
            KeyError::TargetPluginNotInMasterTable { .. }
        )))
    ));
    assert_eq!(before, f.session.plugins());
}

#[path = "new_glob/group.rs"]
mod group;
