#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include "ck_bridge.h"
#include "tes_file_flags_adapter.hpp"

#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <thread>
#include <vector>

namespace {

int g_checks_passed = 0;
int g_checks_failed = 0;

void expect_true(bool cond, const char* expr, int line) {
    if (cond) {
        g_checks_passed += 1;
    } else {
        g_checks_failed += 1;
        std::fprintf(stderr, "FAIL line %d: %s\n", line, expr);
    }
}

#define EXPECT(expr) expect_true((expr), #expr, __LINE__)

void write_u32_le(std::uint8_t* dst, std::uint32_t value) {
    dst[0] = static_cast<std::uint8_t>(value & 0xFFu);
    dst[1] = static_cast<std::uint8_t>((value >> 8) & 0xFFu);
    dst[2] = static_cast<std::uint8_t>((value >> 16) & 0xFFu);
    dst[3] = static_cast<std::uint8_t>((value >> 24) & 0xFFu);
}

void write_u16_le(std::uint8_t* dst, std::uint16_t value) {
    dst[0] = static_cast<std::uint8_t>(value & 0xFFu);
    dst[1] = static_cast<std::uint8_t>((value >> 8) & 0xFFu);
}

std::vector<std::uint8_t> make_chunk(const char tag[4], std::uint32_t size, std::uint32_t flags, std::uint32_t form_id) {
    std::vector<std::uint8_t> buf(24, 0);
    std::memcpy(buf.data(), tag, 4);
    write_u32_le(buf.data() + 4, size);
    write_u32_le(buf.data() + 8, flags);
    write_u32_le(buf.data() + 12, form_id);
    write_u16_le(buf.data() + 16, 0x1122u);
    write_u16_le(buf.data() + 18, 0x3344u);
    write_u16_le(buf.data() + 20, 131u);
    write_u16_le(buf.data() + 22, 0x5566u);
    return buf;
}

bool write_temp_file(const std::string& path, const std::uint8_t* data, std::size_t len) {
    std::FILE* fp = std::fopen(path.c_str(), "wb");
    if (!fp) {
        return false;
    }
    const bool ok = (len == 0) || (std::fwrite(data, 1, len, fp) == len);
    std::fclose(fp);
    return ok;
}

std::string make_temp_path(const char* suffix) {
    char temp_dir[MAX_PATH]{};
    const DWORD n = GetTempPathA(MAX_PATH, temp_dir);
    std::string base = (n > 0 && n < MAX_PATH) ? std::string(temp_dir) : std::string(".\\");
    base += "ck_bridge_host_test_";
    base += std::to_string(static_cast<unsigned long>(GetCurrentProcessId()));
    base += "_";
    base += suffix;
    return base;
}

void test_abi_query_and_layout() {
    CkBridgeAbiInfo info{};
    info.struct_size = sizeof(CkBridgeAbiInfo);
    const std::uint32_t status = ck_bridge_query_abi(&info);
    EXPECT(status == CK_BRIDGE_STATUS_OK);
    EXPECT(info.abi_version == CK_BRIDGE_ABI_VERSION);
    EXPECT(info.struct_size == sizeof(CkBridgeAbiInfo));
    EXPECT(info.first_chunk_size == CK_BRIDGE_FIRST_CHUNK_SIZE);
    EXPECT(info.capabilities == CK_BRIDGE_CAPABILITIES_SUPPORTED);
    EXPECT(info.input_struct_size == sizeof(CkBridgeFirstChunkInput));
    EXPECT(info.output_struct_size == sizeof(CkBridgeFirstChunkOutput));
    EXPECT(info.session_config_size == sizeof(CkBridgeSessionConfig));
    EXPECT(info.session_handle_size == sizeof(CkBridgeSessionHandle));

    EXPECT(ck_bridge_query_abi(nullptr) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);

    CkBridgeAbiInfo bad_info{};
    bad_info.struct_size = sizeof(CkBridgeAbiInfo) - 4;
    EXPECT(ck_bridge_query_abi(&bad_info) == CK_BRIDGE_STATUS_ABI_MISMATCH);
}

void test_flags_unknown_bits_and_esm_esl() {
    const std::uint32_t flag_cases[] = {
        0x00000000u,
        CK_BRIDGE_FLAG_ESM,
        CK_BRIDGE_FLAG_ESL,
        CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL,
        CK_BRIDGE_FLAG_LOCALIZED,
        CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_LOCALIZED | CK_BRIDGE_FLAG_ESL,
        CK_BRIDGE_FLAG_CHECKED | CK_BRIDGE_FLAG_ACTIVE,
        0x00040000u,
        0x80000000u,
        0xDEADBEEFu,
        0xFFFFFFFFu,
        CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL | 0xA5A50000u,
    };

    for (std::uint32_t flags : flag_cases) {
        const auto chunk = make_chunk("TES4", 18u, flags, 0u);
        CkBridgeFirstChunkInput input{};
        input.abi_version = CK_BRIDGE_ABI_VERSION;
        input.struct_size = sizeof(CkBridgeFirstChunkInput);
        input.bytes = chunk.data();
        input.bytes_len = chunk.size();

        CkBridgeFirstChunkOutput output{};
        output.struct_size = sizeof(CkBridgeFirstChunkOutput);

        const std::uint32_t status = ck_bridge_read_first_chunk_flags(&input, &output);
        EXPECT(status == CK_BRIDGE_STATUS_OK);
        EXPECT(output.status == CK_BRIDGE_STATUS_OK);
        EXPECT(output.detail == CK_BRIDGE_DETAIL_NONE);
        EXPECT(output.raw_flags == flags);
        EXPECT(output.known_flags == (flags & CK_BRIDGE_KNOWN_TES4_FLAGS_MASK));
        EXPECT(output.unknown_flags == (flags & ~CK_BRIDGE_KNOWN_TES4_FLAGS_MASK));
        EXPECT(output.bytes_consumed == 24u);
        EXPECT(std::memcmp(output.tag, "TES4", 4) == 0);
        EXPECT(output.is_tes4_tag == 1u);
        EXPECT(output.has_esm_flag == ((flags & CK_BRIDGE_FLAG_ESM) ? 1u : 0u));
        EXPECT(output.has_esl_flag == ((flags & CK_BRIDGE_FLAG_ESL) ? 1u : 0u));
        EXPECT(output.has_localized_flag == ((flags & CK_BRIDGE_FLAG_LOCALIZED) ? 1u : 0u));
    }
}

void test_short_and_foreign_and_trailing_bytes() {
    const auto full = make_chunk("TES4", 18u, CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL, 0u);
    const std::size_t short_lens[] = { 0u, 1u, 4u, 8u, 11u, 12u, 23u };
    for (std::size_t len : short_lens) {
        CkBridgeFirstChunkInput input{};
        input.abi_version = CK_BRIDGE_ABI_VERSION;
        input.struct_size = sizeof(CkBridgeFirstChunkInput);
        input.bytes = len > 0 ? full.data() : nullptr;
        input.bytes_len = len;

        CkBridgeFirstChunkOutput output{};
        output.struct_size = sizeof(CkBridgeFirstChunkOutput);
        output.raw_flags = 0x11112222u;

        const std::uint32_t status = ck_bridge_read_first_chunk_flags(&input, &output);
        EXPECT(status == CK_BRIDGE_STATUS_MALFORMED);
        EXPECT(output.status == CK_BRIDGE_STATUS_MALFORMED);
        EXPECT(output.detail == CK_BRIDGE_DETAIL_SHORT_CHUNK);
        EXPECT(output.raw_flags == 0u);
        EXPECT(output.bytes_consumed == 0u);
    }

    const char foreign_tags[4][4] = {
        { 'G', 'R', 'U', 'P' },
        { 'R', 'E', 'F', 'R' },
        { 'F', 'A', 'K', 'E' },
        { '\0', '\0', '\0', '\0' },
    };
    const std::uint32_t foreign_flags = CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL | 0x12340000u;
    for (const auto& tag : foreign_tags) {
        const auto chunk = make_chunk(tag, 0xFFFFFFFFu, foreign_flags, 0xCAFEBABEu);
        CkBridgeFirstChunkInput input{};
        input.abi_version = CK_BRIDGE_ABI_VERSION;
        input.struct_size = sizeof(CkBridgeFirstChunkInput);
        input.bytes = chunk.data();
        input.bytes_len = chunk.size();

        CkBridgeFirstChunkOutput output{};
        output.struct_size = sizeof(CkBridgeFirstChunkOutput);

        const std::uint32_t status = ck_bridge_read_first_chunk_flags(&input, &output);
        EXPECT(status == CK_BRIDGE_STATUS_OK);
        EXPECT(output.raw_flags == foreign_flags);
        EXPECT(output.is_tes4_tag == 0u);
        EXPECT(std::memcmp(output.tag, tag, 4) == 0);
        EXPECT(output.bytes_consumed == 24u);
    }

    std::vector<std::uint8_t> oversized = make_chunk("TES4", 999999u, CK_BRIDGE_FLAG_ESL | 0x00080000u, 0u);
    oversized.resize(64u, 0xABu);
    CkBridgeFirstChunkInput input{};
    input.abi_version = CK_BRIDGE_ABI_VERSION;
    input.struct_size = sizeof(CkBridgeFirstChunkInput);
    input.bytes = oversized.data();
    input.bytes_len = oversized.size();

    CkBridgeFirstChunkOutput output{};
    output.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_read_first_chunk_flags(&input, &output) == CK_BRIDGE_STATUS_OK);
    EXPECT(output.raw_flags == (CK_BRIDGE_FLAG_ESL | 0x00080000u));
    EXPECT(output.bytes_consumed == 24u);
}

