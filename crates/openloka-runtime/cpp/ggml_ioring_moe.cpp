// Copyright 2026 OpenLoka Contributors
// SPDX-License-Identifier: AGPL-3.0-only

#include "ggml_ioring_moe.h"

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <ioringapi.h>
#endif

#include <algorithm>
#include <cstring>
#include <unordered_map>
#include <vector>

extern "C" ggml_ioring_sector_envelope_t ggml_ioring_compute_envelope(
    uint64_t raw_offset,
    size_t   raw_length) {
    ggml_ioring_sector_envelope_t env{};
    env.raw_length = raw_length;
    if (raw_length == 0) {
        env.aligned_offset = (raw_offset / GGML_IORING_SECTOR_BYTES) * GGML_IORING_SECTOR_BYTES;
        return env;
    }
    const uint64_t start = (raw_offset / GGML_IORING_SECTOR_BYTES) * GGML_IORING_SECTOR_BYTES;
    const uint64_t end_raw = raw_offset + static_cast<uint64_t>(raw_length);
    const uint64_t rem = end_raw % GGML_IORING_SECTOR_BYTES;
    const uint64_t end_aligned = rem == 0 ? end_raw : (end_raw + (GGML_IORING_SECTOR_BYTES - rem));
    env.aligned_offset = start;
    env.aligned_length = end_aligned - start;
    env.head_padding   = static_cast<size_t>(raw_offset - start);
    return env;
}

#ifdef _WIN32

namespace {

using PFN_CreateIoRing = HRESULT(WINAPI *)(
    IORING_VERSION, IORING_CREATE_FLAGS, UINT32, UINT32, HIORING *);
using PFN_BuildIoRingReadFile = HRESULT(WINAPI *)(
    HIORING, IORING_HANDLE_REF, IORING_BUFFER_REF, UINT32, UINT64, UINT_PTR, IORING_SQE_FLAGS);
using PFN_SubmitIoRing = HRESULT(WINAPI *)(HIORING, UINT32, UINT32, UINT32 *);
using PFN_PopIoRingCompletion = HRESULT(WINAPI *)(HIORING, IORING_CQE *);
using PFN_CloseIoRing = HRESULT(WINAPI *)(HIORING);

struct KernelIoRingTable {
    PFN_CreateIoRing        create_ring = nullptr;
    PFN_BuildIoRingReadFile build_read  = nullptr;
    PFN_SubmitIoRing        submit_ring = nullptr;
    PFN_PopIoRingCompletion pop_cqe     = nullptr;
    PFN_CloseIoRing         close_ring  = nullptr;

    static const KernelIoRingTable & instance() {
        static KernelIoRingTable tbl = []() {
            KernelIoRingTable t{};
            HMODULE kb = LoadLibraryA("kernelbase.dll");
            if (kb) {
                t.create_ring = reinterpret_cast<PFN_CreateIoRing>(GetProcAddress(kb, "CreateIoRing"));
                t.build_read  = reinterpret_cast<PFN_BuildIoRingReadFile>(GetProcAddress(kb, "BuildIoRingReadFile"));
                t.submit_ring = reinterpret_cast<PFN_SubmitIoRing>(GetProcAddress(kb, "SubmitIoRing"));
                t.pop_cqe     = reinterpret_cast<PFN_PopIoRingCompletion>(GetProcAddress(kb, "PopIoRingCompletion"));
                t.close_ring  = reinterpret_cast<PFN_CloseIoRing>(GetProcAddress(kb, "CloseIoRing"));
            }
            return t;
        }();
        return tbl;
    }

    bool available() const {
        return create_ring && build_read && submit_ring && pop_cqe && close_ring;
    }
};

struct LfuCacheEntry {
    uint64_t             freq = 0;
    std::vector<uint8_t> payload;
};

} // namespace

struct ggml_ioring_moe_ctx {
    HANDLE   file_handle      = INVALID_HANDLE_VALUE;
    HIORING  ring_handle      = nullptr;
    uint32_t ioring_version   = 0;
    uint32_t queue_depth      = 24;
    size_t   slot_stride      = 0;
    uint8_t *bounce_arena     = nullptr;
    size_t   max_lfu_slots    = 0;
    uint64_t cache_hits       = 0;
    uint64_t nvme_batches     = 0;
    uint64_t nvme_bytes_read  = 0;
    std::unordered_map<uint64_t, LfuCacheEntry> lfu_map;
};

static uint64_t make_expert_key(uint32_t layer_id, uint32_t expert_id) {
    return (static_cast<uint64_t>(layer_id) << 32) | static_cast<uint64_t>(expert_id);
}

