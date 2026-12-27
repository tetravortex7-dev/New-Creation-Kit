use ck_usage::{Error, Event::*, Gap, Identity, Row, Source, State, Usage};
use std::num::NonZeroU32;

fn gen(slot: u64, g: u32) -> Identity {
    Identity::capture(12, slot, NonZeroU32::new(g).unwrap())
}
fn id(slot: u64) -> Identity {
    gen(slot, 1)
}
fn row(cell: Identity, count: u32) -> Row {
    Row {
        cell,
        reference: None,
        count,
    }
}
fn setup() -> (Usage, Identity) {
    let mut u = Usage::new(Source::Capture(12));
    let o = id(1);
    u.apply(o, ConstructEmpty).unwrap();
    (u, o)
}
fn add(u: &mut Usage, o: Identity, c: Identity) {
    u.apply(
        o,
        OrdinaryAdd {
            cell: c,
            argument: None,
        },
    )
    .unwrap();
}
fn known(u: &Usage, o: Identity, rows: &[Row]) {
    assert_eq!(u.state(o), Ok(&State::Known(rows.to_vec())));
}

#[test]
fn cap_owner_43_matches_native_ordered_final_census() {
    let mut u = Usage::new(Source::Capture(12));
    let owner = id(43);
    let mut expected = Vec::new();
    let mut last = 0;
    let mut adds = 0;
    for line in include_str!("data/cap-owner-43.txt").lines() {
        let mut it = line.split_ascii_whitespace();
        let op = it.next().unwrap();
        let mut n = || it.next().unwrap().parse::<u64>().unwrap();
        match op {
            "owner" => {
                assert_eq!(n(), owner.slot());
                last = n();
                u.apply(owner, ConstructEmpty).unwrap();
            }
            "add" => {
                let seq = n();
                assert!(seq > last);
                last = seq;
                let c = id(n());
                let arg = id(n());
                u.apply(
                    owner,
                    OrdinaryAdd {
                        cell: c,
                        argument: Some(arg),
                    },
                )
                .unwrap();
                adds += 1;
            }
            "row" => {
                expected.push(row(id(n()), u32::try_from(n()).unwrap()));
            }
            _ => panic!(),
        }
        assert!(it.next().is_none());
    }
    assert_eq!((last, adds, expected.len()), (1231112, 36, 23));
    known(&u, owner, &expected);
}

