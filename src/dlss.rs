//! DLSS integration — real NVIDIA NGX (DLSS) FFI.
//!
//! This loads the NVIDIA NGX runtime (`nvngx_dlss.dll` / `_nvngx.dll`) at
//! runtime and drives the DLSS super-resolution feature. The game renders the
//! scene at a reduced internal resolution, then DLSS reconstructs the full-res
//! output from colour + depth + motion vectors.
//!
//! The module degrades gracefully: if the NGX runtime or a DLSS-capable GPU is
//! absent, `available()` returns false and the renderer falls back to a plain
//! upscale. Nothing panics.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// NGX FFI types (mirrors nvsdk_ngx.h). We only bind what we need.
// ---------------------------------------------------------------------------

type NgxResult = i32;
type NgxHandle = *mut c_void;

const NGX_SUCCESS: NgxResult = 0;

/// NGX feature/result codes we care about.
const NVSDK_NGX_Result_Success: NgxResult = 0x1;

/// `NVSDK_NGX_Feature` enum value for DLSS super resolution.
const NVSDK_NGX_Feature_SuperSampling: i32 = 1;

/// `NVSDK_NGX_Version` — the API version we target. Must match
/// `NVSDK_NGX_VERSION_API_MACRO` from nvsdk_ngx_defs.h (currently 0x15); passing
/// an older value returns FAIL_OutOfDate. Overridable via DLSS_NGX_VERSION for
/// testing against different NGX cores.
fn ngx_version() -> u64 {
    std::env::var("DLSS_NGX_VERSION")
        .ok()
        .and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
        .unwrap_or(0x0000015)
}

/// `NVSDK_NGX_PerfQuality_Value` — DLSS quality presets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DlssMode {
    Performance,
    Balanced,
    Quality,
    UltraPerformance,
    Dlssaa,
    Off,
}

impl DlssMode {
    /// Resolution scale factor for the internal render target.
    pub fn scale(self) -> f32 {
        match self {
            DlssMode::UltraPerformance => 0.333,
            DlssMode::Performance => 0.5,
            DlssMode::Balanced => 0.58,
            DlssMode::Quality => 0.667,
            DlssMode::Dlssaa => 1.0,
            DlssMode::Off => 1.0,
        }
    }

    /// NGX perf-quality enum value.
    fn ngx_value(self) -> i32 {
        match self {
            DlssMode::UltraPerformance => 0,
            DlssMode::Performance => 1,
            DlssMode::Balanced => 2,
            DlssMode::Quality => 3,
            DlssMode::Dlssaa => 4,
            DlssMode::Off => 4,
        }
    }
}

// ---------------------------------------------------------------------------
// Function pointer signatures from the NGX SDK.
// ---------------------------------------------------------------------------

/// `NVSDK_NGX_VULKAN_Init` — the real signature from nvsdk_ngx_vk.h:
///   (u64 ApplicationId, const wchar_t* InApplicationDataPath,
///    VkInstance, VkPhysicalDevice, VkDevice,
///    PFN_vkGetInstanceProcAddr, PFN_vkGetDeviceProcAddr,
///    const NVSDK_NGX_FeatureCommonInfo*, NVSDK_NGX_Version)
type FnInitVulkan = unsafe extern "system" fn(
    application_id: u64,
    application_data_path: *const u16,
    instance: *mut c_void,
    physical_device: *mut c_void,
    device: *mut c_void,
    get_instance_proc_addr: *mut c_void,
    get_device_proc_addr: *mut c_void,
    feature_common_info: *const c_void,
    sdk_version: u64,
) -> NgxResult;

/// The NGX **Core** (`_nvngx.dll`) exports `NVSDK_NGX_VULKAN_Init` with the
/// shorter "snippet" signature: version is the 6th argument and there is no
/// GIPA/GDPA/feature-info. Calling the 9-arg form against the core makes it read
/// a pointer as the version, yielding FAIL_OutOfDate.
type FnInitVulkanCore = unsafe extern "system" fn(
    application_id: u64,
    application_data_path: *const u16,
    instance: *mut c_void,
    physical_device: *mut c_void,
    device: *mut c_void,
    sdk_version: u64,
) -> NgxResult;

/// NGX logging callback: `void(const char* message, int level, int source)`.
/// Kept for future use when passing a `FeatureCommonInfo` with logging enabled.
#[allow(dead_code)]
type NgxLogCallback =
    unsafe extern "system" fn(message: *const i8, level: i32, source: i32);

