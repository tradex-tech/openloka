#![cfg(windows)]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use openloka_core::{compute_direct_io_sector_envelope, AppError, DIRECT_IO_SECTOR_SIZE};
use windows::core::PCSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_NO_BUFFERING,
    FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, VirtualAlloc, VirtualFree, FILE_MAP_READ,
    MEMORY_MAPPED_VIEW_ADDRESS, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READONLY,
    PAGE_READWRITE,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects, INFINITE};
use windows::Win32::System::IO::OVERLAPPED;

const IORING_VERSION_3: u32 = 300;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct IoRingCreateFlags {
    required: u32,
    advisory: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
union HandleUnion {
    handle: *mut c_void,
    #[allow(dead_code)]
    index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct IoRingHandleRef {
    kind: u32,
    u: HandleUnion,
}

#[repr(C)]
#[derive(Clone, Copy)]
union BufferUnion {
    address: *mut c_void,
    #[allow(dead_code)]
    registered: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct IoRingBufferRef {
    kind: u32,
    u: BufferUnion,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct IoRingCqe {
    user_data: usize,
    result_code: i32,
    information: usize,
}

type FnCreateIoRing =
    unsafe extern "system" fn(u32, IoRingCreateFlags, u32, u32, *mut *mut c_void) -> i32;
type FnBuildIoRingReadFile = unsafe extern "system" fn(
    *mut c_void,
    IoRingHandleRef,
    IoRingBufferRef,
    u32,
    u64,
    usize,
    u32,
) -> i32;
type FnSubmitIoRing = unsafe extern "system" fn(*mut c_void, u32, u32, *mut u32) -> i32;
type FnPopIoRingCompletion = unsafe extern "system" fn(*mut c_void, *mut IoRingCqe) -> i32;
type FnCloseIoRing = unsafe extern "system" fn(*mut c_void) -> i32;

struct KernelIoRingApi {
    create_ring: FnCreateIoRing,
    build_read: FnBuildIoRingReadFile,
    submit_ring: FnSubmitIoRing,
    pop_cqe: FnPopIoRingCompletion,
    close_ring: FnCloseIoRing,
}

static KERNEL_API: OnceLock<Option<KernelIoRingApi>> = OnceLock::new();

#[allow(clippy::missing_transmute_annotations)]
fn load_kernel_api() -> Option<&'static KernelIoRingApi> {
    KERNEL_API
        .get_or_init(|| unsafe {
            let kb = LoadLibraryA(PCSTR(c"kernelbase.dll".as_ptr().cast())).ok()?;
            let create = GetProcAddress(kb, PCSTR(c"CreateIoRing".as_ptr().cast()))?;
            let build = GetProcAddress(kb, PCSTR(c"BuildIoRingReadFile".as_ptr().cast()))?;
            let submit = GetProcAddress(kb, PCSTR(c"SubmitIoRing".as_ptr().cast()))?;
            let pop = GetProcAddress(kb, PCSTR(c"PopIoRingCompletion".as_ptr().cast()))?;
            let close = GetProcAddress(kb, PCSTR(c"CloseIoRing".as_ptr().cast()))?;
            Some(KernelIoRingApi {
                create_ring: std::mem::transmute::<_, FnCreateIoRing>(create),
                build_read: std::mem::transmute::<_, FnBuildIoRingReadFile>(build),
                submit_ring: std::mem::transmute::<_, FnSubmitIoRing>(submit),
                pop_cqe: std::mem::transmute::<_, FnPopIoRingCompletion>(pop),
                close_ring: std::mem::transmute::<_, FnCloseIoRing>(close),
            })
        })
        .as_ref()
}

pub fn probe_os_ioring_version() -> Option<u32> {
    let api = load_kernel_api()?;
    unsafe {
        let mut ring: *mut c_void = null_mut();
        let hr = (api.create_ring)(
            IORING_VERSION_3,
            IoRingCreateFlags::default(),
            64,
            64,
            &mut ring,
        );
        if hr >= 0 && !ring.is_null() {
            let _ = (api.close_ring)(ring);
            Some(IORING_VERSION_3)
        } else {
            None
        }
    }
}

pub struct AlignedArena {
    ptr: *mut u8,
    pub slot_stride: usize,
    pub slot_count: usize,
}

unsafe impl Send for AlignedArena {}
unsafe impl Sync for AlignedArena {}

impl AlignedArena {
    pub fn allocate(max_expert_bytes: usize, slot_count: usize) -> Result<Self, AppError> {
        let sector = DIRECT_IO_SECTOR_SIZE as usize;
        let padded = max_expert_bytes.saturating_add(sector * 2);
        let slot_stride = (padded + sector - 1) & !(sector - 1);
        let total = slot_stride.saturating_mul(slot_count.max(1));
        let raw = unsafe { VirtualAlloc(None, total, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
        if raw.is_null() {
            return Err(AppError::Internal(
                "VirtualAlloc failed for IoRing bounce arena".to_string(),
            ));
        }
        Ok(Self {
            ptr: raw.cast(),
            slot_stride,
            slot_count: slot_count.max(1),
        })
    }

    pub fn slot_mut(&mut self, slot: usize) -> *mut u8 {
        debug_assert!(slot < self.slot_count);
        unsafe { self.ptr.add(slot * self.slot_stride) }
    }

    pub fn slice_payload(&self, slot: usize, head_padding: usize, len: usize) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(self.ptr.add(slot * self.slot_stride + head_padding), len)
        }
    }
}

impl Drop for AlignedArena {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                let _ = VirtualFree(self.ptr.cast(), 0, MEM_RELEASE);
            }
        }
    }
}