#[test]
fn interleaved_owners_and_cell_revisits_preserve_first_appearance() {
    let (mut u, a) = setup();
    let b = id(2);
    u.apply(b, ConstructEmpty).unwrap();
    for (o, c) in [(a, 3), (b, 4), (a, 4), (a, 3), (b, 3)] {
        add(&mut u, o, id(c));
    }
    known(&u, a, &[row(id(3), 2), row(id(4), 1)]);
    known(&u, b, &[row(id(4), 1), row(id(3), 1)]);
}
#[test]
fn first_matching_row_only_and_u32_count_width() {
    let (mut u, o) = setup();
    let c = id(4);
    u.apply(o, Snapshot(vec![row(c, u32::MAX), row(c, 8)]))
        .unwrap();
    add(&mut u, o, c);
    known(&u, o, &[row(c, 0), row(c, 8)]);
    u.apply(o, RemoveOne { cell: c }).unwrap();
    assert_eq!(u.state(o), Ok(&State::Partial(Gap::InconsistentChange)));
}
#[test]
fn remove_decrements_then_erases_then_readd_appends() {
    let (mut u, o) = setup();
    for c in [3, 4, 3] {
        add(&mut u, o, id(c));
    }
    u.apply(o, RemoveOne { cell: id(3) }).unwrap();
    known(&u, o, &[row(id(3), 1), row(id(4), 1)]);
    u.apply(o, RemoveOne { cell: id(3) }).unwrap();
    u.apply(o, RemoveOne { cell: id(88) }).unwrap();
    add(&mut u, o, id(3));
    known(&u, o, &[row(id(4), 1), row(id(3), 1)]);
}
#[test]
fn normalized_move_preserves_counts_and_reports_missing_origin() {
    let (mut u, o) = setup();
    for c in [3, 3, 4] {
        add(&mut u, o, id(c));
    }
    u.apply(
        o,
        MoveOneUse {
            from: id(3),
            to: id(4),
        },
    )
    .unwrap();
    u.apply(
        o,
        MoveOneUse {
            from: id(3),
            to: id(3),
        },
    )
    .unwrap();
    known(&u, o, &[row(id(3), 1), row(id(4), 2)]);
    u.apply(
        o,
        MoveOneUse {
            from: id(5),
            to: id(5),
        },
    )
    .unwrap();
    assert_eq!(u.state(o), Ok(&State::Partial(Gap::InconsistentChange)));
}
#[test]
fn exact_copy_replaces_destination_without_shared_rows() {
    let (mut u, a) = setup();
    let b = id(2);
    u.apply(b, ConstructEmpty).unwrap();
    add(&mut u, b, id(5));
    for c in [3, 4, 3] {
        add(&mut u, a, id(c));
    }
    u.apply(b, CopyRowsFrom { source: a }).unwrap();
    u.apply(b, CopyRowsFrom { source: b }).unwrap();
    u.apply(a, ClearRows).unwrap();
    known(&u, a, &[]);
    known(&u, b, &[row(id(3), 2), row(id(4), 1)]);
}
#[test]
fn unknown_origin_and_gaps_cannot_be_certified_by_replaying_adds() {
    let (mut u, a) = setup();
    let b = id(2);
    assert_eq!(u.state(b), Err(Error::UnseenOwner));
    u.apply(b, ObserveExisting).unwrap();
    add(&mut u, b, id(3));
    u.apply(a, CopyRowsFrom { source: b }).unwrap();
    assert_eq!(u.state(a), Ok(&State::Partial(Gap::UnknownOrigin)));
    u.apply(b, Incomplete(Gap::UnverifiedClear)).unwrap();
    assert_eq!(u.state(b), Ok(&State::Partial(Gap::UnverifiedClear)));
    u.apply(b, ClearRows).unwrap();
    known(&u, b, &[]);
}
#[test]
fn unverified_special_keeps_exact_argument_and_requires_resynchronization() {
    let (mut u, a) = setup();
    let c = id(3);
    let arg = Some(gen(7, 4));
    u.apply(
        a,
        Special {
            cell: c,
            argument: arg,
            observed_after: None,
        },
    )
    .unwrap();
    assert_eq!(
        u.state(a),
        Ok(&State::Partial(Gap::UnverifiedSpecial {
            cell: c,
            argument: arg
        }))
    );
    let rows = vec![
        Row {
            cell: c,
            reference: arg,
            count: 2,
        },
        row(c, 4),
    ];
    u.apply(
        a,
        Special {
            cell: c,
            argument: None,
            observed_after: Some(rows.clone()),
        },
    )
    .unwrap();
    known(&u, a, &rows);
    add(&mut u, a, c);
    assert_eq!(u.state(a), Ok(&State::Partial(Gap::MixedRowLookup)));
}
#[test]
fn delete_destroy_recreate_rejects_old_lifetime_and_advancing_live_slot() {
    let (mut u, a) = setup();
    let b = gen(1, 2);
    add(&mut u, a, id(9));
    assert_eq!(u.apply(b, ConstructEmpty), Err(Error::AlreadyLive));
    u.apply(a, Delete).unwrap();
    assert_eq!(u.state(a), Ok(&State::Deleted));
    assert_eq!(u.apply(a, ClearRows), Err(Error::NotLive));
    u.apply(a, Destroy).unwrap();
    assert_eq!(u.state(a), Ok(&State::Destroyed));
    assert_eq!(u.apply(a, ConstructEmpty), Err(Error::StaleGeneration));
    u.apply(b, ConstructEmpty).unwrap();
    known(&u, b, &[]);
    assert_eq!(u.apply(a, Destroy), Err(Error::StaleGeneration));
}
#[test]
fn cell_tokens_with_reused_slots_or_other_sources_are_not_interchangeable() {
    let (mut u, o) = setup();
    let a = gen(42, 1);
    let b = gen(42, 2);
    add(&mut u, o, a);
    add(&mut u, o, b);
    let alien = Identity::capture(99, 42, NonZeroU32::MIN);
    assert_eq!(
        u.apply(
            o,
            OrdinaryAdd {
                cell: a,
                argument: Some(alien)
            }
        ),
        Err(Error::WrongSource)
    );
    assert_eq!(
        u.apply(o, Snapshot(vec![row(alien, 0)])),
        Err(Error::WrongSource)
    );
    assert_eq!(
        u.apply(o, Incomplete(Gap::UnverifiedCopy { source: alien })),
        Err(Error::WrongSource)
    );
    known(&u, o, &[row(a, 1), row(b, 1)]);
}

#[test]
fn same_cell_move_requires_positive_count_at_first_matching_row() {
    let (mut u, o) = setup();
    let c = id(3);
    for count in [0, u32::MAX] {
        u.apply(o, Snapshot(vec![row(c, count), row(c, 2)]))
            .unwrap();
        if count == u32::MAX {
            add(&mut u, o, c);
        }
        known(&u, o, &[row(c, 0), row(c, 2)]);
        u.apply(o, MoveOneUse { from: c, to: c }).unwrap();
        assert_eq!(u.state(o), Ok(&State::Partial(Gap::InconsistentChange)));
    }
}

