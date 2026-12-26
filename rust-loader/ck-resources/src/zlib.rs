use ck_io::{read_exact_at, ByteSource, CancelToken, SourceError};
use flate2::{Decompress, FlushDecompress, Status};

use crate::error::{MalformedArchiveKind, ResourceError, ResourceErrorKind};

pub const ZLIB_STREAM_CHUNK_BYTES: usize = 8192;

pub fn inflate_bounded_from_source(
    source: &dyn ByteSource,
    archive_name: &str,
    entry_index: u32,
    data_offset: u64,
    packed_len: u64,
    unpacked_len: u64,
    max_read_bytes: u64,
    cancel: Option<&CancelToken>,
) -> Result<Vec<u8>, ResourceError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(ResourceError::from(SourceError::Cancelled {
            offset: data_offset,
            bytes_read: 0,
        }));
    }

    if unpacked_len > max_read_bytes {
        return Err(ResourceError::new(ResourceErrorKind::BudgetExceeded {
            requested: unpacked_len,
            limit: max_read_bytes,
        }));
    }

    if packed_len == 0 {
        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
            archive_name: archive_name.to_string(),
            offset: data_offset,
            kind: MalformedArchiveKind::EmptyCompressedStream { entry_index },
        }));
    }

    if packed_len < 2 {
        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
            archive_name: archive_name.to_string(),
            offset: data_offset,
            kind: MalformedArchiveKind::TruncatedZlibStream {
                entry_index,
                consumed: 0,
                expected_in: packed_len,
                produced: 0,
                expected_out: unpacked_len,
            },
        }));
    }

    let out_len = usize::try_from(unpacked_len).map_err(|_| {
        ResourceError::from(SourceError::SizeConversionOverflow {
            value: unpacked_len,
        })
    })?;

    let mut output = Vec::new();
    output.try_reserve_exact(out_len).map_err(|_| {
        ResourceError::new(ResourceErrorKind::AllocationFailed { requested: out_len })
    })?;
    output.resize(out_len, 0);

    let mut decompress = Decompress::new(true);
    let mut stack_buf = [0u8; ZLIB_STREAM_CHUNK_BYTES];
    let mut header_bytes = [0u8; 2];
    let mut header_seen: usize = 0;

    let mut fetched: u64 = 0;
    let mut consumed: u64 = 0;
    let mut produced: usize = 0;
    let mut stream_done = false;
    let mut probe = [0u8; 1];

    while fetched < packed_len {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(ResourceError::from(SourceError::Cancelled {
                offset: data_offset.saturating_add(fetched),
                bytes_read: fetched,
            }));
        }

        if stream_done {
            return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                archive_name: archive_name.to_string(),
                offset: data_offset.saturating_add(consumed),
                kind: MalformedArchiveKind::TrailingCompressedBytes {
                    entry_index,
                    consumed,
                    total_stream_bytes: packed_len,
                },
            }));
        }

        let remaining = packed_len - fetched;
        let to_read = remaining.min(ZLIB_STREAM_CHUNK_BYTES as u64) as usize;
        let read_off = data_offset
            .checked_add(fetched)
            .ok_or(SourceError::OffsetOverflow {
                offset: data_offset,
                len: fetched,
            })?;
        read_exact_at(source, read_off, &mut stack_buf[..to_read], cancel)?;

        let chunk = &stack_buf[..to_read];
        if header_seen < 2 {
            let take = (2 - header_seen).min(to_read);
            header_bytes[header_seen..header_seen + take].copy_from_slice(&chunk[..take]);
            header_seen += take;
            if header_seen == 2 {
                validate_zlib_header(
                    archive_name,
                    entry_index,
                    data_offset,
                    header_bytes[0],
                    header_bytes[1],
                )?;
            }
        }

        fetched += to_read as u64;
        let is_last_chunk = fetched == packed_len;
        let mut pos: usize = 0;

        loop {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(ResourceError::from(SourceError::Cancelled {
                    offset: data_offset.saturating_add(consumed),
                    bytes_read: consumed,
                }));
            }

            if stream_done {
                return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name: archive_name.to_string(),
                    offset: data_offset.saturating_add(consumed),
                    kind: MalformedArchiveKind::TrailingCompressedBytes {
                        entry_index,
                        consumed,
                        total_stream_bytes: packed_len,
                    },
                }));
            }

            let probing = produced == out_len;
            let dst = if probing {
                &mut probe[..]
            } else {
                &mut output[produced..]
            };
            let flush = if is_last_chunk {
                FlushDecompress::Sync
            } else {
                FlushDecompress::None
            };

            let before_in = decompress.total_in();
            let before_out = decompress.total_out();
            let status = decompress.decompress(&chunk[pos..], dst, flush);
            let delta_in = decompress.total_in().saturating_sub(before_in) as usize;
            let delta_out = decompress.total_out().saturating_sub(before_out) as usize;

            pos += delta_in;
            consumed = consumed.saturating_add(delta_in as u64);

            if probing && delta_out > 0 {
                return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name: archive_name.to_string(),
                    offset: data_offset.saturating_add(consumed),
                    kind: MalformedArchiveKind::OutputSizeExceeded {
                        entry_index,
                        expected: unpacked_len,
                        produced_at_least: unpacked_len.saturating_add(delta_out as u64),
                    },
                }));
            }

            produced = produced.saturating_add(delta_out);

            match status {
                Ok(Status::StreamEnd) => {
                    stream_done = true;
                    break;
                }
                Ok(Status::Ok) => {
                    if delta_in == 0 && delta_out == 0 {
                        if !is_last_chunk && pos == chunk.len() {
                            break;
                        }
                        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                            archive_name: archive_name.to_string(),
                            offset: data_offset.saturating_add(consumed),
                            kind: MalformedArchiveKind::TruncatedZlibStream {
                                entry_index,
                                consumed,
                                expected_in: packed_len,
                                produced: produced as u64,
                                expected_out: unpacked_len,
                            },
                        }));
                    }
                    if !is_last_chunk && pos == chunk.len() && delta_out == 0 {
                        break;
                    }
                }
                Ok(Status::BufError) => {
                    if !is_last_chunk && pos == chunk.len() {
                        break;
                    }
                    if delta_in == 0 && delta_out == 0 {
                        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                            archive_name: archive_name.to_string(),
                            offset: data_offset.saturating_add(consumed),
                            kind: MalformedArchiveKind::TruncatedZlibStream {
                                entry_index,
                                consumed,
                                expected_in: packed_len,
                                produced: produced as u64,
                                expected_out: unpacked_len,
                            },
                        }));
                    }
                }
                Err(err) => {
                    let kind = if err.needs_dictionary().is_some() {
                        MalformedArchiveKind::PresetDictionaryNotSupported { entry_index }
                    } else if err
                        .message()
                        .is_some_and(|m| m.contains("incorrect data check"))
                    {
                        MalformedArchiveKind::ZlibChecksumMismatch {
                            entry_index,
                            consumed,
                            produced: produced as u64,
                        }
                    } else {
                        MalformedArchiveKind::CorruptZlibStream {
                            entry_index,
                            consumed,
                            produced: produced as u64,
                        }
                    };
                    return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                        archive_name: archive_name.to_string(),
                        offset: data_offset.saturating_add(consumed),
                        kind,
                    }));
                }
            }
        }
    }

    if !stream_done {
        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
            archive_name: archive_name.to_string(),
            offset: data_offset.saturating_add(consumed),
            kind: MalformedArchiveKind::TruncatedZlibStream {
                entry_index,
                consumed,
                expected_in: packed_len,
                produced: produced as u64,
                expected_out: unpacked_len,
            },
        }));
    }

    if produced != out_len {
        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
            archive_name: archive_name.to_string(),
            offset: data_offset.saturating_add(consumed),
            kind: MalformedArchiveKind::OutputSizeMismatch {
                entry_index,
                expected: unpacked_len,
                produced: produced as u64,
            },
        }));
    }

    if consumed != packed_len {
        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
            archive_name: archive_name.to_string(),
            offset: data_offset.saturating_add(consumed),
            kind: MalformedArchiveKind::TrailingCompressedBytes {
                entry_index,
                consumed,
                total_stream_bytes: packed_len,
            },
        }));
    }

    Ok(output)
}

fn validate_zlib_header(
    archive_name: &str,
    entry_index: u32,
    offset: u64,
    cmf: u8,
    flg: u8,
) -> Result<(), ResourceError> {
    let cm = cmf & 0x0F;
    let cinfo = cmf >> 4;
    let check = (u16::from(cmf) << 8) | u16::from(flg);
    if cm != 8 || cinfo > 7 || check % 31 != 0 {
        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
            archive_name: archive_name.to_string(),
            offset,
            kind: MalformedArchiveKind::InvalidZlibHeader {
                entry_index,
                cmf,
                flg,
            },
        }));
    }
    if (flg & 0x20) != 0 {
        return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
            archive_name: archive_name.to_string(),
            offset,
            kind: MalformedArchiveKind::PresetDictionaryNotSupported { entry_index },
        }));
    }
    Ok(())
}