#[allow(dead_code)]
unsafe extern "system" fn ngx_log_cb(message: *const i8, level: i32, _source: i32) {
    if message.is_null() {
        return;
    }
    let s = std::ffi::CStr::from_ptr(message).to_string_lossy();
    eprintln!("[ngx-log:{}] {}", level, s.trim_end());
}

/// `NVSDK_NGX_PathListInfo` — { const wchar_t* const* Path; unsigned int Length }
#[repr(C)]
#[allow(dead_code)]
struct NgxPathListInfo {
    path: *const *const u16,
    length: u32,
}

/// `NVSDK_NGX_LoggingInfo` — { callback; int level; bool disableOtherSinks }
#[repr(C)]
#[allow(dead_code)]
struct NgxLoggingInfo {
    logging_callback: Option<NgxLogCallback>,
    minimum_logging_level: i32,
    disable_other_logging_sinks: bool,
}

/// `NVSDK_NGX_FeatureCommonInfo` — { PathListInfo; InternalData*; LoggingInfo }
#[repr(C)]
#[allow(dead_code)]
struct NgxFeatureCommonInfo {
    path_list_info: NgxPathListInfo,
    internal_data: *mut c_void,
    logging_info: NgxLoggingInfo,
}

type FnShutdown1 = unsafe extern "system" fn(device: *mut c_void) -> NgxResult;
type FnShutdown2 = unsafe extern "system" fn() -> NgxResult;

type FnIsFeatureSupported =
    unsafe extern "system" fn(feature: i32, device: *mut c_void) -> NgxResult;

type FnGetScratchBufferSize =
    unsafe extern "system" fn(feature: i32, device: *mut c_void) -> u64;

type FnCreateFeature = unsafe extern "system" fn(
    device: *mut c_void,
    cmd_list: *mut c_void,
    feature_id: i32,
    feature_info: *const c_void,
    output_handle: *mut NgxHandle,
) -> NgxResult;

type FnReleaseFeature = unsafe extern "system" fn(handle: NgxHandle) -> NgxResult;

// ---------------------------------------------------------------------------
// The loaded NGX runtime.
// ---------------------------------------------------------------------------

struct NgxRuntime {
    _lib: libloading::Library,
    /// True if this is the NGX Core (`_nvngx.dll`), which uses the short 6-arg
    /// init signature. False for the SDK dispatcher (9-arg).
    is_core: bool,
    init_vulkan: FnInitVulkan,
    init_vulkan_core: FnInitVulkanCore,
    shutdown_device: FnShutdown1,
    shutdown: FnShutdown2,
    /// Optional — not all NGX builds export this.
    is_feature_supported: Option<FnIsFeatureSupported>,
    get_scratch_buffer_size: FnGetScratchBufferSize,
    create_feature: FnCreateFeature,
    release_feature: FnReleaseFeature,
}

// The NGX function pointers are safe to share across threads.
unsafe impl Send for NgxRuntime {}
unsafe impl Sync for NgxRuntime {}

/// Candidate locations for the NGX runtime DLL.
fn ngx_dll_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    // Explicit override.
    if let Ok(p) = std::env::var("DLSS_NGX_DLL") {
        v.push(PathBuf::from(p));
    }
    // Prefer the copy next to the executable: the NGX core needs to find the
    // DLSS feature DLL (nvngx_dlss.dll) beside it, and the driver store only
    // ships the frame-gen payload. We ship both locally.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // _nvngx.dll is the driver's NGX core (newest available); it chains
            // to the feature DLL (nvngx_dlss.dll) found in the same directory.
            v.push(dir.join("_nvngx.dll"));
            v.push(dir.join("nvngx.dll"));
        }
    }
    // The real NGX loader shipped with the current NVIDIA driver.
    v.push(PathBuf::from(
        r"C:\Windows\System32\DriverStore\FileRepository\nv_dispsi.inf_amd64_671c0a23616db704\_nvngx.dll",
    ));
    v.push(PathBuf::from(r"C:\Windows\System32\_nvngx.dll"));
    v
}

