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
    crate::world::env_var("DLSS_NGX_VERSION")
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

    /// NGX perf-quality enum value (NVSDK_NGX_PerfQuality_Value).
    fn ngx_value(self) -> i32 {
        match self {
            DlssMode::Performance => 0,
            DlssMode::Balanced => 1,
            DlssMode::Quality => 2,
            DlssMode::UltraPerformance => 3,
            DlssMode::Dlssaa => 5,
            DlssMode::Off => 2,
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

/// `NVSDK_NGX_VULKAN_Init_Ext2` — the core's extended init that also takes the
/// Vulkan loader function pointers and a parameter block. The core needs
/// `vkGetInstanceProcAddr`/`vkGetDeviceProcAddr` to set up Vulkan dispatch for
/// the DLSS snippet; without them the snippet fails to initialise and
/// `CreateFeature` returns `FAIL_UnableToInitializeFeature` (0xBAD0000B).
type FnInitVulkanCoreExt2 = unsafe extern "system" fn(
    application_id: u64,
    application_data_path: *const u16,
    instance: *mut c_void,
    physical_device: *mut c_void,
    device: *mut c_void,
    get_instance_proc_addr: *mut c_void,
    get_device_proc_addr: *mut c_void,
    sdk_version: u64,
    parameters: *mut c_void,
) -> NgxResult;

/// `NVSDK_NGX_VULKAN_Init_ProjectID` — initialise NGX using a project ID
/// instead of an NVIDIA-issued application ID. This is the documented path for
/// applications that do not have an app ID from NVIDIA. The current DLSS
/// snippet carries the `REQUIRE_CMSID` flag, which rejects `ApplicationId = 0`
/// ("Invalid app id was passed in"), so this is required for DLSS to load.
///
/// The NGX **Core** also exports `NVSDK_NGX_VULKAN_Init_ProjectID_Ext` with the
/// full SDK signature including the Vulkan loader entry points:
///   (const char* InProjectId, NVSDK_NGX_EngineType InEngineType,
///    const char* InEngineVersion, const wchar_t* InApplicationDataPath,
///    VkInstance, VkPhysicalDevice, VkDevice,
///    PFN_vkGetInstanceProcAddr, PFN_vkGetDeviceProcAddr, NVSDK_NGX_Version)
type FnInitVulkanProjectIdExt = unsafe extern "system" fn(
    project_id: *const i8,
    engine_type: i32,
    engine_version: *const i8,
    application_data_path: *const u16,
    instance: *mut c_void,
    physical_device: *mut c_void,
    device: *mut c_void,
    get_instance_proc_addr: *mut c_void,
    get_device_proc_addr: *mut c_void,
    sdk_version: u64,
) -> NgxResult;

/// The short "snippet-host" ProjectID variant (no GIPA/GDPA).
type FnInitVulkanProjectId = unsafe extern "system" fn(
    project_id: *const i8,
    engine_type: i32,
    engine_version: *const i8,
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

/// `NVSDK_NGX_VULKAN_RequiredExtensions(unsigned* instanceCount,
/// const char*** instanceExtensions, unsigned* deviceCount,
/// const char*** deviceExtensions)`.
type FnRequiredExtensions = unsafe extern "system" fn(
    instance_count: *mut u32,
    instance_exts: *mut *const *const i8,
    device_count: *mut u32,
    device_exts: *mut *const *const i8,
) -> NgxResult;

type FnIsFeatureSupported =
    unsafe extern "system" fn(feature: i32, device: *mut c_void) -> NgxResult;

type FnGetScratchBufferSize =
    unsafe extern "system" fn(feature: i32, device: *mut c_void) -> u64;

type FnCreateFeature = unsafe extern "system" fn(
    cmd_list: *mut c_void,
    feature_id: i32,
    feature_info: *mut c_void,
    output_handle: *mut NgxHandle,
) -> NgxResult;

type FnReleaseFeature = unsafe extern "system" fn(handle: NgxHandle) -> NgxResult;

// --- Parameter API (NVSDK_NGX_Parameter_*) --------------------------------
// NGX exposes a generic key/value parameter object. The Set/Get methods are
// **C++ virtual methods on the NVSDK_NGX_Parameter vtable**, not exported
// functions, so we call them through the vtable. On Windows (MSVC) the SDK's
// overload groups are laid out in REVERSE declaration order, so the vtable is:
//   0: Set(const char*, void*)      (S_P)
//   1: Set(const char*, ID3D12Resource*)
//   2: Set(const char*, ID3D11Resource*)
//   3: Set(const char*, int)        (S_I)
//   4: Set(const char*, u32)        (S_U32)
//   5: Set(const char*, double)
//   6: Set(const char*, float)      (S_F)
//   7: Set(const char*, u64)
//   8..15: Get overloads (same order), 16: Reset.
// (Confirmed against NVIDIA's own NGX-using code.)
type FnGetCapabilityParameters =
    unsafe extern "system" fn(out_params: *mut *mut c_void) -> NgxResult;
type FnAllocateParameters = unsafe extern "system" fn(out_params: *mut *mut c_void) -> NgxResult;
type FnDestroyParameters = unsafe extern "system" fn(params: *mut c_void) -> NgxResult;

/// A C++ virtual method on the parameter object: `void(const char*, T)`.
type VtableSetI = unsafe extern "system" fn(this: *mut c_void, name: *const i8, value: i32);
type VtableSetUI = unsafe extern "system" fn(this: *mut c_void, name: *const i8, value: u32);
type VtableSetF = unsafe extern "system" fn(this: *mut c_void, name: *const i8, value: f32);
type VtableSetPtr = unsafe extern "system" fn(this: *mut c_void, name: *const i8, value: *mut c_void);

/// Call a vtable method at `index` on the parameter object `params`.
unsafe fn param_vtable_fn<T>(params: *mut c_void, index: usize) -> T {
    // The object begins with a pointer to its vtable.
    let vtable = *(params as *const *const usize);
    let fn_ptr = *vtable.add(index);
    std::mem::transmute_copy(&fn_ptr)
}

unsafe fn param_set_ui(params: *mut c_void, name: *const i8, value: u32) {
    let f: VtableSetUI = param_vtable_fn(params, 4);
    f(params, name, value);
}
unsafe fn param_set_i(params: *mut c_void, name: *const i8, value: i32) {
    let f: VtableSetI = param_vtable_fn(params, 3);
    f(params, name, value);
}
unsafe fn param_set_f(params: *mut c_void, name: *const i8, value: f32) {
    let f: VtableSetF = param_vtable_fn(params, 6);
    f(params, name, value);
}
unsafe fn param_set_ptr(params: *mut c_void, name: *const i8, value: *mut c_void) {
    let f: VtableSetPtr = param_vtable_fn(params, 0);
    f(params, name, value);
}

/// `NVSDK_NGX_VULKAN_CreateFeature1(VkDevice, VkCommandBuffer, NVSDK_NGX_Feature,
/// NVSDK_NGX_Parameter*, NVSDK_NGX_Handle**)` — the device-taking variant.
type FnCreateFeature1Dev = unsafe extern "system" fn(
    device: *mut c_void,
    cmd_list: *mut c_void,
    feature_id: i32,
    params: *mut c_void,
    out_handle: *mut NgxHandle,
) -> NgxResult;

/// `NVSDK_NGX_Parameter_GetUI` vtable slot (8..15 are Get overloads, same
/// reverse order as Set; u32 Get is slot 12).
type VtableGetUI =
    unsafe extern "system" fn(this: *const c_void, name: *const i8, out: *mut u32) -> NgxResult;

#[allow(dead_code)]
unsafe fn param_get_ui(params: *mut c_void, name: *const i8, out: *mut u32) -> NgxResult {
    let f: VtableGetUI = param_vtable_fn(params, 12);
    f(params, name, out)
}

/// `NVSDK_NGX_Resource_VK` — an image view resource (from nvsdk_ngx_vk.h). NGX
/// takes these by pointer for the Color/Depth/MotionVectors/Output parameters.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkImageSubresourceRange {
    pub aspect_mask: u32,
    pub base_mip_level: u32,
    pub level_count: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NgxResourceVk {
    // union { img { view, image, range, format, width, height }, buf {..} }
    pub view: u64,
    pub image: u64,
    pub range: VkImageSubresourceRange,
    pub format: i32,
    pub width: u32,
    pub height: u32,
    pub rtype: i32, // 0 = image view, 1 = buffer
    pub rw: u8,     // bool
    pub _pad: [u8; 3],
}

impl NgxResourceVk {
    pub fn image(view: u64, image: u64, format: i32, width: u32, height: u32, rw: bool) -> Self {
        Self {
            view,
            image,
            range: VkImageSubresourceRange {
                aspect_mask: 0x1, // VK_IMAGE_ASPECT_COLOR_BIT
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            },
            format,
            width,
            height,
            rtype: 0,
            rw: if rw { 1 } else { 0 },
            _pad: [0; 3],
        }
    }
}

/// `NVSDK_NGX_VULKAN_EvaluateFeature(VkCommandBuffer, const NVSDK_NGX_Handle*,
/// const NVSDK_NGX_Parameter*, PFN_NVSDK_NGX_ProgressCallback)`.
type FnEvaluateFeature = unsafe extern "system" fn(
    cmd_list: *mut c_void,
    handle: *const c_void,
    params: *mut c_void,
    callback: *mut c_void,
) -> NgxResult;

// ---------------------------------------------------------------------------
// The loaded NGX runtime.
// ---------------------------------------------------------------------------

struct NgxRuntime {
    #[cfg(not(target_arch = "wasm32"))]
    _lib: libloading::Library,
    #[cfg(target_arch = "wasm32")]
    _lib: (),
    /// True if this is the NGX Core (`_nvngx.dll`), which uses the short 6-arg
    /// init signature. False for the SDK dispatcher (9-arg).
    is_core: bool,
    init_vulkan: FnInitVulkan,
    init_vulkan_core: FnInitVulkanCore,
    init_vulkan_core_ext2: Option<FnInitVulkanCoreExt2>,
    init_vulkan_project_id: Option<FnInitVulkanProjectId>,
    init_vulkan_project_id_ext: Option<FnInitVulkanProjectIdExt>,
    shutdown_device: FnShutdown1,
    shutdown: FnShutdown2,
    /// Optional — not all NGX builds export this.
    is_feature_supported: Option<FnIsFeatureSupported>,
    get_scratch_buffer_size: FnGetScratchBufferSize,
    create_feature: FnCreateFeature,
    create_feature1: Option<FnCreateFeature1Dev>,
    release_feature: FnReleaseFeature,
    evaluate_feature: Option<FnEvaluateFeature>,
    get_capability_parameters: Option<FnGetCapabilityParameters>,
    allocate_parameters: Option<FnAllocateParameters>,
    destroy_parameters: Option<FnDestroyParameters>,
    required_extensions: Option<FnRequiredExtensions>,
}

// The NGX function pointers are safe to share across threads.
unsafe impl Send for NgxRuntime {}
unsafe impl Sync for NgxRuntime {}

/// Candidate locations for the NGX runtime DLL.
fn ngx_dll_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    // Explicit override.
    if let Some(p) = crate::world::env_var("DLSS_NGX_DLL") {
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
    #[cfg(target_arch = "wasm32")]
    return None; // NGX DLLs don't exist on the web.
    #[cfg(not(target_arch = "wasm32"))]
    {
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
            let init_vulkan_core_ext2 = lib
                .get::<FnInitVulkanCoreExt2>(b"NVSDK_NGX_VULKAN_Init_Ext2\0")
                .ok()
                .map(|f| *f);
            let init_vulkan_project_id = lib
                .get::<FnInitVulkanProjectId>(b"NVSDK_NGX_VULKAN_Init_ProjectID\0")
                .ok()
                .map(|f| *f);
            let init_vulkan_project_id_ext = lib
                .get::<FnInitVulkanProjectIdExt>(b"NVSDK_NGX_VULKAN_Init_ProjectID_Ext\0")
                .ok()
                .map(|f| *f);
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
            let create_feature1 = lib
                .get::<FnCreateFeature1Dev>(b"NVSDK_NGX_VULKAN_CreateFeature1\0")
                .ok()
                .map(|f| *f);
            let evaluate_feature = lib
                .get::<FnEvaluateFeature>(b"NVSDK_NGX_VULKAN_EvaluateFeature_C\0")
                .ok()
                .map(|f| *f)
                .or_else(|| {
                    lib.get::<FnEvaluateFeature>(b"NVSDK_NGX_VULKAN_EvaluateFeature\0")
                        .ok()
                        .map(|f| *f)
                });
            let get_capability_parameters = lib
                .get::<FnGetCapabilityParameters>(b"NVSDK_NGX_VULKAN_GetCapabilityParameters\0")
                .ok()
                .map(|f| *f);
            let allocate_parameters = lib
                .get::<FnAllocateParameters>(b"NVSDK_NGX_VULKAN_AllocateParameters\0")
                .ok()
                .map(|f| *f);
            let destroy_parameters = lib
                .get::<FnDestroyParameters>(b"NVSDK_NGX_VULKAN_DestroyParameters\0")
                .ok()
                .map(|f| *f);
            let required_extensions = lib
                .get::<FnRequiredExtensions>(b"NVSDK_NGX_VULKAN_RequiredExtensions\0")
                .ok()
                .map(|f| *f);

            eprintln!("[dlss] loaded NGX runtime from {}", path.display());
            return Some(NgxRuntime {
                _lib: lib,
                is_core,
                init_vulkan,
                init_vulkan_core,
                init_vulkan_core_ext2,
                init_vulkan_project_id,
                init_vulkan_project_id_ext,
                shutdown_device,
                shutdown,
                is_feature_supported,
                get_scratch_buffer_size,
                create_feature,
                create_feature1,
                release_feature,
                evaluate_feature,
                get_capability_parameters,
                allocate_parameters,
                destroy_parameters,
                required_extensions,
            });
        }
    }
    None
    }
    #[cfg(target_arch = "wasm32")]
    None
}

fn runtime() -> &'static Option<NgxRuntime> {
    static RT: OnceLock<Option<NgxRuntime>> = OnceLock::new();
    RT.get_or_init(load_runtime)
}

