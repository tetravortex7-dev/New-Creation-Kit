#[path = "../../ck-init/tests/fixture/mod.rs"]
mod fixture;

use super::*;
use ck_init::{flst_projection_schema, InitPlan};
use ck_links::ExpectedTypes;
use ck_store::FormRegistry;
use ck_usage::{Event, Source};
use fixture::{handle, policy, record, registry, sub};

fn sample() -> FormRegistry {
    let list = |id: u32| record(FLST, id, 0, 131, &sub(LNAM, &0x805u32.to_le_bytes()));
    let kw = FourCc(*b"KYWD");
    registry(
        vec![
            (
                FLST,
                vec![list(0x804), list(0x803), list(0x802), list(0x801)],
            ),
            (kw, vec![record(kw, 0x805, 0, 131, &[])]),
        ],
        Some(flst_projection_schema()),
        true,
    )
}

fn equiv(g: &LinkGraph<'_>, rows: &[InitRow], u: Option<&Usage>) {
    let a = validate(g, rows, u);
    let b = super::parallel::validate_pair(g, rows, u);
    match (a, b) {
        (Ok(a), Ok(b)) => {
            assert_eq!(a.forms, b.forms);
            assert_eq!(a.init_is_complete, b.init_is_complete);
            assert_eq!(a.catalog_is_partial, b.catalog_is_partial);
            assert_eq!(a.repair.groups(), b.repair.groups());
        }
        (Err(a), Err(b)) => assert_eq!(a, b),
        _ => panic!("sequential and two-worker outcomes disagree"),
    }
}

#[test]
fn pair_preserves_global_order_repairs_and_usage() {
    let r = sample();
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    let plan = InitPlan::new(&g);
    let mut rows: Vec<_> = plan
        .order()
        .iter()
        .map(|&h| plan.prepare(h).unwrap())
        .collect();
    let bad = rows[0].winner.active_version().unwrap().into();
    for index in [1, 3] {
        let InitOutcome::PartialFormList(slots) = &mut rows[index].outcome else {
            panic!()
        };
        slots[0].target = bad;
    }
    for n in 0..=rows.len() {
        equiv(&g, &rows[..n], None);
    }
    let owner = Identity::from_form(handle(&r, 0x804)).unwrap();
    let mut u = Usage::new(owner.source());
    u.apply(owner, Event::ObserveExisting).unwrap();
    equiv(&g, &rows, Some(&u));
    let v = parallel::validate_pair(&g, &rows, Some(&u)).unwrap();
    assert_eq!(v.forms[3].usage, UsageEvidence::Partial(Gap::UnknownOrigin));
    assert_eq!(
        v.repair
            .groups()
            .iter()
            .map(|x| x.row_index)
            .collect::<Vec<_>>(),
        [1, 3]
    );
    assert_eq!(v.repair.apply(&mut rows), Ok(2));
    assert_eq!(v.repair.apply(&mut rows), Ok(0));
    equiv(&g, &rows, Some(&u));
    let stale = Usage::new(Source::Registry {
        store: r.store_id().raw(),
        session: r.session_generation().raw() + 1,
    });
    equiv(&g, &rows, Some(&stale));
    assert_eq!(
        parallel::validate_pair(&g, &rows, Some(&stale))
            .unwrap()
            .forms[3]
            .usage,
        UsageEvidence::Unavailable(UsageError::WrongSource)
    );
}

#[test]
fn pair_rejects_earliest_error_in_either_range_and_foreign_inputs() {
    let r = sample();
    let other = sample();
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    let foreign = LinkGraph::build(&other, &policy(), &ExpectedTypes::default()).unwrap();
    let plan = InitPlan::new(&g);
    let mut rows: Vec<_> = plan
        .order()
        .iter()
        .map(|&h| plan.prepare(h).unwrap())
        .collect();
    equiv(&foreign, &rows, None);
    let foreign_vid = foreign
        .row(handle(&other, 0x805))
        .unwrap()
        .winner
        .active_version()
        .unwrap();
    let InitOutcome::PartialFormList(slots) = &mut rows[3].outcome else {
        panic!()
    };
    slots[0].target = foreign_vid.into();
    equiv(&g, &rows, None);
    assert!(matches!(
        parallel::validate_pair(&g, &rows, None).unwrap().forms[3].diagnostics[..],
        [Diagnostic::ForeignTarget { index: 0, .. }]
    ));
    rows.swap(2, 3);
    equiv(&g, &rows, None);
    assert!(matches!(
        parallel::validate_pair(&g, &rows, None),
        Err(Error::InitOrder { at: 2 })
    ));
    rows.swap(0, 1);
    equiv(&g, &rows, None);
    assert!(matches!(
        parallel::validate_pair(&g, &rows, None),
        Err(Error::InitOrder { at: 0 })
    ));
    rows.push(plan.prepare(plan.order()[0]).unwrap());
    equiv(&g, &rows, None);
    assert!(matches!(
        parallel::validate_pair(&g, &rows, None),
        Err(Error::ExtraInitRows)
    ));
}

#[test]
fn pair_preserves_empty_and_incomplete_catalog() {
    let kw = FourCc(*b"KYWD");
    let r = registry(
        vec![(kw, vec![record(kw, 0x01000803, 0, 131, &[])])],
        None,
        true,
    );
    let g = LinkGraph::build(&r, &policy(), &ExpectedTypes::default()).unwrap();
    equiv(&g, &[], None);
    let v = parallel::validate_pair(&g, &[], None).unwrap();
    assert!(v.catalog_is_partial && v.init_is_complete && v.forms.is_empty());
}