void test_abi_misuse_and_overlap_and_error_preservation() {
    const auto chunk = make_chunk("TES4", 18u, CK_BRIDGE_FLAG_ESM, 0u);
    CkBridgeFirstChunkInput valid{};
    valid.abi_version = CK_BRIDGE_ABI_VERSION;
    valid.struct_size = sizeof(CkBridgeFirstChunkInput);
    valid.bytes = chunk.data();
    valid.bytes_len = chunk.size();

    EXPECT(ck_bridge_read_first_chunk_flags(&valid, nullptr) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);

    CkBridgeFirstChunkOutput out{};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput) - 4;
    EXPECT(ck_bridge_read_first_chunk_flags(&valid, &out) == CK_BRIDGE_STATUS_ABI_MISMATCH);

    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_read_first_chunk_flags(nullptr, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(out.detail == CK_BRIDGE_DETAIL_NULL_INPUT);

    CkBridgeFirstChunkInput bad = valid;
    bad.abi_version = CK_BRIDGE_ABI_VERSION + 1u;
    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_read_first_chunk_flags(&bad, &out) == CK_BRIDGE_STATUS_ABI_MISMATCH);
    EXPECT(out.detail == CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH);

    bad = valid;
    bad.struct_size = sizeof(CkBridgeFirstChunkInput) - 4;
    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_read_first_chunk_flags(&bad, &out) == CK_BRIDGE_STATUS_ABI_MISMATCH);
    EXPECT(out.detail == CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH);

    bad = valid;
    bad.reserved = 7u;
    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_read_first_chunk_flags(&bad, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(out.detail == CK_BRIDGE_DETAIL_RESERVED_NONZERO);

    bad = valid;
    bad.request_flags = 1u;
    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_read_first_chunk_flags(&bad, &out) == CK_BRIDGE_STATUS_UNSUPPORTED);
    EXPECT(out.detail == CK_BRIDGE_DETAIL_UNSUPPORTED_FLAGS);

    bad = valid;
    bad.bytes = nullptr;
    bad.bytes_len = 24u;
    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_read_first_chunk_flags(&bad, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(out.detail == CK_BRIDGE_DETAIL_NULL_BYTES_WITH_NONZERO_LEN);

    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    bad = valid;
    bad.bytes = reinterpret_cast<const std::uint8_t*>(&out);
    bad.bytes_len = 24u;
    EXPECT(ck_bridge_read_first_chunk_flags(&bad, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);

    SetLastError(ERROR_INVALID_DATA);
    errno = EINVAL;
    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_read_first_chunk_flags(&valid, &out) == CK_BRIDGE_STATUS_OK);
    EXPECT(GetLastError() == ERROR_INVALID_DATA);
    EXPECT(errno == EINVAL);
}