#[test]
fn same_cell_move_preserves_positive_first_match_and_all_other_rows() {
    let (mut u, o) = setup();
    let c = id(3);
    let rows = vec![
        row(id(4), 0),
        row(c, 1),
        Row {
            cell: c,
            reference: Some(id(5)),
            count: 2,
        },
        row(id(6), 3),
    ];
    u.apply(o, Snapshot(rows.clone())).unwrap();
    u.apply(o, MoveOneUse { from: c, to: c }).unwrap();
    known(&u, o, &rows);
}

#[test]
fn copy_rejects_destroyed_or_stale_source_without_changing_destination() {
    let (mut u, a) = setup();
    let b = id(2);
    u.apply(b, ConstructEmpty).unwrap();
    add(&mut u, a, id(3));
    u.apply(b, Destroy).unwrap();
    assert_eq!(u.apply(a, CopyRowsFrom { source: b }), Err(Error::NotLive));
    known(&u, a, &[row(id(3), 1)]);
    u.apply(gen(2, 2), ConstructEmpty).unwrap();
    assert_eq!(
        u.apply(a, CopyRowsFrom { source: b }),
        Err(Error::StaleGeneration)
    );
    known(&u, a, &[row(id(3), 1)]);
}

#[test]
fn missing_events_require_authoritative_snapshot_before_replay_is_known() {
    let (mut u, o) = setup();
    add(&mut u, o, id(3));
    u.apply(o, Incomplete(Gap::MissingEvents)).unwrap();
    add(&mut u, o, id(3));
    assert_eq!(u.state(o), Ok(&State::Partial(Gap::MissingEvents)));
    u.apply(o, Snapshot(vec![row(id(3), 9)])).unwrap();
    known(&u, o, &[row(id(3), 9)]);
    add(&mut u, o, id(3));
    known(&u, o, &[row(id(3), 10)]);
}

#[test]
fn indexed_usage_keeps_first_match_after_duplicate_removal_and_snapshot() {
    let (mut u, o) = setup();
    let c = id(1000);
    let mut rows = (10..138).map(|n| row(id(n), 1)).collect::<Vec<_>>();
    rows.insert(40, row(c, 1));
    rows.push(row(c, 7));
    u.apply(o, Snapshot(rows.clone())).unwrap();
    add(&mut u, o, c);
    rows[40].count = 2;
    known(&u, o, &rows);
    u.apply(o, RemoveOne { cell: c }).unwrap();
    rows[40].count = 1;
    u.apply(o, RemoveOne { cell: c }).unwrap();
    rows.remove(40);
    add(&mut u, o, c);
    rows.last_mut().unwrap().count = 8;
    known(&u, o, &rows);
    rows.insert(0, row(c, 10));
    u.apply(o, Snapshot(rows.clone())).unwrap();
    add(&mut u, o, c);
    rows[0].count = 11;
    known(&u, o, &rows);
}

#[test]
fn long_index_and_last_match_do_not_survive_clear_copy_gap_or_generation() {
    let (mut u, o) = setup();
    let other = id(2);
    let c = id(1000);
    let mut rows = (10..140).map(|n| row(id(n), 1)).collect::<Vec<_>>();
    rows.push(row(c, 3));
    u.apply(o, Snapshot(rows.clone())).unwrap();
    add(&mut u, o, c);
    u.apply(o, ClearRows).unwrap();
    add(&mut u, o, c);
    known(&u, o, &[row(c, 1)]);
    u.apply(other, ConstructEmpty).unwrap();
    rows.insert(0, row(c, 4));
    u.apply(other, Snapshot(rows.clone())).unwrap();
    u.apply(o, CopyRowsFrom { source: other }).unwrap();
    add(&mut u, o, c);
    rows[0].count = 5;
    known(&u, o, &rows);
    u.apply(o, Incomplete(Gap::MissingEvents)).unwrap();
    add(&mut u, o, c);
    assert_eq!(u.state(o), Ok(&State::Partial(Gap::MissingEvents)));
    u.apply(o, Destroy).unwrap();
    let next = gen(1, 2);
    u.apply(next, ConstructEmpty).unwrap();
    add(&mut u, next, c);
    known(&u, next, &[row(c, 1)]);
}

#[test]
fn indexed_first_match_with_special_ref_is_partial_not_later_duplicate_hit() {
    let (mut u, o) = setup();
    let c = id(1000);
    let mut rows = (10..140).map(|n| row(id(n), 1)).collect::<Vec<_>>();
    rows.insert(
        2,
        Row {
            cell: c,
            reference: Some(id(2000)),
            count: 1,
        },
    );
    rows.push(row(c, 4));
    u.apply(o, Snapshot(rows)).unwrap();
    add(&mut u, o, c);
    assert_eq!(u.state(o), Ok(&State::Partial(Gap::MixedRowLookup)));
}
