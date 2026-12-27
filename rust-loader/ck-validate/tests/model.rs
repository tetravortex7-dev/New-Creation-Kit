#[path = "../../ck-init/tests/fixture/mod.rs"]
mod fixture;

use ck_format::FourCc;
use ck_init::{flst_projection_schema, InitOutcome, InitPlan, InitRow, ListSlot, FLST, LNAM};
use ck_links::{ExpectedTypes, LinkGraph, Resolution};
use ck_store::{FormRegistry, RECORD_FLAG_DELETED};
use ck_usage::{Error as UsageError, Event, Gap, Identity, Source, Usage};
use ck_validate::{validate, Diagnostic as D, Error, Scope, UsageEvidence};
use fixture::{handle, policy, record, registry, sub};

const A: u32 = 0x801;
const B: u32 = 0x802;
const C: u32 = 0x803;
const Z: u32 = 0x807;
const KYWD: FourCc = FourCc(*b"KYWD");
const LCTN: FourCc = FourCc(*b"LCTN");

fn list(id: u32, ids: &[u32]) -> Vec<u8> {
    record(
        FLST,
        id,
        0,
        131,
        &ids.iter()
            .flat_map(|n| sub(LNAM, &n.to_le_bytes()))
            .collect::<Vec<_>>(),
    )
}
fn sample(ids: &[u32]) -> FormRegistry {
    registry(
        vec![
            (FLST, vec![list(B, &[C]), list(A, ids)]),
            (KYWD, vec![record(KYWD, C, 0, 131, &[])]),
        ],
        Some(flst_projection_schema()),
        true,
    )
}
fn graph(r: &FormRegistry) -> LinkGraph<'_> {
    LinkGraph::build(r, &policy(), &ExpectedTypes::default()).unwrap()
}
fn init(g: &LinkGraph) -> Vec<InitRow> {
    let p = InitPlan::new(g);
    p.order().iter().map(|&f| p.prepare(f).unwrap()).collect()
}
fn slots(r: &mut InitRow) -> &mut Vec<ListSlot> {
    let InitOutcome::PartialFormList(s) = &mut r.outcome else {
        panic!()
    };
    s
}

#[test]
fn canonical_order_repeats_self_and_empty_are_partial_only() {
    for ids in [&[][..], &[C, A, C][..]] {
        let r = sample(ids);
        let g = graph(&r);
        let mut e = InitPlan::new(&g).start();
        let v = validate(&g, e.run().unwrap(), None).unwrap();
        assert_eq!(
            v.forms.iter().map(|f| f.form).collect::<Vec<_>>(),
            [handle(&r, A), handle(&r, B), handle(&r, C)]
        );
        for i in [0, 1] {
            assert_eq!(v.forms[i].scope, Scope::PartialFormList);
            assert!(v.forms[i].diagnostics.is_empty());
        }
        assert_eq!(
            v.forms[2].scope,
            Scope::NativeOnly {
                kind: KYWD,
                version: 131
            }
        );
        assert!(v.repair.groups().is_empty());
    }
}

#[test]
fn all_unresolved_entries_report_in_order_no_delete_or_invent() {
    let r = sample(&[Z, 0, C, 0x01000811, Z]);
    let g = graph(&r);
    let rows = init(&g);
    let v = validate(&g, &rows, None).unwrap();
    let warnings: Vec<_> = v.forms[0]
        .diagnostics
        .iter()
        .map(|d| match d {
            D::Unbound { path, raw, status } => (path.leaf().occurrence, *raw, *status),
            _ => panic!("{d:?}"),
        })
        .collect();
    assert_eq!(
        warnings,
        [
            (0, Z, Resolution::AbsentFromRegistry),
            (1, 0, Resolution::Null),
            (3, 0x01000811, Resolution::UnresolvedId),
            (4, Z, Resolution::AbsentFromRegistry)
        ]
    );
    assert_eq!(v.forms[0].scope, Scope::Blocked);
    assert!(v.repair.groups().is_empty());
}

