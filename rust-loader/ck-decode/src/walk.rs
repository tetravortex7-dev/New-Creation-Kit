use ck_format::{Limits, SubrecordPolicy, WalkEvent, WalkSummary};
use ck_io::{
    walk_source, walk_source_for_publication, ByteSource, CancelToken, ReadWindow, SourceError,
};

use crate::decoder::RecordDecoder;
use crate::error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};
use crate::types::DecodedRecordView;

pub fn walk_and_decode_source<S, F>(
    source: &S,
    window: &mut ReadWindow,
    decoder: &mut RecordDecoder,
    format_limits: Limits,
    format_policy: SubrecordPolicy,
    cancel: Option<&CancelToken>,
    mut on_record: F,
) -> Result<WalkSummary, DecodeError>
where
    S: ByteSource + ?Sized,
    F: FnMut(&DecodedRecordView<'_>) -> Result<(), DecodeError>,
{
    let mut deferred_err: Option<DecodeError> = None;
    let walk_res = walk_source(
        source,
        window,
        format_limits,
        format_policy,
        cancel,
        |ev, win_start, win| {
            if let WalkEvent::Record(rec) = ev {
                match decoder.decode_from_walk_event(source, win_start, win, rec, cancel) {
                    Ok(view) => {
                        if cancel.is_some_and(CancelToken::is_cancelled) {
                            deferred_err = Some(
                                DecodeError::new(
                                    DecodeErrorCategory::Cancelled,
                                    DecodeErrorKind::Cancelled {
                                        consumed: view.stats().consumed_stream_bytes,
                                    },
                                    rec.header_span.offset,
                                )
                                .with_record_context(
                                    rec.seq,
                                    rec.header.record_type,
                                    rec.header.form_id,
                                ),
                            );
                            return Err(SourceError::Cancelled {
                                offset: rec.header_span.offset,
                                bytes_read: 0,
                            }
                            .into());
                        }
                        if let Err(cb_err) = on_record(&view) {
                            deferred_err = Some(cb_err);
                            return Err(SourceError::Cancelled {
                                offset: rec.header_span.offset,
                                bytes_read: 0,
                            }
                            .into());
                        }
                    }
                    Err(err) => {
                        deferred_err = Some(err);
                        return Err(SourceError::Cancelled {
                            offset: rec.header_span.offset,
                            bytes_read: 0,
                        }
                        .into());
                    }
                }
            }
            Ok(())
        },
    );

    if let Some(err) = deferred_err {
        return Err(err);
    }
    walk_res.map_err(DecodeError::from_walk_error)
}

pub fn walk_and_decode_source_for_publication<S, F>(
    source: &S,
    window: &mut ReadWindow,
    decoder: &mut RecordDecoder,
    format_limits: Limits,
    format_policy: SubrecordPolicy,
    cancel: Option<&CancelToken>,
    mut on_record: F,
) -> Result<WalkSummary, DecodeError>
where
    S: ByteSource + ?Sized,
    F: FnMut(&DecodedRecordView<'_>) -> Result<(), DecodeError>,
{
    let mut deferred_err: Option<DecodeError> = None;
    let walk_res = walk_source_for_publication(
        source,
        window,
        format_limits,
        format_policy,
        cancel,
        |ev, win_start, win| {
            if let WalkEvent::Record(rec) = ev {
                match decoder.decode_from_walk_event(source, win_start, win, rec, cancel) {
                    Ok(view) => {
                        if cancel.is_some_and(CancelToken::is_cancelled) {
                            deferred_err = Some(
                                DecodeError::new(
                                    DecodeErrorCategory::Cancelled,
                                    DecodeErrorKind::Cancelled {
                                        consumed: view.stats().consumed_stream_bytes,
                                    },
                                    rec.header_span.offset,
                                )
                                .with_record_context(
                                    rec.seq,
                                    rec.header.record_type,
                                    rec.header.form_id,
                                ),
                            );
                            return Err(SourceError::Cancelled {
                                offset: rec.header_span.offset,
                                bytes_read: 0,
                            }
                            .into());
                        }
                        if let Err(cb_err) = on_record(&view) {
                            deferred_err = Some(cb_err);
                            return Err(SourceError::Cancelled {
                                offset: rec.header_span.offset,
                                bytes_read: 0,
                            }
                            .into());
                        }
                    }
                    Err(err) => {
                        deferred_err = Some(err);
                        return Err(SourceError::Cancelled {
                            offset: rec.header_span.offset,
                            bytes_read: 0,
                        }
                        .into());
                    }
                }
            }
            Ok(())
        },
    );

    if let Some(err) = deferred_err {
        return Err(err);
    }
    walk_res.map_err(DecodeError::from_walk_error)
}