void test_session_lifecycle_and_threads() {
    CkBridgeSessionConfig disabled_cfg{};
    disabled_cfg.abi_version = CK_BRIDGE_ABI_VERSION;
    disabled_cfg.struct_size = sizeof(CkBridgeSessionConfig);
    disabled_cfg.mode = CK_BRIDGE_MODE_DISABLED;

    CkBridgeSessionHandle disabled_handle{};
    EXPECT(ck_bridge_session_open(&disabled_cfg, &disabled_handle) == CK_BRIDGE_STATUS_OK);

    const auto chunk = make_chunk("TES4", 18u, CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL, 0u);
    CkBridgeFirstChunkInput input{};
    input.abi_version = CK_BRIDGE_ABI_VERSION;
    input.struct_size = sizeof(CkBridgeFirstChunkInput);
    input.bytes = chunk.data();
    input.bytes_len = chunk.size();

    CkBridgeFirstChunkOutput out{};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_session_read_first_chunk_flags(disabled_handle, &input, &out) == CK_BRIDGE_STATUS_UNSUPPORTED);
    EXPECT(out.detail == CK_BRIDGE_DETAIL_SESSION_DISABLED);
    EXPECT(ck_bridge_session_close(disabled_handle) == CK_BRIDGE_STATUS_OK);

    CkBridgeSessionConfig consume_cfg = disabled_cfg;
    consume_cfg.mode = CK_BRIDGE_MODE_CONSUME;
    CkBridgeSessionHandle h1{};
    EXPECT(ck_bridge_session_open(&consume_cfg, &h1) == CK_BRIDGE_STATUS_OK);

    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_session_read_first_chunk_flags(h1, &input, &out) == CK_BRIDGE_STATUS_OK);
    EXPECT(out.raw_flags == (CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL));

    std::uint32_t foreign_read_status = 0;
    std::uint32_t foreign_read_detail = 0;
    std::uint32_t foreign_close_status = 0;
    std::thread worker([&]() {
        CkBridgeFirstChunkOutput worker_out{};
        worker_out.struct_size = sizeof(CkBridgeFirstChunkOutput);
        foreign_read_status = ck_bridge_session_read_first_chunk_flags(h1, &input, &worker_out);
        foreign_read_detail = worker_out.detail;
        foreign_close_status = ck_bridge_session_close(h1);
    });
    worker.join();
    EXPECT(foreign_read_status == CK_BRIDGE_STATUS_INVALID_HANDLE);
    EXPECT(foreign_read_detail == CK_BRIDGE_DETAIL_FOREIGN_THREAD);
    EXPECT(foreign_close_status == CK_BRIDGE_STATUS_INVALID_HANDLE);

    EXPECT(ck_bridge_session_close(h1) == CK_BRIDGE_STATUS_OK);
    EXPECT(ck_bridge_session_close(h1) == CK_BRIDGE_STATUS_INVALID_HANDLE);

    CkBridgeSessionHandle h2{};
    EXPECT(ck_bridge_session_open(&consume_cfg, &h2) == CK_BRIDGE_STATUS_OK);
    EXPECT(h2.generation > h1.generation || h2.slot != h1.slot);

    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_session_read_first_chunk_flags(h1, &input, &out) == CK_BRIDGE_STATUS_INVALID_HANDLE);

    out = {};
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    EXPECT(ck_bridge_session_read_first_chunk_flags(h2, &input, &out) == CK_BRIDGE_STATUS_OK);
    EXPECT(out.raw_flags == (CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL));
    EXPECT(ck_bridge_session_close(h2) == CK_BRIDGE_STATUS_OK);
}

