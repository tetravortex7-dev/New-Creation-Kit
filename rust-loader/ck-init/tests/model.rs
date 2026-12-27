mod fixture;

use ck_fields::{
    Cardinality, FieldKind, FieldPath, FieldRule, OrderConstraint, RecordSchema, SchemaCoverage,
    VersionSpec,
};
use ck_format::FourCc;
use ck_init::{flst_projection_schema, InitOutcome, InitPlan, InitReason, Transition, FLST, LNAM};
use ck_links::{ExpectedTypes, LinkGraph, Resolution};
use ck_store::{FormRegistry, WinnerOutcome, RECORD_FLAG_DELETED};
use fixture::{handle, policy, record, registry, sub};
const OTHER: FourCc = FourCc(*b"KYWD");
const A: u32 = 0x801;
const B: u32 = 0x802;
const C: u32 = 0x803;
fn list(id: u32, ids: &[u32]) -> Vec<u8> {
    let fields = ids
        .iter()
        .flat_map(|v| sub(LNAM, &v.to_le_bytes()))
        .collect::<Vec<_>>();
    record(FLST, id, 0, 131, &fields)
}
fn build(ids: &[u32], target_flags: u32) -> FormRegistry {
    registry(
        vec![
            (FLST, vec![list(A, ids)]),
            (OTHER, vec![record(OTHER, B, target_flags, 131, &[])]),
        ],
        Some(flst_projection_schema()),
        true,
    )
}
fn graph(r: &FormRegistry) -> LinkGraph<'_> {
    LinkGraph::build(r, &policy(), &ExpectedTypes::default()).unwrap()
}

