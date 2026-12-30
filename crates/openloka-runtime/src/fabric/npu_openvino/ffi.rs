//! Dynamic zero-build-dependency C-ABI loader for Intel OpenVINO (`openvino_c.dll` 2026.5+).
//! Prototypes match `openvino/include/openvino/c/*.h` verbatim.

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
use std::ptr::{null, null_mut};

use openloka_core::AppError;

pub const OV_OK: i32 = 0;
pub const OV_ELEM_F32: u32 = 4;
pub const OV_ELEM_I64: u32 = 10;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct OvDimension {
    pub min: i64,
    pub max: i64,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct OvPartialShape {
    pub rank: OvDimension,
    pub dims: *mut OvDimension,
}

impl Default for OvPartialShape {
    fn default() -> Self {
        Self {
            rank: OvDimension::default(),
            dims: null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct OvShape {
    pub rank: i64,
    pub dims: *mut i64,
}

impl Default for OvShape {
    fn default() -> Self {
        Self {
            rank: 0,
            dims: null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct OvProperty {
    pub key: *const c_char,
    pub value: *const c_void,
}

#[repr(C)]
pub struct OvAvailableDevices {
    pub devices: *mut *mut c_char,
    pub size: usize,
}

impl Default for OvAvailableDevices {
    fn default() -> Self {
        Self {
            devices: null_mut(),
            size: 0,
        }
    }
}

pub enum OvCoreOpaque {}
pub enum OvModelOpaque {}
pub enum OvCompiledModelOpaque {}
pub enum OvInferRequestOpaque {}
pub enum OvTensorOpaque {}

pub struct OpenVinoCApi {
    #[allow(dead_code)]
    module_handle: usize,
    pub get_error_info: unsafe extern "C" fn(i32) -> *const c_char,
    pub get_last_err_msg: unsafe extern "C" fn() -> *const c_char,
    pub core_create: unsafe extern "C" fn(*mut *mut OvCoreOpaque) -> i32,
    pub core_free: unsafe extern "C" fn(*mut OvCoreOpaque),
    pub core_set_properties:
        unsafe extern "C" fn(*const OvCoreOpaque, *const c_char, usize, *const OvProperty) -> i32,
    pub core_get_available_devices:
        unsafe extern "C" fn(*const OvCoreOpaque, *mut OvAvailableDevices) -> i32,
    pub available_devices_free: unsafe extern "C" fn(*mut OvAvailableDevices),
    #[cfg(windows)]
    pub core_read_model_unicode: unsafe extern "C" fn(
        *const OvCoreOpaque,
        *const u16,
        *const u16,
        *mut *mut OvModelOpaque,
    ) -> i32,
    pub core_read_model: unsafe extern "C" fn(
        *const OvCoreOpaque,
        *const c_char,
        *const c_char,
        *mut *mut OvModelOpaque,
    ) -> i32,
    pub model_free: unsafe extern "C" fn(*mut OvModelOpaque),
    pub model_inputs_size: unsafe extern "C" fn(*const OvModelOpaque, *mut usize) -> i32,
    pub model_reshape_by_port_indexes: unsafe extern "C" fn(
        *const OvModelOpaque,
        *const usize,
        *const OvPartialShape,
        usize,
    ) -> i32,
    pub partial_shape_create_static:
        unsafe extern "C" fn(i64, *const i64, *mut OvPartialShape) -> i32,
    pub partial_shape_free: unsafe extern "C" fn(*mut OvPartialShape),
    pub shape_create: unsafe extern "C" fn(i64, *const i64, *mut OvShape) -> i32,
    pub shape_free: unsafe extern "C" fn(*mut OvShape) -> i32,
    pub core_compile_model_props: unsafe extern "C" fn(
        *const OvCoreOpaque,
        *const OvModelOpaque,
        *const c_char,
        usize,
        *const OvProperty,
        *mut *mut OvCompiledModelOpaque,
    ) -> i32,
    pub compiled_model_free: unsafe extern "C" fn(*mut OvCompiledModelOpaque),
    pub compiled_model_create_infer_request: unsafe extern "C" fn(
        *const OvCompiledModelOpaque,
        *mut *mut OvInferRequestOpaque,
    ) -> i32,
    pub infer_request_free: unsafe extern "C" fn(*mut OvInferRequestOpaque),
    pub infer_request_set_input_tensor_by_index:
        unsafe extern "C" fn(*mut OvInferRequestOpaque, usize, *const OvTensorOpaque) -> i32,
    pub infer_request_infer: unsafe extern "C" fn(*mut OvInferRequestOpaque) -> i32,
    pub infer_request_get_output_tensor_by_index: unsafe extern "C" fn(
        *const OvInferRequestOpaque,
        usize,
        *mut *mut OvTensorOpaque,
    ) -> i32,
    pub tensor_create_from_host_ptr:
        unsafe extern "C" fn(u32, OvShape, *mut c_void, *mut *mut OvTensorOpaque) -> i32,
    pub tensor_get_shape: unsafe extern "C" fn(*const OvTensorOpaque, *mut OvShape) -> i32,
    pub tensor_get_size: unsafe extern "C" fn(*const OvTensorOpaque, *mut usize) -> i32,
    pub tensor_data: unsafe extern "C" fn(*const OvTensorOpaque, *mut *mut c_void) -> i32,
    pub tensor_free: unsafe extern "C" fn(*mut OvTensorOpaque),
}

unsafe impl Send for OpenVinoCApi {}
unsafe impl Sync for OpenVinoCApi {}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(lpLibFileName: *const u16, hFile: *mut c_void, dwFlags: u32) -> *mut c_void;
    fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *const c_void;
    fn GetLastError() -> u32;
}

impl OpenVinoCApi {
    #[cfg(windows)]
    #[allow(clippy::missing_transmute_annotations)]
    pub fn load_from_dir(runtime_dir: &Path) -> Result<Self, AppError> {
        use std::os::windows::ffi::OsStrExt;
        let dll_path = runtime_dir.join("openvino_c.dll");
        if !dll_path.exists() {
            return Err(AppError::EngineNotFound(format!(
                "openvino_c.dll not found in {}",
                runtime_dir.display()
            )));
        }
        let wide: Vec<u16> = dll_path.as_os_str().encode_wide().chain(Some(0)).collect();
        // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR (0x100) | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS (0x1000)
        let handle = unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), 0x0000_1100) };
        if handle.is_null() {
            let err = unsafe { GetLastError() };
            return Err(AppError::EngineStartFailed(format!(
                "LoadLibraryExW(openvino_c.dll) failed with Win32 error {err}"
            )));
        }
        let resolve = |sym: &[u8]| -> Result<*const c_void, AppError> {
            let p = unsafe { GetProcAddress(handle, sym.as_ptr()) };
            if p.is_null() {
                let name = String::from_utf8_lossy(&sym[..sym.len().saturating_sub(1)]);
                Err(AppError::EngineStartFailed(format!(
                    "Missing OpenVINO C symbol '{name}'"
                )))
            } else {
                Ok(p)
            }
        };

        unsafe {
            Ok(Self {
                module_handle: handle as usize,
                get_error_info: std::mem::transmute(resolve(b"ov_get_error_info\0")?),
                get_last_err_msg: std::mem::transmute(resolve(b"ov_get_last_err_msg\0")?),
                core_create: std::mem::transmute(resolve(b"ov_core_create\0")?),
                core_free: std::mem::transmute(resolve(b"ov_core_free\0")?),
                core_set_properties: std::mem::transmute(resolve(b"ov_core_set_properties\0")?),
                core_get_available_devices: std::mem::transmute(resolve(
                    b"ov_core_get_available_devices\0",
                )?),
                available_devices_free: std::mem::transmute(resolve(
                    b"ov_available_devices_free\0",
                )?),
                core_read_model_unicode: std::mem::transmute(resolve(
                    b"ov_core_read_model_unicode\0",
                )?),
                core_read_model: std::mem::transmute(resolve(b"ov_core_read_model\0")?),
                model_free: std::mem::transmute(resolve(b"ov_model_free\0")?),
                model_inputs_size: std::mem::transmute(resolve(b"ov_model_inputs_size\0")?),
                model_reshape_by_port_indexes: std::mem::transmute(resolve(
                    b"ov_model_reshape_by_port_indexes\0",
                )?),
                partial_shape_create_static: std::mem::transmute(resolve(
                    b"ov_partial_shape_create_static\0",
                )?),
                partial_shape_free: std::mem::transmute(resolve(b"ov_partial_shape_free\0")?),
                shape_create: std::mem::transmute(resolve(b"ov_shape_create\0")?),
                shape_free: std::mem::transmute(resolve(b"ov_shape_free\0")?),
                core_compile_model_props: std::mem::transmute(resolve(
                    b"ov_core_compile_model_props\0",
                )?),
                compiled_model_free: std::mem::transmute(resolve(b"ov_compiled_model_free\0")?),
                compiled_model_create_infer_request: std::mem::transmute(resolve(
                    b"ov_compiled_model_create_infer_request\0",
                )?),
                infer_request_free: std::mem::transmute(resolve(b"ov_infer_request_free\0")?),
                infer_request_set_input_tensor_by_index: std::mem::transmute(resolve(
                    b"ov_infer_request_set_input_tensor_by_index\0",
                )?),
                infer_request_infer: std::mem::transmute(resolve(b"ov_infer_request_infer\0")?),
                infer_request_get_output_tensor_by_index: std::mem::transmute(resolve(
                    b"ov_infer_request_get_output_tensor_by_index\0",
                )?),
                tensor_create_from_host_ptr: std::mem::transmute(resolve(
                    b"ov_tensor_create_from_host_ptr\0",
                )?),
                tensor_get_shape: std::mem::transmute(resolve(b"ov_tensor_get_shape\0")?),
                tensor_get_size: std::mem::transmute(resolve(b"ov_tensor_get_size\0")?),
                tensor_data: std::mem::transmute(resolve(b"ov_tensor_data\0")?),
                tensor_free: std::mem::transmute(resolve(b"ov_tensor_free\0")?),
            })
        }
    }

    #[cfg(not(windows))]
    pub fn load_from_dir(_runtime_dir: &Path) -> Result<Self, AppError> {
        Err(AppError::EngineNotFound(
            "Intel NPU OpenVINO runtime plugin currently targets Windows AI PCs".to_string(),
        ))
    }

    pub fn check(&self, status: i32, ctx: &str) -> Result<(), AppError> {
        if status == OV_OK {
            return Ok(());
        }
        let detail = unsafe {
            let last = (self.get_last_err_msg)();
            if !last.is_null() {
                CStr::from_ptr(last).to_string_lossy().into_owned()
            } else {
                let info = (self.get_error_info)(status);
                if !info.is_null() {
                    CStr::from_ptr(info).to_string_lossy().into_owned()
                } else {
                    format!("ov_status={status}")
                }
            }
        };
        Err(AppError::EngineStartFailed(format!(
            "OpenVINO NPU error ({ctx}): {detail}"
        )))
    }

    pub(super) fn read_model_file(
        &self,
        core: *const OvCoreOpaque,
        model_path: &Path,
    ) -> Result<*mut OvModelOpaque, AppError> {
        let mut model: *mut OvModelOpaque = null_mut();
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            let wide: Vec<u16> = model_path
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect();
            let st = unsafe { (self.core_read_model_unicode)(core, wide.as_ptr(), null(), &mut model) };
            self.check(st, "ov_core_read_model_unicode")?;
        }
        #[cfg(not(windows))]
        {
            let cpath = CString::new(model_path.to_string_lossy().as_bytes())
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?;
            let st = unsafe { (self.core_read_model)(core, cpath.as_ptr(), null(), &mut model) };
            self.check(st, "ov_core_read_model")?;
        }
        Ok(model)
    }

    pub(super) fn list_devices(&self, core: *const OvCoreOpaque) -> Vec<String> {
        let mut devs = OvAvailableDevices::default();
        let st = unsafe { (self.core_get_available_devices)(core, &mut devs) };
        if st != OV_OK {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(devs.size);
        unsafe {
            for i in 0..devs.size {
                let p = *devs.devices.add(i);
                if !p.is_null() {
                    out.push(CStr::from_ptr(p).to_string_lossy().into_owned());
                }
            }
            (self.available_devices_free)(&mut devs);
        }
        out
    }

    pub(super) fn set_cache_dir(&self, core: *const OvCoreOpaque, cache_dir: &Path) -> Result<(), AppError> {
        let key = CString::new("CACHE_DIR").unwrap();
        let val = CString::new(cache_dir.to_string_lossy().as_bytes())
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?;
        let dev = CString::new("NPU").unwrap();
        let prop = OvProperty {
            key: key.as_ptr(),
            value: val.as_ptr() as *const c_void,
        };
        let st = unsafe { (self.core_set_properties)(core, dev.as_ptr(), 1, &prop) };
        self.check(st, "set CACHE_DIR on NPU")
    }
}
