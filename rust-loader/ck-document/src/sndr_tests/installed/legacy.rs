use super::*;

pub(super) fn legacy_shape(selected: &[RawSub]) -> char {
    let tags: Vec<_> = selected.iter().map(|s| &s.tag).collect();
    match tags.as_slice() {
        [b"EDID", b"CNAM", b"GNAM", b"ONAM", b"LNAM"] => 'F',
        [b"EDID", b"CNAM"] => 'E',
        [b"EDID", b"CNAM", b"ONAM", b"LNAM"] => 'O',
        [b"EDID", b"CNAM", b"GNAM"] => 'G',
        [b"CNAM"] => 'C',
        other => panic!("unattested selected order {other:?}"),
    }
}

pub(super) fn expected_legacy_counts() -> BTreeMap<(u16, char), usize> {
    let mut out = BTreeMap::new();
    for row in include_str!("../../../../test-data/sndr-legacy-layouts.tsv").lines() {
        let cols: Vec<_> = row.split_whitespace().collect();
        assert_eq!(cols.len(), 3);
        assert!(out
            .insert(
                (cols[0].parse().unwrap(), cols[1].parse().unwrap()),
                cols[2].parse().unwrap()
            )
            .is_none());
    }
    assert_eq!(out.len(), 109);
    assert_eq!(out.values().sum::<usize>(), 3164);
    out
}

pub(super) fn expected_diff_variant(
    outcome: TypedVersionCompareOutcome,
    v131: bool,
) -> Box<SndrVersionDiff> {
    match (outcome, v131) {
        (TypedVersionCompareOutcome::SndrV131(diff), true)
        | (TypedVersionCompareOutcome::SndrLegacy(diff), false) => diff,
        _ => panic!("unexpected SNDR comparison kind"),
    }
}
