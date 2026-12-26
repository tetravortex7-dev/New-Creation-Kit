#ifndef CK_BRIDGE_H
#define CK_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define CK_BRIDGE_ABI_VERSION_MAJOR 1u
#define CK_BRIDGE_ABI_VERSION_MINOR 0u
#define CK_BRIDGE_ABI_VERSION ((CK_BRIDGE_ABI_VERSION_MAJOR << 16) | CK_BRIDGE_ABI_VERSION_MINOR)

#define CK_BRIDGE_FIRST_CHUNK_SIZE 24u

#define CK_BRIDGE_CAP_FIRST_CHUNK_FLAGS (1u << 0)
#define CK_BRIDGE_CAP_SESSION_LIFECYCLE (1u << 1)
#define CK_BRIDGE_CAPABILITIES_SUPPORTED (CK_BRIDGE_CAP_FIRST_CHUNK_FLAGS | CK_BRIDGE_CAP_SESSION_LIFECYCLE)

#define CK_BRIDGE_FLAG_ESM 0x00000001u
#define CK_BRIDGE_FLAG_CHECKED 0x00000004u
#define CK_BRIDGE_FLAG_ACTIVE 0x00000008u
#define CK_BRIDGE_FLAG_LOCALIZED 0x00000080u
#define CK_BRIDGE_FLAG_ESL 0x00000200u
#define CK_BRIDGE_KNOWN_TES4_FLAGS_MASK (CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_LOCALIZED | CK_BRIDGE_FLAG_ESL)
#define CK_BRIDGE_KNOWN_CKPE_FLAGS_MASK (CK_BRIDGE_FLAG_ESM | CK_BRIDGE_FLAG_CHECKED | CK_BRIDGE_FLAG_ACTIVE | CK_BRIDGE_FLAG_LOCALIZED | CK_BRIDGE_FLAG_ESL)

#define CK_BRIDGE_MODE_DISABLED 0u
#define CK_BRIDGE_MODE_VERIFY_SHADOW 1u
#define CK_BRIDGE_MODE_CONSUME 2u

#define CK_BRIDGE_STATUS_OK 0u
#define CK_BRIDGE_STATUS_INVALID_ARGUMENT 1u
#define CK_BRIDGE_STATUS_ABI_MISMATCH 2u
#define CK_BRIDGE_STATUS_UNSUPPORTED 3u
#define CK_BRIDGE_STATUS_MALFORMED 4u
#define CK_BRIDGE_STATUS_STALE_SOURCE 5u
#define CK_BRIDGE_STATUS_CANCELLED 6u
#define CK_BRIDGE_STATUS_BUDGET_EXCEEDED 7u
#define CK_BRIDGE_STATUS_FAULT 8u
#define CK_BRIDGE_STATUS_INVALID_HANDLE 9u
#define CK_BRIDGE_STATUS_REENTRANT_CALL 10u

#define CK_BRIDGE_DETAIL_NONE 0u
#define CK_BRIDGE_DETAIL_NULL_INPUT 1u
#define CK_BRIDGE_DETAIL_NULL_OUTPUT 2u
#define CK_BRIDGE_DETAIL_NULL_BYTES_WITH_NONZERO_LEN 3u
#define CK_BRIDGE_DETAIL_ABI_VERSION_MISMATCH 4u
#define CK_BRIDGE_DETAIL_INPUT_SIZE_MISMATCH 5u
#define CK_BRIDGE_DETAIL_OUTPUT_SIZE_MISMATCH 6u
#define CK_BRIDGE_DETAIL_BUFFER_OVERLAP 7u
#define CK_BRIDGE_DETAIL_SHORT_CHUNK 8u
#define CK_BRIDGE_DETAIL_RESERVED_NONZERO 9u
#define CK_BRIDGE_DETAIL_LENGTH_OVERFLOW 10u
#define CK_BRIDGE_DETAIL_UNSUPPORTED_FLAGS 11u
#define CK_BRIDGE_DETAIL_PANIC_CAUGHT 12u
#define CK_BRIDGE_DETAIL_CLOSED_SESSION 13u
#define CK_BRIDGE_DETAIL_STALE_GENERATION 14u
#define CK_BRIDGE_DETAIL_REENTRANT 15u
#define CK_BRIDGE_DETAIL_FOREIGN_THREAD 16u
#define CK_BRIDGE_DETAIL_UNSUPPORTED_MODE 17u
#define CK_BRIDGE_DETAIL_SESSION_DISABLED 18u
#define CK_BRIDGE_DETAIL_SESSION_CAPACITY 19u
#define CK_BRIDGE_DETAIL_MISALIGNED_POINTER 20u

