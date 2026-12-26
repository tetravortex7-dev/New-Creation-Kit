use crate::error::{ErrorKind, FormatError, Limits, SubrecordPolicy};
use crate::subrecords::SubrecordIter;
use crate::types::{
    RecordEvent, RecordPayload, SubrecordSizeKind, UncompressedLayout, WalkEvent, WalkSummary,
};
use crate::walker::walk_plugin;
use crate::{
    FOURCC_HEDR, FOURCC_XXXX, GROUP_HEADER_SIZE, RECORD_HEADER_SIZE, SUBRECORD_HEADER_SIZE,
    XXXX_DATA_SIZE,
};

#[derive(Debug, Default)]
pub struct Reconstructor {
    out: Vec<u8>,
    cursor: u64,
    group_headers_emitted: u64,
    group_ends_checked: u64,
    records_emitted: u64,
    subrecords_emitted: u64,
    xxxx_markers_emitted: u64,
    compressed_envelopes_emitted: u64,
    opaque_payloads_emitted: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundtripReport {
    pub summary: WalkSummary,
    pub group_headers_emitted: u64,
    pub group_ends_checked: u64,
    pub records_emitted: u64,
    pub subrecords_emitted: u64,
    pub xxxx_markers_emitted: u64,
    pub compressed_envelopes_emitted: u64,
    pub opaque_payloads_emitted: u64,
}

impl Reconstructor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(bytes: usize) -> Self {
        Self {
            out: Vec::with_capacity(bytes),
            ..Self::default()
        }
    }

    pub const fn cursor(&self) -> u64 {
        self.cursor
    }

    fn expect_cursor(&self, expected_offset: u64) -> Result<(), FormatError> {
        if self.cursor != expected_offset {
            return Err(
                FormatError::malformed(ErrorKind::NonContiguousSpan, expected_offset)
                    .with_counts(self.cursor, expected_offset),
            );
        }
        Ok(())
    }