void test_cpp_adapter_modes_and_single_open_read() {
    const std::string missing_path = make_temp_path("missing.esp");
    std::remove(missing_path.c_str());

    {
        ck_bridge_adapter::AdapterCallStats stats{};
        const std::uint32_t flags = ck_bridge_adapter::get_type_file_flags(
            missing_path.c_str(), ck_bridge_adapter::AdapterMode::ConsumeRust, nullptr, &stats);
        EXPECT(flags == 0u);
        EXPECT(stats.open_attempts == 1u);
        EXPECT(stats.read_attempts == 0u);
        EXPECT(stats.rust_calls == 0u);
    }

    const std::string short_path = make_temp_path("short.esp");
    const std::uint8_t short_bytes[12] = { 'T', 'E', 'S', '4', 0, 0, 0, 0, 1, 2, 0, 0 };
    EXPECT(write_temp_file(short_path, short_bytes, sizeof(short_bytes)));

    for (auto mode : {
             ck_bridge_adapter::AdapterMode::Disabled,
             ck_bridge_adapter::AdapterMode::VerifyShadow,
             ck_bridge_adapter::AdapterMode::ConsumeRust }) {
        ck_bridge_adapter::AdapterCallStats stats{};
        const std::uint32_t flags = ck_bridge_adapter::get_type_file_flags(short_path.c_str(), mode, nullptr, &stats);
        EXPECT(flags == 0u);
        EXPECT(stats.open_attempts == 1u);
        EXPECT(stats.read_attempts == 1u);
        EXPECT(stats.shadow_mismatches == 0u);
        if (mode == ck_bridge_adapter::AdapterMode::Disabled) {
            EXPECT(stats.rust_calls == 0u);
        } else {
            EXPECT(stats.rust_calls == 1u);
            EXPECT(stats.last_rust_status == CK_BRIDGE_STATUS_MALFORMED);
        }
    }
    std::remove(short_path.c_str());

    const std::string foreign_path = make_temp_path("foreign.bin");
    const std::uint32_t expected_flags = CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_ESL | 0x00F00000u;
    const auto foreign_chunk = make_chunk("GRUP", 0x100u, expected_flags, 0x99u);
    EXPECT(write_temp_file(foreign_path, foreign_chunk.data(), foreign_chunk.size()));

    CkBridgeSessionConfig cfg{};
    cfg.abi_version = CK_BRIDGE_ABI_VERSION;
    cfg.struct_size = sizeof(CkBridgeSessionConfig);
    cfg.mode = CK_BRIDGE_MODE_CONSUME;
    CkBridgeSessionHandle session{};
    EXPECT(ck_bridge_session_open(&cfg, &session) == CK_BRIDGE_STATUS_OK);

    for (auto mode : {
             ck_bridge_adapter::AdapterMode::Disabled,
             ck_bridge_adapter::AdapterMode::VerifyShadow,
             ck_bridge_adapter::AdapterMode::ConsumeRust }) {
        ck_bridge_adapter::AdapterCallStats stats{};
        const std::uint32_t flags = ck_bridge_adapter::get_type_file_flags(
            foreign_path.c_str(), mode, &session, &stats);
        EXPECT(flags == expected_flags);
        EXPECT(stats.open_attempts == 1u);
        EXPECT(stats.read_attempts == 1u);
        EXPECT(stats.shadow_mismatches == 0u);
        EXPECT(stats.fallback_to_cpp == 0u);
        if (mode == ck_bridge_adapter::AdapterMode::Disabled) {
            EXPECT(stats.rust_calls == 0u);
        } else {
            EXPECT(stats.rust_calls == 1u);
            EXPECT(stats.last_rust_status == CK_BRIDGE_STATUS_OK);
        }
    }

    EXPECT(ck_bridge_session_close(session) == CK_BRIDGE_STATUS_OK);
    std::remove(foreign_path.c_str());
}

