#![forbid(unsafe_code)]

mod buffer;
pub mod decoder;
pub mod error;
pub mod types;
pub mod walk;
mod zlib;

pub use decoder::RecordDecoder;
pub use error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};
pub use types::{
    DecodeLimits, DecodedPayloadKind, DecodedRecordView, DecodedSubrecordLayout, OriginalPayload,
    RecordBinding, RecordDecodeStats, VerifiedRecordEnvelope, COMPRESSED_PREFIX_SIZE,
    DEFAULT_MAX_COMPRESSED_STREAM_BYTES, DEFAULT_MAX_DECODER_BUFFER_BYTES,
    DEFAULT_MAX_SINGLE_RECORD_BYTES, DEFAULT_STREAM_CHUNK_BYTES,
};
pub use walk::{walk_and_decode_source, walk_and_decode_source_for_publication};
