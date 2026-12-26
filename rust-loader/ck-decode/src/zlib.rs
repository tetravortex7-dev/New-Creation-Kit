use ck_io::CancelToken;
use miniz_oxide::inflate::stream::{inflate, InflateState};
use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

use crate::error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};

pub(crate) struct ZlibSingleStreamDecoder {
    state: Box<InflateState>,
}

impl std::fmt::Debug for ZlibSingleStreamDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZlibSingleStreamDecoder").finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZlibDecodeOutcome {
    pub consumed: u64,
    pub produced: usize,
}

impl ZlibSingleStreamDecoder {
    pub(crate) fn new() -> Self {
        Self {
            state: InflateState::new_boxed(DataFormat::Zlib),
        }
    }

    pub(crate) fn inflate_slice(
        &mut self,
        stream: &[u8],
        output: &mut [u8],
        stream_offset: u64,
        cancel: Option<&CancelToken>,
    ) -> Result<ZlibDecodeOutcome, DecodeError> {
        let total_stream_bytes = stream.len() as u64;
        let expected_len = output.len();
        self.prepare_stream(total_stream_bytes, expected_len, stream_offset, cancel)?;
        validate_zlib_header(stream[0], stream[1], stream_offset)?;

        let mut session = ZlibStreamSession::new(total_stream_bytes, expected_len, stream_offset);
        self.feed_chunk(&mut session, stream, output, true, cancel)?;
        session.finish()
    }

    pub(crate) fn inflate_chunked<F>(
        &mut self,
        total_stream_bytes: u64,
        output: &mut [u8],
        stream_offset: u64,
        max_chunk_bytes: usize,
        cancel: Option<&CancelToken>,
        mut next_chunk: F,
    ) -> Result<ZlibDecodeOutcome, DecodeError>
    where
        F: FnMut(u64, u64, &mut [u8]) -> Result<usize, DecodeError>,
    {
        let expected_len = output.len();
        self.prepare_stream(total_stream_bytes, expected_len, stream_offset, cancel)?;

        let mut session = ZlibStreamSession::new(total_stream_bytes, expected_len, stream_offset);
        let mut header_bytes = [0u8; 2];
        let mut header_len: usize = 0;
        let mut chunk_buf = [0u8; 8192];
        let chunk_cap = chunk_buf.len().min(max_chunk_bytes.max(1));
        let mut fetched: u64 = 0;

        while fetched < total_stream_bytes {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(DecodeError::new(
                    DecodeErrorCategory::Cancelled,
                    DecodeErrorKind::Cancelled {
                        consumed: session.consumed,
                    },
                    stream_offset,
                ));
            }
            let remaining = total_stream_bytes - fetched;
            let to_fetch = remaining.min(chunk_cap as u64);
            let n = next_chunk(fetched, to_fetch, &mut chunk_buf[..to_fetch as usize])?;
            if n == 0 || (n as u64) > to_fetch {
                return Err(DecodeError::new(
                    DecodeErrorCategory::Malformed,
                    DecodeErrorKind::TruncatedZlibStream {
                        consumed: session.consumed,
                        total_stream_bytes,
                        produced: session.produced as u64,
                        expected: expected_len as u64,
                    },
                    stream_offset,
                ));
            }
            let chunk = &chunk_buf[..n];
            if header_len < 2 {
                let take = (2 - header_len).min(n);
                header_bytes[header_len..header_len + take].copy_from_slice(&chunk[..take]);
                header_len += take;
                if header_len == 2 {
                    validate_zlib_header(header_bytes[0], header_bytes[1], stream_offset)?;
                }
            }

            fetched += n as u64;
            let is_last = fetched == total_stream_bytes;
            self.feed_chunk(&mut session, chunk, output, is_last, cancel)?;
            if session.done {
                break;
            }
        }

