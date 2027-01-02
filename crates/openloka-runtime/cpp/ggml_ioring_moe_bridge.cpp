// Copyright 2026 OpenLoka Contributors
// SPDX-License-Identifier: AGPL-3.0-only

#include "ggml_ioring_moe_bridge.h"
#include "ggml-impl.h"
#include "ggml_ioring_moe_win32.hpp"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <unordered_map>
#include <vector>

#ifdef _WIN32

namespace {

using openloka_ioring::compute_envelope;
using openloka_ioring::detect_auto_cache_budget_bytes;
using openloka_ioring::KernelIoRingApi;
using openloka_ioring::quantize_slot_capacity;
using openloka_ioring::SECTOR_BYTES;
using openloka_ioring::ZeroCopyPageSlabPool;

constexpr size_t MAX_FUSED_LAYER_MATRICES = 4;

struct RegisteredMapping {
    uint32_t  id          = 0;
    uintptr_t base        = 0;
    size_t    size        = 0;
    HANDLE    direct_file = INVALID_HANDLE_VALUE;
    HIORING   ring        = nullptr;
    uint32_t  ring_ver    = 0;
};

struct LfuExpertSlot {
    uint64_t freq          = 0;
    uint64_t pinned_op_gen = 0;
    size_t   raw_len       = 0;
    size_t   slot_cap      = 0;
    char *   page_buf      = nullptr; // 4096B-aligned DMA buffer
    char *   exact_ptr     = nullptr; // page_buf + head_padding (32B-aligned GGUF tensor slice)
};

struct ActiveTensorStage {
    const void *              tensor_data = nullptr;
    std::vector<const char *> expert_ptrs;
};

struct IoRingGlobalEngine {
    std::mutex                                  mtx;
    bool                                        cfg_loaded      = false;
    bool                                        enabled         = false;
    uint32_t                                    queue_depth     = 24;
    size_t                                      cache_budget    = 0;
    uint32_t                                    next_map_id     = 1;
    uint64_t                                    op_gen          = 1;

    ZeroCopyPageSlabPool                        slab_pool;
    uint8_t *                                   scratch_arena   = nullptr;
    size_t                                      scratch_stride  = 0;
    size_t                                      scratch_slots   = 0;

    ActiveTensorStage                           stages[MAX_FUSED_LAYER_MATRICES];
    size_t                                      active_stage_n  = 0;

    uint64_t                                    stat_batches    = 0;
    uint64_t                                    stat_nvme_bytes = 0;
    double                                      stat_io_seconds = 0.0;
    uint64_t                                    stat_lfu_hits   = 0;
    uint64_t                                    stat_lfu_misses = 0;
    bool                                        logged_first_op = false;

    std::vector<RegisteredMapping>              mappings;
    std::unordered_map<uint64_t, LfuExpertSlot> lfu;

    void ensure_config() {
        if (cfg_loaded) return;
        cfg_loaded = true;
        const char * env_en = std::getenv("OPENLOKA_IORING_MOE");
        enabled = (env_en && (std::strcmp(env_en, "1") == 0 || std::strcmp(env_en, "true") == 0));
        if (const char * env_qd = std::getenv("OPENLOKA_IORING_QD")) {
            int q = std::atoi(env_qd);
            if (q >= 1 && q <= 32) queue_depth = static_cast<uint32_t>(q);
        }
        cache_budget = detect_auto_cache_budget_bytes();
        if (const char * env_mb = std::getenv("OPENLOKA_IORING_CACHE_MIB")) {
            if (std::strcmp(env_mb, "auto") != 0) {
                long long mb = std::atoll(env_mb);
                if (mb > 0 && mb <= 24576) {
                    cache_budget = static_cast<size_t>(mb) * 1024ULL * 1024ULL;
                }
            }
        }
    }