#[test]
fn exact_transitions_separate_planning_from_publication_and_repeats_are_noops() {
    let r = build(&[B, B, A], 0);
    let g = graph(&r);
    let a = handle(&r, A);
    let b = handle(&r, B);
    let mut e = InitPlan::new(&g).start();
    assert_eq!(e.step().unwrap(), Some(Transition::Checked(a)));
    assert!(e.rows().is_empty());
    assert_eq!(e.pending().unwrap().form, a);
    assert_eq!(e.step().unwrap(), Some(Transition::AppliedProjection(a)));
    assert!(e.pending().is_none());
    let InitOutcome::PartialFormList(slots) = &e.rows()[0].outcome else {
        panic!()
    };
    assert_eq!(
        slots.iter().map(|s| s.raw_id).collect::<Vec<_>>(),
        [B, B, A]
    );
    assert_eq!(
        slots[0].target,
        g.row(b).unwrap().winner.active_version().unwrap()
    );
    assert_eq!(slots[1].target, slots[0].target);
    assert_eq!(
        slots[2].target,
        g.row(a).unwrap().winner.active_version().unwrap()
    );
    assert_eq!(e.step().unwrap(), Some(Transition::Checked(b)));
    assert_eq!(e.step().unwrap(), Some(Transition::Deferred(b)));
    assert_eq!(e.step().unwrap(), None);
    assert_eq!(e.run().unwrap().len(), 2);
    assert_eq!(e.run().unwrap().len(), 2);
}
#[test]
fn cycles_bind_registered_winners_without_recursive_callbacks() {
    let r = registry(
        vec![(FLST, vec![list(B, &[A]), list(A, &[B])])],
        Some(flst_projection_schema()),
        true,
    );
    let g = graph(&r);
    let mut e = InitPlan::new(&g).start();
    let rows = e.run().unwrap();
    assert_eq!(
        rows.iter().map(|r| r.form).collect::<Vec<_>>(),
        [handle(&r, A), handle(&r, B)]
    );
    for (row, id) in rows.iter().zip([B, A]) {
        let InitOutcome::PartialFormList(slots) = &row.outcome else {
            panic!()
        };
        assert_eq!(slots.len(), 1);
        assert_eq!(
            slots[0].target,
            g.row(handle(&r, id))
                .unwrap()
                .winner
                .active_version()
                .unwrap()
        );
    }
}
#[test]
fn failure_in_late_slot_has_no_partial_effect_and_rebuild_repairs() {
    let r = build(&[B, C], 0);
    let g = graph(&r);
    let mut e = InitPlan::new(&g).start();
    let before = e.run().unwrap();
    assert!(matches!(
        before[0].outcome,
        InitOutcome::NotApplied(InitReason::Unbound {
            raw_id: C,
            status: Resolution::AbsentFromRegistry,
            ..
        })
    ));
    let repaired = registry(
        vec![
            (FLST, vec![list(A, &[B, C])]),
            (
                OTHER,
                vec![record(OTHER, B, 0, 131, &[]), record(OTHER, C, 0, 131, &[])],
            ),
        ],
        Some(flst_projection_schema()),
        true,
    );
    let rg = graph(&repaired);
    let new = InitPlan::new(&rg);
    assert!(new.prepare(handle(&r, A)).is_err());
    let mut re = new.start();
    let after = re.run().unwrap();
    let InitOutcome::PartialFormList(slots) = &after[0].outcome else {
        panic!()
    };
    assert_eq!(slots.iter().map(|s| s.raw_id).collect::<Vec<_>>(), [B, C]);
    assert!(matches!(before[0].outcome, InitOutcome::NotApplied(_)));
}
#[test]
fn missing_and_null_are_distinct_from_a_supported_empty_list() {
    let r = build(&[], 0);
    let g = graph(&r);
    assert_eq!(
        InitPlan::new(&g).prepare(handle(&r, A)).unwrap().outcome,
        InitOutcome::PartialFormList(vec![])
    );
    for (id, status) in [
        (0, Resolution::Null),
        (C, Resolution::AbsentFromRegistry),
        (0x01000803, Resolution::UnresolvedId),
    ] {
        let r = build(&[id], 0);
        let g = graph(&r);
        assert!(
            matches!(InitPlan::new(&g).prepare(handle(&r,A)).unwrap().outcome,InitOutcome::NotApplied(InitReason::Unbound{raw_id,status:s,..}) if raw_id==id && s==status)
        );
    }
}
#[test]
fn deleted_targets_and_inactive_sources_never_bind() {
    let r = build(&[B], RECORD_FLAG_DELETED);
    let g = graph(&r);
    assert!(matches!(
        InitPlan::new(&g).prepare(handle(&r, A)).unwrap().outcome,
        InitOutcome::NotApplied(InitReason::Unbound {
            status: Resolution::Winner(WinnerOutcome::Deleted { .. }),
            ..
        })
    ));
    assert!(matches!(
        InitPlan::new(&g).prepare(handle(&r, B)).unwrap().outcome,
        InitOutcome::NotApplied(InitReason::Inactive(WinnerOutcome::Deleted { .. }))
    ));
}
#[test]
fn declared_target_mismatch_remains_explicit() {
    let r = build(&[B], 0);
    let plain = graph(&r);
    let path = plain.direct(handle(&r, A)).unwrap()[0].path;
    let mut expected = ExpectedTypes::default();
    expected.insert(FLST, 131, path, FLST);
    let g = LinkGraph::build(&r, &policy(), &expected).unwrap();
    assert!(matches!(
        InitPlan::new(&g).prepare(handle(&r, A)).unwrap().outcome,
        InitOutcome::NotApplied(InitReason::Unbound {
            status: Resolution::TypeMismatch { actual: OTHER, .. },
            ..
        })
    ));
}
#[test]
fn absent_schema_and_compact_retention_are_not_empty_lists() {
    for (schema, retain, want) in [
        (None, true, InitReason::OpaqueBody),
        (
            Some(flst_projection_schema()),
            false,
            InitReason::FieldsNotRetained,
        ),
    ] {
        let r = registry(vec![(FLST, vec![list(A, &[A])])], schema, retain);
        let g = graph(&r);
        assert_eq!(
            InitPlan::new(&g).prepare(handle(&r, A)).unwrap().outcome,
            InitOutcome::NotApplied(want)
        );
    }
}
#[test]
fn unknown_type_and_unknown_version_never_call_native() {
    let r = registry(
        vec![
            (FLST, vec![record(FLST, A, 0, 130, &[])]),
            (OTHER, vec![record(OTHER, B, 0, 131, &[])]),
        ],
        Some(flst_projection_schema()),
        true,
    );
    let g = graph(&r);
    for (id, k, v) in [(A, FLST, 130), (B, OTHER, 131)] {
        assert_eq!(
            InitPlan::new(&g).prepare(handle(&r, id)).unwrap().outcome,
            InitOutcome::NotApplied(InitReason::NativeOnly {
                kind: k,
                internal_version: v
            })
        );
    }
}
#[test]
fn opaque_or_array_list_slot_cannot_disappear_from_projection() {
    for rules in [
        vec![],
        vec![FieldRule::root(
            LNAM,
            FieldKind::FormIdArray,
            Cardinality::ZeroOrMore,
            OrderConstraint::Any,
        )],
    ] {
        let s = RecordSchema::new(
            FLST,
            VersionSpec::Exact(131),
            SchemaCoverage::Partial,
            rules,
        );
        let r = registry(vec![(FLST, vec![list(A, &[A])])], Some(s), true);
        let g = graph(&r);
        assert!(
            matches!(InitPlan::new(&g).prepare(handle(&r,A)).unwrap().outcome, InitOutcome::NotApplied(InitReason::UnsupportedSlot{path}) if path==FieldPath::root(LNAM,0))
        );
    }
}
#[test]
fn incomplete_catalog_defers_even_a_locally_resolved_reference() {
    let r = registry(
        vec![
            (FLST, vec![list(A, &[A])]),
            (OTHER, vec![record(OTHER, 0x01000803, 0, 131, &[])]),
        ],
        Some(flst_projection_schema()),
        true,
    );
    let g = graph(&r);
    assert!(g.catalog_is_partial());
    assert_eq!(
        InitPlan::new(&g).prepare(handle(&r, A)).unwrap().outcome,
        InitOutcome::NotApplied(InitReason::PartialCatalog)
    );
}

#[test]
fn draining_after_partial_publication_preserves_pending_and_every_ordered_row() {
    let records = (0x802..0x8a2)
        .map(|id| record(OTHER, id, 0, 131, &[]))
        .collect();
    let r = registry(
        vec![(OTHER, records), (FLST, vec![list(A, &[B, B])])],
        Some(flst_projection_schema()),
        true,
    );
    let g = graph(&r);
    let mut expected = InitPlan::new(&g).start();
    while expected.step().unwrap().is_some() {}
    let mut actual = InitPlan::new(&g).start();
    for _ in 0..17 {
        assert!(actual.step().unwrap().is_some());
    }
    assert_eq!(actual.rows().len(), 8);
    assert_eq!(actual.pending().unwrap().form, InitPlan::new(&g).order()[8]);
    assert_eq!(actual.run().unwrap(), expected.rows());
    assert!(actual.pending().is_none());
    assert_eq!(actual.run().unwrap(), expected.rows());
    assert!(actual.step().unwrap().is_none());
}