        session.finish()
    }

    fn prepare_stream(
        &mut self,
        total_stream_bytes: u64,
        expected_len: usize,
        stream_offset: u64,
        cancel: Option<&CancelToken>,
    ) -> Result<(), DecodeError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(DecodeError::new(
                DecodeErrorCategory::Cancelled,
                DecodeErrorKind::Cancelled { consumed: 0 },
                stream_offset,
            ));
        }
        if total_stream_bytes == 0 {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::EmptyCompressedStream,
                stream_offset,
            ));
        }
        if total_stream_bytes < 2 {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::TruncatedZlibStream {
                    consumed: 0,
                    total_stream_bytes,
                    produced: 0,
                    expected: expected_len as u64,
                },
                stream_offset,
            ));
        }
        self.state.reset(DataFormat::Zlib);
        Ok(())
    }

    fn feed_chunk(
        &mut self,
        session: &mut ZlibStreamSession,
        chunk: &[u8],
        output: &mut [u8],
        is_last_chunk: bool,
        cancel: Option<&CancelToken>,
    ) -> Result<(), DecodeError> {
        let mut pos: usize = 0;
        let mut probe = [0u8; 1];

        loop {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(DecodeError::new(
                    DecodeErrorCategory::Cancelled,
                    DecodeErrorKind::Cancelled {
                        consumed: session.consumed,
                    },
                    session.stream_offset,
                ));
            }

            if session.done {
                return Err(DecodeError::new(
                    DecodeErrorCategory::Malformed,
                    DecodeErrorKind::TrailingCompressedBytes {
                        consumed: session.consumed,
                        total_stream_bytes: session.total_stream_bytes,
                        trailing_bytes: session.total_stream_bytes.saturating_sub(session.consumed),
                    },
                    session.stream_offset,
                ));
            }

            let probing = session.produced == session.expected_len;
            let dst = if probing {
                &mut probe[..]
            } else {
                &mut output[session.produced..]
            };
            let flush = if is_last_chunk {
                MZFlush::Sync
            } else {
                MZFlush::None
            };

            let res = inflate(&mut self.state, &chunk[pos..], dst, flush);
            pos += res.bytes_consumed;
            session.consumed = session.consumed.saturating_add(res.bytes_consumed as u64);

            if probing && res.bytes_written > 0 {
                return Err(DecodeError::new(
                    DecodeErrorCategory::Malformed,
                    DecodeErrorKind::OutputSizeExceeded {
                        expected: session.expected_len as u64,
                        produced_at_least: (session.expected_len as u64)
                            .saturating_add(res.bytes_written as u64),
                    },
                    session.stream_offset,
                ));
            }

            session.produced = session.produced.saturating_add(res.bytes_written);

            match res.status {
                Ok(MZStatus::StreamEnd) => {
                    session.done = true;
                    return Ok(());
                }
                Ok(MZStatus::NeedDict) => {
                    return Err(DecodeError::new(
                        DecodeErrorCategory::Malformed,
                        DecodeErrorKind::PresetDictionaryNotSupported,
                        session.stream_offset,
                    ));
                }
                Ok(MZStatus::Ok) => {
                    if res.bytes_consumed == 0 && res.bytes_written == 0 {
                        if !is_last_chunk && pos == chunk.len() {
                            return Ok(());
                        }
                        return Err(DecodeError::new(
                            DecodeErrorCategory::Malformed,
                            DecodeErrorKind::TruncatedZlibStream {
                                consumed: session.consumed,
                                total_stream_bytes: session.total_stream_bytes,
                                produced: session.produced as u64,
                                expected: session.expected_len as u64,
                            },
                            session.stream_offset,
                        ));
                    }
                    if !is_last_chunk && pos == chunk.len() && res.bytes_written == 0 {
                        return Ok(());
                    }
                }
                Err(MZError::Buf) => {
                    if self.state.last_status() == TINFLStatus::HasMoreOutput && probing {
                        return Err(DecodeError::new(
                            DecodeErrorCategory::Malformed,
                            DecodeErrorKind::OutputSizeExceeded {
                                expected: session.expected_len as u64,
                                produced_at_least: (session.expected_len as u64).saturating_add(1),
                            },
                            session.stream_offset,
                        ));
                    }
                    if !is_last_chunk && pos == chunk.len() {
                        return Ok(());
                    }
                    if res.bytes_consumed == 0 && res.bytes_written == 0 {
                        return Err(DecodeError::new(
                            DecodeErrorCategory::Malformed,
                            DecodeErrorKind::TruncatedZlibStream {
                                consumed: session.consumed,
                                total_stream_bytes: session.total_stream_bytes,
                                produced: session.produced as u64,
                                expected: session.expected_len as u64,
                            },
                            session.stream_offset,
                        ));
                    }
                }
                Err(MZError::Data) => {
                    if self.state.last_status() == TINFLStatus::Adler32Mismatch {
                        return Err(DecodeError::new(
                            DecodeErrorCategory::Malformed,
                            DecodeErrorKind::ChecksumMismatch {
                                consumed: session.consumed,
                                produced: session.produced as u64,
                            },
                            session.stream_offset,
                        ));
                    }
                    return Err(DecodeError::new(
                        DecodeErrorCategory::Malformed,
                        DecodeErrorKind::CorruptZlibStream {
                            consumed: session.consumed,
                            produced: session.produced as u64,
                        },
                        session.stream_offset,
                    ));
                }
                Err(_) => {
                    return Err(DecodeError::new(
                        DecodeErrorCategory::Malformed,
                        DecodeErrorKind::CorruptZlibStream {
                            consumed: session.consumed,
                            produced: session.produced as u64,
                        },
                        session.stream_offset,
                    ));
                }
            }
        }
    }
}

