use ck_fields::{inspect_plugin_source, TrustedPlanSnapshot};
use ck_format::{HedrFields, Limits, FOURCC_DATA, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4};
use ck_io::{MemorySource, SourceGeneration};
use ck_keys::KeySession;
use ck_masters::{
    resolve_standalone, MasterPolicy, NamePolicyVersion, PluginCatalog, PluginSelection,
    SelectionEntry,
};

use ck_fields::{
    Cardinality, FieldKind, FieldPath, FieldRule, MaterializeBudget, OpaqueRetention,
    OrderConstraint, RecordSchema, SchemaCoverage, SchemaRegistryBuilder, VersionSpec,
    FALLOUT4_INTERNAL_VERSION as V,
};
use ck_format::{FourCc, FILE_FLAG_ESM};
use ck_keys::{KeyProfile, RawResolution, SessionGeneration, UnresolvedStatus};
use ck_links::{Coverage, ExpectedTypes, LinkGraph, Resolution};
use ck_masters::SourceRevision;
use ck_store::{
    ConfirmedRuleTable, FieldRetentionPolicy, FormHandle, FormRegistry, IgnoredVersionPolicy,
    RegistryLimits, StandaloneWinnerPolicy, WinnerOutcome, WinnerPolicy, RECORD_FLAG_DELETED,
    RECORD_FLAG_IGNORED,
};
const M: FourCc = FourCc(*b"MISC");
const R: FourCc = FourCc(*b"REFR");

fn subrecord(tag: FourCc, data: &[u8]) -> Vec<u8> {
    [
        &tag.0[..],
        &u16::try_from(data.len()).unwrap().to_le_bytes(),
        data,
    ]
    .concat()
}

fn group(label: [u8; 4], kind: i32, body: &[u8]) -> Vec<u8> {
    [
        &b"GRUP"[..],
        &u32::try_from(24 + body.len()).unwrap().to_le_bytes(),
        &label,
        &kind.to_le_bytes(),
        &[0; 8],
        body,
    ]
    .concat()
}

