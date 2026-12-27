#![allow(dead_code)]
mod a;
mod ab;
mod b;
mod base;
#[path = "../../tests/fixture/mod.rs"]
mod fixture;

use ck_format::FourCc;
use ck_links::{ExpectedTypes, LinkGraph, Resolution};
use ck_store::FormRegistry;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::hint::black_box;
use std::io::{Read, Seek, SeekFrom};
use std::time::Instant;

struct RawRecord {
    id: u32,
    version: u16,
    kind: FourCc,
    slots: Vec<u32>,
    bytes: Vec<u8>,
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes(b.try_into().unwrap())
}

fn le16(b: &[u8]) -> u16 {
    u16::from_le_bytes(b.try_into().unwrap())
}

fn extract(path: &std::ffi::OsStr) -> Vec<RawRecord> {
    let mut file = File::open(path).unwrap();
    assert_eq!(file.metadata().unwrap().len(), 330776576);
    let mut result = Vec::new();
    for (offset, size, kind, expected_count) in [
        (146290, 303362, FourCc(*b"KYWD"), 3539),
        (324655362, 101004, FourCc(*b"FLST"), 586),
    ] {
        file.seek(SeekFrom::Start(offset)).unwrap();
        let mut group = [0; 24];
        file.read_exact(&mut group).unwrap();
        assert_eq!(&group[..4], b"GRUP");
        assert_eq!(le32(&group[4..8]), size);
        assert_eq!(group[8..12], kind.0);
        assert_eq!(le32(&group[12..16]), 0);
        let end = offset + u64::from(size);
        let before = result.len();
        while file.stream_position().unwrap() < end {
            let mut header = [0; 24];
            file.read_exact(&mut header).unwrap();
            assert_eq!(header[..4], kind.0);
            let len = le32(&header[4..8]) as usize;
            let id = le32(&header[12..16]);
            let version = le16(&header[20..22]);
            assert_eq!(le32(&header[8..12]) & 0x40000, 0);
            let mut bytes = header.to_vec();
            bytes.resize(24 + len, 0);
            file.read_exact(&mut bytes[24..]).unwrap();
            let mut slots = Vec::new();
            if kind == FourCc(*b"FLST") && version == 131 {
                let mut pos = 24;
                while pos < bytes.len() {
                    assert!(pos + 6 <= bytes.len());
                    let field = &bytes[pos..pos + 4];
                    let size = le16(&bytes[pos + 4..pos + 6]) as usize;
                    assert_ne!(field, b"XXXX");
                    assert!(pos + 6 + size <= bytes.len());
                    if field == b"LNAM" {
                        assert_eq!(size, 4);
                        slots.push(le32(&bytes[pos + 6..pos + 10]));
                    }
                    pos += 6 + size;
                }
                assert_eq!(pos, bytes.len());
            }
            result.push(RawRecord {
                id,
                version,
                kind,
                slots,
                bytes,
            });
        }
        assert_eq!(file.stream_position().unwrap(), end);
        assert_eq!(result.len() - before, expected_count);
    }
    result
}

fn check_oracle(records: &[RawRecord], r: &FormRegistry, g: &LinkGraph<'_>) {
    let ids: BTreeSet<_> = records.iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), records.len());
    let mut versions = BTreeMap::new();
    for &h in r.forms_in_canonical_key_order() {
        let row = g.row(h).unwrap();
        let v = row.winner.active_version().unwrap();
        assert!(versions
            .insert(r.version(v).unwrap().raw_form_id(), v)
            .is_none());
    }
    let mut e = base::InitPlan::new(g).start();
    let rows = e.run().unwrap();
    let mut counts = [0; 5];
    let lookup: BTreeMap<_, _> = records.iter().map(|r| (r.id, r)).collect();
    for row in rows {
        let v = row.winner.active_version().unwrap();
        let rec = lookup[&r.version(v).unwrap().raw_form_id()];
        if rec.kind != FourCc(*b"FLST") || rec.version != 131 {
            assert!(
                matches!(row.outcome, base::InitOutcome::NotApplied(base::InitReason::NativeOnly {kind, internal_version}) if kind == rec.kind && internal_version == rec.version)
            );
            counts[0] += 1;
        } else if let Some((i, id)) = rec
            .slots
            .iter()
            .enumerate()
            .find(|(_, id)| !ids.contains(id))
        {
            let base::InitOutcome::NotApplied(base::InitReason::Unbound {
                path,
                raw_id,
                status,
            }) = row.outcome
            else {
                panic!("bad row: {:?}", row.outcome)
            };
            assert_eq!(path.leaf().occurrence as usize, i);
            assert_eq!(raw_id, *id);
            if id >> 24 == 0 {
                assert_eq!(status, Resolution::AbsentFromRegistry);
                counts[1] += 1;
            } else {
                assert_eq!(status, Resolution::UnresolvedId);
                counts[2] += 1;
            }
        } else {
            let base::InitOutcome::PartialFormList(slots) = &row.outcome else {
                panic!("bad row: {:?}", row.outcome)
            };
            assert_eq!(slots.len(), rec.slots.len());
            for (slot, id) in slots.iter().zip(&rec.slots) {
                assert_eq!(slot.raw_id, *id);
                assert_eq!(slot.target, versions[id]);
            }
            counts[3] += 1;
            counts[4] += slots.len();
        }
    }
    assert_eq!(counts, [3851, 220, 1, 53, 273]);
    assert_eq!(e.rows().len(), 4125);
    assert!(e.step().unwrap().is_none());
    println!(
        "oracle: native-only, absent, unresolved, applied, slots = {:?}",
        counts
    );
}