struct ZlibStreamSession {
    total_stream_bytes: u64,
    expected_len: usize,
    stream_offset: u64,
    consumed: u64,
    produced: usize,
    done: bool,
}

impl ZlibStreamSession {
    const fn new(total_stream_bytes: u64, expected_len: usize, stream_offset: u64) -> Self {
        Self {
            total_stream_bytes,
            expected_len,
            stream_offset,
            consumed: 0,
            produced: 0,
            done: false,
        }
    }

    fn finish(self) -> Result<ZlibDecodeOutcome, DecodeError> {
        if !self.done {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::TruncatedZlibStream {
                    consumed: self.consumed,
                    total_stream_bytes: self.total_stream_bytes,
                    produced: self.produced as u64,
                    expected: self.expected_len as u64,
                },
                self.stream_offset,
            ));
        }
        if self.produced != self.expected_len {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::OutputSizeMismatch {
                    expected: self.expected_len as u64,
                    produced: self.produced as u64,
                },
                self.stream_offset,
            ));
        }
        if self.consumed != self.total_stream_bytes {
            return Err(DecodeError::new(
                DecodeErrorCategory::Malformed,
                DecodeErrorKind::TrailingCompressedBytes {
                    consumed: self.consumed,
                    total_stream_bytes: self.total_stream_bytes,
                    trailing_bytes: self.total_stream_bytes.saturating_sub(self.consumed),
                },
                self.stream_offset,
            ));
        }
        Ok(ZlibDecodeOutcome {
            consumed: self.consumed,
            produced: self.produced,
        })
    }
}

fn validate_zlib_header(cmf: u8, flg: u8, stream_offset: u64) -> Result<(), DecodeError> {
    let cm = cmf & 0x0F;
    let cinfo = cmf >> 4;
    let check = (u16::from(cmf) << 8) | u16::from(flg);
    if cm != 8 || cinfo > 7 || check % 31 != 0 {
        return Err(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::InvalidZlibHeader { cmf, flg },
            stream_offset,
        ));
    }
    if (flg & 0x20) != 0 {
        return Err(DecodeError::new(
            DecodeErrorCategory::Malformed,
            DecodeErrorKind::PresetDictionaryNotSupported,
            stream_offset,
        ));
    }
    Ok(())
}