#[test]
fn read_only_report_explicit_repair_recheck_and_idempotence() {
    let r = sample(&[C, C, B]);
    let g = graph(&r);
    let mut rows = init(&g);
    let bad = rows[0].winner.active_version().unwrap();
    let valid = rows[2].winner.active_version().unwrap();
    slots(&mut rows[0])[1].target = bad.into();
    let v = validate(&g, &rows, None).unwrap();
    assert_eq!(v.repair.groups().len(), 1);
    let p = &v.repair.groups()[0];
    assert_eq!(p.form, handle(&r, A));
    assert_eq!(p.changes.len(), 1);
    assert_eq!(
        (
            p.changes[0].index,
            p.changes[0].raw_id,
            p.changes[0].previous,
            p.changes[0].replacement
        ),
        (1, C, bad.into(), valid.into())
    );
    assert_eq!(slots(&mut rows[0])[1].target, bad);
    assert_eq!(v.repair.apply(&mut rows), Ok(1));
    assert_eq!(v.repair.apply(&mut rows), Ok(0));
    assert_eq!(
        slots(&mut rows[0])
            .iter()
            .map(|s| s.raw_id)
            .collect::<Vec<_>>(),
        [C, C, B]
    );
    assert_eq!(slots(&mut rows[0])[1].target, valid);
    let post = validate(&g, &rows, None).unwrap();
    assert_eq!(post.forms[0].scope, Scope::PartialFormList);
    assert!(post.repair.groups().is_empty());
}

#[test]
fn batch_preflight_before_writes_including_changes_of_correct_sibling() {
    let r = sample(&[C, C]);
    let g = graph(&r);
    let mut rows = init(&g);
    let bad = rows[0].winner.active_version().unwrap();
    slots(&mut rows[0])[0].target = bad.into();
    slots(&mut rows[1])[0].target = bad.into();
    let p = validate(&g, &rows, None).unwrap().repair;
    assert_eq!(p.groups().len(), 2);
    slots(&mut rows[1])[0].raw_id = Z;
    assert_eq!(p.apply(&mut rows), Err(Error::StalePlan));
    assert_eq!(slots(&mut rows[0])[0].target, bad);
    slots(&mut rows[1])[0].raw_id = C;
    slots(&mut rows[0])[1].target = bad.into();
    assert_eq!(p.apply(&mut rows), Err(Error::StalePlan));
    assert_eq!(slots(&mut rows[1])[0].target, bad);
    slots(&mut rows[0]).pop();
    assert_eq!(p.apply(&mut rows), Err(Error::StalePlan));
}

#[test]
fn wrong_shape_raw_or_winner_has_no_repair() {
    let r = sample(&[C, C, B]);
    let g = graph(&r);
    let mut rows = init(&g);
    let bad = rows[0].winner.active_version().unwrap();
    let s = slots(&mut rows[0]);
    s[0].target = bad.into();
    s[1].raw_id = B;
    s.pop();
    let v = validate(&g, &rows, None).unwrap();
    assert_eq!(v.forms[0].scope, Scope::Blocked);
    assert!(v.repair.groups().is_empty());
    assert!(matches!(
        &v.forms[0].diagnostics[..],
        [
            D::WrongTarget(_),
            D::WrongRawId { index: 1, .. },
            D::SlotCount {
                expected: 3,
                observed: 2
            }
        ]
    ));
    rows[0].winner = rows[1].winner;
    assert!(matches!(
        &validate(&g, &rows, None).unwrap().forms[0].diagnostics[..],
        [D::WinnerChanged]
    ));
}