pub struct WinDirectFile {
    handle: HANDLE,
    ring: *mut c_void,
}

unsafe impl Send for WinDirectFile {}
unsafe impl Sync for WinDirectFile {}

impl WinDirectFile {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        let wpath: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = unsafe {
            CreateFileW(
                windows::core::PCWSTR(wpath.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ,
                None,
                OPEN_EXISTING,
                FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED,
                None,
            )
        }
        .map_err(|e| AppError::Io(format!("Direct-IO CreateFileW failed: {e}")))?;

        let mut ring: *mut c_void = null_mut();
        if let Some(api) = load_kernel_api() {
            unsafe {
                let hr = (api.create_ring)(
                    IORING_VERSION_3,
                    IoRingCreateFlags::default(),
                    64,
                    64,
                    &mut ring,
                );
                if hr < 0 {
                    ring = null_mut();
                }
            }
        }
        Ok(Self { handle, ring })
    }

    pub fn read_envelopes_batch(
        &self,
        envelopes: &[(u64, usize)],
        arena: &mut AlignedArena,
    ) -> Result<(), AppError> {
        if envelopes.is_empty() {
            return Ok(());
        }
        if envelopes.len() > arena.slot_count {
            return Err(AppError::InvalidArgument(
                "Batch exceeds IoRing slot count".to_string(),
            ));
        }
        if !self.ring.is_null() {
            if let Some(api) = load_kernel_api() {
                unsafe {
                    for (slot, &(aligned_off, aligned_len)) in envelopes.iter().enumerate() {
                        if aligned_len > arena.slot_stride {
                            return Err(AppError::InvalidArgument(
                                "Expert slice exceeds IoRing slot_stride".to_string(),
                            ));
                        }
                        let href = IoRingHandleRef {
                            kind: 0,
                            u: HandleUnion {
                                handle: self.handle.0,
                            },
                        };
                        let bref = IoRingBufferRef {
                            kind: 0,
                            u: BufferUnion {
                                address: arena.slot_mut(slot).cast(),
                            },
                        };
                        let hr = (api.build_read)(
                            self.ring,
                            href,
                            bref,
                            aligned_len as u32,
                            aligned_off,
                            slot,
                            0,
                        );
                        if hr < 0 {
                            return Err(AppError::Io(format!(
                                "BuildIoRingReadFile failed: 0x{hr:08x}"
                            )));
                        }
                    }
                    let mut submitted = 0u32;
                    let hr = (api.submit_ring)(
                        self.ring,
                        envelopes.len() as u32,
                        INFINITE,
                        &mut submitted,
                    );
                    if hr < 0 {
                        return Err(AppError::Io(format!("SubmitIoRing failed: 0x{hr:08x}")));
                    }
                    for _ in 0..envelopes.len() {
                        let mut cqe = IoRingCqe::default();
                        let pop_hr = (api.pop_cqe)(self.ring, &mut cqe);
                        if pop_hr < 0 || cqe.result_code < 0 {
                            return Err(AppError::Io(format!(
                                "IoRing CQE error: pop=0x{pop_hr:08x}, res=0x{:08x}",
                                cqe.result_code
                            )));
                        }
                    }
                }
                return Ok(());
            }
        }

        // Windows 10 Overlapped Direct-I/O fallback
        unsafe {
            let mut events = Vec::with_capacity(envelopes.len());
            let mut ovs = vec![OVERLAPPED::default(); envelopes.len()];
            for (slot, &(aligned_off, aligned_len)) in envelopes.iter().enumerate() {
                let evt = CreateEventW(None, true, false, None)
                    .map_err(|e| AppError::Io(format!("CreateEventW failed: {e}")))?;
                events.push(evt);
                ovs[slot].Anonymous.Anonymous.Offset = (aligned_off & 0xFFFF_FFFF) as u32;
                ovs[slot].Anonymous.Anonymous.OffsetHigh = (aligned_off >> 32) as u32;
                ovs[slot].hEvent = evt;
                let buf = std::slice::from_raw_parts_mut(arena.slot_mut(slot), aligned_len);
                let res = ReadFile(self.handle, Some(buf), None, Some(&mut ovs[slot]));
                if res.is_err() && GetLastError() != ERROR_IO_PENDING {
                    for h in events {
                        let _ = CloseHandle(h);
                    }
                    return Err(AppError::Io("Overlapped ReadFile failed".to_string()));
                }
            }
            let _ = WaitForMultipleObjects(&events, true, INFINITE);
            for h in events {
                let _ = CloseHandle(h);
            }
        }
        Ok(())
    }
}