    char * acquire_scratch_slot(size_t idx, size_t needed_aligned, size_t total_needed_slots) {
        if (!scratch_arena || needed_aligned > scratch_stride || total_needed_slots > scratch_slots) {
            if (scratch_arena) VirtualFree(scratch_arena, 0, MEM_RELEASE);
            scratch_stride = std::max<size_t>((needed_aligned + 65535ULL) & ~65535ULL, 4ULL * 1024ULL * 1024ULL);
            scratch_slots  = std::max<size_t>(total_needed_slots, 32);
            scratch_arena  = static_cast<uint8_t *>(VirtualAlloc(
                nullptr, scratch_stride * scratch_slots, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE));
        }
        return scratch_arena ? reinterpret_cast<char *>(scratch_arena + idx * scratch_stride) : nullptr;
    }

    const RegisteredMapping * find_mapping(const void * ptr) const {
        const uintptr_t u = reinterpret_cast<uintptr_t>(ptr);
        for (const auto & m : mappings) {
            if (u >= m.base && u < m.base + m.size) return &m;
        }
        return nullptr;
    }
};

static IoRingGlobalEngine & engine() {
    static IoRingGlobalEngine g;
    return g;
}

static inline uint64_t make_lfu_key(uint32_t map_id, uint64_t raw_off) {
    return (static_cast<uint64_t>(map_id) << 48) ^ raw_off;
}

} // namespace

extern "C" GGML_API int ggml_ioring_moe_is_enabled(void) {
    auto & g = engine();
    std::lock_guard<std::mutex> lk(g.mtx);
    g.ensure_config();
    return g.enabled ? 1 : 0;
}

extern "C" GGML_API void ggml_ioring_moe_register_mapping(
    const void * base_addr,
    size_t       size_bytes,
    void *       win32_file_handle) {
    auto & g = engine();
    std::lock_guard<std::mutex> lk(g.mtx);
    g.ensure_config();
    if (!g.enabled || !base_addr || size_bytes == 0 || !win32_file_handle) return;

    HANDLE h_direct = ReOpenFile(
        static_cast<HANDLE>(win32_file_handle),
        GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED);
    if (h_direct == INVALID_HANDLE_VALUE) {
        std::fprintf(stderr, "[ggml-ioring-moe] warn: ReOpenFile(NO_BUFFERING) failed (err=%lu)\n", GetLastError());
        return;
    }

    RegisteredMapping m{};
    m.id          = g.next_map_id++;
    m.base        = reinterpret_cast<uintptr_t>(base_addr);
    m.size        = size_bytes;
    m.direct_file = h_direct;

    const auto & api = KernelIoRingApi::get();
    if (api.ok()) {
        IORING_CREATE_FLAGS flags{};
        if (SUCCEEDED(api.create_ring(IORING_VERSION_3, flags, 64, 64, &m.ring))) {
            m.ring_ver = 300;
        }
    }
    std::fprintf(stderr,
                 "[ggml-ioring-moe] registered Zero-Copy Direct-I/O GGUF (%.2f GiB, IoRing v%u, QD=%u, LFU slab=%zu MiB)\n",
                 static_cast<double>(size_bytes) / (1024.0 * 1024.0 * 1024.0),
                 m.ring_ver,
                 g.queue_depth,
                 g.cache_budget / (1024ULL * 1024ULL));
    std::fflush(stderr);
    g.mappings.push_back(m);
}

