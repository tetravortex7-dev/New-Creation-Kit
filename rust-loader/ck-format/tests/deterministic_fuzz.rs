mod common;

use ck_format::{
    verify_roundtrip, walk_plugin, ErrorKind, FourCc, HedrFields, Limits, PluginParser,
    RecordHeader, StepOutcome, SubrecordPolicy,
};
use common::{
    append_subrecord, append_xxxx_subrecord, make_compressed_record, make_group, make_record,
    make_tes4_with_extras, XorShift64,
};

struct GeneratedCounts {
    records: u64,
    groups: u64,
    compressed: u64,
    opaque: u64,
}

fn gen_record(
    rng: &mut XorShift64,
    seq_id: u32,
    allow_opaque: bool,
    counts: &mut GeneratedCounts,
) -> Vec<u8> {
    let tags = [
        *b"KYWD",
        *b"WEAP",
        *b"CELL",
        *b"LAND",
        *b"NAVM",
        *b"Z999",
        [0x90, 0x01, 0xFE, 0x20],
    ];
    let tag = tags[rng.range_usize(0, tags.len() - 1)];
    let mut header = RecordHeader {
        record_type: FourCc(tag),
        data_size: 0,
        flags: rng.next_u64() as u32 & !ck_format::RECORD_FLAG_COMPRESSED,
        form_id: 0x0000_0800 + seq_id,
        timestamp: rng.next_u64() as u16,
        version_control_info: rng.next_u64() as u16,
        internal_version: 131,
        unknown: rng.next_u64() as u16,
    };

    let mode = rng.range_u32(0, 9);
    counts.records += 1;

    if mode <= 1 {
        counts.compressed += 1;
        let stream_len = rng.range_usize(1, 96);
        let mut stream = vec![0u8; stream_len];
        rng.fill_bytes(&mut stream);
        let declared = rng.range_u32(16, 8192);
        return make_compressed_record(header, declared, &stream);
    }

    if allow_opaque && mode == 2 {
        let mut raw = vec![0xFFu8; rng.range_usize(1, 5)];
        rng.fill_bytes(&mut raw);
        counts.opaque += 1;
        return make_record(header, &raw);
    }

    let sub_count = rng.range_usize(0, 5);
    let mut payload = Vec::new();
    for _ in 0..sub_count {
        let mut stag = [0u8; 4];
        rng.fill_bytes(&mut stag);
        if stag == *b"XXXX" {
            stag = *b"EDID";
        }
        if rng.range_u32(0, 12) == 0 {
            let len = rng.range_usize(0, 200);
            let mut data = vec![0u8; len];
            rng.fill_bytes(&mut data);
            let short_field = rng.next_u64() as u16;
            append_xxxx_subrecord(&mut payload, stag, short_field, &data);
        } else {
            let len = rng.range_usize(0, 64);
            let mut data = vec![0u8; len];
            rng.fill_bytes(&mut data);
            append_subrecord(&mut payload, stag, &data);
        }
    }
    header.data_size = payload.len() as u32;
    make_record(header, &payload)
}

fn gen_children(
    rng: &mut XorShift64,
    depth: u32,
    max_depth: u32,
    next_id: &mut u32,
    allow_opaque: bool,
    counts: &mut GeneratedCounts,
) -> Vec<u8> {
    let mut out = Vec::new();
    let items = rng.range_usize(0, 5);
    for _ in 0..items {
        let make_grp = depth < max_depth && rng.range_u32(0, 2) == 0;
        if make_grp {
            counts.groups += 1;
            let child_bytes = if rng.range_u32(0, 4) == 0 {
                Vec::new()
            } else {
                gen_children(rng, depth + 1, max_depth, next_id, allow_opaque, counts)
            };
            let mut label = [0u8; 4];
            rng.fill_bytes(&mut label);
            let mut tail = [0u8; 8];
            rng.fill_bytes(&mut tail);
            let gtype = if rng.range_u32(0, 6) == 0 {
                (rng.next_u64() as i32) % 64 - 16
            } else {
                rng.range_u32(0, 10) as i32
            };
            out.extend_from_slice(&make_group(label, gtype, tail, &child_bytes));
        } else {
            let id = *next_id;
            *next_id += 1;
            out.extend_from_slice(&gen_record(rng, id, allow_opaque, counts));
        }
    }
    out
}

fn gen_valid_plugin(seed: u64, allow_opaque: bool) -> (Vec<u8>, GeneratedCounts) {
    let mut rng = XorShift64::new(seed);
    let mut counts = GeneratedCounts {
        records: 1,
        groups: 0,
        compressed: 0,
        opaque: 0,
    };
    let flags = (rng.next_u64() as u32) & !ck_format::RECORD_FLAG_COMPRESSED;
    let hedr = HedrFields {
        version_bits: rng.next_u64() as u32,
        num_records: rng.next_u64() as u32,
        next_form_id: rng.next_u64() as u32,
    };
    let master_cnt = rng.range_usize(0, 3);
    let mut master_bufs: Vec<Vec<u8>> = Vec::new();
    let mut master_vals: Vec<Option<u64>> = Vec::new();
    for m in 0..master_cnt {
        master_bufs.push(format!("Master{}.esm\0", m).into_bytes());
        master_vals.push(if rng.range_u32(0, 3) == 0 {
            None
        } else {
            Some(rng.next_u64())
        });
    }
    let master_refs: Vec<(&[u8], Option<u64>)> = master_bufs
        .iter()
        .zip(master_vals.iter())
        .map(|(b, v)| (b.as_slice(), *v))
        .collect();

    let mut file = make_tes4_with_extras(flags, hedr, &master_refs, &[]);
    let mut next_id = 1u32;
    let max_depth = rng.range_u32(1, 8);
    let body = gen_children(
        &mut rng,
        0,
        max_depth,
        &mut next_id,
        allow_opaque,
        &mut counts,
    );
    file.extend_from_slice(&body);
    (file, counts)
}