impl Drop for WinDirectFile {
    fn drop(&mut self) {
        unsafe {
            if !self.ring.is_null() {
                if let Some(api) = load_kernel_api() {
                    let _ = (api.close_ring)(self.ring);
                }
            }
            let _ = CloseHandle(self.handle);
        }
    }
}

pub fn write_uncached_arena_file(path: &Path, total_bytes: usize) -> Result<(), AppError> {
    let wpath: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let chunk_len = 4 * 1024 * 1024;
    let mut arena = AlignedArena::allocate(chunk_len, 1)?;
    unsafe {
        let slice = std::slice::from_raw_parts_mut(arena.slot_mut(0), chunk_len);
        for (i, b) in slice.iter_mut().enumerate() {
            *b = ((i.wrapping_mul(131) ^ 0x5A) & 0xFF) as u8;
        }
        let h = CreateFileW(
            windows::core::PCWSTR(wpath.as_ptr()),
            GENERIC_WRITE.0,
            FILE_SHARE_READ,
            None,
            CREATE_ALWAYS,
            FILE_FLAG_NO_BUFFERING,
            None,
        )
        .map_err(|e| AppError::Io(format!("Uncached CreateFileW write failed: {e}")))?;
        let mut written_total = 0usize;
        while written_total < total_bytes {
            let n = (total_bytes - written_total).min(chunk_len);
            let mut wr = 0u32;
            let res = WriteFile(h, Some(&slice[..n]), Some(&mut wr), None);
            if res.is_err() {
                let _ = CloseHandle(h);
                return Err(AppError::Io("Uncached WriteFile failed".to_string()));
            }
            written_total += wr as usize;
        }
        let _ = CloseHandle(h);
    }
    Ok(())
}

pub fn measure_cold_mmap_sparse_read(
    path: &Path,
    offsets: &[u64],
    expert_bytes: usize,
) -> Result<u64, AppError> {
    let wpath: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let hf = CreateFileW(
            windows::core::PCWSTR(wpath.as_ptr()),
            GENERIC_READ.0,
            FILE_SHARE_READ,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .map_err(|e| AppError::Io(format!("mmap CreateFileW failed: {e}")))?;
        let map = CreateFileMappingW(hf, None, PAGE_READONLY, 0, 0, None).map_err(|e| {
            let _ = CloseHandle(hf);
            AppError::Io(format!("CreateFileMappingW failed: {e}"))
        })?;
        let view: MEMORY_MAPPED_VIEW_ADDRESS = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
        if view.Value.is_null() {
            let _ = CloseHandle(map);
            let _ = CloseHandle(hf);
            return Err(AppError::Io("MapViewOfFile returned null".to_string()));
        }
        let base = view.Value as *const u8;
        let mut checksum = 0u64;
        for &off in offsets {
            let mut pos = 0usize;
            while pos < expert_bytes {
                checksum = checksum.wrapping_add(*base.add(off as usize + pos) as u64);
                pos += 4096;
            }
        }
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(map);
        let _ = CloseHandle(hf);
        let _ = std::hint::black_box(checksum);
        let _ = null::<c_void>();
        let _ = compute_direct_io_sector_envelope(0, 0);
        Ok(checksum)
    }
}
