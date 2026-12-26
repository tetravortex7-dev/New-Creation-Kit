use ck_format::{
    ErrorKind, FormatError, Limits, PluginParser, RecordPayload, StepOutcome, SubrecordIter,
    SubrecordPolicy, SubrecordSizeKind, UncompressedLayout, WalkEvent, WalkSummary, FOURCC_HEDR,
    FOURCC_XXXX, GROUP_HEADER_SIZE, RECORD_HEADER_SIZE, SUBRECORD_HEADER_SIZE, XXXX_DATA_SIZE,
};

use crate::error::{SourceError, SourceWalkError};
use crate::identity::CancelToken;
use crate::source::{read_exact_at, validate_for_publication, ByteSource};
use crate::window::ReadWindow;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SourceReconstructStats {
    pub group_headers_emitted: u64,
    pub group_ends_checked: u64,
    pub records_emitted: u64,
    pub subrecords_emitted: u64,
    pub xxxx_markers_emitted: u64,
    pub compressed_envelopes_emitted: u64,
    pub opaque_payloads_emitted: u64,
}

fn walk_source_inner<S, F>(
    source: &S,
    window: &mut ReadWindow,
    limits: Limits,
    policy: SubrecordPolicy,
    cancel: Option<&CancelToken>,
    mut on_event: F,
) -> Result<WalkSummary, SourceWalkError>
where
    S: ByteSource + ?Sized,
    F: FnMut(&WalkEvent, u64, &[u8]) -> Result<(), SourceWalkError>,
{
    let total_len = source.len();
    let strong_reuse = source.guarantee().is_strong_for_reuse();
    if !strong_reuse || !window.same_source_binding(source.identity()) {
        window.reset();
    }

    let mut parser = PluginParser::new(total_len, limits, policy);
    let mut tes4_out = None;

    loop {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(SourceError::Cancelled {
                offset: parser.offset(),
                bytes_read: parser.offset(),
            }
            .into());
        }

        match parser.next_step(window.window_start(), window.as_slice())? {
            StepOutcome::Event(ev) => {
                if let WalkEvent::Record(ref rec) = ev {
                    if let Some(ref t) = rec.tes4 {
                        tes4_out = Some((**t).clone());
                    }
                }
                on_event(&ev, window.window_start(), window.as_slice())?;
            }
            StepOutcome::NeedMoreBytes(need) => {
                window.ensure_range(source, need.offset, need.min_bytes, cancel)?;
            }
            StepOutcome::Finished => break,
        }
    }

    if !strong_reuse {
        window.reset();
    }

    let tes4 = tes4_out.ok_or_else(|| FormatError::malformed(ErrorKind::InvalidTes4Header, 0))?;

    Ok(WalkSummary {
        input_bytes: total_len,
        record_count: parser.record_count(),
        group_count: parser.group_count(),
        compressed_record_count: parser.compressed_record_count(),
        total_compressed_stream_bytes: parser.total_compressed_stream_bytes(),
        total_declared_decoded_bytes: parser.total_declared_decoded_bytes(),
        max_group_depth_seen: parser.max_group_depth_seen(),
        unknown_group_type_count: parser.unknown_group_type_count(),
        opaque_record_count: parser.opaque_record_count(),
        tes4,
    })
}

pub fn walk_source<S, F>(
    source: &S,
    window: &mut ReadWindow,
    limits: Limits,
    policy: SubrecordPolicy,
    cancel: Option<&CancelToken>,
    on_event: F,
) -> Result<WalkSummary, SourceWalkError>
where
    S: ByteSource + ?Sized,
    F: FnMut(&WalkEvent, u64, &[u8]) -> Result<(), SourceWalkError>,
{
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(SourceError::Cancelled {
            offset: 0,
            bytes_read: 0,
        }
        .into());
    }

    source.ensure_open()?;
    source.validate_handle()?;

    let summary = walk_source_inner(source, window, limits, policy, cancel, on_event)?;

    source.validate_handle()?;
    Ok(summary)
}

pub fn walk_source_for_publication<S, F>(
    source: &S,
    window: &mut ReadWindow,
    limits: Limits,
    policy: SubrecordPolicy,
    cancel: Option<&CancelToken>,
    on_event: F,
) -> Result<WalkSummary, SourceWalkError>
where
    S: ByteSource + ?Sized,
    F: FnMut(&WalkEvent, u64, &[u8]) -> Result<(), SourceWalkError>,
{
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(SourceError::Cancelled {
            offset: 0,
            bytes_read: 0,
        }
        .into());
    }

    let _ = validate_for_publication(source)?;
    let summary = walk_source_inner(source, window, limits, policy, cancel, on_event)?;
    let _ = validate_for_publication(source)?;
    Ok(summary)
}