macro_rules! check {
    ($m:ident, $graph:ident) => {{
        let mut base = base::InitPlan::new(&$graph).start();
        let mut candidate = $m::InitPlan::new(&$graph).start();
        assert_eq!(base.rows().len(), candidate.rows().len());
        loop {
            let a = base.step().unwrap();
            let b = candidate.step().unwrap();
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
            assert_eq!(
                format!("{:?}", base.pending()),
                format!("{:?}", candidate.pending())
            );
            assert_eq!(base.rows().len(), candidate.rows().len());
            assert_eq!(
                format!("{:?}", base.rows().last()),
                format!("{:?}", candidate.rows().last())
            );
            if a.is_none() {
                break;
            }
        }
        assert_eq!(
            format!("{:?}", base.rows()),
            format!("{:?}", candidate.rows())
        );
        let mut candidate = $m::InitPlan::new(&$graph).start();
        candidate.step().unwrap();
        assert_eq!(
            format!("{:?}", base.rows()),
            format!("{:?}", candidate.run().unwrap())
        );
        assert!(candidate.step().unwrap().is_none());
    }};
}

fn time(g: &LinkGraph<'_>, variant: &str, reps: usize) -> u128 {
    macro_rules! batch {
        ($m:ident) => {{
            let t = Instant::now();
            for _ in 0..reps {
                let mut e = $m::InitPlan::new(black_box(g)).start();
                black_box(e.run().unwrap());
                black_box(e);
            }
            t.elapsed().as_nanos()
        }};
    }
    match variant {
        "base" => batch!(base),
        "a" => batch!(a),
        "b" => batch!(b),
        "ab" => batch!(ab),
        _ => panic!("unknown variant"),
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    let records = extract(&args[1]);
    let variant = args[2].to_str().unwrap();
    let repeat = args[3].to_str().unwrap();
    let reps = 128;
    let groups = [FourCc(*b"KYWD"), FourCc(*b"FLST")].map(|kind| {
        (
            kind,
            records
                .iter()
                .filter(|r| r.kind == kind)
                .map(|r| r.bytes.clone())
                .collect(),
        )
    });
    let r = fixture::registry(groups.to_vec(), Some(base::flst_projection_schema()), true);
    let g = LinkGraph::build(&r, &fixture::policy(), &ExpectedTypes::default()).unwrap();
    check_oracle(&records, &r, &g);
    check!(a, g);
    check!(b, g);
    check!(ab, g);
    println!(
        "sizeof row={}, reason={}, native fields={}",
        std::mem::size_of::<base::InitRow>(),
        std::mem::size_of::<base::InitReason>(),
        std::mem::size_of::<(FourCc, u16)>()
    );
    let (left, right) = variant.split_once(':').unwrap();
    for _ in 0..2 {
        black_box(time(&g, left, 8));
        black_box(time(&g, right, 8));
    }
    let mut results = Vec::new();
    for pair in 0..8 {
        let (l, r) = if pair % 2 == 0 {
            (left, right)
        } else {
            (right, left)
        };
        let a = time(&g, l, reps);
        let b = time(&g, r, reps);
        results.push((pair + 1, l, a, r, b));
    }
    println!("repeat,comparison,pair,reps,first,first_ns,second,second_ns");
    for (pair, l, a, r, b) in results {
        println!("{repeat},{variant},{pair},{reps},{l},{a},{r},{b}");
    }
}
