use ck_format::WalkEvent;
use ck_io::{MemorySource, SourceGeneration};
use ck_prep::{Config, Failure, Position, Session};
const PLUGIN: &[u8] = include_bytes!("../../ck-decode/tests/fixtures/l-w1/plugin.bin");
fn source(bytes: Vec<u8>) -> MemorySource {
    MemorySource::from_vec(bytes, SourceGeneration::new(1))
}
fn many(count: usize) -> Vec<u8> {
    let mut bytes = PLUGIN[..42].to_vec();
    for _ in 0..count {
        bytes.extend_from_slice(&PLUGIN[105..167]);
    }
    bytes
}
fn config(w: usize, b: usize) -> Config {
    Config {
        workers: w,
        batch_size: b,
        ..Config::default()
    }
}
fn capture(files: &[ck_prep::Source<'_>], cfg: Config) -> Vec<(Position, String, Vec<u8>)> {
    let session = Session::new(cfg);
    let mut observed = vec![];
    let summary = session
        .run(files, |event| {
            let body = match event.framing {
                WalkEvent::Record(r) => {
                    let v = event.record.unwrap();
                    assert_eq!((r.header, r.seq), (v.binding().header, v.record_seq()));
                    assert!(v.original().borrowed_raw_payload().is_some());
                    v.body().to_vec()
                }
                WalkEvent::BeginGroup(_) => vec![],
                WalkEvent::EndGroup(_) => vec![],
            };
            observed.push((event.position, format!("{:?}", event.framing), body));
            true
        })
        .unwrap();
    assert_eq!(summary.events as usize, observed.len());
    assert!(summary.peak_reserved <= cfg.budget_bytes);
    assert_eq!(session.reserved_bytes(), 0);
    observed
}
#[test]
fn every_width_and_batch_preserve_source_group_record_order_and_bodies() {
    let first = source(PLUGIN.to_vec());
    let second = source(many(540));
    let files: [ck_prep::Source; 2] = [&first, &second];
    let expected = capture(&files, config(1, 1));
    for w in [1, 2, 4, 6] {
        for b in [8, 32, 64, 128, 256] {
            assert_eq!(capture(&files, config(w, b)), expected);
        }
    }
}
#[test]
fn errors_are_ordered_and_cancellation_releases_ranges() {
    let mut bytes = many(34);
    bytes[42 + 8 * 62 + 30] ^= 0xff;
    bytes[42 + 20 * 62 + 30] ^= 0xff;
    let bad = source(bytes);
    let run = |cfg| {
        let session = Session::new(cfg);
        let mut seen = vec![];
        let err = session
            .run(&[&bad], |ev| {
                seen.push(ev.position);
                true
            })
            .unwrap_err();
        assert_eq!(session.reserved_bytes(), 0);
        (err, seen)
    };
    let expected = run(config(1, 1));
    for w in [1, 2, 4, 6] {
        for b in [8, 32, 256] {
            let (err, seen) = run(config(w, b));
            assert_eq!(
                (err.position, seen),
                (expected.0.position, expected.1.clone())
            );
            assert!(matches!(err.failure, Failure::Decode(_)));
        }
    }
    let data = source(many(400));
    for w in [1, 2, 4, 6] {
        let session = Session::new(config(w, 32));
        let mut seen = vec![];
        let err = session
            .run(&[&data], |e| {
                seen.push(e.position.event);
                if e.position.event == 34 {
                    session.cancel();
                }
                true
            })
            .unwrap_err();
        assert_eq!(err.failure, Failure::Cancelled);
        assert_eq!(seen, (0..=34).collect::<Vec<_>>());
        assert_eq!(session.reserved_bytes(), 0);
    }
}
#[test]
fn budget_pressure_drains_and_compact_fallback_are_bounded() {
    let data = source(many(130));
    let expected = capture(&[&data], config(1, 1));
    for w in [1, 2, 4, 6] {
        let mut cfg = config(w, 256);
        let base = Session::new(cfg).run(&[], |_| true).unwrap().peak_reserved;
        cfg.budget_bytes = base + 8192;
        assert_eq!(capture(&[&data], cfg), expected);
        let too_small = Session::new(Config {
            budget_bytes: base - 1,
            ..cfg
        });
        assert!(too_small.run(&[&data], |_| true).is_err());
        assert_eq!(too_small.reserved_bytes(), 0);
    }
}

#[test]
fn oversized_body_survives_between_contiguous_ranges() {
    let mut bytes = many(15);
    let body_size = 3 * 1024 * 1024;
    bytes.extend(b"MISC");
    bytes.extend((body_size as u32).to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(0x800u32.to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(131u16.to_le_bytes());
    bytes.extend([0; 2]);
    bytes.resize(bytes.len() + body_size, 0);
    bytes.extend_from_slice(&many(24)[42..]);
    let data = source(bytes);
    let baseline = capture(&[&data], config(1, 1));
    assert!(baseline.iter().any(|(_, _, body)| body.len() == body_size));
    for w in [4, 6] {
        assert_eq!(capture(&[&data], config(w, 128)), baseline);
    }
}