pub fn reconstruct_source_bytes<S: ByteSource + ?Sized>(
    source: &S,
    window: &mut ReadWindow,
    limits: Limits,
    policy: SubrecordPolicy,
    cancel: Option<&CancelToken>,
    max_output_bytes: u64,
) -> Result<(Vec<u8>, WalkSummary, SourceReconstructStats), SourceWalkError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(SourceError::Cancelled {
            offset: 0,
            bytes_read: 0,
        }
        .into());
    }

    source.ensure_open()?;
    source.validate_handle()?;

    let total_len = source.len();
    if total_len > max_output_bytes {
        return Err(SourceError::BudgetExceeded {
            requested: total_len,
            limit: max_output_bytes,
            offset: 0,
        }
        .into());
    }

    let out_cap = usize::try_from(total_len)
        .map_err(|_| SourceError::SizeConversionOverflow { value: total_len })?;
    let mut out = Vec::new();
    out.try_reserve_exact(out_cap)
        .map_err(|_| SourceError::AllocationFailed { requested: out_cap })?;
    let actual_out_cap = out.capacity() as u64;
    if actual_out_cap > max_output_bytes {
        return Err(SourceError::BudgetExceeded {
            requested: actual_out_cap,
            limit: max_output_bytes,
            offset: 0,
        }
        .into());
    }

    let mut chunk_buf = Vec::new();
    let chunk_cap = window.capacity().min(64 * 1024).max(1);
    chunk_buf
        .try_reserve_exact(chunk_cap)
        .map_err(|_| SourceError::AllocationFailed {
            requested: chunk_cap,
        })?;
    chunk_buf.resize(chunk_cap, 0);

    let mut cursor: u64 = 0;
    let mut stats = SourceReconstructStats::default();

    let summary = walk_source_inner(
        source,
        window,
        limits,
        policy,
        cancel,
        |ev, win_start, win| match ev {
            WalkEvent::BeginGroup(grp) => {
                expect_cursor(cursor, grp.header_span.offset)?;
                if grp.header_span.len != GROUP_HEADER_SIZE {
                    return Err(FormatError::malformed(
                        ErrorKind::NonContiguousSpan,
                        grp.header_span.offset,
                    )
                    .with_counts(GROUP_HEADER_SIZE, grp.header_span.len)
                    .into());
                }
                grp.header.write_to(&mut out);
                cursor = advance_cursor(cursor, GROUP_HEADER_SIZE)?;
                stats.group_headers_emitted += 1;
                Ok(())
            }
            WalkEvent::EndGroup(end) => {
                let expected_end = end.total_span.checked_end().ok_or_else(|| {
                    FormatError::malformed(ErrorKind::OffsetOverflow, end.total_span.offset)
                })?;
                expect_cursor(cursor, expected_end)?;
                stats.group_ends_checked += 1;
                Ok(())
            }
            WalkEvent::Record(rec) => {
                expect_cursor(cursor, rec.header_span.offset)?;
                if rec.header_span.len != RECORD_HEADER_SIZE {
                    return Err(FormatError::malformed(
                        ErrorKind::NonContiguousSpan,
                        rec.header_span.offset,
                    )
                    .with_counts(RECORD_HEADER_SIZE, rec.header_span.len)
                    .into());
                }
                rec.header.write_to(&mut out);
                cursor = advance_cursor(cursor, RECORD_HEADER_SIZE)?;
                expect_cursor(cursor, rec.payload_span.offset)?;

                match rec.payload {
                    RecordPayload::Compressed(env) => {
                        out.extend_from_slice(&env.declared_uncompressed_size.to_le_bytes());
                        cursor = advance_cursor(cursor, 4)?;
                        expect_cursor(cursor, env.stream_span.offset)?;
                        emit_span(
                            source,
                            win_start,
                            win,
                            env.stream_span.offset,
                            env.stream_span.len,
                            &mut chunk_buf,
                            &mut out,
                            cancel,
                        )?;
                        cursor = advance_cursor(cursor, env.stream_span.len)?;
                        stats.compressed_envelopes_emitted += 1;
                    }
                    RecordPayload::Uncompressed {
                        layout: UncompressedLayout::Subrecords { .. },
                    } => {
                        if rec.payload_span.len > 0 {
                            let payload_bytes = rec.payload_span.slice(win_start, win)?;
                            let mut master_cursor: usize = 0;
                            for sub_res in
                                SubrecordIter::new(payload_bytes, rec.payload_span.offset)
                            {
                                let sub = sub_res?;
                                if let SubrecordSizeKind::Extended {
                                    marker_span,
                                    extended_len,
                                } = sub.size_kind
                                {
                                    expect_cursor(cursor, marker_span.offset)?;
                                    out.extend_from_slice(&FOURCC_XXXX.0);
                                    out.extend_from_slice(&XXXX_DATA_SIZE.to_le_bytes());
                                    out.extend_from_slice(&extended_len.to_le_bytes());
                                    cursor = advance_cursor(
                                        cursor,
                                        SUBRECORD_HEADER_SIZE + XXXX_DATA_SIZE as u64,
                                    )?;
                                    stats.xxxx_markers_emitted += 1;
                                }
                                expect_cursor(cursor, sub.header_span.offset)?;
                                out.extend_from_slice(&sub.tag.0);
                                out.extend_from_slice(&sub.raw_short_len.to_le_bytes());
                                cursor = advance_cursor(cursor, SUBRECORD_HEADER_SIZE)?;

                                expect_cursor(cursor, sub.data_span.offset)?;
                                if let Some(ref tes4) = rec.tes4 {
                                    if sub.index == 0 && sub.tag == FOURCC_HEDR {
                                        tes4.hedr.write_to(&mut out);
                                        cursor = advance_cursor(cursor, sub.data_span.len)?;
                                        stats.subrecords_emitted += 1;
                                        continue;
                                    }
                                    let mut emitted_master_data = false;
                                    while master_cursor < tes4.masters.len() {
                                        match tes4.masters[master_cursor].data {
                                            Some(d) if d.subrecord_index < sub.index => {
                                                master_cursor += 1;
                                            }
                                            Some(d) if d.subrecord_index == sub.index => {
                                                out.extend_from_slice(&d.value.to_le_bytes());
                                                cursor = advance_cursor(cursor, sub.data_span.len)?;
                                                stats.subrecords_emitted += 1;
                                                master_cursor += 1;
                                                emitted_master_data = true;
                                                break;
                                            }
                                            None => {
                                                master_cursor += 1;
                                            }
                                            _ => break,
                                        }
                                    }
                                    if emitted_master_data {
                                        continue;
                                    }
                                }
                                let data_bytes = sub.data_span.slice(win_start, win)?;
                                out.extend_from_slice(data_bytes);
                                cursor = advance_cursor(cursor, sub.data_span.len)?;
                                stats.subrecords_emitted += 1;
                            }
                        }
                    }
                    RecordPayload::Uncompressed {
                        layout: UncompressedLayout::Opaque | UncompressedLayout::Unchecked,
                    } => {
                        emit_span(
                            source,
                            win_start,
                            win,
                            rec.payload_span.offset,
                            rec.payload_span.len,
                            &mut chunk_buf,
                            &mut out,
                            cancel,
                        )?;
                        cursor = advance_cursor(cursor, rec.payload_span.len)?;
                        stats.opaque_payloads_emitted += 1;
                    }
                }

                let payload_end = rec.payload_span.checked_end().ok_or_else(|| {
                    FormatError::malformed(ErrorKind::OffsetOverflow, rec.payload_span.offset)
                })?;
                expect_cursor(cursor, payload_end)?;
                stats.records_emitted += 1;
                Ok(())
            }
        },
    )?;

    source.validate_handle()?;

    if cursor != total_len || out.len() as u64 != total_len {
        return Err(
            FormatError::malformed(ErrorKind::ReconstructedLengthMismatch, cursor)
                .with_counts(total_len, out.len() as u64)
                .into(),
        );
    }

    Ok((out, summary, stats))
}

