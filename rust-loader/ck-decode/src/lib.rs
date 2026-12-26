#![forbid(unsafe_code)]

mod buffer;
pub mod decoder;
pub mod envelope;
pub mod error;
pub mod types;
pub mod walk;
mod zlib;

pub use decoder::RecordDecoder;
pub use envelope::VerifiedRecordEnvelope;
pub use error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};
pub use types::{
    DecodeLimits, DecodedPayloadKind, DecodedRecordView, DecodedSubrecordLayout,
    DecoderMemoryAccounting, OriginalPayload, RecordBinding, RecordDecodeStats,
    COMPRESSED_PREFIX_SIZE, DEFAULT_MAX_COMPRESSED_STREAM_BYTES, DEFAULT_MAX_DECODER_BUFFER_BYTES,
    DEFAULT_MAX_SINGLE_RECORD_BYTES, DEFAULT_STREAM_CHUNK_BYTES,
};
pub use walk::{walk_and_decode_source, walk_and_decode_source_for_publication};
pub use zlib::{STREAM_CHUNK_STACK_BYTES, ZLIB_DECODER_WORKING_BYTES};