#[test]
fn missing_rows_wrong_order_foreign_registry_and_handle() {
    let r = sample(&[C]);
    let g = graph(&r);
    let mut rows = init(&g);
    let truncated = validate(&g, &rows[..1], None).unwrap();
    assert_eq!(truncated.forms[1].diagnostics, [D::InitMissing]);
    assert_eq!(truncated.forms[1].scope, Scope::Blocked);
    rows.swap(0, 1);
    assert!(matches!(
        validate(&g, &rows, None),
        Err(Error::InitOrder { at: 0 })
    ));
    rows.swap(0, 1);
    rows.push(InitPlan::new(&g).prepare(handle(&r, A)).unwrap());
    assert!(matches!(
        validate(&g, &rows, None),
        Err(Error::ExtraInitRows)
    ));
    rows.pop();
    let r2 = sample(&[C]);
    let g2 = graph(&r2);
    let other = init(&g2);
    assert!(matches!(
        validate(&g, &other, None),
        Err(Error::InitOrder { at: 0 })
    ));
    slots(&mut rows[0])[0].target = other[2].winner.active_version().unwrap().into();
    let v = validate(&g, &rows, None).unwrap();
    assert!(matches!(
        v.forms[0].diagnostics[..],
        [D::ForeignTarget { index: 0, .. }]
    ));
    assert!(v.repair.groups().is_empty());
}

#[test]
fn usage_not_supplied_missing_partial_and_known_are_distinct_facts() {
    let r = sample(&[]);
    let g = graph(&r);
    let rows = init(&g);
    let owner = Identity::from_form(handle(&r, A)).unwrap();
    let mut u = Usage::new(owner.source());
    assert_eq!(
        validate(&g, &rows, None).unwrap().forms[0].usage,
        UsageEvidence::NotSupplied
    );
    assert_eq!(
        validate(&g, &rows, Some(&u)).unwrap().forms[0].usage,
        UsageEvidence::Unavailable(UsageError::UnseenOwner)
    );
    u.apply(owner, Event::ObserveExisting).unwrap();
    assert_eq!(
        validate(&g, &rows, Some(&u)).unwrap().forms[0].usage,
        UsageEvidence::Partial(Gap::UnknownOrigin)
    );
    u.apply(owner, Event::Snapshot(vec![])).unwrap();
    let result = validate(&g, &rows, Some(&u)).unwrap();
    assert_eq!(result.forms[0].usage, UsageEvidence::KnownRows(0));
    assert_eq!(result.forms[0].scope, Scope::PartialFormList);
    let wrong = Usage::new(Source::Capture(0));
    assert_eq!(
        validate(&g, &rows, Some(&wrong)).unwrap().forms[0].usage,
        UsageEvidence::Unavailable(UsageError::WrongSource)
    );
}

#[test]
fn deleted_native_lctn_and_version_130_never_get_schema_repair() {
    let r = registry(
        vec![
            (
                FLST,
                vec![
                    record(FLST, A, 0, 130, &[]),
                    record(FLST, B, RECORD_FLAG_DELETED, 131, &[]),
                ],
            ),
            (LCTN, vec![record(LCTN, C, 0, 131, &[])]),
        ],
        Some(flst_projection_schema()),
        true,
    );
    let g = graph(&r);
    let mut rows = init(&g);
    let v = validate(&g, &rows, None).unwrap();
    assert_eq!(
        v.forms[0].scope,
        Scope::NativeOnly {
            kind: FLST,
            version: 130
        }
    );
    assert_eq!(v.forms[1].scope, Scope::Inactive);
    assert_eq!(
        v.forms[2].scope,
        Scope::NativeOnly {
            kind: LCTN,
            version: 131
        }
    );
    rows[2].outcome = InitOutcome::PartialFormList(vec![]);
    let v = validate(&g, &rows, None).unwrap();
    assert_eq!(v.forms[2].diagnostics, [D::UnexpectedProjection]);
    assert!(v.repair.groups().is_empty());
}

#[test]
fn unknown_schema_and_unretained_body_are_not_empty_lists() {
    for (schema, retain, expected) in [
        (None, true, D::OpaqueBody),
        (Some(flst_projection_schema()), false, D::FieldsNotRetained),
    ] {
        let r = registry(vec![(FLST, vec![list(A, &[])])], schema, retain);
        let g = graph(&r);
        let v = validate(&g, &init(&g), None).unwrap();
        assert_eq!(v.forms[0].diagnostics, [expected]);
        assert_eq!(v.forms[0].scope, Scope::Blocked);
        assert!(v.repair.groups().is_empty());
    }
}