fn expect_cursor(cursor: u64, expected_offset: u64) -> Result<(), SourceWalkError> {
    if cursor != expected_offset {
        return Err(
            FormatError::malformed(ErrorKind::NonContiguousSpan, expected_offset)
                .with_counts(cursor, expected_offset)
                .into(),
        );
    }
    Ok(())
}

fn advance_cursor(cursor: u64, delta: u64) -> Result<u64, SourceWalkError> {
    cursor
        .checked_add(delta)
        .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, cursor).into())
}

#[allow(clippy::too_many_arguments)]
fn emit_span<S: ByteSource + ?Sized>(
    source: &S,
    win_start: u64,
    win: &[u8],
    offset: u64,
    len: u64,
    chunk_buf: &mut [u8],
    out: &mut Vec<u8>,
    cancel: Option<&CancelToken>,
) -> Result<(), SourceWalkError> {
    if len == 0 {
        return Ok(());
    }
    let span = ck_format::ByteSpan::new(offset, len);
    if let Ok(slice) = span.slice(win_start, win) {
        out.extend_from_slice(slice);
        return Ok(());
    }
    let mut remaining = len;
    let mut cur = offset;
    while remaining > 0 {
        let step = remaining.min(chunk_buf.len() as u64) as usize;
        read_exact_at(source, cur, &mut chunk_buf[..step], cancel)?;
        out.extend_from_slice(&chunk_buf[..step]);
        cur = cur
            .checked_add(step as u64)
            .ok_or(SourceError::OffsetOverflow {
                offset: cur,
                len: step as u64,
            })?;
        remaining -= step as u64;
    }
    Ok(())
}