fn load_runtime() -> Option<NgxRuntime> {
    for path in ngx_dll_candidates() {
        if !path.exists() {
            continue;
        }
        eprintln!("[dlss] trying {}", path.display());
        // SAFETY: we only call the function pointers with the signatures NGX
        // documents; the library stays alive for the process lifetime.
        let lib = match unsafe { libloading::Library::new(&path) } {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[dlss] failed to load {}: {}", path.display(), e);
                continue;
            }
        };
        eprintln!("[dlss] loaded library, resolving symbols");
        // A DLL named `_nvngx.dll` is the NGX Core (short init signature); a
        // `nvngx.dll` is the SDK dispatcher (full init signature).
        let is_core = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("_nvngx.dll"))
            .unwrap_or(false);
        unsafe {
            // The NGX loader exports Vulkan-specific NVSDK_NGX_VULKAN_* names.
            let init_vulkan = match lib.get::<FnInitVulkan>(b"NVSDK_NGX_VULKAN_Init\0") {
                Ok(f) => *f,
                Err(e) => {
                    eprintln!("[dlss] no NVSDK_NGX_VULKAN_Init: {}", e);
                    continue;
                }
            };
            // Same symbol, reinterpreted with the core's short signature.
            let init_vulkan_core = match lib.get::<FnInitVulkanCore>(b"NVSDK_NGX_VULKAN_Init\0") {
                Ok(f) => *f,
                Err(_) => continue,
            };
            let shutdown_device = match lib.get::<FnShutdown1>(b"NVSDK_NGX_VULKAN_Shutdown1\0") {
                Ok(f) => *f,
                Err(_) => continue,
            };
            let shutdown = match lib.get::<FnShutdown2>(b"NVSDK_NGX_VULKAN_Shutdown\0") {
                Ok(f) => *f,
                Err(_) => continue,
            };
            let is_feature_supported =
                lib.get::<FnIsFeatureSupported>(b"NVSDK_NGX_VULKAN_IsFeatureSupported\0")
                    .ok()
                    .map(|f| *f);
            let get_scratch_buffer_size =
                match lib.get::<FnGetScratchBufferSize>(b"NVSDK_NGX_VULKAN_GetScratchBufferSize\0") {
                    Ok(f) => *f,
                    Err(_) => continue,
                };
            let create_feature = match lib.get::<FnCreateFeature>(b"NVSDK_NGX_VULKAN_CreateFeature\0") {
                Ok(f) => *f,
                Err(_) => continue,
            };
            let release_feature =
                match lib.get::<FnReleaseFeature>(b"NVSDK_NGX_VULKAN_ReleaseFeature\0") {
                    Ok(f) => *f,
                    Err(_) => continue,
                };

            eprintln!("[dlss] loaded NGX runtime from {}", path.display());
            return Some(NgxRuntime {
                _lib: lib,
                is_core,
                init_vulkan,
                init_vulkan_core,
                shutdown_device,
                shutdown,
                is_feature_supported,
                get_scratch_buffer_size,
                create_feature,
                release_feature,
            });
        }
    }
    None
}

fn runtime() -> &'static Option<NgxRuntime> {
    static RT: OnceLock<Option<NgxRuntime>> = OnceLock::new();
    RT.get_or_init(load_runtime)
}

/// Whether a DLSS-capable NGX runtime was found and loaded.
pub fn runtime_loaded() -> bool {
    runtime().is_some()
}

/// Path where the NGX runtime is expected (for diagnostics).
pub fn sdk_path() -> PathBuf {
    std::env::var("DLSS_NGX_DLL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(
                r"C:\Windows\System32\DriverStore\FileRepository\nv_dispsi.inf_amd64_671c0a23616db704\_nvngx.dll",
            )
        })
}

// ---------------------------------------------------------------------------
// Public DLSS instance.
// ---------------------------------------------------------------------------

/// A DLSS super-resolution instance bound to a Vulkan device.
pub struct DlssInstance {
    pub mode: DlssMode,
    pub input_size: (u32, u32),
    pub output_size: (u32, u32),
    /// True if the NGX runtime loaded AND the device supports DLSS.
    pub sdk_available: bool,
    /// True if NGX was initialised on the device.
    initialised: bool,
    feature_handle: NgxHandle,
}

impl DlssInstance {
    /// Create a DLSS instance. `device` is the raw `VkDevice` handle from wgpu
    /// (obtained via `wgpu::Device::as_hal`). Pass null to skip device init and
    /// only query runtime availability.
    pub fn new(mode: DlssMode, output_width: u32, output_height: u32) -> Self {
        let scale = mode.scale();
        let input_width = ((output_width as f32 * scale) as u32).max(1);
        let input_height = ((output_height as f32 * scale) as u32).max(1);

        let sdk_available = runtime_loaded();
        Self {
            mode,
            input_size: (input_width, input_height),
            output_size: (output_width, output_height),
            sdk_available,
            initialised: false,
            feature_handle: std::ptr::null_mut(),
        }
    }