CkBridgeFirstChunkOutput make_sentinel_output() {
    CkBridgeFirstChunkOutput out{};
    out.abi_version = 0x11223344u;
    out.struct_size = sizeof(CkBridgeFirstChunkOutput);
    out.status = 0x55667788u;
    out.detail = 0x99AABBCCu;
    out.raw_flags = 0xDEADBEEFu;
    out.known_flags = 0x13572468u;
    out.unknown_flags = 0x86427531u;
    out.bytes_consumed = 0xCAFEBABEu;
    out.tag[0] = 0xA1u;
    out.tag[1] = 0xB2u;
    out.tag[2] = 0xC3u;
    out.tag[3] = 0xD4u;
    out.is_tes4_tag = 0x71u;
    out.has_esm_flag = 0x72u;
    out.has_esl_flag = 0x73u;
    out.has_localized_flag = 0x74u;
    return out;
}

void test_overlap_regression_unchanged_buffers() {
    CkBridgeFirstChunkOutput out = make_sentinel_output();
    const CkBridgeFirstChunkOutput expected = out;
    const auto* out_bytes = reinterpret_cast<const std::uint8_t*>(&out);

    CkBridgeFirstChunkInput bad_ver{};
    bad_ver.abi_version = CK_BRIDGE_ABI_VERSION + 5u;
    bad_ver.struct_size = sizeof(CkBridgeFirstChunkInput);
    bad_ver.bytes = out_bytes;
    bad_ver.bytes_len = 24u;
    EXPECT(ck_bridge_read_first_chunk_flags(&bad_ver, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&out, &expected, sizeof(out)) == 0);

    CkBridgeFirstChunkInput bad_res{};
    bad_res.abi_version = CK_BRIDGE_ABI_VERSION;
    bad_res.struct_size = sizeof(CkBridgeFirstChunkInput);
    bad_res.bytes = out_bytes;
    bad_res.bytes_len = 24u;
    bad_res.reserved = 0x55u;
    EXPECT(ck_bridge_read_first_chunk_flags(&bad_res, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&out, &expected, sizeof(out)) == 0);

    CkBridgeFirstChunkInput bad_req{};
    bad_req.abi_version = CK_BRIDGE_ABI_VERSION;
    bad_req.struct_size = sizeof(CkBridgeFirstChunkInput);
    bad_req.bytes = out_bytes;
    bad_req.bytes_len = 24u;
    bad_req.request_flags = 0x01u;
    EXPECT(ck_bridge_read_first_chunk_flags(&bad_req, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&out, &expected, sizeof(out)) == 0);

    CkBridgeFirstChunkInput huge_overlap{};
    huge_overlap.abi_version = CK_BRIDGE_ABI_VERSION;
    huge_overlap.struct_size = sizeof(CkBridgeFirstChunkInput);
    huge_overlap.bytes = out_bytes;
    huge_overlap.bytes_len = UINT64_MAX;
    EXPECT(ck_bridge_read_first_chunk_flags(&huge_overlap, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&out, &expected, sizeof(out)) == 0);

    CkBridgeFirstChunkInput tail_overlap{};
    tail_overlap.abi_version = CK_BRIDGE_ABI_VERSION;
    tail_overlap.struct_size = sizeof(CkBridgeFirstChunkInput);
    tail_overlap.bytes = out_bytes + sizeof(CkBridgeFirstChunkOutput) - 1u;
    tail_overlap.bytes_len = 1u;
    EXPECT(ck_bridge_read_first_chunk_flags(&tail_overlap, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&out, &expected, sizeof(out)) == 0);

    struct AdjacentInOut {
        CkBridgeFirstChunkInput input;
        CkBridgeFirstChunkOutput output;
    };
    AdjacentInOut adj{};
    adj.input.abi_version = CK_BRIDGE_ABI_VERSION;
    adj.input.struct_size = sizeof(CkBridgeFirstChunkInput) + 8u;
    adj.output = make_sentinel_output();
    const CkBridgeFirstChunkOutput adj_expected = adj.output;
    EXPECT(ck_bridge_read_first_chunk_flags(&adj.input, &adj.output) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&adj.output, &adj_expected, sizeof(adj.output)) == 0);

    CkBridgeSessionHandle invalid_handle{ 0u, 0u };
    EXPECT(ck_bridge_session_read_first_chunk_flags(invalid_handle, &bad_ver, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&out, &expected, sizeof(out)) == 0);

    CkBridgeSessionConfig disabled_cfg{};
    disabled_cfg.abi_version = CK_BRIDGE_ABI_VERSION;
    disabled_cfg.struct_size = sizeof(CkBridgeSessionConfig);
    disabled_cfg.mode = CK_BRIDGE_MODE_DISABLED;
    CkBridgeSessionHandle disabled_handle{};
    EXPECT(ck_bridge_session_open(&disabled_cfg, &disabled_handle) == CK_BRIDGE_STATUS_OK);
    EXPECT(ck_bridge_session_read_first_chunk_flags(disabled_handle, &tail_overlap, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&out, &expected, sizeof(out)) == 0);
    EXPECT(ck_bridge_session_close(disabled_handle) == CK_BRIDGE_STATUS_OK);

    EXPECT(ck_bridge_session_read_first_chunk_flags(disabled_handle, &tail_overlap, &out) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&out, &expected, sizeof(out)) == 0);

    CkBridgeSessionConfig consume_cfg = disabled_cfg;
    consume_cfg.mode = CK_BRIDGE_MODE_CONSUME;
    CkBridgeSessionHandle active_handle{};
    EXPECT(ck_bridge_session_open(&consume_cfg, &active_handle) == CK_BRIDGE_STATUS_OK);
    bool foreign_unchanged = false;
    std::thread foreign_worker([&]() {
        CkBridgeFirstChunkOutput w_out = make_sentinel_output();
        const CkBridgeFirstChunkOutput w_expected = w_out;
        CkBridgeFirstChunkInput w_in{};
        w_in.abi_version = CK_BRIDGE_ABI_VERSION;
        w_in.struct_size = sizeof(CkBridgeFirstChunkInput);
        w_in.bytes = reinterpret_cast<const std::uint8_t*>(&w_out);
        w_in.bytes_len = 24u;
        const std::uint32_t st = ck_bridge_session_read_first_chunk_flags(active_handle, &w_in, &w_out);
        foreign_unchanged = (st == CK_BRIDGE_STATUS_INVALID_ARGUMENT) && (std::memcmp(&w_out, &w_expected, sizeof(w_out)) == 0);
    });
    foreign_worker.join();
    EXPECT(foreign_unchanged);
    EXPECT(ck_bridge_session_close(active_handle) == CK_BRIDGE_STATUS_OK);

    union ConfigOrHandle {
        CkBridgeSessionConfig cfg;
        CkBridgeSessionHandle hdl;
    };
    ConfigOrHandle aliased{};
    aliased.cfg.abi_version = 0x99990000u;
    aliased.cfg.struct_size = sizeof(CkBridgeSessionConfig);
    aliased.cfg.mode = 77u;
    aliased.cfg.reserved = 123u;
    const CkBridgeSessionConfig before_cfg = aliased.cfg;
    EXPECT(ck_bridge_session_open(&aliased.cfg, &aliased.hdl) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&aliased.cfg, &before_cfg, sizeof(before_cfg)) == 0);

    struct AdjacentCfgHandle {
        CkBridgeSessionConfig cfg;
        CkBridgeSessionHandle hdl;
    };
    AdjacentCfgHandle adj_cfg{};
    adj_cfg.cfg.abi_version = CK_BRIDGE_ABI_VERSION;
    adj_cfg.cfg.struct_size = sizeof(CkBridgeSessionConfig) + 4u;
    adj_cfg.cfg.mode = CK_BRIDGE_MODE_CONSUME;
    adj_cfg.hdl.slot = 0xAAAABBBBu;
    adj_cfg.hdl.generation = 0xCCCCDDDDu;
    const CkBridgeSessionHandle before_hdl = adj_cfg.hdl;
    EXPECT(ck_bridge_session_open(&adj_cfg.cfg, &adj_cfg.hdl) == CK_BRIDGE_STATUS_INVALID_ARGUMENT);
    EXPECT(std::memcmp(&adj_cfg.hdl, &before_hdl, sizeof(before_hdl)) == 0);
}

}

int main() {
    test_abi_query_and_layout();
    test_flags_unknown_bits_and_esm_esl();
    test_short_and_foreign_and_trailing_bytes();
    test_abi_misuse_and_overlap_and_error_preservation();
    test_session_lifecycle_and_threads();
    test_cpp_adapter_modes_and_single_open_read();
    test_overlap_regression_unchanged_buffers();

    std::printf(
        "ck-bridge MSVC host test: passed=%d failed=%d\n",
        g_checks_passed,
        g_checks_failed);
    return g_checks_failed == 0 ? 0 : 1;
}
