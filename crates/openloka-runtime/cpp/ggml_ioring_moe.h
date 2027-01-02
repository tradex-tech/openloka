// Copyright 2026 OpenLoka Contributors
// SPDX-License-Identifier: AGPL-3.0-only
//
// ggml_ioring_moe.h — Windows 11 IoRing (QD=24) Direct-I/O Sparse-MoE Expert Streamer
// Bypasses Win32 Standby-List page-fault serialization (mmap 4 KiB synchronous faults)
// while bridging GGUF 32-byte tensor alignment to 4096-byte NVMe physical sectors.

#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define GGML_IORING_SECTOR_BYTES 4096ULL
#define GGML_IORING_MAX_QD       32U

typedef struct ggml_ioring_sector_envelope {
    uint64_t aligned_offset;
    uint64_t aligned_length;
    size_t   head_padding;
    size_t   raw_length;
} ggml_ioring_sector_envelope_t;

typedef struct ggml_ioring_expert_slice {
    uint64_t raw_file_offset;
    size_t   raw_byte_length;
    uint32_t layer_id;
    uint32_t expert_id;
    void *   dst_buffer;
} ggml_ioring_expert_slice_t;

typedef struct ggml_ioring_moe_stats {
    uint32_t ioring_version;
    uint32_t queue_depth;
    uint64_t cache_hits;
    uint64_t nvme_batches;
    uint64_t nvme_bytes_read;
} ggml_ioring_moe_stats_t;

typedef struct ggml_ioring_moe_ctx ggml_ioring_moe_ctx_t;

/// Computes the 4096-byte sector-aligned Direct-I/O envelope for an arbitrary
/// 32-byte-aligned GGUF expert tensor slice.
ggml_ioring_sector_envelope_t ggml_ioring_compute_envelope(
    uint64_t raw_offset,
    size_t   raw_length);

/// Opens `gguf_utf8_path` with `FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED`,
/// initializes Windows 11 `HIORING` (`IORING_VERSION_3`, `QD <= 32`) with automatic
/// Win32 Overlapped IOCP fallback on Windows 10, and allocates `VirtualAlloc`
/// 4096-byte page-aligned Direct-I/O bounce slots plus an LFU hot-expert cache.
ggml_ioring_moe_ctx_t * ggml_ioring_moe_open(
    const char * gguf_utf8_path,
    uint32_t     queue_depth,
    size_t       max_expert_bytes,
    size_t       lfu_cache_slots);

/// Streams a batch of `count` routed MoE experts (`k = 8..24` experts for one layer)
/// in a single `SubmitIoRing` kernel transition, serving hot experts from the LFU
/// RAM cache in 0 syscalls and unaligned 32B GGUF slices via sector-envelope slicing.
/// Returns 0 on success, negative Win32/HRESULT code on failure.
int ggml_ioring_moe_read_experts(
    ggml_ioring_moe_ctx_t *            ctx,
    const ggml_ioring_expert_slice_t * slices,
    size_t                             count);

/// Copies live telemetry counters out of `ctx`.
void ggml_ioring_moe_get_stats(
    const ggml_ioring_moe_ctx_t * ctx,
    ggml_ioring_moe_stats_t *     out_stats);

/// Releases `HIORING`, `VirtualAlloc` bounce arena, LFU cache, and file handle.
void ggml_ioring_moe_close(ggml_ioring_moe_ctx_t * ctx);

#ifdef __cplusplus
}
#endif