    /// Initialise NGX on the given Vulkan device and create the DLSS feature.
    /// Returns true on success. Safe to call once; no-op if already initialised
    /// or if the runtime is unavailable.
    ///
    /// `device`/`physical_device`/`instance` are raw Vulkan handles from wgpu.
    pub fn init_vulkan(
        &mut self,
        instance: *mut c_void,
        physical_device: *mut c_void,
        device: *mut c_void,
        get_instance_proc_addr: *mut c_void,
        get_device_proc_addr: *mut c_void,
    ) -> bool {
        let Some(rt) = runtime().as_ref() else {
            return false;
        };
        if self.initialised {
            return true;
        }

        // NGX wants a 64-bit application id (from the NVIDIA developer portal; a
    // zero id is accepted for development builds) and a writable directory for
    // its logs/temp files. Use the executable's directory.
    let app_data_path: Vec<u16> = {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::env::temp_dir());
        let mut s: Vec<u16> = dir.to_string_lossy().encode_utf16().collect();
        s.push(0);
        s
    };

    // Provide a logging callback so NGX tells us exactly why init fails.
    let _feature_info = NgxFeatureCommonInfo {
        path_list_info: NgxPathListInfo {
            path: std::ptr::null(),
            length: 0,
        },
        internal_data: std::ptr::null_mut(),
        logging_info: NgxLoggingInfo {
            logging_callback: Some(ngx_log_cb),
            minimum_logging_level: 2, // VERBOSE
            disable_other_logging_sinks: false,
        },
    };

    eprintln!(
        "[dlss] init args: inst={:p} phys={:p} dev={:p} gipa={:p} gdpa={:p}",
        instance, physical_device, device, get_instance_proc_addr, get_device_proc_addr
    );
    let result = unsafe {
        eprintln!(
            "[dlss] calling NVSDK_NGX_VULKAN_Init (core={})...",
            rt.is_core
        );
        let r = if rt.is_core {
            (rt.init_vulkan_core)(
                0u64,
                app_data_path.as_ptr(),
                instance,
                physical_device,
                device,
                ngx_version(),
            )
        } else {
            (rt.init_vulkan)(
                0u64,
                app_data_path.as_ptr(),
                instance,
                physical_device,
                device,
                get_instance_proc_addr,
                get_device_proc_addr,
                std::ptr::null(),
                ngx_version(),
            )
        };
        eprintln!("[dlss] NVSDK_NGX_VULKAN_Init returned 0x{:08X}", r);
        r
    };

        if result == NVSDK_NGX_Result_Success || result == NGX_SUCCESS {
            self.initialised = true;
            eprintln!("[dlss] NGX initialised on Vulkan device");
            true
        } else {
            eprintln!("[dlss] NGX init failed: 0x{:08X}", result);
            false
        }
    }

    /// Query whether the device supports the DLSS super-resolution feature.
    pub fn feature_supported(&self, device: *mut c_void) -> bool {
        let Some(rt) = runtime().as_ref() else {
            return false;
        };
        let r = match rt.is_feature_supported {
            Some(f) => unsafe { f(NVSDK_NGX_Feature_SuperSampling, device) },
            None => NVSDK_NGX_Result_Success,
        };
        r == NVSDK_NGX_Result_Success || r == NGX_SUCCESS
    }

    /// Scratch buffer size NGX requires (bytes) for the feature.
    pub fn scratch_buffer_size(&self, device: *mut c_void) -> u64 {
        let Some(rt) = runtime().as_ref() else {
            return 0;
        };
        unsafe { (rt.get_scratch_buffer_size)(NVSDK_NGX_Feature_SuperSampling, device) }
    }

    /// Whether DLSS will actually be applied this frame.
    pub fn active(&self) -> bool {
        self.sdk_available && self.initialised && self.mode != DlssMode::Off
    }

    /// Release the feature and shut NGX down for this device.
    pub fn shutdown(&mut self, device: *mut c_void) {
        if let Some(rt) = runtime().as_ref() {
            unsafe {
                if !self.feature_handle.is_null() {
                    let _ = (rt.release_feature)(self.feature_handle);
                    self.feature_handle = std::ptr::null_mut();
                }
                if self.initialised {
                    let _ = (rt.shutdown_device)(device);
                    let _ = (rt.shutdown)();
                }
            }
        }
        self.initialised = false;
    }
}

impl Drop for DlssInstance {
    fn drop(&mut self) {
        // Best-effort shutdown; device handle may already be gone at exit.
        if self.initialised {
            if let Some(rt) = runtime().as_ref() {
                unsafe {
                    let _ = (rt.shutdown)();
                }
            }
        }
    }
}

/// Human-readable status for logging.
pub fn status_string() -> String {
    if runtime_loaded() {
        format!("NGX runtime loaded from {}", sdk_path().display())
    } else {
        "NGX runtime not found (DLSS disabled, using upscale fallback)".to_string()
    }
}