    fn advance(&mut self, delta: u64) -> Result<(), FormatError> {
        self.cursor = self
            .cursor
            .checked_add(delta)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, self.cursor))?;
        Ok(())
    }

    pub fn push_event(&mut self, event: &WalkEvent, input: &[u8]) -> Result<(), FormatError> {
        match event {
            WalkEvent::BeginGroup(grp) => {
                self.expect_cursor(grp.header_span.offset)?;
                if grp.header_span.len != GROUP_HEADER_SIZE {
                    return Err(FormatError::malformed(
                        ErrorKind::NonContiguousSpan,
                        grp.header_span.offset,
                    )
                    .with_counts(GROUP_HEADER_SIZE, grp.header_span.len));
                }
                grp.header.write_to(&mut self.out);
                self.advance(GROUP_HEADER_SIZE)?;
                self.group_headers_emitted += 1;
                Ok(())
            }
            WalkEvent::EndGroup(end) => {
                let expected_end = end.total_span.checked_end().ok_or_else(|| {
                    FormatError::malformed(ErrorKind::OffsetOverflow, end.total_span.offset)
                })?;
                self.expect_cursor(expected_end)?;
                self.group_ends_checked += 1;
                Ok(())
            }
            WalkEvent::Record(rec) => self.push_record(rec, input),
        }
    }

    fn push_record(&mut self, rec: &RecordEvent, input: &[u8]) -> Result<(), FormatError> {
        self.expect_cursor(rec.header_span.offset)?;
        if rec.header_span.len != RECORD_HEADER_SIZE {
            return Err(FormatError::malformed(
                ErrorKind::NonContiguousSpan,
                rec.header_span.offset,
            )
            .with_counts(RECORD_HEADER_SIZE, rec.header_span.len));
        }
        rec.header.write_to(&mut self.out);
        self.advance(RECORD_HEADER_SIZE)?;

        self.expect_cursor(rec.payload_span.offset)?;

        match rec.payload {
            RecordPayload::Compressed(env) => {
                self.out
                    .extend_from_slice(&env.declared_uncompressed_size.to_le_bytes());
                self.advance(4)?;
                self.expect_cursor(env.stream_span.offset)?;
                let stream_bytes = env.stream_span.slice(0, input)?;
                self.out.extend_from_slice(stream_bytes);
                self.advance(env.stream_span.len)?;
                self.compressed_envelopes_emitted += 1;
            }
            RecordPayload::Uncompressed {
                layout: UncompressedLayout::Subrecords { .. },
            } => {
                let payload_bytes = rec.payload_span.slice(0, input)?;
                let mut master_cursor: usize = 0;
                for sub_res in SubrecordIter::new(payload_bytes, rec.payload_span.offset) {
                    let sub = sub_res?;
                    if let SubrecordSizeKind::Extended {
                        marker_span,
                        extended_len,
                    } = sub.size_kind
                    {
                        self.expect_cursor(marker_span.offset)?;
                        self.out.extend_from_slice(&FOURCC_XXXX.0);
                        self.out.extend_from_slice(&XXXX_DATA_SIZE.to_le_bytes());
                        self.out.extend_from_slice(&extended_len.to_le_bytes());
                        self.advance(SUBRECORD_HEADER_SIZE + XXXX_DATA_SIZE as u64)?;
                        self.xxxx_markers_emitted += 1;
                    }
                    self.expect_cursor(sub.header_span.offset)?;
                    self.out.extend_from_slice(&sub.tag.0);
                    self.out.extend_from_slice(&sub.raw_short_len.to_le_bytes());
                    self.advance(SUBRECORD_HEADER_SIZE)?;

                    self.expect_cursor(sub.data_span.offset)?;
                    if let Some(ref tes4) = rec.tes4 {
                        if sub.index == 0 && sub.tag == FOURCC_HEDR {
                            tes4.hedr.write_to(&mut self.out);
                            self.advance(sub.data_span.len)?;
                            self.subrecords_emitted += 1;
                            continue;
                        }
                        let mut emitted_master_data = false;
                        while master_cursor < tes4.masters.len() {
                            match tes4.masters[master_cursor].data {
                                Some(d) if d.subrecord_index < sub.index => {
                                    master_cursor += 1;
                                }
                                Some(d) if d.subrecord_index == sub.index => {
                                    self.out.extend_from_slice(&d.value.to_le_bytes());
                                    self.advance(sub.data_span.len)?;
                                    self.subrecords_emitted += 1;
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
                    let data_bytes = sub.data_span.slice(0, input)?;
                    self.out.extend_from_slice(data_bytes);
                    self.advance(sub.data_span.len)?;
                    self.subrecords_emitted += 1;
                }
            }
            RecordPayload::Uncompressed {
                layout: UncompressedLayout::Opaque | UncompressedLayout::Unchecked,
            } => {
                let payload_bytes = rec.payload_span.slice(0, input)?;
                self.out.extend_from_slice(payload_bytes);
                self.advance(rec.payload_span.len)?;
                self.opaque_payloads_emitted += 1;
            }
        }

        let payload_end = rec.payload_span.checked_end().ok_or_else(|| {
            FormatError::malformed(ErrorKind::OffsetOverflow, rec.payload_span.offset)
        })?;
        self.expect_cursor(payload_end)?;
        self.records_emitted += 1;
        Ok(())
    }

    pub fn finish(self, expected_len: u64) -> Result<(Vec<u8>, ReconstructorStats), FormatError> {
        if self.cursor != expected_len || self.out.len() as u64 != expected_len {
            return Err(FormatError::malformed(
                ErrorKind::ReconstructedLengthMismatch,
                self.cursor,
            )
            .with_counts(expected_len, self.out.len() as u64));
        }
        let stats = ReconstructorStats {
            group_headers_emitted: self.group_headers_emitted,
            group_ends_checked: self.group_ends_checked,
            records_emitted: self.records_emitted,
            subrecords_emitted: self.subrecords_emitted,
            xxxx_markers_emitted: self.xxxx_markers_emitted,
            compressed_envelopes_emitted: self.compressed_envelopes_emitted,
            opaque_payloads_emitted: self.opaque_payloads_emitted,
        };
        Ok((self.out, stats))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconstructorStats {
    pub group_headers_emitted: u64,
    pub group_ends_checked: u64,
    pub records_emitted: u64,
    pub subrecords_emitted: u64,
    pub xxxx_markers_emitted: u64,
    pub compressed_envelopes_emitted: u64,
    pub opaque_payloads_emitted: u64,
}

pub fn reconstruct_record_bytes(rec: &RecordEvent, input: &[u8]) -> Result<Vec<u8>, FormatError> {
    let mut r = Reconstructor {
        cursor: rec.header_span.offset,
        ..Reconstructor::new()
    };
    r.push_record(rec, input)?;
    Ok(r.out)
}

pub fn reconstruct_from_bytes(
    input: &[u8],
    limits: Limits,
    policy: SubrecordPolicy,
) -> Result<(Vec<u8>, RoundtripReport), FormatError> {
    let mut rec = Reconstructor::with_capacity(input.len());
    let summary = walk_plugin(input, limits, policy, |ev| rec.push_event(ev, input))?;
    let (bytes, stats) = rec.finish(input.len() as u64)?;
    let report = RoundtripReport {
        summary,
        group_headers_emitted: stats.group_headers_emitted,
        group_ends_checked: stats.group_ends_checked,
        records_emitted: stats.records_emitted,
        subrecords_emitted: stats.subrecords_emitted,
        xxxx_markers_emitted: stats.xxxx_markers_emitted,
        compressed_envelopes_emitted: stats.compressed_envelopes_emitted,
        opaque_payloads_emitted: stats.opaque_payloads_emitted,
    };
    Ok((bytes, report))
}

pub fn verify_roundtrip(
    input: &[u8],
    limits: Limits,
    policy: SubrecordPolicy,
) -> Result<RoundtripReport, FormatError> {
    let (reconstructed, report) = reconstruct_from_bytes(input, limits, policy)?;
    if reconstructed.len() != input.len() {
        return Err(FormatError::malformed(
            ErrorKind::ReconstructedLengthMismatch,
            reconstructed.len() as u64,
        )
        .with_counts(input.len() as u64, reconstructed.len() as u64));
    }
    if let Some((idx, _)) = reconstructed
        .iter()
        .zip(input.iter())
        .enumerate()
        .find(|(_, (a, b))| a != b)
    {
        return Err(FormatError::malformed(
            ErrorKind::ReconstructedLengthMismatch,
            idx as u64,
        ));
    }
    Ok(report)
}
