mod common;

use ck_decode::{
    decoder::DecoderSlot, DecodeLimits, RecordDecoder, VerifiedRecordEnvelope,
    ZLIB_DECODER_WORKING_BYTES,
};
use ck_io::{CancelToken, MemorySource, ReadWindow, SourceGeneration, WindowBudgetTracker};
use common::extract_records;

#[test]
fn reservation_covers_every_decode_and_invalidates_previous_view() {
    let bytes = include_bytes!("fixtures/l-w1/plugin.bin");
    let mem = MemorySource::from_vec(bytes.to_vec(), SourceGeneration::new(1));
    let records = extract_records(bytes);
    for width in [1, 18, 38, 256] {
        for retain in [false, true] {
            let limits = DecodeLimits {
                retain_streamed_compressed_original: retain,
                ..DecodeLimits::strict_subrecords()
            };
            let tracker = WindowBudgetTracker::new(1024 * 1024);
            let decoder = RecordDecoder::with_budget_tracker(limits, tracker.clone()).unwrap();
            let window = ReadWindow::new_tracked(width, &tracker, width as usize).unwrap();
            let mut slot = DecoderSlot::new(decoder, window);
            for i in [0, 2, 3, 1, 2] {
                let envelope =
                    VerifiedRecordEnvelope::from_memory_source(&mem, &records[i]).unwrap();
                slot.reserve(&envelope).unwrap();
                assert!(slot.view().is_none());
                let reserved = tracker.in_use_bytes();
                let rest = tracker.try_reserve(tracker.remaining_bytes()).unwrap();
                slot.decode(&mem, &envelope, None).unwrap();
                drop(rest);
                assert_eq!(tracker.in_use_bytes(), reserved);
                let v = slot.view().unwrap();
                assert_eq!(v.binding(), envelope.binding());
                let mut reference = RecordDecoder::new(limits).unwrap();
                let expected = reference
                    .decode_from_memory_source(&mem, &envelope, None)
                    .unwrap();
                assert_eq!(v.body(), expected.body());
                assert_eq!(v.subrecord_layout(), expected.subrecord_layout());
                if i == 2 && width < 38 && !retain {
                    assert!(v.original().borrowed_raw_payload().is_none());
                } else {
                    assert_eq!(v.original(), expected.original());
                }
                let cancel = CancelToken::new();
                cancel.cancel();
                assert!(slot.decode(&mem, &envelope, Some(&cancel)).is_err());
                assert!(slot.view().is_none());
            }
            slot.release_buffers();
            assert_eq!(tracker.in_use_bytes(), width + ZLIB_DECODER_WORKING_BYTES);
            drop(slot);
            assert_eq!(tracker.in_use_bytes(), 0);
        }
    }
}