extern "C" ggml_ioring_moe_ctx_t * ggml_ioring_moe_open(
    const char * gguf_utf8_path,
    uint32_t     queue_depth,
    size_t       max_expert_bytes,
    size_t       lfu_cache_slots) {
    if (!gguf_utf8_path || max_expert_bytes == 0) {
        return nullptr;
    }
    const int wlen = MultiByteToWideChar(CP_UTF8, 0, gguf_utf8_path, -1, nullptr, 0);
    if (wlen <= 0) {
        return nullptr;
    }
    std::vector<wchar_t> wpath(static_cast<size_t>(wlen));
    MultiByteToWideChar(CP_UTF8, 0, gguf_utf8_path, -1, wpath.data(), wlen);

    HANDLE hf = CreateFileW(
        wpath.data(),
        GENERIC_READ,
        FILE_SHARE_READ,
        nullptr,
        OPEN_EXISTING,
        FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED,
        nullptr);
    if (hf == INVALID_HANDLE_VALUE) {
        return nullptr;
    }

    auto * ctx = new ggml_ioring_moe_ctx();
    ctx->file_handle   = hf;
    ctx->queue_depth   = std::clamp(queue_depth, 1U, GGML_IORING_MAX_QD);
    ctx->max_lfu_slots = lfu_cache_slots;
    // Pad each bounce slot by 2 extra 4096B sectors so head+tail envelope padding always fits.
    const size_t padded = max_expert_bytes + static_cast<size_t>(2 * GGML_IORING_SECTOR_BYTES);
    ctx->slot_stride = ((padded + 4095ULL) / 4096ULL) * 4096ULL;
    ctx->bounce_arena = static_cast<uint8_t *>(VirtualAlloc(
        nullptr,
        ctx->slot_stride * ctx->queue_depth,
        MEM_COMMIT | MEM_RESERVE,
        PAGE_READWRITE));
    if (!ctx->bounce_arena) {
        CloseHandle(hf);
        delete ctx;
        return nullptr;
    }

    const auto & tbl = KernelIoRingTable::instance();
    if (tbl.available()) {
        IORING_CREATE_FLAGS flags{};
        if (SUCCEEDED(tbl.create_ring(IORING_VERSION_3, flags, 64, 64, &ctx->ring_handle))) {
            ctx->ioring_version = 300;
        }
    }
    return ctx;
}