typedef struct CkBridgeAbiInfo {
    uint32_t abi_version;
    uint32_t struct_size;
    uint32_t first_chunk_size;
    uint32_t capabilities;
    uint32_t input_struct_size;
    uint32_t output_struct_size;
    uint32_t session_config_size;
    uint32_t session_handle_size;
} CkBridgeAbiInfo;

typedef struct CkBridgeFirstChunkInput {
    uint32_t abi_version;
    uint32_t struct_size;
    const uint8_t* bytes;
    uint64_t bytes_len;
    uint32_t request_flags;
    uint32_t reserved;
} CkBridgeFirstChunkInput;

typedef struct CkBridgeFirstChunkOutput {
    uint32_t abi_version;
    uint32_t struct_size;
    uint32_t status;
    uint32_t detail;
    uint32_t raw_flags;
    uint32_t known_flags;
    uint32_t unknown_flags;
    uint32_t bytes_consumed;
    uint8_t tag[4];
    uint8_t is_tes4_tag;
    uint8_t has_esm_flag;
    uint8_t has_esl_flag;
    uint8_t has_localized_flag;
} CkBridgeFirstChunkOutput;

typedef struct CkBridgeSessionConfig {
    uint32_t abi_version;
    uint32_t struct_size;
    uint32_t mode;
    uint32_t reserved;
} CkBridgeSessionConfig;

typedef struct CkBridgeSessionHandle {
    uint32_t slot;
    uint32_t generation;
} CkBridgeSessionHandle;

/*
 * ABI safety preconditions (see CONTRACT.md for full specification):
 * - Validity & alignment: every non-null struct pointer must point to caller-owned
 *   memory aligned to its C alignof. Non-null input/config require a readable, initialized
 *   8-byte ABI prefix regardless of declared struct_size, and at least struct_size
 *   readable bytes. Non-null out_info/output/out_handle require their full sizeof
 *   writable bytes.
 *   Pre-initialize out_info->struct_size / output->struct_size before calling.
 * - Lifetime & exclusivity: input pointers and input->bytes[0..min(bytes_len, 24)]
 *   must remain immutable for the synchronous call; output pointers must have
 *   exclusive write access for the call. Rust retains no caller pointers.
 * - Non-aliasing / overlap: output must not overlap input or input->bytes, and
 *   out_handle must not overlap config. Any detected overlap returns
 *   CK_BRIDGE_STATUS_INVALID_ARGUMENT without modifying output / out_handle.
 * - Ownership: zero cross-boundary allocation or free; sessions are thread-bound.
 */
uint32_t ck_bridge_query_abi(CkBridgeAbiInfo* out_info);
uint32_t ck_bridge_read_first_chunk_flags(
    const CkBridgeFirstChunkInput* input,
    CkBridgeFirstChunkOutput* output);
uint32_t ck_bridge_session_open(
    const CkBridgeSessionConfig* config,
    CkBridgeSessionHandle* out_handle);
uint32_t ck_bridge_session_read_first_chunk_flags(
    CkBridgeSessionHandle handle,
    const CkBridgeFirstChunkInput* input,
    CkBridgeFirstChunkOutput* output);
uint32_t ck_bridge_session_close(CkBridgeSessionHandle handle);

#ifdef __cplusplus
}
#endif