fn record(tag: FourCc, flags: u32, id: u32, version: u16, body: &[u8]) -> Vec<u8> {
    [
        &tag.0[..],
        &u32::try_from(body.len()).unwrap().to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &version.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

fn tes4(flags: u32, count: u32, master: Option<&[u8]>) -> Vec<u8> {
    let hedr = HedrFields {
        version_bits: 0.95f32.to_bits(),
        num_records: count,
        next_form_id: 0x900,
    };
    let mut bytes = Vec::new();
    hedr.write_to(&mut bytes);
    let mut body = subrecord(FOURCC_HEDR, &bytes);
    if let Some(name) = master {
        body.extend(subrecord(FOURCC_MAST, name));
        body.extend(subrecord(FOURCC_DATA, &[0; 8]));
    }
    record(FOURCC_TES4, flags, 0, V, &body)
}

const ONE: FourCc = FourCc(*b"TEST");
const ARR: FourCc = FourCc(*b"ARRY");
const UNKNOWN: FourCc = FourCc(*b"ZZZZ");
const A: u32 = 0x801;
const B: u32 = 0x802;
const GONE: u32 = 0x803;
const OPAQUE: u32 = 0x804;
const ABSENT: u32 = 0x8ff;

fn refs(tag: FourCc, ids: &[u32]) -> Vec<u8> {
    subrecord(
        tag,
        &ids.iter()
            .flat_map(|id| id.to_le_bytes())
            .collect::<Vec<_>>(),
    )
}

fn policy() -> WinnerPolicy {
    WinnerPolicy::ExplicitStandalone(StandaloneWinnerPolicy::strict_last_eligible())
}

fn registry(generation: u64, revision: u64, retained: bool) -> FormRegistry {
    build_fixture(generation, revision, retained, false)
}

fn build_fixture(generation: u64, revision: u64, retained: bool, partial: bool) -> FormRegistry {
    fixture_with_partial_ingest(generation, revision, retained, partial, false)
}

fn fixture_with_partial_ingest(
    generation: u64,
    revision: u64,
    retained: bool,
    partial: bool,
    partial_plugin: bool,
) -> FormRegistry {
    let mut base = tes4(FILE_FLAG_ESM, if partial { 5 } else { 4 }, None);
    let a_fields = [
        refs(ONE, &[if revision >= 99 { GONE } else { B }]),
        refs(ONE, &[A]),
        refs(ARR, &[0, ABSENT, B, B, 0x02000803, GONE]),
        refs(UNKNOWN, &[B]),
        refs(ARR, &[]),
    ]
    .concat();
    let a = record(M, 0, A, V, &a_fields);
    let b = record(M, 0, B, V, &refs(ONE, &[A]));
    let gone = record(M, RECORD_FLAG_DELETED, GONE, V, &[]);
    let unkeyed = if partial {
        record(M, 0, 0x02000900, V, &[])
    } else {
        Vec::new()
    };
    base.extend(group(M.0, 0, &[a, b, gone, unkeyed].concat()));
    base.extend(group(R.0, 0, &record(R, 0, OPAQUE, V, &refs(ONE, &[A]))));
    let mut patch = tes4(0, 1, Some(b"Base.esm\0"));
    patch.extend(group(
        M.0,
        0,
        &record(M, RECORD_FLAG_IGNORED, B, V, &refs(ONE, &[ABSENT])),
    ));
    let entries = [
        (b"Base.esm".as_slice(), revision, base, false),
        (b"Patch.esp".as_slice(), 2, patch, true),
    ];
    let sources: Vec<_> = entries
        .iter()
        .enumerate()
        .map(|(i, (_, _, bytes, _))| {
            MemorySource::from_vec(bytes.clone(), SourceGeneration::new(i as u64 + 11))
        })
        .collect();
    let snapshots: Vec<_> = entries
        .iter()
        .zip(&sources)
        .map(|((name, rev, _, _), source)| {
            inspect_plugin_source(
                source,
                *name,
                Some(SourceRevision(*rev)),
                Limits::load_lab_default(),
            )
            .unwrap()
        })
        .collect();
    let catalog = PluginCatalog::build(
        snapshots.iter().map(|s| s.to_catalog_candidate()).collect(),
        NamePolicyVersion::AsciiCaseInsensitiveV1,
    )
    .unwrap();
    let selection = PluginSelection::new(
        entries
            .iter()
            .map(|(name, _, _, active)| SelectionEntry {
                raw_name: name.to_vec(),
                is_active: *active,
            })
            .collect(),
    );
    let policy = MasterPolicy::default();
    let plan = resolve_standalone(&catalog, &selection, &policy).unwrap();
    let session = KeySession::build(
        &plan,
        SessionGeneration::new(generation),
        KeyProfile::fallout4_candidate_conservative(),
    )
    .unwrap();
    let trusted =
        TrustedPlanSnapshot::build(&plan, &session, policy.mast_nul_policy, &snapshots).unwrap();
    let bindings: Vec<_> = plan
        .ordered_plugins
        .iter()
        .zip(&sources)
        .map(|(p, src)| trusted.bind_source(&session, &p.key, src).unwrap())
        .collect();
    let schema = SchemaRegistryBuilder::from_fallout4_proven()
        .with_schema(RecordSchema::new(
            M,
            VersionSpec::Exact(V),
            SchemaCoverage::Partial,
            vec![
                FieldRule::root(
                    ONE,
                    FieldKind::FormIdRef,
                    Cardinality::ZeroOrMore,
                    OrderConstraint::Any,
                ),
                FieldRule::root(
                    ARR,
                    FieldKind::FormIdArray,
                    Cardinality::ZeroOrMore,
                    OrderConstraint::Any,
                ),
            ],
        ))
        .unwrap()
        .build();
    let mut limits = RegistryLimits::default();
    if retained {
        limits.field_retention = FieldRetentionPolicy::RetainOwnedFields {
            opaque_retention: OpaqueRetention::SpanOnly,
            materialize_budget: MaterializeBudget::new(256 * 1024),
        };
    }
    if partial_plugin {
        use ck_fields::{run_prep_fields, FieldStreamEvent};
        use ck_store::FormRegistryBuilder;
        let mut builder = FormRegistryBuilder::new(&plan, &session, &trusted, limits).unwrap();
        for (i, binding) in bindings.iter().enumerate() {
            let ctx = binding.context();
            builder.begin_plugin(ctx).unwrap();
            run_prep_fields(
                Default::default(),
                &schema,
                std::slice::from_ref(binding),
                |event| {
                    match event {
                        FieldStreamEvent::BeginGroup { frame, .. } if i == 0 => {
                            builder.push_begin_group(ctx, frame).unwrap();
                        }
                        FieldStreamEvent::Record {
                            position, facts, ..
                        } if i == 0 || facts.header.record_type == FOURCC_TES4 => {
                            builder
                                .push_record_view(ctx, &facts, position.event)
                                .unwrap();
                        }
                        FieldStreamEvent::EndGroup { event, .. } if i == 0 => {
                            builder.push_end_group(ctx, event).unwrap();
                        }
                        _ => {}
                    }
                    Ok(true)
                },
            )
            .unwrap();
            if i == 0 {
                builder.finish_plugin(ctx).unwrap();
            } else {
                builder.finish_plugin_partial(ctx).unwrap();
            }
        }
        return builder.build().unwrap();
    }
    ck_store::build_registry_from_prep(
        &plan,
        &session,
        &trusted,
        &bindings,
        &schema,
        Default::default(),
        Default::default(),
        limits,
    )
    .unwrap()
    .registry
}

fn handle(r: &FormRegistry, id: u32) -> FormHandle {
    *r.forms_in_canonical_key_order()
        .iter()
        .find(|&&h| {
            r.version(r.form(h).unwrap().versions[0])
                .unwrap()
                .raw_form_id()
                == id
        })
        .unwrap()
}

#[test]
fn forward_cycle_self_reference_and_multiplicity() {
    let r = registry(71, 1, true);
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    let a = handle(&r, A);
    let b = handle(&r, B);
    let ae = g.direct(a).unwrap();
    let be = g.direct(b).unwrap();
    assert_eq!(ae.len(), 8);
    assert_eq!(be.len(), 1);
    assert_eq!(ae[0].status, Resolution::Winner(g.row(b).unwrap().winner));
    assert_eq!(ae[1].status, Resolution::Winner(g.row(a).unwrap().winner));
    assert_eq!(be[0].status, Resolution::Winner(g.row(a).unwrap().winner));
    assert_ne!(ae[0].path, ae[1].path);
    let incoming: Vec<_> = g.incoming(&r.form(b).unwrap().stable_key).collect();
    assert_eq!(incoming, vec![&ae[0], &ae[4], &ae[5]]);
    assert_eq!(
        incoming.iter().map(|e| e.element).collect::<Vec<_>>(),
        [None, Some(2), Some(3)]
    );
    assert_eq!(ae[0].fact.raw.source_revision(), Some(SourceRevision(1)));
}

#[test]
fn null_missing_master_dangling_deleted_and_opaque_are_distinct() {
    let r = registry(71, 1, true);
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    let a = handle(&r, A);
    let ae = g.direct(a).unwrap();
    assert_eq!(ae[2].status, Resolution::Null);
    assert_eq!(ae[3].status, Resolution::AbsentFromRegistry);
    assert_eq!(g.incoming(ae[3].fact.stable_key().unwrap()).count(), 1);
    assert_eq!(ae[6].status, Resolution::UnresolvedId);
    assert!(matches!(
        &ae[6].fact.resolution,
        RawResolution::Unresolved {
            status: UnresolvedStatus::MasterIndexOutOfRange { .. },
            ..
        }
    ));
    assert!(matches!(
        ae[7].status,
        Resolution::Winner(WinnerOutcome::Deleted { .. })
    ));
    assert!(
        matches!(&g.row(a).unwrap().coverage,Coverage::Parsed{schema:SchemaCoverage::Partial,opaque_fields} if opaque_fields.len()==1 && opaque_fields[0].leaf().tag == UNKNOWN)
    );
    assert!(matches!(
        &g.row(handle(&r, OPAQUE)).unwrap().coverage,
        Coverage::OpaqueRecord(ck_fields::OpaqueBlockReason::UnknownRecordType)
    ));
    assert!(g.direct(handle(&r, OPAQUE)).unwrap().is_empty());
    assert!(!g.catalog_is_partial());
}

#[test]
fn absent_field_empty_array_null_opaque_and_unknown_are_not_aliases() {
    use ck_links::FieldPresence;
    let r = registry(71, 1, true);
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    let a = handle(&r, A);
    let edges = g.direct(a).unwrap();
    let array = edges[2].path.leaf().occurrence;
    assert_eq!(
        g.field_presence(a, FieldPath::root(ARR, array + 1))
            .unwrap(),
        FieldPresence::ReferenceArray { elements: 0 }
    );
    assert_eq!(
        g.field_presence(a, FieldPath::root(ARR, array + 2))
            .unwrap(),
        FieldPresence::NotPresentInParsedRecord
    );
    assert_eq!(
        g.field_presence(a, edges[0].path).unwrap(),
        FieldPresence::ScalarReference
    );
    assert_eq!(
        g.field_presence(a, edges[2].path).unwrap(),
        FieldPresence::ReferenceArray { elements: 6 }
    );
    assert_eq!(edges[2].status, Resolution::Null);
    let Coverage::Parsed { opaque_fields, .. } = &g.row(a).unwrap().coverage else {
        panic!("expected parsed MISC")
    };
    assert_eq!(
        g.field_presence(a, opaque_fields[0]).unwrap(),
        FieldPresence::OpaqueField
    );
    assert_eq!(
        g.field_presence(handle(&r, OPAQUE), edges[0].path).unwrap(),
        FieldPresence::OpaqueRecord
    );
}

#[test]
fn partial_catalog_keeps_unknown_absence_separate_from_dangling() {
    let r = build_fixture(71, 1, true, true);
    assert_eq!(r.unkeyed_records_in_load_order().len(), 1);
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    let a = handle(&r, A);
    let edges = g.direct(a).unwrap();
    assert!(g.catalog_is_partial());
    assert_eq!(edges[3].status, Resolution::AbsentFromPartialRegistry);
    assert!(matches!(
        edges[0].status,
        Resolution::Winner(WinnerOutcome::ActiveWinner { .. })
    ));
    assert_eq!(edges[2].status, Resolution::Null);
}

#[test]
fn partial_ingest_without_unkeyed_record_is_not_complete() {
    let r = fixture_with_partial_ingest(71, 1, true, false, true);
    assert!(r.unkeyed_records_in_load_order().is_empty());
    assert_eq!(
        r.plugins()[1].ingest_state,
        ck_store::PluginIngestState::Partial
    );
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    assert!(g.catalog_is_partial());
    assert_eq!(
        g.direct(handle(&r, A)).unwrap()[3].status,
        Resolution::AbsentFromPartialRegistry
    );
}

#[test]
fn compact_fields_not_retained_are_not_proof_of_no_links() {
    let r = registry(71, 1, false);
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    assert!(g.links().is_empty());
    assert!(matches!(
        g.row(handle(&r, A)).unwrap().coverage,
        Coverage::FieldsNotRetained(_)
    ));
}

#[test]
fn update_replaces_incoming_and_outgoing_and_matches_independent_rebuild() {
    let r = registry(71, 1, true);
    let types = ExpectedTypes::default();
    let mut g = LinkGraph::build(&r, &policy(), &types).unwrap();
    let a = handle(&r, A);
    let b = handle(&r, B);
    let old_b = g.row(b).unwrap().winner;
    let missing = g.direct(a).unwrap()[3].fact.stable_key().unwrap();
    assert_eq!(g.incoming(missing).count(), 1);
    let mut p = StandaloneWinnerPolicy::strict_last_eligible();
    p.ignored_policy = IgnoredVersionPolicy::IncludeIgnored;
    let p = WinnerPolicy::ExplicitStandalone(p);
    g.replace(&r, &p, &types).unwrap();
    let full = LinkGraph::build(&r, &p, &types).unwrap();
    assert_eq!(g.links(), full.links());
    assert_ne!(g.row(b).unwrap().winner, old_b);
    assert_eq!(
        g.direct(a).unwrap()[0].status,
        Resolution::Winner(g.row(b).unwrap().winner)
    );
    assert_eq!(
        g.direct(b).unwrap()[0].fact.raw.source_revision(),
        Some(SourceRevision(2))
    );
    assert_eq!(g.direct(b).unwrap()[0].fact.raw_u32(), ABSENT);
    assert_eq!(g.incoming(missing).count(), 2);
    assert_eq!(
        g.incoming(missing).collect::<Vec<_>>(),
        full.incoming(missing).collect::<Vec<_>>()
    );
    assert_eq!(g.incoming(&r.form(a).unwrap().stable_key).count(), 1);
    for h in r.forms_in_canonical_key_order() {
        let key = &r.form(*h).unwrap().stable_key;
        assert_eq!(
            g.incoming(key).collect::<Vec<_>>(),
            full.incoming(key).collect::<Vec<_>>()
        );
    }
}

#[test]
fn equal_generation_foreign_handles_and_new_revision_are_not_interchangeable() {
    let first = registry(71, 1, true);
    let second = registry(71, 99, true);
    let third = registry(72, 100, true);
    let types = ExpectedTypes::default();
    let mut g = LinkGraph::build(&first, &policy(), &types).unwrap();
    assert_ne!(first.store_id(), second.store_id());
    for r in [&second, &third] {
        let old = g.registry();
        g.replace(r, &policy(), &types).unwrap();
        assert!(g.direct(handle(old, A)).is_err());
        let edges = g.direct(handle(r, A)).unwrap();
        assert_eq!(edges[0].fact.raw_u32(), GONE);
        assert!(matches!(
            edges[0].status,
            Resolution::Winner(WinnerOutcome::Deleted { .. })
        ));
        let full = LinkGraph::build(r, &policy(), &types).unwrap();
        assert_eq!(g.links(), full.links());
        assert_eq!(
            g.incoming(&r.form(handle(r, B)).unwrap().stable_key)
                .count(),
            2
        );
        assert_eq!(
            g.incoming(&r.form(handle(r, GONE)).unwrap().stable_key)
                .count(),
            2
        );
        assert_eq!(edges[0].fact.raw.source_revision(), r.plugins()[0].revision);
        assert_eq!(edges[0].source.session_generation(), r.session_generation());
    }
}

#[test]
fn expected_type_applies_only_to_the_qualified_field_and_occurrence() {
    let r = registry(71, 1, true);
    let a = handle(&r, A);
    let mut types = ExpectedTypes::default();
    let graph = LinkGraph::build(&r, &policy(), &types).unwrap();
    let first = graph.direct(a).unwrap()[0].path;
    types.insert(M, V, first, R);
    types.insert(M, V + 1, FieldPath::root(ONE, 1), R);
    let g = LinkGraph::build(&r, &policy(), &types).unwrap();
    let edges = g.direct(a).unwrap();
    assert_eq!(edges[0].expected, Some(R));
    assert!(matches!(
        edges[0].status,
        Resolution::TypeMismatch { actual: M, .. }
    ));
    assert_eq!(edges[1].expected, None);
    assert!(matches!(edges[1].status, Resolution::Winner(_)));
    assert_eq!(
        g.incoming(&r.form(handle(&r, B)).unwrap().stable_key)
            .count(),
        3
    );
}

#[test]
fn absent_winner_authority_is_not_a_dangling_target_or_an_empty_record() {
    let r = registry(71, 1, true);
    let g = LinkGraph::build(
        &r,
        &WinnerPolicy::RequireConfirmedTypeRule(ConfirmedRuleTable::empty()),
        &ExpectedTypes::default(),
    )
    .unwrap();
    assert!(matches!(
        g.row(handle(&r, A)).unwrap().winner,
        WinnerOutcome::UnconfirmedPolicy { .. }
    ));
    assert_eq!(
        g.row(handle(&r, A)).unwrap().coverage,
        Coverage::NoActiveWinner
    );
    assert!(g.links().is_empty());
}