extern "C" GGML_API void ggml_ioring_moe_unregister_mapping(const void * base_addr) {
    if (!base_addr) return;
    auto & g = engine();
    std::lock_guard<std::mutex> lk(g.mtx);
    const uintptr_t target = reinterpret_cast<uintptr_t>(base_addr);
    for (auto it = g.mappings.begin(); it != g.mappings.end(); ++it) {
        if (it->base == target) {
            const double mib  = static_cast<double>(g.stat_nvme_bytes) / (1024.0 * 1024.0);
            const double gbps = g.stat_io_seconds > 1e-6
                ? (static_cast<double>(g.stat_nvme_bytes) / 1e9) / g.stat_io_seconds
                : 0.0;
            std::fprintf(stderr,
                         "[ggml-ioring-moe] session summary: batches=%llu, nvme_dma=%.1f MiB (%.2f GB/s), lfu_hits=%llu, lfu_misses=%llu\n",
                         static_cast<unsigned long long>(g.stat_batches),
                         mib,
                         gbps,
                         static_cast<unsigned long long>(g.stat_lfu_hits),
                         static_cast<unsigned long long>(g.stat_lfu_misses));
            std::fflush(stderr);

            const auto & api = KernelIoRingApi::get();
            if (it->ring && api.close_ring) api.close_ring(it->ring);
            if (it->direct_file != INVALID_HANDLE_VALUE) CloseHandle(it->direct_file);
            g.mappings.erase(it);
            if (g.mappings.empty()) {
                g.lfu.clear();
                g.slab_pool.release_all();
                g.active_stage_n = 0;
            }
            break;
        }
    }
}