#[test]
fn deterministic_generated_valid_trees_roundtrip_and_window_parity() {
    for case in 0u64..200 {
        let allow_opaque = case % 2 == 1;
        let policy = if allow_opaque {
            SubrecordPolicy::AllowOpaque
        } else {
            SubrecordPolicy::Strict
        };
        let (bytes, expected) = gen_valid_plugin(0x5EED_0001 + case * 997, allow_opaque);

        let report = verify_roundtrip(&bytes, Limits::default(), policy).unwrap();
        assert_eq!(report.summary.record_count, expected.records);
        assert_eq!(report.summary.group_count, expected.groups);
        assert_eq!(report.summary.compressed_record_count, expected.compressed);
        if allow_opaque {
            assert_eq!(report.summary.opaque_record_count, expected.opaque);
        } else {
            assert_eq!(report.summary.opaque_record_count, 0);
        }

        if case < 25 {
            let mut full_events = Vec::new();
            walk_plugin(&bytes, Limits::default(), policy, |ev| {
                full_events.push(ev.clone());
                Ok(())
            })
            .unwrap();

            let mut parser = PluginParser::new(bytes.len() as u64, Limits::default(), policy);
            let mut win_events = Vec::new();
            let mut ws = 0usize;
            let mut we = 23usize.min(bytes.len());
            let mut last_need: Option<(u64, u64)> = None;
            let mut steps = 0usize;
            let max_steps = full_events.len().saturating_mul(6).saturating_add(32);
            loop {
                steps += 1;
                assert!(steps <= max_steps);
                match parser.next_step(ws as u64, &bytes[ws..we]).unwrap() {
                    StepOutcome::Event(ev) => {
                        last_need = None;
                        win_events.push(ev);
                    }
                    StepOutcome::NeedMoreBytes(need) => {
                        assert!(need.min_bytes > 0);
                        assert!(need.missing() > 0);
                        if let Some((prev_off, prev_min)) = last_need {
                            assert!(
                                need.offset > prev_off
                                    || (need.offset == prev_off && need.min_bytes > prev_min)
                            );
                        }
                        last_need = Some((need.offset, need.min_bytes));
                        ws = need.offset as usize;
                        we = (ws + (need.min_bytes as usize).max(23)).min(bytes.len());
                    }
                    StepOutcome::Finished => break,
                }
            }
            assert_eq!(win_events, full_events);
        }
    }
}

#[test]
fn deterministic_corrupted_and_random_inputs_never_panic_or_hang() {
    let mut rng = XorShift64::new(0xBAD_C0DE_2026_1226);

    for case in 0u64..400 {
        let (mut bytes, _) = gen_valid_plugin(0xAAAA_0000 + case, false);
        let mutation = case % 6;
        match mutation {
            0 => {
                if !bytes.is_empty() {
                    let cut = rng.range_usize(0, bytes.len() - 1);
                    bytes.truncate(cut);
                }
            }
            1 => {
                let flips = rng.range_usize(1, 8);
                for _ in 0..flips {
                    let pos = rng.range_usize(0, bytes.len() - 1);
                    bytes[pos] ^= 1u8 << (rng.next_u64() & 7);
                }
            }
            2 => {
                if bytes.len() >= 8 {
                    let pos = rng.range_usize(0, bytes.len() - 4);
                    let extreme = [0u32, 1, 23, u32::MAX, 0x8000_0000][rng.range_usize(0, 4)];
                    bytes[pos..pos + 4].copy_from_slice(&extreme.to_le_bytes());
                }
            }
            3 => {
                let extra = rng.range_usize(1, 23);
                for _ in 0..extra {
                    bytes.push((rng.next_u64() & 0xFF) as u8);
                }
            }
            4 => {
                let pos = rng.range_usize(0, bytes.len().saturating_sub(1));
                bytes.splice(
                    pos..pos,
                    [b'X', b'X', b'X', b'X', 4, 0, 0xFF, 0xFF, 0xFF, 0x7F],
                );
            }
            _ => {
                let rand_len = rng.range_usize(0, 512);
                bytes = vec![0u8; rand_len];
                rng.fill_bytes(&mut bytes);
            }
        }

        for policy in [
            SubrecordPolicy::Strict,
            SubrecordPolicy::AllowOpaque,
            SubrecordPolicy::Deferred,
        ] {
            match verify_roundtrip(&bytes, Limits::default(), policy) {
                Ok(report) => {
                    assert_eq!(report.summary.input_bytes, bytes.len() as u64);
                }
                Err(err) => {
                    if err.kind != ErrorKind::OffsetOverflow {
                        assert!(err.offset <= bytes.len() as u64);
                    }
                }
            }
        }
    }
}
