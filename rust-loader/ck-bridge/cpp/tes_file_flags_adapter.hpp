#ifndef CK_BRIDGE_TES_FILE_FLAGS_ADAPTER_HPP
#define CK_BRIDGE_TES_FILE_FLAGS_ADAPTER_HPP

#include "ck_bridge.h"

#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>

namespace ck_bridge_adapter {

struct TesChunkLayout {
    char type[4];
    std::uint32_t size;
    std::uint32_t flags;
    std::uint32_t identifier;
    std::uint16_t timestamp;
    std::uint16_t vercontrol;
    std::uint16_t internalver;
    std::uint16_t unk;
};

static_assert(sizeof(TesChunkLayout) == 0x18, "TESChunk size must be 24");
static_assert(offsetof(TesChunkLayout, flags) == 0x08, "TESChunk flags offset must be 8");
static_assert(offsetof(TesChunkLayout, identifier) == 0x0C, "TESChunk identifier offset must be 12");

enum class AdapterMode : std::uint32_t {
    Disabled = CK_BRIDGE_MODE_DISABLED,
    VerifyShadow = CK_BRIDGE_MODE_VERIFY_SHADOW,
    ConsumeRust = CK_BRIDGE_MODE_CONSUME,
};

struct FirstChunkReadResult {
    bool open_ok = false;
    std::size_t bytes_read = 0;
    std::uint8_t bytes[CK_BRIDGE_FIRST_CHUNK_SIZE]{};
};

struct AdapterCallStats {
    std::uint32_t open_attempts = 0;
    std::uint32_t read_attempts = 0;
    std::uint32_t rust_calls = 0;
    std::uint32_t fallback_to_cpp = 0;
    std::uint32_t shadow_mismatches = 0;
    std::uint32_t last_rust_status = CK_BRIDGE_STATUS_OK;
    std::uint32_t last_rust_detail = CK_BRIDGE_DETAIL_NONE;
};

inline FirstChunkReadResult read_first_chunk_bytes_cpp(const char* file_name, AdapterCallStats* stats) noexcept {
    FirstChunkReadResult result{};
    if (stats) {
        stats->open_attempts += 1;
    }
    if (!file_name) {
        return result;
    }
    std::FILE* fp = std::fopen(file_name, "rb");
    if (!fp) {
        return result;
    }
    result.open_ok = true;
    if (stats) {
        stats->read_attempts += 1;
    }
    result.bytes_read = std::fread(result.bytes, 1, sizeof(result.bytes), fp);
    std::fclose(fp);
    return result;
}

inline std::uint32_t extract_flags_cpp(const FirstChunkReadResult& read) noexcept {
    if (!read.open_ok || read.bytes_read != sizeof(TesChunkLayout)) {
        return 0;
    }
    TesChunkLayout chunk{};
    std::memcpy(&chunk, read.bytes, sizeof(TesChunkLayout));
    return chunk.flags;
}

inline std::uint32_t get_type_file_flags_from_read(
    const FirstChunkReadResult& read,
    AdapterMode mode,
    const CkBridgeSessionHandle* session_handle,
    AdapterCallStats* stats) noexcept {
    if (!read.open_ok) {
        return 0;
    }

    if (mode == AdapterMode::Disabled) {
        return extract_flags_cpp(read);
    }

    CkBridgeFirstChunkInput input{};
    input.abi_version = CK_BRIDGE_ABI_VERSION;
    input.struct_size = sizeof(CkBridgeFirstChunkInput);
    input.bytes = read.bytes_read > 0 ? read.bytes : nullptr;
    input.bytes_len = static_cast<std::uint64_t>(read.bytes_read);
    input.request_flags = 0;
    input.reserved = 0;

    CkBridgeFirstChunkOutput output{};
    output.struct_size = sizeof(CkBridgeFirstChunkOutput);

    std::uint32_t status = CK_BRIDGE_STATUS_UNSUPPORTED;
    if (session_handle && session_handle->generation != 0) {
        status = ck_bridge_session_read_first_chunk_flags(*session_handle, &input, &output);
    } else {
        status = ck_bridge_read_first_chunk_flags(&input, &output);
    }

    if (stats) {
        stats->rust_calls += 1;
        stats->last_rust_status = status;
        stats->last_rust_detail = output.detail;
    }

    if (mode == AdapterMode::VerifyShadow) {
        const std::uint32_t cpp_flags = extract_flags_cpp(read);
        const bool rust_matches =
            ((status == CK_BRIDGE_STATUS_OK && read.bytes_read == CK_BRIDGE_FIRST_CHUNK_SIZE && output.raw_flags == cpp_flags) ||
             (status == CK_BRIDGE_STATUS_MALFORMED && read.bytes_read < CK_BRIDGE_FIRST_CHUNK_SIZE && output.raw_flags == 0 && cpp_flags == 0));
        if (!rust_matches && stats) {
            stats->shadow_mismatches += 1;
        }
        return cpp_flags;
    }

    if (status == CK_BRIDGE_STATUS_OK) {
        return output.raw_flags;
    }
    if (status == CK_BRIDGE_STATUS_MALFORMED) {
        return 0;
    }

    if (stats) {
        stats->fallback_to_cpp += 1;
    }
    return extract_flags_cpp(read);
}

inline std::uint32_t get_type_file_flags(
    const char* file_name,
    AdapterMode mode = AdapterMode::Disabled,
    const CkBridgeSessionHandle* session_handle = nullptr,
    AdapterCallStats* stats = nullptr) noexcept {
    const FirstChunkReadResult read = read_first_chunk_bytes_cpp(file_name, stats);
    return get_type_file_flags_from_read(read, mode, session_handle, stats);
}

}

#endif
