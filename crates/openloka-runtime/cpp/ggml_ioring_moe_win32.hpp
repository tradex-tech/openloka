// Copyright 2026 OpenLoka Contributors
// SPDX-License-Identifier: AGPL-3.0-only
//
// ggml_ioring_moe_win32.hpp — Win32 kernelbase.dll IoRing dispatch table,
// 4096-byte Direct-I/O sector-envelope geometry, and Zero-Copy VirtualAlloc Page-Slab Pool.

#pragma once

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <ioringapi.h>
#include <algorithm>
#include <stddef.h>
#include <stdint.h>
#include <unordered_map>
#include <vector>

namespace openloka_ioring {

constexpr uint64_t SECTOR_BYTES = 4096ULL;
constexpr size_t   SLAB_CHUNK_BYTES = 64ULL * 1024ULL * 1024ULL; // 64 MiB VirtualAlloc slabs

using PFN_CreateIoRing = HRESULT(WINAPI *)(
    IORING_VERSION, IORING_CREATE_FLAGS, UINT32, UINT32, HIORING *);
using PFN_BuildIoRingReadFile = HRESULT(WINAPI *)(
    HIORING, IORING_HANDLE_REF, IORING_BUFFER_REF, UINT32, UINT64, UINT_PTR, IORING_SQE_FLAGS);
using PFN_SubmitIoRing = HRESULT(WINAPI *)(HIORING, UINT32, UINT32, UINT32 *);
using PFN_PopIoRingCompletion = HRESULT(WINAPI *)(HIORING, IORING_CQE *);
using PFN_CloseIoRing = HRESULT(WINAPI *)(HIORING);

struct KernelIoRingApi {
    PFN_CreateIoRing        create_ring = nullptr;
    PFN_BuildIoRingReadFile build_read  = nullptr;
    PFN_SubmitIoRing        submit_ring = nullptr;
    PFN_PopIoRingCompletion pop_cqe     = nullptr;
    PFN_CloseIoRing         close_ring  = nullptr;

    static const KernelIoRingApi & get() {
        static KernelIoRingApi api = []() {
            KernelIoRingApi t{};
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
        return api;
    }

    bool ok() const {
        return create_ring && build_read && submit_ring && pop_cqe && close_ring;
    }
};

struct SectorEnvelope {
    uint64_t aligned_offset;
    uint64_t aligned_length;
    size_t   head_padding;
};

static inline SectorEnvelope compute_envelope(uint64_t raw_off, size_t raw_len) {
    const uint64_t start = raw_off & ~(SECTOR_BYTES - 1ULL);
    const uint64_t head  = raw_off - start;
    const uint64_t len   = (head + static_cast<uint64_t>(raw_len) + SECTOR_BYTES - 1ULL) & ~(SECTOR_BYTES - 1ULL);
    return { start, len, static_cast<size_t>(head) };
}

static inline size_t quantize_slot_capacity(size_t aligned_len) {
    // 64 KiB quantum (always 4096B-aligned) so all MoE expert matrices share O(1) recycled slots.
    return (aligned_len + 65535ULL) & ~65535ULL;
}

static inline size_t detect_auto_cache_budget_bytes() {
    MEMORYSTATUSEX ms{};
    ms.dwLength = sizeof(ms);
    if (!GlobalMemoryStatusEx(&ms)) {
        return 4096ULL * 1024ULL * 1024ULL;
    }
    const uint64_t reserve = 3584ULL * 1024ULL * 1024ULL; // Keep 3.5 GiB physical RAM headroom
    const uint64_t avail   = ms.ullAvailPhys > reserve ? (ms.ullAvailPhys - reserve) : (512ULL * 1024ULL * 1024ULL);
    const uint64_t target  = static_cast<uint64_t>(static_cast<double>(avail) * 0.78);
    const uint64_t capped  = std::clamp<uint64_t>(
        target,
        512ULL * 1024ULL * 1024ULL,
        11264ULL * 1024ULL * 1024ULL);
    return static_cast<size_t>(capped);
}

// Persistent 4096B-aligned VirtualAlloc slab allocator with O(1) per-quantum freelist (zero VirtualFree churn).
struct ZeroCopyPageSlabPool {
    struct Slab {
        uint8_t * base = nullptr;
        size_t    cap  = 0;
        size_t    used = 0;
    };
    std::vector<Slab>                              slabs;
    std::unordered_map<size_t, std::vector<char*>> freelists;
    size_t                                         allocated_bytes = 0;

    char * acquire_slot(size_t slot_cap, size_t max_budget) {
        auto it = freelists.find(slot_cap);
        if (it != freelists.end() && !it->second.empty()) {
            char * p = it->second.back();
            it->second.pop_back();
            return p;
        }
        if (allocated_bytes + slot_cap > max_budget) {
            return nullptr;
        }
        if (slabs.empty() || slabs.back().used + slot_cap > slabs.back().cap) {
            const size_t chunk = std::max<size_t>(SLAB_CHUNK_BYTES, slot_cap * 4);
            auto * mem = static_cast<uint8_t *>(VirtualAlloc(nullptr, chunk, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE));
            if (!mem) return nullptr;
            slabs.push_back(Slab{ mem, chunk, 0 });
        }
        Slab & s = slabs.back();
        char * out = reinterpret_cast<char *>(s.base + s.used);
        s.used += slot_cap;
        allocated_bytes += slot_cap;
        return out;
    }

    void recycle_slot(char * page_buf, size_t slot_cap) {
        if (page_buf) freelists[slot_cap].push_back(page_buf);
    }

    void release_all() {
        for (auto & s : slabs) {
            if (s.base) VirtualFree(s.base, 0, MEM_RELEASE);
        }
        slabs.clear();
        freelists.clear();
        allocated_bytes = 0;
    }
};

} // namespace openloka_ioring
#endif