#[test]
fn partial_catalog_blocks_locally_resolved_self_link() {
    let r = registry(
        vec![
            (FLST, vec![list(A, &[A])]),
            (KYWD, vec![record(KYWD, 0x01000803, 0, 131, &[])]),
        ],
        Some(flst_projection_schema()),
        true,
    );
    let g = graph(&r);
    assert!(g.catalog_is_partial());
    let rows = init(&g);
    let v = validate(&g, &rows, None).unwrap();
    let a = v.forms.iter().find(|f| f.form == handle(&r, A)).unwrap();
    assert_eq!(a.scope, Scope::Blocked);
    assert_eq!(a.diagnostics, [D::PartialCatalog]);
    assert!(v.repair.groups().is_empty());
}

#[test]
fn edited_batch_cannot_reuse_plan_after_shape_or_order_changes() {
    let r = sample(&[C, C]);
    let g = graph(&r);
    let mut rows = init(&g);
    let bad = rows[0].winner.active_version().unwrap();
    slots(&mut rows[0])[1].target = bad.into();
    let p = validate(&g, &rows, None).unwrap().repair;
    let third = rows.pop().unwrap();
    assert_eq!(p.apply(&mut rows), Err(Error::StalePlan));
    rows.push(third);
    rows.swap(1, 2);
    assert_eq!(p.apply(&mut rows), Err(Error::StalePlan));
    assert_eq!(slots(&mut rows[0])[1].target, bad);
}

#[test]
fn unsupported_array_shape_emits_one_diagnostic_per_occurrence() {
    use ck_fields::{
        Cardinality, FieldKind, FieldPath, FieldRule, OrderConstraint, RecordSchema,
        SchemaCoverage, VersionSpec,
    };
    let wrong = RecordSchema::new(
        FLST,
        VersionSpec::Exact(131),
        SchemaCoverage::Partial,
        vec![FieldRule::root(
            LNAM,
            FieldKind::FormIdArray,
            Cardinality::ZeroOrMore,
            OrderConstraint::Any,
        )],
    );
    let data = [
        sub(LNAM, &[A.to_le_bytes(), A.to_le_bytes()].concat()),
        sub(LNAM, &A.to_le_bytes()),
    ]
    .concat();
    let r = registry(
        vec![(FLST, vec![record(FLST, A, 0, 131, &data)])],
        Some(wrong),
        true,
    );
    let g = graph(&r);
    let v = validate(&g, &init(&g), None).unwrap();
    assert_eq!(v.forms[0].scope, Scope::Blocked);
    assert_eq!(
        v.forms[0].diagnostics,
        [
            D::UnsupportedSlot(FieldPath::root(LNAM, 0)),
            D::UnsupportedSlot(FieldPath::root(LNAM, 1))
        ]
    );
    assert!(v.repair.groups().is_empty());
}

#[test]
fn declared_type_mismatch_is_not_a_repair_permission() {
    let r = sample(&[C]);
    let plain = graph(&r);
    let path = plain.direct(handle(&r, A)).unwrap()[0].path;
    let mut types = ExpectedTypes::default();
    types.insert(FLST, 131, path, FLST);
    let g = LinkGraph::build(&r, &policy(), &types).unwrap();
    let v = validate(&g, &init(&g), None).unwrap();
    assert!(matches!(
        v.forms[0].diagnostics[..],
        [D::Unbound {
            raw: C,
            status: Resolution::TypeMismatch { actual: KYWD, .. },
            ..
        }]
    ));
    assert_eq!(v.forms[0].scope, Scope::Blocked);
    assert!(v.repair.groups().is_empty());
}

#[test]
fn partial_catalog_without_any_registered_forms_is_not_clean_evidence() {
    let r = registry(
        vec![(KYWD, vec![record(KYWD, 0x01000803, 0, 131, &[])])],
        Some(flst_projection_schema()),
        true,
    );
    let g = graph(&r);
    let v = validate(&g, &[], None).unwrap();
    assert!(v.forms.is_empty());
    assert!(v.catalog_is_partial);
    assert!(v.init_is_complete);
    let complete = sample(&[]);
    let g = graph(&complete);
    let v = validate(&g, &[], None).unwrap();
    assert!(!v.catalog_is_partial);
    assert!(!v.init_is_complete);
}