#if defined(__cplusplus)
static_assert(sizeof(CkBridgeAbiInfo) == 32, "CkBridgeAbiInfo size");
static_assert(alignof(CkBridgeAbiInfo) == 4, "CkBridgeAbiInfo align");
static_assert(offsetof(CkBridgeAbiInfo, abi_version) == 0, "abi_version offset");
static_assert(offsetof(CkBridgeAbiInfo, struct_size) == 4, "struct_size offset");
static_assert(offsetof(CkBridgeAbiInfo, first_chunk_size) == 8, "first_chunk_size offset");
static_assert(offsetof(CkBridgeAbiInfo, capabilities) == 12, "capabilities offset");
static_assert(offsetof(CkBridgeAbiInfo, input_struct_size) == 16, "input_struct_size offset");
static_assert(offsetof(CkBridgeAbiInfo, output_struct_size) == 20, "output_struct_size offset");
static_assert(offsetof(CkBridgeAbiInfo, session_config_size) == 24, "session_config_size offset");
static_assert(offsetof(CkBridgeAbiInfo, session_handle_size) == 28, "session_handle_size offset");

static_assert(sizeof(CkBridgeFirstChunkInput) == 32, "CkBridgeFirstChunkInput size");
static_assert(alignof(CkBridgeFirstChunkInput) == 8, "CkBridgeFirstChunkInput align");
static_assert(offsetof(CkBridgeFirstChunkInput, abi_version) == 0, "in abi_version offset");
static_assert(offsetof(CkBridgeFirstChunkInput, struct_size) == 4, "in struct_size offset");
static_assert(offsetof(CkBridgeFirstChunkInput, bytes) == 8, "in bytes offset");
static_assert(offsetof(CkBridgeFirstChunkInput, bytes_len) == 16, "in bytes_len offset");
static_assert(offsetof(CkBridgeFirstChunkInput, request_flags) == 24, "in request_flags offset");
static_assert(offsetof(CkBridgeFirstChunkInput, reserved) == 28, "in reserved offset");

static_assert(sizeof(CkBridgeFirstChunkOutput) == 40, "CkBridgeFirstChunkOutput size");
static_assert(alignof(CkBridgeFirstChunkOutput) == 4, "CkBridgeFirstChunkOutput align");
static_assert(offsetof(CkBridgeFirstChunkOutput, abi_version) == 0, "out abi_version offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, struct_size) == 4, "out struct_size offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, status) == 8, "out status offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, detail) == 12, "out detail offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, raw_flags) == 16, "out raw_flags offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, known_flags) == 20, "out known_flags offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, unknown_flags) == 24, "out unknown_flags offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, bytes_consumed) == 28, "out bytes_consumed offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, tag) == 32, "out tag offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, is_tes4_tag) == 36, "out is_tes4_tag offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, has_esm_flag) == 37, "out has_esm_flag offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, has_esl_flag) == 38, "out has_esl_flag offset");
static_assert(offsetof(CkBridgeFirstChunkOutput, has_localized_flag) == 39, "out has_localized_flag offset");

static_assert(sizeof(CkBridgeSessionConfig) == 16, "CkBridgeSessionConfig size");
static_assert(alignof(CkBridgeSessionConfig) == 4, "CkBridgeSessionConfig align");
static_assert(offsetof(CkBridgeSessionConfig, abi_version) == 0, "cfg abi_version offset");
static_assert(offsetof(CkBridgeSessionConfig, struct_size) == 4, "cfg struct_size offset");
static_assert(offsetof(CkBridgeSessionConfig, mode) == 8, "cfg mode offset");
static_assert(offsetof(CkBridgeSessionConfig, reserved) == 12, "cfg reserved offset");

static_assert(sizeof(CkBridgeSessionHandle) == 8, "CkBridgeSessionHandle size");
static_assert(alignof(CkBridgeSessionHandle) == 4, "CkBridgeSessionHandle align");
static_assert(offsetof(CkBridgeSessionHandle, slot) == 0, "hdl slot offset");
static_assert(offsetof(CkBridgeSessionHandle, generation) == 4, "hdl generation offset");
#endif

#endif
