// Copyright 2026 OpenLoka Contributors
// SPDX-License-Identifier: AGPL-3.0-only
//
// ggml_ioring_moe_bridge.h — Surgical zero-copy Windows 11 IoRing (QD=24) Direct-I/O
// layer-fused out-of-core MoE bridge for llama.cpp (`llama-mmap.cpp` + `ggml-cpu`).

#pragma once

#include "ggml.h"
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// Returns 1 when `OPENLOKA_IORING_MOE=1` is active for this engine process.
GGML_API int ggml_ioring_moe_is_enabled(void);

// Registers an active GGUF `MapViewOfFile` range and re-opens its Win32 `HANDLE`
// with `FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED` + `IoRing v3 (QD=24)`.
GGML_API void ggml_ioring_moe_register_mapping(
    const void * base_addr,
    size_t       size_bytes,
    void *       win32_file_handle);

// Unregisters a GGUF mapping on model unload and logs final Direct-I/O telemetry.
GGML_API void ggml_ioring_moe_unregister_mapping(const void * base_addr);

// Called on thread 0 (`ith == 0`) inside `ggml_compute_forward_mul_mat_id` right after
// `matrix_row_counts` is populated and BEFORE `ggml_barrier(params->threadpool)`.
// Scans forward in `cgraph` to fuse sibling MoE layer matrices (`up_exps`, `gate_exps`,
// `down_exps`) sharing the same `selected_experts` routing tensor into a single
// zero-copy `SubmitIoRing(QD=24)` NVMe DMA burst directly into 4096B-aligned LFU page slots.
GGML_API int ggml_ioring_moe_stage_layer_experts(
    const void *    cgraph_ptr,
    const void *    cur_node_ptr,
    const void *    tensor_data,
    size_t          expert_stride_nb02,
    int             n_experts,
    const int64_t * matrix_row_counts);

// Lock-free read-only lookup called by worker threads between threadpool barriers.
// Returns the 32B-aligned Direct-I/O RAM pointer for `expert_idx`, or `NULL` to fall back to `mmap`.
GGML_API const char * ggml_ioring_moe_get_staged_ptr(
    const void * tensor_data,
    int          expert_idx);

#ifdef __cplusplus
}
#endif
