use crate::abi::{
    CkBridgeFirstChunkOutput, CK_BRIDGE_ABI_VERSION, CK_BRIDGE_DETAIL_NONE,
    CK_BRIDGE_DETAIL_SHORT_CHUNK, CK_BRIDGE_FIRST_CHUNK_SIZE, CK_BRIDGE_STATUS_MALFORMED,
    CK_BRIDGE_STATUS_OK,
};
use ck_format::{
    parse_raw_header, FILE_FLAG_ESL, FILE_FLAG_ESM, FILE_FLAG_LOCALIZED, FOURCC_TES4,
    KNOWN_TES4_FILE_FLAGS_MASK,
};
use std::mem::size_of;

pub fn extract_first_chunk_flags(bytes: &[u8]) -> CkBridgeFirstChunkOutput {
    let prefix = match bytes.get(..CK_BRIDGE_FIRST_CHUNK_SIZE as usize) {
        Some(slice) => slice,
        None => {
            return CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_MALFORMED,
                CK_BRIDGE_DETAIL_SHORT_CHUNK,
            );
        }
    };

    let raw = match parse_raw_header(prefix, 0) {
        Ok(header) => header,
        Err(_) => {
            return CkBridgeFirstChunkOutput::with_error(
                CK_BRIDGE_STATUS_MALFORMED,
                CK_BRIDGE_DETAIL_SHORT_CHUNK,
            );
        }
    };

    let raw_flags = raw.flags_le();
    let known_flags = raw_flags & KNOWN_TES4_FILE_FLAGS_MASK;
    let unknown_flags = raw_flags & !KNOWN_TES4_FILE_FLAGS_MASK;

    CkBridgeFirstChunkOutput {
        abi_version: CK_BRIDGE_ABI_VERSION,
        struct_size: size_of::<CkBridgeFirstChunkOutput>() as u32,
        status: CK_BRIDGE_STATUS_OK,
        detail: CK_BRIDGE_DETAIL_NONE,
        raw_flags,
        known_flags,
        unknown_flags,
        bytes_consumed: CK_BRIDGE_FIRST_CHUNK_SIZE,
        tag: raw.tag.0,
        is_tes4_tag: u8::from(raw.tag == FOURCC_TES4),
        has_esm_flag: u8::from((raw_flags & FILE_FLAG_ESM) != 0),
        has_esl_flag: u8::from((raw_flags & FILE_FLAG_ESL) != 0),
        has_localized_flag: u8::from((raw_flags & FILE_FLAG_LOCALIZED) != 0),
    }
}