/// Whether a DLSS-capable NGX runtime was found and loaded.
pub fn runtime_loaded() -> bool {
    if cfg!(target_arch = "wasm32") {
        return false; // NGX DLLs don't exist on the web.
    }
    runtime().is_some()
}

/// Path where the NGX runtime is expected (for diagnostics).
pub fn sdk_path() -> PathBuf {
    crate::world::env_var("DLSS_NGX_DLL")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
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
    /// The NGX parameter object used for create/evaluate.
    params: *mut c_void,
    /// True once the DLSS feature has been created.
    feature_created: bool,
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
            params: std::ptr::null_mut(),
            feature_created: false,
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
    // Log the Vulkan extensions DLSS requires, so we can compare against what
    // wgpu enabled on the device.
    if let Some(req) = rt.required_extensions {
        unsafe {
            let mut ni: u32 = 0;
            let mut nd: u32 = 0;
            let mut ie: *const *const i8 = std::ptr::null();
            let mut de: *const *const i8 = std::ptr::null();
            let r = req(&mut ni, &mut ie, &mut nd, &mut de);
            if r == NVSDK_NGX_Result_Success || r == NGX_SUCCESS {
                let mut names = Vec::new();
                for i in 0..nd {
                    let p = *de.add(i as usize);
                    if !p.is_null() {
                        names.push(
                            std::ffi::CStr::from_ptr(p)
                                .to_string_lossy()
                                .into_owned(),
                        );
                    }
                }
                eprintln!(
                    "[dlss] required device extensions ({}): {:?}",
                    nd, names
                );
            }
        }
    }
    let result = unsafe {
        eprintln!(
            "[dlss] calling NVSDK_NGX_VULKAN_Init (core={})...",
            rt.is_core
        );
        let r = if rt.is_core {
            // The current DLSS snippet carries the REQUIRE_CMSID flag, which
            // rejects ApplicationId = 0 with "Invalid app id was passed in".
            // The documented path for apps without an NVIDIA-issued app ID is
            // Init_ProjectID with a GUID-like project ID and a custom engine
            // type. This is what makes the snippet load and CreateFeature work.
            if let Some(init_pid_ext) = rt.init_vulkan_project_id_ext {
                // Prefer the Ext variant: the core's plain ProjectID entry point
                // reads the GIPA/GDPA arguments and can crash if they're absent.
                let project_id = b"a0f57b54-1daf-4934-90ae-c4035c19df04\0";
                let engine_version = b"1.0\0";
                eprintln!("[dlss] using NVSDK_NGX_VULKAN_Init_ProjectID_Ext (custom engine)");
                init_pid_ext(
                    project_id.as_ptr() as *const i8,
                    0, // NVSDK_NGX_ENGINE_TYPE_CUSTOM
                    engine_version.as_ptr() as *const i8,
                    app_data_path.as_ptr(),
                    instance,
                    physical_device,
                    device,
                    get_instance_proc_addr,
                    get_device_proc_addr,
                    ngx_version(),
                )
            } else if let Some(init_pid) = rt.init_vulkan_project_id {
                // A stable, GUID-like project id (any valid GUID works for a
                // custom engine; this one is arbitrary but well-formed).
                let project_id = b"a0f57b54-1daf-4934-90ae-c4035c19df04\0";
                let engine_version = b"1.0\0";
                eprintln!("[dlss] using NVSDK_NGX_VULKAN_Init_ProjectID (custom engine)");
                init_pid(
                    project_id.as_ptr() as *const i8,
                    0, // NVSDK_NGX_ENGINE_TYPE_CUSTOM
                    engine_version.as_ptr() as *const i8,
                    app_data_path.as_ptr(),
                    instance,
                    physical_device,
                    device,
                    ngx_version(),
                )
            } else if let Some(ext2) = rt.init_vulkan_core_ext2 {
                eprintln!("[dlss] using NVSDK_NGX_VULKAN_Init_Ext2 (with GIPA/GDPA)");
                ext2(
                    0u64,
                    app_data_path.as_ptr(),
                    instance,
                    physical_device,
                    device,
                    get_instance_proc_addr,
                    get_device_proc_addr,
                    ngx_version(),
                    std::ptr::null_mut(),
                )
            } else {
                (rt.init_vulkan_core)(
                    0u64,
                    app_data_path.as_ptr(),
                    instance,
                    physical_device,
                    device,
                    ngx_version(),
                )
            }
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

    /// True once the DLSS feature has been created and can be evaluated.
    pub fn feature_ready(&self) -> bool {
        self.feature_created && !self.feature_handle.is_null()
    }

    /// Create the DLSS super-resolution feature. `cmd_list` is the raw
    /// `VkCommandBuffer` (may be null for creation). Must be called after
    /// `init_vulkan`. Returns true on success.
    ///
    /// `render_w`/`render_h` are the internal (low-res) dimensions DLSS will
    /// upscale from; `target_w`/`target_h` are the output dimensions.
    pub fn create_feature(
        &mut self,
        _device: *mut c_void,
        cmd_list: *mut c_void,
        render_w: u32,
        render_h: u32,
        target_w: u32,
        target_h: u32,
    ) -> bool {
        let Some(rt) = runtime().as_ref() else {
            return false;
        };
        if !self.initialised || self.feature_created {
            return self.feature_created;
        }
        let (Some(get_cap), Some(alloc)) = (rt.get_capability_parameters, rt.allocate_parameters)
        else {
            eprintln!("[dlss] parameter API unavailable; cannot create feature");
            return false;
        };

        unsafe {
            // Prefer a freshly allocated parameters object (writable).
            let mut params: *mut c_void = std::ptr::null_mut();
            let mut r = alloc(&mut params);
            if (r != NVSDK_NGX_Result_Success && r != NGX_SUCCESS) || params.is_null() {
                r = get_cap(&mut params);
            }
            if (r != NVSDK_NGX_Result_Success && r != NGX_SUCCESS) || params.is_null() {
                eprintln!("[dlss] parameter allocation failed 0x{:08X}", r);
                return false;
            }
            self.params = params;

            // Parameter names are the SHORT strings NGX uses (not the
            // NVSDK_NGX_Parameter_* macro names). These are set through the
            // parameter object's C++ vtable.
            let c = |s: &str| -> Vec<u8> {
                let mut v = s.as_bytes().to_vec();
                v.push(0);
                v
            };
            param_set_ui(params, c("CreationNodeMask").as_ptr() as *const i8, 1);
            param_set_ui(params, c("VisibilityNodeMask").as_ptr() as *const i8, 1);
            param_set_ui(params, c("Width").as_ptr() as *const i8, render_w);
            param_set_ui(params, c("Height").as_ptr() as *const i8, render_h);
            param_set_ui(params, c("OutWidth").as_ptr() as *const i8, target_w);
            param_set_ui(params, c("OutHeight").as_ptr() as *const i8, target_h);
            param_set_i(
                params,
                c("PerfQualityValue").as_ptr() as *const i8,
                self.mode.ngx_value(),
            );
            // Feature create flags: bit0 = IsHDR, bit1 = MVLowRes. Our colour is
            // LDR (Rgba8Unorm) and our motion vectors are at render resolution,
            // so set MVLowRes only.
            param_set_i(params, c("DLSS.Feature.Create.Flags").as_ptr() as *const i8, 2);
            param_set_i(params, c("DLSS.Enable.Output.Subrects").as_ptr() as *const i8, 0);
            // Request the latest transformer model (preset K) via the quality hint.
            param_set_i(
                params,
                c("DLSS.Hint.Render.Preset.Quality").as_ptr() as *const i8,
                10,
            );

            let mut handle: NgxHandle = std::ptr::null_mut();
            // Prefer the 4-arg CreateFeature (accepts a null command buffer);
            // CreateFeature1 requires a live command buffer and extra params.
            let r = (rt.create_feature)(
                cmd_list,
                NVSDK_NGX_Feature_SuperSampling,
                params,
                &mut handle,
            );
            if r == NVSDK_NGX_Result_Success || r == NGX_SUCCESS {
                self.feature_handle = handle;
                self.feature_created = true;
                // Set the per-frame params that stay constant.
                param_set_f(params, c("Sharpness").as_ptr() as *const i8, 0.0);
                param_set_ui(
                    params,
                    c("DLSS.Render.Subrect.Dimensions.Width").as_ptr() as *const i8,
                    render_w,
                );
                param_set_ui(
                    params,
                    c("DLSS.Render.Subrect.Dimensions.Height").as_ptr() as *const i8,
                    render_h,
                );
                param_set_f(params, c("DLSS.Pre.Exposure").as_ptr() as *const i8, 1.0);
                param_set_f(params, c("DLSS.Exposure.Scale").as_ptr() as *const i8, 1.0);
                eprintln!("[dlss] DLSS feature created ({}x{} -> {}x{})", render_w, render_h, target_w, target_h);
                true
            } else {
                eprintln!("[dlss] CreateFeature failed 0x{:08X}", r);
                false
            }
        }
    }

    /// Evaluate (run) the DLSS feature for this frame, upscaling the low-res
    /// colour into the output. The image handles are raw Vulkan `VkImage` and
    /// `VkImageView` handles; NGX takes them in `NVSDK_NGX_Resource_VK` structs.
    /// Returns true on success.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        &mut self,
        cmd_list: *mut c_void,
        color: (u64, u64, i32, u32, u32),   // (view, image, format, w, h)
        depth: (u64, u64, i32, u32, u32),
        motion_vectors: (u64, u64, i32, u32, u32),
        output: (u64, u64, i32, u32, u32),
        jitter_x: f32,
        jitter_y: f32,
        reset: bool,
    ) -> bool {
        let Some(rt) = runtime().as_ref() else {
            return false;
        };
        if !self.feature_ready() {
            return false;
        }
        let Some(eval) = rt.evaluate_feature else {
            return false;
        };
        let params = self.params;
        if params.is_null() {
            return false;
        }
        let c = |s: &str| -> Vec<u8> {
            let mut v = s.as_bytes().to_vec();
            v.push(0);
            v
        };
        unsafe {
            // Build the resource structs NGX expects.
            let color_r = NgxResourceVk::image(color.0, color.1, color.2, color.3, color.4, false);
            let depth_r = NgxResourceVk::image(depth.0, depth.1, depth.2, depth.3, depth.4, false);
            let motion_r = NgxResourceVk::image(motion_vectors.0, motion_vectors.1, motion_vectors.2, motion_vectors.3, motion_vectors.4, false);
            let output_r = NgxResourceVk::image(output.0, output.1, output.2, output.3, output.4, true);
            param_set_ptr(
                params,
                c("Color").as_ptr() as *const i8,
                &color_r as *const _ as *mut c_void,
            );
            param_set_ptr(
                params,
                c("Depth").as_ptr() as *const i8,
                &depth_r as *const _ as *mut c_void,
            );
            param_set_ptr(
                params,
                c("MotionVectors").as_ptr() as *const i8,
                &motion_r as *const _ as *mut c_void,
            );
            param_set_ptr(
                params,
                c("Output").as_ptr() as *const i8,
                &output_r as *const _ as *mut c_void,
            );
            param_set_f(params, c("Jitter.Offset.X").as_ptr() as *const i8, jitter_x);
            param_set_f(params, c("Jitter.Offset.Y").as_ptr() as *const i8, jitter_y);
            param_set_i(
                params,
                c("Reset").as_ptr() as *const i8,
                if reset { 1 } else { 0 },
            );
            let r = eval(cmd_list, self.feature_handle, params, std::ptr::null_mut());
            r == NVSDK_NGX_Result_Success || r == NGX_SUCCESS
        }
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

    /// Release the current feature (if any) so it can be recreated at a new
    /// resolution after a window resize. NGX is left initialised; only the
    /// feature handle and its parameters are torn down. The next
    /// `create_feature` call will build a fresh feature for the new size.
    pub fn reset_feature(&mut self) {
        if let Some(rt) = runtime().as_ref() {
            unsafe {
                if !self.feature_handle.is_null() {
                    let _ = (rt.release_feature)(self.feature_handle);
                    self.feature_handle = std::ptr::null_mut();
                }
                if !self.params.is_null() {
                    if let Some(destroy) = rt.destroy_parameters {
                        let _ = destroy(self.params);
                    }
                    self.params = std::ptr::null_mut();
                }
            }
        }
        self.feature_created = false;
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