extern "C" int ggml_ioring_moe_read_experts(
    ggml_ioring_moe_ctx_t *            ctx,
    const ggml_ioring_expert_slice_t * slices,
    size_t                             count) {
    if (!ctx || (!slices && count > 0)) {
        return -1;
    }

    std::vector<size_t> misses;
    misses.reserve(count);
    for (size_t i = 0; i < count; ++i) {
        const uint64_t key = make_expert_key(slices[i].layer_id, slices[i].expert_id);
        auto it = ctx->lfu_map.find(key);
        if (it != ctx->lfu_map.end() && it->second.payload.size() == slices[i].raw_byte_length) {
            it->second.freq += 1;
            std::memcpy(slices[i].dst_buffer, it->second.payload.data(), slices[i].raw_byte_length);
            ctx->cache_hits += 1;
        } else {
            misses.push_back(i);
        }
    }

    const auto & tbl = KernelIoRingTable::instance();
    for (size_t base = 0; base < misses.size(); base += ctx->queue_depth) {
        const size_t batch_n = std::min(static_cast<size_t>(ctx->queue_depth), misses.size() - base);
        ctx->nvme_batches += 1;

        if (ctx->ring_handle && tbl.available()) {
            for (size_t slot = 0; slot < batch_n; ++slot) {
                const auto & s = slices[misses[base + slot]];
                const auto env = ggml_ioring_compute_envelope(s.raw_file_offset, s.raw_byte_length);
                if (env.aligned_length > ctx->slot_stride) {
                    return -2;
                }
                uint8_t * slot_ptr = ctx->bounce_arena + slot * ctx->slot_stride;
                IORING_HANDLE_REF href = IoRingHandleRefFromHandle(ctx->file_handle);
                IORING_BUFFER_REF bref = IoRingBufferRefFromPointer(slot_ptr);
                HRESULT hr = tbl.build_read(
                    ctx->ring_handle,
                    href,
                    bref,
                    static_cast<UINT32>(env.aligned_length),
                    env.aligned_offset,
                    static_cast<UINT_PTR>(slot),
                    IOSQE_FLAGS_NONE);
                if (FAILED(hr)) {
                    return static_cast<int>(hr);
                }
                ctx->nvme_bytes_read += env.aligned_length;
            }

            UINT32 submitted = 0;
            HRESULT hr = tbl.submit_ring(
                ctx->ring_handle,
                static_cast<UINT32>(batch_n),
                INFINITE,
                &submitted);
            if (FAILED(hr)) {
                return static_cast<int>(hr);
            }
            for (size_t c = 0; c < batch_n; ++c) {
                IORING_CQE cqe{};
                if (tbl.pop_cqe(ctx->ring_handle, &cqe) != S_OK || FAILED(cqe.ResultCode)) {
                    return -3;
                }
            }
        } else {
            // Windows 10 Overlapped Direct-I/O fallback
            std::vector<OVERLAPPED> ovs(batch_n);
            std::vector<HANDLE>     evts(batch_n, nullptr);
            for (size_t slot = 0; slot < batch_n; ++slot) {
                const auto & s = slices[misses[base + slot]];
                const auto env = ggml_ioring_compute_envelope(s.raw_file_offset, s.raw_byte_length);
                uint8_t * slot_ptr = ctx->bounce_arena + slot * ctx->slot_stride;
                evts[slot] = CreateEventW(nullptr, TRUE, FALSE, nullptr);
                std::memset(&ovs[slot], 0, sizeof(OVERLAPPED));
                ovs[slot].Offset     = static_cast<DWORD>(env.aligned_offset & 0xFFFFFFFFULL);
                ovs[slot].OffsetHigh = static_cast<DWORD>(env.aligned_offset >> 32);
                ovs[slot].hEvent     = evts[slot];
                DWORD rd = 0;
                BOOL ok = ReadFile(
                    ctx->file_handle, slot_ptr, static_cast<DWORD>(env.aligned_length), &rd, &ovs[slot]);
                if (!ok && GetLastError() != ERROR_IO_PENDING) {
                    for (HANDLE e : evts) if (e) CloseHandle(e);
                    return -4;
                }
                ctx->nvme_bytes_read += env.aligned_length;
            }
            WaitForMultipleObjects(static_cast<DWORD>(batch_n), evts.data(), TRUE, INFINITE);
            for (HANDLE e : evts) if (e) CloseHandle(e);
        }

        // Slice exact 32-byte-aligned GGUF payload out of each 4096-byte sector envelope & update LFU pool.
        for (size_t slot = 0; slot < batch_n; ++slot) {
            const auto & s = slices[misses[base + slot]];
            const auto env = ggml_ioring_compute_envelope(s.raw_file_offset, s.raw_byte_length);
            const uint8_t * exact_src = ctx->bounce_arena + slot * ctx->slot_stride + env.head_padding;
            std::memcpy(s.dst_buffer, exact_src, s.raw_byte_length);

            if (ctx->max_lfu_slots > 0) {
                if (ctx->lfu_map.size() >= ctx->max_lfu_slots) {
                    auto victim = std::min_element(
                        ctx->lfu_map.begin(),
                        ctx->lfu_map.end(),
                        [](const auto & a, const auto & b) { return a.second.freq < b.second.freq; });
                    if (victim != ctx->lfu_map.end()) {
                        ctx->lfu_map.erase(victim);
                    }
                }
                const uint64_t key = make_expert_key(s.layer_id, s.expert_id);
                LfuCacheEntry entry{};
                entry.freq = 1;
                entry.payload.assign(exact_src, exact_src + s.raw_byte_length);
                ctx->lfu_map.emplace(key, std::move(entry));
            }
        }
    }
    return 0;
}

extern "C" void ggml_ioring_moe_get_stats(
    const ggml_ioring_moe_ctx_t * ctx,
    ggml_ioring_moe_stats_t *     out_stats) {
    if (!ctx || !out_stats) return;
    out_stats->ioring_version  = ctx->ioring_version;
    out_stats->queue_depth     = ctx->queue_depth;
    out_stats->cache_hits      = ctx->cache_hits;
    out_stats->nvme_batches    = ctx->nvme_batches;
    out_stats->nvme_bytes_read = ctx->nvme_bytes_read;
}

extern "C" void ggml_ioring_moe_close(ggml_ioring_moe_ctx_t * ctx) {
    if (!ctx) return;
    const auto & tbl = KernelIoRingTable::instance();
    if (ctx->ring_handle && tbl.close_ring) {
        tbl.close_ring(ctx->ring_handle);
    }
    if (ctx->bounce_arena) {
        VirtualFree(ctx->bounce_arena, 0, MEM_RELEASE);
    }
    if (ctx->file_handle != INVALID_HANDLE_VALUE) {
        CloseHandle(ctx->file_handle);
    }
    delete ctx;
}

#endif // _WIN32