extern "C" GGML_API int ggml_ioring_moe_stage_layer_experts(
    const void *    cgraph_ptr,
    const void *    cur_node_ptr,
    const void *    tensor_data,
    size_t          expert_stride_nb02,
    int             n_experts,
    const int64_t * matrix_row_counts) {
    auto & g = engine();
    if (!g.cfg_loaded || !g.enabled || !tensor_data || n_experts <= 1 || expert_stride_nb02 == 0) {
        return 0;
    }

    // Fast path: earlier matrix in this MoE layer already staged `tensor_data`.
    for (size_t s = 0; s < g.active_stage_n; ++s) {
        if (g.stages[s].tensor_data == tensor_data &&
            g.stages[s].expert_ptrs.size() == static_cast<size_t>(n_experts)) {
            return 1;
        }
    }
    const RegisteredMapping * map = g.find_mapping(tensor_data);
    if (!map) { g.active_stage_n = 0; return 0; }

    struct TargetMatrix { const void * data; size_t stride_nb02; };
    TargetMatrix targets[MAX_FUSED_LAYER_MATRICES];
    size_t target_n = 0;
    targets[target_n++] = { tensor_data, expert_stride_nb02 };

    // Fuse sibling GGML_OP_MUL_MAT_ID matrices sharing the same routing tensor into one QD=24 burst.
    const auto * cgraph   = static_cast<const struct ggml_cgraph *>(cgraph_ptr);
    const auto * cur_node = static_cast<const struct ggml_tensor *>(cur_node_ptr);
    if (cgraph && cur_node && cur_node->src[2]) {
        int cur_idx = -1;
        for (int i = 0; i < cgraph->n_nodes; ++i) {
            if (cgraph->nodes[i] == cur_node) { cur_idx = i; break; }
        }
        if (cur_idx >= 0) {
            const int limit = std::min(cgraph->n_nodes, cur_idx + 12);
            for (int j = cur_idx + 1; j < limit && target_n < MAX_FUSED_LAYER_MATRICES; ++j) {
                const struct ggml_tensor * cand = cgraph->nodes[j];
                if (!cand || cand->op != GGML_OP_MUL_MAT_ID || !cand->src[2] || !cand->src[0]) continue;
                const bool same_ids = (cand->src[2] == cur_node->src[2]) ||
                                      (cand->src[2]->data && cand->src[2]->data == cur_node->src[2]->data);
                if (!same_ids || cand->src[0]->ne[2] != n_experts) continue;
                if (g.find_mapping(cand->src[0]->data) != map) continue;
                targets[target_n++] = { cand->src[0]->data, cand->src[0]->nb[2] };
            }
        }
    }

    ++g.op_gen;
    g.active_stage_n = target_n;

    struct DmaMiss {
        size_t   stage_idx;
        int      expert_idx;
        uint64_t raw_off;
        size_t   raw_len;
        uint64_t aligned_off;
        size_t   aligned_len;
        size_t   head_pad;
        size_t   slot_cap;
        char *   dma_page_dst;
        bool     cache_in_lfu;
    };
    std::vector<DmaMiss> misses;
    misses.reserve(target_n * 12);
    size_t max_miss_aligned = 0;

    for (size_t t = 0; t < target_n; ++t) {
        g.stages[t].tensor_data = targets[t].data;
        g.stages[t].expert_ptrs.assign(static_cast<size_t>(n_experts), nullptr);
        const uint64_t base_off = static_cast<uint64_t>(reinterpret_cast<uintptr_t>(targets[t].data) - map->base);
        const size_t   stride   = targets[t].stride_nb02;

        for (int e = 0; e < n_experts; ++e) {
            if (matrix_row_counts[e] <= 0) continue;
            const uint64_t raw_off = base_off + static_cast<uint64_t>(e) * stride;
            const uint64_t key     = make_lfu_key(map->id, raw_off);
            auto it = g.lfu.find(key);
            if (it != g.lfu.end() && it->second.raw_len == stride) {
                it->second.freq += 1;
                it->second.pinned_op_gen = g.op_gen;
                g.stages[t].expert_ptrs[static_cast<size_t>(e)] = it->second.exact_ptr;
                g.stat_lfu_hits += 1;
            } else {
                const auto env      = compute_envelope(raw_off, stride);
                const size_t alen   = static_cast<size_t>(env.aligned_length);
                const size_t scap   = quantize_slot_capacity(alen);
                max_miss_aligned    = std::max(max_miss_aligned, alen);
                misses.push_back({ t, e, raw_off, stride, env.aligned_offset, alen, env.head_padding, scap, nullptr, false });
                g.stat_lfu_misses += 1;
            }
        }
    }

    if (misses.empty()) return 1;

    // Assign Zero-Copy 4096B-aligned destination page buffers BEFORE submitting IoRing DMA.
    size_t scratch_needed = 0;
    for (auto & m : misses) {
        char * page = g.slab_pool.acquire_slot(m.slot_cap, g.cache_budget);
        if (!page) {
            auto victim = g.lfu.end();
            for (auto it = g.lfu.begin(); it != g.lfu.end(); ++it) {
                if (it->second.pinned_op_gen == g.op_gen || it->second.slot_cap != m.slot_cap) continue;
                if (victim == g.lfu.end() || it->second.freq < victim->second.freq) victim = it;
            }
            if (victim != g.lfu.end()) {
                page = victim->second.page_buf;
                g.lfu.erase(victim);
            }
        }
        if (page) {
            m.dma_page_dst = page;
            m.cache_in_lfu = true;
            g.lfu[make_lfu_key(map->id, m.raw_off)] = LfuExpertSlot{ 1, g.op_gen, m.raw_len, m.slot_cap, page, page + m.head_pad };
        } else {
            ++scratch_needed;
        }
    }
    if (scratch_needed > 0) {
        size_t s_idx = 0;
        for (auto & m : misses) {
            if (!m.dma_page_dst) {
                m.dma_page_dst = g.acquire_scratch_slot(s_idx++, max_miss_aligned, scratch_needed);
                if (!m.dma_page_dst) { g.active_stage_n = 0; return 0; }
            }
        }
    }

    // Submit Zero-Copy NVMe Direct-I/O DMA directly into `m.dma_page_dst` at Queue Depth = 24!
    const auto & api = KernelIoRingApi::get();
    for (size_t base = 0; base < misses.size(); base += g.queue_depth) {
        const size_t batch_n = std::min<size_t>(g.queue_depth, misses.size() - base);
        const auto t0 = std::chrono::steady_clock::now();
        uint64_t batch_bytes = 0;

        if (map->ring && api.ok()) {
            for (size_t slot = 0; slot < batch_n; ++slot) {
                const auto & m = misses[base + slot];
                HRESULT hr = api.build_read(
                    map->ring,
                    IoRingHandleRefFromHandle(map->direct_file),
                    IoRingBufferRefFromPointer(m.dma_page_dst),
                    static_cast<UINT32>(m.aligned_len),
                    m.aligned_off,
                    static_cast<UINT_PTR>(base + slot),
                    IOSQE_FLAGS_NONE);
                if (FAILED(hr)) { g.active_stage_n = 0; return 0; }
                batch_bytes += m.aligned_len;
            }
            UINT32 submitted = 0;
            if (FAILED(api.submit_ring(map->ring, static_cast<UINT32>(batch_n), INFINITE, &submitted))) {
                g.active_stage_n = 0;
                return 0;
            }
            for (size_t c = 0; c < batch_n; ++c) {
                IORING_CQE cqe{};
                if (api.pop_cqe(map->ring, &cqe) != S_OK || FAILED(cqe.ResultCode)) {
                    g.active_stage_n = 0;
                    return 0;
                }
            }
        } else {
            std::vector<OVERLAPPED> ovs(batch_n);
            std::vector<HANDLE>     evts(batch_n, nullptr);
            for (size_t slot = 0; slot < batch_n; ++slot) {
                const auto & m = misses[base + slot];
                evts[slot] = CreateEventW(nullptr, TRUE, FALSE, nullptr);
                std::memset(&ovs[slot], 0, sizeof(OVERLAPPED));
                ovs[slot].Offset     = static_cast<DWORD>(m.aligned_off & 0xFFFFFFFFULL);
                ovs[slot].OffsetHigh = static_cast<DWORD>(m.aligned_off >> 32);
                ovs[slot].hEvent     = evts[slot];
                DWORD rd = 0;
                if (!ReadFile(map->direct_file, m.dma_page_dst, static_cast<DWORD>(m.aligned_len), &rd, &ovs[slot])
                    && GetLastError() != ERROR_IO_PENDING) {
                    for (HANDLE e : evts) if (e) CloseHandle(e);
                    g.active_stage_n = 0;
                    return 0;
                }
                batch_bytes += m.aligned_len;
            }
            WaitForMultipleObjects(static_cast<DWORD>(batch_n), evts.data(), TRUE, INFINITE);
            for (HANDLE e : evts) if (e) CloseHandle(e);
        }

        const double dt = std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count();
        g.stat_batches    += 1;
        g.stat_nvme_bytes += batch_bytes;
        g.stat_io_seconds += dt;

        for (size_t slot = 0; slot < batch_n; ++slot) {
            const auto & m = misses[base + slot];
            g.stages[m.stage_idx].expert_ptrs[static_cast<size_t>(m.expert_idx)] = m.dma_page_dst + m.head_pad;
        }
    }

    if (!g.logged_first_op) {
        g.logged_first_op = true;
        std::fprintf(stderr,
                     "[ggml-ioring-moe] zero-copy layer-fused DMA active: fused %zu MoE matrices (%zu slices in 1 IoRing QD=%u burst)\n",
                     target_n,
                     misses.size(),
                     g.queue_depth);
        std::fflush(stderr);
    }
    return 1;
}

extern "C" GGML_API const char * ggml_ioring_moe_get_staged_ptr(
    const void * tensor_data,
    int          expert_idx) {
    if (expert_idx < 0) return nullptr;
    const auto & g = engine();
    for (size_t s = 0; s < g.active_stage_n; ++s) {
        if (g.stages[s].tensor_data == tensor_data) {
            const auto & vec = g.stages[s].expert_ptrs;
            return static_cast<size_t>(expert_idx) < vec.size() ? vec[static_cast<size_t>(expert_idx)] : nullptr;
        }
    }
    return nullptr;
}

#else

extern "C" GGML_API int ggml_ioring_moe_is_enabled(void) { return 0; }
extern "C" GGML_API void ggml_ioring_moe_register_mapping(const void *, size_t, void *) {}
extern "C" GGML_API void ggml_ioring_moe_unregister_mapping(const void *) {}
extern "C" GGML_API int ggml_ioring_moe_stage_layer_experts(const void *, const void *, const void *, size_t, int, const int64_t *) { return 0; }
extern "C" GGML_API const char * ggml_ioring_moe_get_staged_ptr(const void *, int) { return nullptr; }

#endif
