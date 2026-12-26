use crate::error::{ErrorKind, FormatError};
use crate::types::{ByteSpan, FourCc, SubrecordSizeKind, SubrecordView};
use crate::{FOURCC_XXXX, SUBRECORD_HEADER_SIZE, XXXX_DATA_SIZE};

#[derive(Debug, Clone)]
pub struct SubrecordIter<'a> {
    payload: &'a [u8],
    base_offset: u64,
    pos: usize,
    next_index: usize,
    failed: bool,
}

impl<'a> SubrecordIter<'a> {
    pub const fn new(payload: &'a [u8], base_offset: u64) -> Self {
        Self {
            payload,
            base_offset,
            pos: 0,
            next_index: 0,
            failed: false,
        }
    }

    fn abs_offset(&self, rel: usize) -> Result<u64, FormatError> {
        self.base_offset
            .checked_add(rel as u64)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, self.base_offset))
    }

    fn read_header_at(&self, rel: usize) -> Result<(FourCc, u16), FormatError> {
        let abs = self.abs_offset(rel)?;
        let avail = self.payload.len().saturating_sub(rel);
        if avail < SUBRECORD_HEADER_SIZE as usize {
            return Err(
                FormatError::malformed(ErrorKind::TruncatedSubrecordHeader, abs)
                    .with_counts(SUBRECORD_HEADER_SIZE, avail as u64),
            );
        }
        let h = &self.payload[rel..rel + 6];
        let tag = FourCc([h[0], h[1], h[2], h[3]]);
        let short_len = u16::from_le_bytes([h[4], h[5]]);
        Ok((tag, short_len))
    }

    fn step(&mut self) -> Result<SubrecordView, FormatError> {
        let start_rel = self.pos;
        let (first_tag, first_short_len) = self.read_header_at(start_rel)?;

        if first_tag == FOURCC_XXXX {
            let marker_abs = self.abs_offset(start_rel)?;
            if first_short_len != XXXX_DATA_SIZE {
                return Err(
                    FormatError::malformed(ErrorKind::InvalidXxxxSize, marker_abs)
                        .with_counts(XXXX_DATA_SIZE as u64, first_short_len as u64),
                );
            }
            let marker_data_rel = start_rel
                .checked_add(SUBRECORD_HEADER_SIZE as usize)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, marker_abs))?;
            let marker_end_rel = marker_data_rel
                .checked_add(XXXX_DATA_SIZE as usize)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, marker_abs))?;
            if marker_end_rel > self.payload.len() {
                let avail = self.payload.len().saturating_sub(marker_data_rel) as u64;
                return Err(
                    FormatError::malformed(ErrorKind::TruncatedSubrecordData, marker_abs)
                        .with_counts(XXXX_DATA_SIZE as u64, avail),
                );
            }
            let ext_bytes = &self.payload[marker_data_rel..marker_end_rel];
            let extended_len =
                u32::from_le_bytes([ext_bytes[0], ext_bytes[1], ext_bytes[2], ext_bytes[3]]);

            if marker_end_rel == self.payload.len() {
                return Err(FormatError::malformed(ErrorKind::DanglingXxxx, marker_abs));
            }

            let next_header_abs = self.abs_offset(marker_end_rel)?;
            let (next_tag, next_short_len) = self.read_header_at(marker_end_rel)?;
            if next_tag == FOURCC_XXXX {
                return Err(FormatError::malformed(
                    ErrorKind::NestedXxxx,
                    next_header_abs,
                ));
            }

            let data_rel = marker_end_rel
                .checked_add(SUBRECORD_HEADER_SIZE as usize)
                .ok_or_else(|| {
                    FormatError::malformed(ErrorKind::OffsetOverflow, next_header_abs)
                })?;
            let data_abs = self.abs_offset(data_rel)?;
            let data_len_u64 = extended_len as u64;
            let data_len_usize = usize::try_from(data_len_u64)
                .map_err(|_| FormatError::malformed(ErrorKind::IndexOutOfRange, data_abs))?;
            let data_end_rel = data_rel
                .checked_add(data_len_usize)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, data_abs))?;
            let _ = data_abs
                .checked_add(data_len_u64)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, data_abs))?;

            if data_end_rel > self.payload.len() {
                let avail = self.payload.len().saturating_sub(data_rel) as u64;
                return Err(FormatError::malformed(
                    ErrorKind::TruncatedSubrecordData,
                    next_header_abs,
                )
                .with_counts(data_len_u64, avail));
            }

            let idx = self.next_index;
            self.next_index += 1;
            self.pos = data_end_rel;

            Ok(SubrecordView {
                index: idx,
                tag: next_tag,
                header_span: ByteSpan::new(next_header_abs, SUBRECORD_HEADER_SIZE),
                data_span: ByteSpan::new(data_abs, data_len_u64),
                raw_short_len: next_short_len,
                size_kind: SubrecordSizeKind::Extended {
                    marker_span: ByteSpan::new(
                        marker_abs,
                        SUBRECORD_HEADER_SIZE + XXXX_DATA_SIZE as u64,
                    ),
                    extended_len,
                },
            })
        } else {
            let header_abs = self.abs_offset(start_rel)?;
            let data_rel = start_rel
                .checked_add(SUBRECORD_HEADER_SIZE as usize)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, header_abs))?;
            let data_abs = self.abs_offset(data_rel)?;
            let data_len_u64 = first_short_len as u64;
            let data_end_rel = data_rel
                .checked_add(first_short_len as usize)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, data_abs))?;
            let _ = data_abs
                .checked_add(data_len_u64)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, data_abs))?;

            if data_end_rel > self.payload.len() {
                let avail = self.payload.len().saturating_sub(data_rel) as u64;
                return Err(
                    FormatError::malformed(ErrorKind::TruncatedSubrecordData, header_abs)
                        .with_counts(data_len_u64, avail),
                );
            }

            let idx = self.next_index;
            self.next_index += 1;
            self.pos = data_end_rel;

            Ok(SubrecordView {
                index: idx,
                tag: first_tag,
                header_span: ByteSpan::new(header_abs, SUBRECORD_HEADER_SIZE),
                data_span: ByteSpan::new(data_abs, data_len_u64),
                raw_short_len: first_short_len,
                size_kind: SubrecordSizeKind::Short(first_short_len),
            })
        }
    }
}

impl Iterator for SubrecordIter<'_> {
    type Item = Result<SubrecordView, FormatError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.pos >= self.payload.len() {
            return None;
        }
        match self.step() {
            Ok(view) => Some(Ok(view)),
            Err(err) => {
                self.failed = true;
                Some(Err(err))
            }
        }
    }
}

pub fn validate_subrecords(payload: &[u8], base_offset: u64) -> Result<usize, FormatError> {
    let mut count = 0usize;
    for item in SubrecordIter::new(payload, base_offset) {
        let _ = item?;
        count += 1;
    }
    Ok(count)
}

pub fn parse_subrecords(
    payload: &[u8],
    base_offset: u64,
) -> Result<Vec<SubrecordView>, FormatError> {
    let mut out = Vec::new();
    for item in SubrecordIter::new(payload, base_offset) {
        out.push(item?);
    }
    Ok(out)
}
