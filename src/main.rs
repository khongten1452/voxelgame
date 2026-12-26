mod vanilla;
mod pond;
mod europe;
mod worldmap;
mod zermatt;
mod paris;
mod medieval;
mod world;
mod mesh;
mod renderer;
mod dlss;
mod textures;
mod animals;
mod time;

use std::collections::HashSet;
use std::sync::Arc;

/// Read a `VOXEL_*` setting: a process env var natively, or a URL query
/// parameter on wasm32 (`?VOXEL_CAM=...&VOXEL_HUD=0`). Delegates to
/// `world::env_var` (defined after the modules below).
fn env_var(name: &str) -> Option<String> {
    world::env_var(name)
}

/// True when `VOXEL_X` is set (to any value).
fn env_is(name: &str) -> bool {
    env_var(name).is_some()
}

/// Simple timestamped logger. Writes to stderr and appends to `voxelgame.log`
/// in the working directory so a hang can be diagnosed after the fact.
/// Set `VOXEL_LOG=1` to enable verbose per-chunk timing messages.
mod log {
    use std::io::Write;
    use std::sync::OnceLock;
    use std::sync::Mutex;

    #[cfg(not(target_arch = "wasm32"))]
    static FILE: OnceLock<Mutex<std::fs::File>> = OnceLock::new();
    static VERBOSE: OnceLock<bool> = OnceLock::new();

    #[cfg(not(target_arch = "wasm32"))]
    fn file() -> &'static Mutex<std::fs::File> {
        FILE.get_or_init(|| {
            let f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("voxelgame.log")
                .unwrap_or_else(|_| {
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(std::env::temp_dir().join("voxelgame.log"))
                        .expect("open log")
                });
            Mutex::new(f)
        })
    }

    pub fn verbose() -> bool {
        *VERBOSE.get_or_init(|| crate::env_is("VOXEL_LOG"))
    }

    pub fn line(msg: &str) {
        // `std::time::SystemTime` panics on wasm32-unknown-unknown; use the
    // monotonic clock instead (seconds since the first log line).
    use std::sync::OnceLock;
    static EPOCH: OnceLock<crate::time::Instant> = OnceLock::new();
    let secs = EPOCH.get_or_init(crate::time::Instant::now).elapsed().as_secs_f64();
        let line = format!("[{:10.3}] {}\n", secs, msg);
        let _ = std::io::stderr().write_all(line.as_bytes());
        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(mut f) = file().lock() {
            let _ = f.write_all(line.as_bytes());
        }
        #[cfg(target_arch = "wasm32")]
        web_sys::console::info_1(&wasm_bindgen::JsValue::from_str(line.trim_end()));
    }
}

/// Log only when `VOXEL_LOG` is set.
macro_rules! vlog {
    ($($arg:tt)*) => {
        if log::verbose() {
            log::line(&format!($($arg)*));
        }
    };
}

/// Always-on diagnostic log line.
macro_rules! logline {
    ($($arg:tt)*) => {
        log::line(&format!($($arg)*));
    };
}
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, ElementState, MouseButton, WindowEvent},
    event_loop::EventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowAttributes},
};

/// A chat/slash command entered with `/`: sets time, weather, water look,
/// flight and travel. Parsed from the HUD input buffer when Enter is pressed.
fn run_command(app: &mut VoxelApp, raw: &str) -> String {
    let line = raw.trim().trim_start_matches('/').trim();
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.is_empty() {
        return "USAGE: /TIME <0-24|DAY|NOON|SUNSET|NIGHT> /WEATHER <CLEAR|CLOUDY|RAIN|STORM|SNOW> /WATER <TURQUOISE|GREEN> /FLY <ON|OFF> /TP <LAT> <LON> /HOME /PARIS /SWISS /ZERMATT /HELP".to_string();
    }
    match parts[0].to_lowercase().as_str() {
        "time" | "t" => {
            if parts.len() < 2 {
                return format!("TIME = {:.2} (0=midnight 0.5=noon 0.75=sunset)", app.time_of_day * 24.0);
            }
            let arg = parts[1].to_lowercase();
            let t = match arg.as_str() {
                "day" | "noon" | "midday" => Some(0.5),
                "morning" | "sunrise" | "dawn" => Some(0.28),
                "evening" | "sunset" | "dusk" => Some(0.74),
                "night" | "midnight" => Some(0.0),
                _ => {
                    let v: f32 = arg.trim_end_matches('h').parse().unwrap_or(f32::NAN);
                    if v.is_finite() { Some((v / 24.0).rem_euclid(1.0)) } else { None }
                }
            };
            match t {
                Some(t) => {
                    app.time_of_day = t;
                    app.time_pinned = true;
                    format!("TIME SET TO {:.2} ({:.1}H)", t, t * 24.0)
                }
                None => "USAGE: /TIME <0-24|DAY|NOON|MORNING|SUNSET|NIGHT>".to_string(),
            }
        }
        "weather" | "w" => {
            if parts.len() < 2 {
                return format!("WEATHER = {:.2} (0 clear .. 1 storm)", app.weather_target);
            }
            let a = parts[1].to_lowercase();
            let w = match a.as_str() {
                "clear" | "sun" | "sunny" => Some(0.0),
                "cloudy" | "overcast" | "clouds" => Some(0.45),
                "rain" | "rainy" | "fog" => Some(0.7),
                "storm" | "thunder" | "heavy" => Some(1.0),
                "snow" | "snowy" | "winter" => Some(0.85),
                _ => a.parse::<f32>().ok().map(|v| v.clamp(0.0, 1.0)),
            };
            match w {
                Some(v) => {
                    app.weather_target = v;
                    app.weather_pinned = true;
                    format!("WEATHER SET TO {:.2}", v)
                }
                None => "USAGE: /WEATHER <CLEAR|CLOUDY|RAIN|STORM|SNOW>".to_string(),
            }
        }
        "water" => {
            let a = parts.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
            let v = match a.as_str() {
                "green" | "emerald" | "forest" | "lake" | "0" => 0.0,
                "turquoise" | "clear" | "blue" | "1" => 1.0,
                _ => if app.water_style_target < 0.5 { 1.0 } else { 0.0 },
            };
            app.water_style_target = v;
            if v > 0.5 { "WATER: TURQUOISE".to_string() } else { "WATER: DARK EMERALD".to_string() }
        }
        "fly" => {
            let a = parts.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
            app.flying = match a.as_str() { "off" | "0" | "false" => false, "on" | "1" | "true" => true, _ => !app.flying };
            app.velocity[1] = 0.0;
            if app.flying { "FLIGHT ON".to_string() } else { "FLIGHT OFF".to_string() }
        }
        "tp" | "teleport" | "goto" | "go" => {
            if parts.len() >= 3 {
                if let (Ok(lat), Ok(lon)) = (parts[1].parse::<f32>(), parts[2].parse::<f32>()) {
                    let (x, z) = worldmap::geo_to_world(lon, lat);
                    app.teleport_to(x, z);
                    return format!("TELEPORT TO {:.2}N {:.2}E", lat, lon);
                }
            }
            "USAGE: /TP <LAT> <LON>   (e.g. /TP 48.86 2.35 = PARIS)".to_string()
        }
        "home" => {
            app.teleport_to(8.0, 8.0);
            "TELEPORT TO SWISS SPAWN".to_string()
        }
        "paris" => {
            let c = europe::SITE_PARIS;
            app.teleport_to(c[0] as f32 - 12.5, c[1] as f32 + 150.5);
            app.yaw = -2.46;
            app.pitch = 0.16;
            "TELEPORT TO PARIS".to_string()
        }
        "medieval" | "city" | "med" | "cathedral" => {
            let m = medieval::SITE_MEDIEVAL;
            let t = app
                .world
                .as_ref()
                .and_then(|w| w.medieval())
                .map(|r| r.spawn_target())
                .unwrap_or([m[0] as f32 - 321.5, m[1] as f32 + 94.5]);
            app.teleport_to(t[0], t[1]);
            let (yaw, pitch) = medieval::Medieval::spawn_look();
            app.yaw = yaw;
            app.pitch = pitch;
            "TELEPORT TO MEDIEVAL CITY".to_string()
        }
        "swiss" | "interlaken" => {
            if let Some((c, _)) = app.pond_center {
                app.teleport_to(c[0] as f32 + 0.5, c[1] as f32 + 0.5);
            }
            "TELEPORT TO INTERLAKEN".to_string()
        }
        "zermatt" => {
            if let Some(z) = app.world.as_ref().and_then(|w| w.zermatt()) {
                let zc = z.center;
                app.teleport_to(zc[0] as f32 + 0.5, zc[1] as f32 + 0.5);
            }
            "TELEPORT TO ZERMATT".to_string()
        }
        "render" | "view" | "distance" | "radius" => {
            // Set how far detailed blocks load around the player (chunks, or
            // blocks with a `b` suffix, e.g. /render 384b = 24 chunks).
            if parts.len() < 2 {
                return match &mut app.world {
                    Some(w) => format!(
                        "RENDER DISTANCE = {} CHUNKS ({} BLOCKS)  (USAGE: /RENDER <N> or /RENDER <N>B)",
                        w.view_radius_chunks,
                        w.view_radius_chunks * 16
                    ),
                    None => "USAGE: /RENDER <N> (chunks) or /RENDER <N>B (blocks)".to_string(),
                };
            }
            let arg = parts[1].to_lowercase();
            let chunks = if let Some(b) = arg.strip_suffix('b') {
                b.parse::<i32>().ok().map(|v| (v + 15) / 16)
            } else {
                arg.parse::<i32>().ok()
            };
            match chunks {
                Some(n) if (2..=32).contains(&n) => {
                    if let Some(w) = &mut app.world {
                        w.view_radius_chunks = n;
                        format!("RENDER DISTANCE SET TO {} CHUNKS ({} BLOCKS)", n, n * 16)
                    } else {
                        "WORLD NOT READY YET".to_string()
                    }
                }
                _ => "USAGE: /RENDER <2-32> (chunks) or /RENDER <32-512>B (blocks)".to_string(),
            }
        }
        "help" | "?" => "COMMANDS: /TIME <0-24|DAY|MORNING|SUNSET|NIGHT>  /WEATHER <CLEAR|CLOUDY|RAIN|STORM|SNOW>  /WATER <TURQUOISE|GREEN>  /FLY <ON|OFF>  /TP <LAT> <LON>  /RENDER <N|NB>  /HOME  /SWISS  /ZERMATT  /PARIS  /MEDIEVAL".to_string(),
        other => format!("UNKNOWN COMMAND: /{}  (TRY /HELP)", other.to_uppercase()),
    }
}

/// Blocks the player can place, in hotbar order.
const HOTBAR: [world::Block; 9] = [
    world::Block::Grass,
    world::Block::Dirt,
    world::Block::Stone,
    world::Block::Cobblestone,
    world::Block::Sand,
    world::Block::Wood,
    world::Block::Planks,
    world::Block::Leaves,
    world::Block::Glass,
];

/// Additional hotbar pages: number keys pick slots directly on page 0; `Tab`
/// cycles pages so the extended palette is placeable without 50 keys.
const HOTBAR_PAGES: [&[world::Block]; 6] = [
    &HOTBAR,
    &[
        world::Block::Snow,
        world::Block::Ice,
        world::Block::Sandstone,
        world::Block::Gravel,
        world::Block::Clay,
        world::Block::MossBlock,
        world::Block::MossyCobblestone,
        world::Block::StoneBricks,
        world::Block::Deepslate,
    ],
    &[
        world::Block::Bricks,
        world::Block::Obsidian,
        world::Block::BirchWood,
        world::Block::BirchLeaves,
        world::Block::SpruceWood,
        world::Block::SpruceLeaves,
        world::Block::Pumpkin,
        world::Block::Hay,
        world::Block::Bookshelf,
    ],
    &[
        world::Block::LilyPad,
        world::Block::Seagrass,
        world::Block::Kelp,
        world::Block::Fern,
        world::Block::DeadBush,
        world::Block::SugarCane,
        world::Block::OxeyeDaisy,
        world::Block::Allium,
        world::Block::AzureBluet,
    ],
    &[
        world::Block::LilyOfTheValley,
        world::Block::RedTulip,
        world::Block::OrangeTulip,
        world::Block::WhiteTulip,
        world::Block::PinkTulip,
        world::Block::BlueOrchid,
        world::Block::RedMushroom,
        world::Block::BrownMushroom,
        world::Block::TallGrass,
    ],
    // Imported Medieval City palette: dark oak, slate and wool.
    &[
        world::Block::DarkOak,
        world::Block::DarkOakWood,
        world::Block::DarkOakLeaves,
        world::Block::Slate,
        world::Block::WhiteWool,
        world::Block::RedWool,
        world::Block::BlueWool,
        world::Block::YellowWool,
        world::Block::OrangeWool,
    ],
];

struct VoxelApp {
    window: Option<Arc<Window>>,
    /// wasm only: the GPU init result delivered from the async `spawn_local`
    /// task (pollster::block_on can't block on wasm: Condvar unsupported).
    #[cfg(target_arch = "wasm32")]
    pending_gpu: Option<std::sync::Arc<std::sync::Mutex<Option<PendingGpu>>>>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    resources: Option<renderer::RenderResources>,
    world: Option<world::World>,
    // Per-chunk GPU meshes, keyed by chunk coordinate.
    chunk_meshes: std::collections::HashMap<(i32, i32), ChunkGpu>,
    keys: HashSet<KeyCode>,
    camera: [f32; 3],
    velocity: [f32; 3],
    yaw: f32,
    pitch: f32,
    on_ground: bool,
    #[allow(dead_code)]
    dlss: dlss::DlssInstance,
    grabbed: bool,
    last_frame: crate::time::Instant,
    frame_count: u64,
    screenshot_path: Option<String>,
    elapsed: f32,
    // Gameplay state.
    hotbar_index: usize,
    /// Time of day in [0,1): 0 = midnight, 0.25 = sunrise, 0.5 = noon, 0.75 = sunset.
    time_of_day: f32,
    /// Weather intensity 0..1 (clouds/rain/storm).
    weather: f32,
    /// Target weather set by `/weather`; eases toward it.
    weather_target: f32,
    /// True once the user pinned time/weather with a command (stops the auto cycle).
    time_pinned: bool,
    weather_pinned: bool,
    /// Slash-command input: open flag, buffer and last response message.
    chat_open: bool,
    chat_buf: String,
    chat_msg: Option<(String, f32)>,
    /// Player eye height above feet.
    eye_height: f32,
    /// Player half-width for collision.
    player_radius: f32,
    player_height: f32,
    /// Chunks that need remeshing next frame (edited or newly streamed).
    dirty_chunks: HashSet<(i32, i32)>,
    /// Swiss lake scene centre + water level, when one was built.
    pond_center: Option<([i32; 2], i32)>,
    /// Last chunk the player was in, to detect streaming needs.
    last_player_chunk: (i32, i32),
    /// View radius (chunks) the streaming code last used, so a `/render`
    /// change re-streams immediately.
    last_stream_radius: i32,
    /// Number of surface errors logged (rate-limits the diagnostic).
    surface_err_logged: u32,
    /// Frames presented so far (diagnostic log for the first few).
    frames_presented: u32,
    /// Accumulator for the FPS report.
    fps_accum: f32,
    /// Accumulated CPU time spent in render (ms) for the FPS report.
    cpu_ms_accum: f32,
    /// Whether the player is in flight mode (double-tap space toggles).
    flying: bool,
    /// Timestamp of the last space press, for double-tap detection.
    last_space_press: Option<crate::time::Instant>,
    /// Hotbar page (see `HOTBAR_PAGES`).
    hotbar_page: usize,
    /// Ambient wildlife.
    herd: animals::Herd,
    /// GPU buffers for the herd mesh, rebuilt every frame.
    animal_vertex_buffer: Option<wgpu::Buffer>,
    animal_index_buffer: Option<wgpu::Buffer>,
    animal_vertex_capacity: usize,
    animal_index_capacity: usize,
    animal_index_count: u32,
    /// Last time a periodic `[status]` diagnostic line was written.
    last_status_log: crate::time::Instant,
    /// Frames rendered since the last `[status]` line.
    status_frame_count: u32,
    /// Toggle for the on-screen FPS / system-info report (F3).
    show_hud_info: bool,
    /// Water style blend (0 = forest-green lake, 1 = turquoise), eased.
    water_style: f32,
    /// Target water style for the F4 toggle.
    water_style_target: f32,
    /// Prebuilt text lines for the on-screen info report.
    hud_info_lines: Vec<String>,
    /// FPS value shown in the on-screen report (updated every ~0.5 s).
    hud_fps: f32,
    /// Average frame time in ms shown in the on-screen report.
    hud_frame_ms: f32,
    /// Frame counter/timer for the on-screen FPS readout.
    hud_frames: u32,
    hud_time: f32,
    /// Adapter/system details gathered at startup for the info report.
    gpu_name: String,
    gpu_backend: String,
    /// Far-distance LOD terrain mesh (opaque terrain + water) built from the
    /// coarse heightmap so the horizon shows real terrain.
    far_opaque: Option<GpuMesh>,
    far_water: Option<GpuMesh>,
    /// Very-far continental backdrop mesh (Alpine range -> plains -> coast and
    /// sea out to the horizon, like real Europe).
    continent_opaque: Option<GpuMesh>,
    continent_water: Option<GpuMesh>,
    continent_center: Option<[i32; 2]>,
    /// Last time the far mesh was rebuilt (rate-limits rebuilds).
    far_mesh_time: crate::time::Instant,
    /// Minimap: shown/hidden, map center (world block), span, and image data.
    minimap_visible: bool,
    minimap_center: [i32; 2],
    minimap_span: i32,
    minimap_image: Option<(usize, Vec<u8>)>,
    minimap_dirty: bool,
    /// Whole-world map overlay (N): shows the complete Earth map; clicking a
    /// position travels there.
    worldmap_visible: bool,
    /// (width, height, RGBA) of the whole-world map.
    worldmap_image: Option<(usize, usize, Vec<u8>)>,
    /// Screen rect (x, y, w, h) of the expanded world map, physical pixels.
    worldmap_screen_rect: (f32, f32, f32, f32),
    /// What the shared HUD map texture currently holds: 0 none, 1 minimap,
    /// 2 whole-world map.
    map_tex_mode: u8,
    /// True once the HUD has been laid out at least once (map rects valid).
    hud_laid_out: bool,
    /// Cursor position in physical window pixels (for minimap clicks).
    cursor_px: (f64, f64),
    /// Screen rect (x, y, w, h) of the minimap in physical pixels, set each frame.
    minimap_screen_rect: (f32, f32, f32, f32),
    /// Debug: VOXEL_MAPCLICK="px,py" simulates a minimap click once.
    map_click_pending: Option<(f64, f64)>,
    /// Pending minimap-teleport landing: (x, z) waiting for the real chunk to
    /// load so the player can be snapped to the true surface instead of the
    /// coarse LOD height.
    teleport_landing: Option<(i32, i32)>,
    /// Built-place markers drawn on the maps: (label, world x/z, colour).
    places: Vec<(&'static str, [i32; 2], [f32; 3])>,
}

/// Current process resident memory in MB (0 if unavailable).
fn current_rss_mb() -> u64 {
    #[cfg(windows)]
    {
        // K32GetProcessMemoryInfo via psapi, no extra crate.
        #[repr(C)]
        struct ProcessMemoryCounters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }
        #[link(name = "psapi")]
        extern "system" {
            fn K32GetProcessMemoryInfo(
                process: *mut std::ffi::c_void,
                counters: *mut ProcessMemoryCounters,
                cb: u32,
            ) -> i32;
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
        }
        unsafe {
            let mut c: ProcessMemoryCounters = std::mem::zeroed();
            c.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
            if K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut c,
                c.cb,
            ) != 0
            {
                return (c.working_set_size / (1024 * 1024)) as u64;
            }
        }
        0
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// Real backing-store pixel size of the page canvas (winit's `inner_size` on
/// wasm starts out 0x0 and only updates on resize events).
#[cfg(target_arch = "wasm32")]
fn wasm_canvas_size() -> winit::dpi::PhysicalSize<u32> {
    use wasm_bindgen::JsCast;
    // index.html's fitCanvas() sizes the backing store to the viewport.
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("voxel-canvas"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .map(|c| winit::dpi::PhysicalSize::new(c.width().max(1), c.height().max(1)))
        .unwrap_or(winit::dpi::PhysicalSize::new(1280, 720))
}

#[cfg(not(target_arch = "wasm32"))]
fn wasm_canvas_size() -> winit::dpi::PhysicalSize<u32> {
    winit::dpi::PhysicalSize::new(1280, 720)
}

#[cfg(target_arch = "wasm32")]
type PendingGpu = (
    wgpu::Device,
    wgpu::Queue,
    wgpu::Surface<'static>,
    wgpu::TextureFormat,
    wgpu::Adapter,
    wgpu::SurfaceConfiguration,
);

struct ChunkGpu {
    opaque: Option<GpuMesh>,
    water: Option<GpuMesh>,
    transparent: Option<GpuMesh>,
}

struct GpuMesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

impl VoxelApp {
    /// True if the player's bounding box at the current camera position
    /// intersects a solid block (used to make sure the spawn isn't embedded).
    fn spawn_blocked(&self, world: &world::World) -> bool {
        let feet = [
            self.camera[0],
            self.camera[1] - self.eye_height,
            self.camera[2],
        ];
        let r = self.player_radius;
        let h = self.player_height;
        let min = [feet[0] - r, feet[1], feet[2] - r];
        let max = [feet[0] + r, feet[1] + h, feet[2] + r];
        for x in (min[0].floor() as i32)..=(max[0].floor() as i32) {
            for y in (min[1].floor() as i32)..=(max[1].floor() as i32) {
                for z in (min[2].floor() as i32)..=(max[2].floor() as i32) {
                    if world::Block::from_u8(world.get(x, y, z)).is_solid() {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn new() -> Self {
        Self {
            window: None,
            #[cfg(target_arch = "wasm32")]
            pending_gpu: None,
            device: None,
            queue: None,
            surface: None,
            surface_config: None,
            resources: None,
            world: None,
            chunk_meshes: std::collections::HashMap::new(),
            keys: HashSet::new(),
            camera: [8.0, world::SEA_LEVEL as f32 + 10.0, 8.0],
            velocity: [0.0; 3],
            yaw: 0.0,
            pitch: -0.35,
            on_ground: false,
            dlss: dlss::DlssInstance::new(dlss::DlssMode::Quality, 1280, 720),
            grabbed: false,
            last_frame: crate::time::Instant::now(),
            frame_count: 0,
            screenshot_path: env_var("VOXEL_SCREENSHOT"),
            elapsed: 0.0,
            hotbar_index: 0,
            // Clear midday so the alpine lake reads like the Swiss reference
            // (bright turquoise water, clear sky); F5 / VOXEL_DAY still change it.
            time_of_day: 0.5,
            weather: 0.0,
            weather_target: 0.0,
            time_pinned: false,
            weather_pinned: false,
            chat_open: false,
            chat_buf: String::new(),
            chat_msg: None,
            eye_height: 1.62,
            player_radius: 0.3,
            player_height: 1.8,
            dirty_chunks: HashSet::new(),
            pond_center: None,
            last_player_chunk: (i32::MIN, i32::MIN),
            last_stream_radius: -1,
            surface_err_logged: 0,
            frames_presented: 0,
            fps_accum: 0.0,
            cpu_ms_accum: 0.0,
            flying: false,
            last_space_press: None,
            hotbar_page: 0,
            herd: animals::Herd::new(),
            animal_vertex_buffer: None,
            animal_index_buffer: None,
            animal_vertex_capacity: 0,
            animal_index_capacity: 0,
            animal_index_count: 0,
            last_status_log: crate::time::Instant::now(),
            status_frame_count: 0,
            show_hud_info: env_var("VOXEL_HUD")
                .map(|v| v != "0")
                .unwrap_or(true),
            // Default to the turquoise glacial-lake look of the Swiss reference;
            // F4 toggles to dark forest-green and VOXEL_WATER=0 forces that.
            water_style: env_var("VOXEL_WATER")
                .map(|v| if v == "0" { 0.0 } else { 1.0 })
                .unwrap_or(1.0),
            water_style_target: env_var("VOXEL_WATER")
                .map(|v| if v == "0" { 0.0 } else { 1.0 })
                .unwrap_or(1.0),
            hud_info_lines: Vec::new(),
            hud_fps: 0.0,
            hud_frame_ms: 0.0,
            hud_frames: 0,
            hud_time: 0.0,
            gpu_name: String::new(),
            gpu_backend: String::new(),
            far_opaque: None,
            far_water: None,
            continent_opaque: None,
            continent_water: None,
            continent_center: None,
            far_mesh_time: crate::time::Instant::now(),
            minimap_visible: !env_is("VOXEL_NOMAP"),
            minimap_center: [0, 0],
            minimap_span: env_var("VOXEL_MAPSPAN")
                .and_then(|v| v.trim().parse().ok())
                .map(|v: i32| v.clamp(256, 16384))
                .unwrap_or(512),
            minimap_image: None,
            minimap_dirty: false,
            worldmap_visible: env_is("VOXEL_WORLDMAP"),
            worldmap_image: None,
            worldmap_screen_rect: (0.0, 0.0, 0.0, 0.0),
            map_tex_mode: 0,
            hud_laid_out: false,
            cursor_px: (0.0, 0.0),
            minimap_screen_rect: (0.0, 0.0, 0.0, 0.0),
            map_click_pending: env_var("VOXEL_MAPCLICK").and_then(|v| {
                let p: Vec<f64> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                if p.len() == 2 { Some((p[0], p[1])) } else { None }
            }),
            teleport_landing: None,
            places: vec![
                ("INT", [crate::europe::SITE_A[0] as i32, crate::europe::SITE_A[1] as i32], [1.0, 0.32, 0.26]),
                ("ZER", [crate::europe::SITE_B[0] as i32, crate::europe::SITE_B[1] as i32], [1.0, 0.32, 0.26]),
                ("PAR", crate::europe::SITE_PARIS, [0.35, 0.80, 1.0]),
                ("MED", crate::medieval::SITE_MEDIEVAL, [0.55, 0.95, 0.45]),
            ],
        }
    }

    /// Build the text lines for the on-screen FPS / system-info report.
    fn build_hud_info_lines(&mut self) -> Vec<String> {
        let size = self
            .window
            .as_ref()
            .map(|w| w.inner_size())
            .unwrap_or(winit::dpi::PhysicalSize::new(0, 0));
        let chunks = self.world.as_ref().map_or(0, |w| w.chunks.len());
        let mem_mb = current_rss_mb();
        let threads = if cfg!(target_arch = "wasm32") {
        1
    } else {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0)
    };
        let gpu = if self.gpu_name.is_empty() {
            "UNKNOWN".to_string()
        } else {
            self.gpu_name.to_uppercase()
        };
        let backend = if self.gpu_backend.is_empty() {
            String::new()
        } else {
            format!(" [{}]", self.gpu_backend.to_uppercase())
        };
        let dlss_line = if self.dlss.active() {
            let (rw, rh) = self.dlss.input_size;
            let (ow, oh) = self.dlss.output_size;
            format!(
                "DLSS: {} {}X{} -> {}X{}",
                format!("{:?}", self.dlss.mode).to_uppercase(),
                rw, rh, ow, oh
            )
        } else {
            "DLSS: OFF (PLAIN UPSCALE)".to_string()
        };
        let os = std::env::consts::OS.to_uppercase();
        vec![
            format!(
                "FPS {}  FRAME {:.1} MS  RES {}X{}",
                self.hud_fps.round() as i32,
                self.hud_frame_ms,
                size.width,
                size.height
            ),
            format!("GPU: {}{}", gpu, backend),
            dlss_line,
            format!(
                "CPU: {} THREADS  MEM: {} MB  OS: {}",
                threads, mem_mb, os
            ),
            format!(
                "POS: {:.0} {:.0} {:.0}  CHUNKS: {}",
                self.camera[0], self.camera[1], self.camera[2], chunks
            ),
            format!(
                "WATER: {}  [F4 TOGGLES]",
                if self.water_style < 0.5 {
                    "FOREST GREEN"
                } else {
                    "TURQUOISE"
                }
            ),
        ]
    }

    /// Forward look direction from yaw/pitch.
    fn look_dir(&self) -> [f32; 3] {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        [cp * sy, sp, cp * cy]
    }

    fn update_player(&mut self, dt: f32) {
        // Arrow-key look control: span the view around instead of the mouse.
        // Left/Right turn the yaw, Up/Down tilt the pitch.
        let look_speed = 1.8; // radians per second
        if self.keys.contains(&KeyCode::ArrowLeft) {
            self.yaw += look_speed * dt;
        }
        if self.keys.contains(&KeyCode::ArrowRight) {
            self.yaw -= look_speed * dt;
        }
        if self.keys.contains(&KeyCode::ArrowUp) {
            self.pitch = (self.pitch + look_speed * dt).clamp(-1.5, 1.5);
        }
        if self.keys.contains(&KeyCode::ArrowDown) {
            self.pitch = (self.pitch - look_speed * dt).clamp(-1.5, 1.5);
        }

        let (sy, cy) = self.yaw.sin_cos();
        let forward = [sy, 0.0, cy];
        let right = [-cy, 0.0, sy];

        let speed = if self.keys.contains(&KeyCode::ControlLeft) { 22.0 } else { 8.0 };
        let mut wish = [0.0f32; 3];
        if self.keys.contains(&KeyCode::KeyW) {
            wish[0] += forward[0];
            wish[2] += forward[2];
        }
        if self.keys.contains(&KeyCode::KeyS) {
            wish[0] -= forward[0];
            wish[2] -= forward[2];
        }
        if self.keys.contains(&KeyCode::KeyA) {
            wish[0] -= right[0];
            wish[2] -= right[2];
        }
        if self.keys.contains(&KeyCode::KeyD) {
            wish[0] += right[0];
            wish[2] += right[2];
        }
        let wlen = (wish[0] * wish[0] + wish[2] * wish[2]).sqrt();
        if wlen > 1e-4 {
            wish[0] /= wlen;
            wish[2] /= wlen;
        }

        // Horizontal velocity: accelerate toward the wish direction.
        let accel = if self.on_ground { 60.0 } else { 20.0 };
        self.velocity[0] += (wish[0] * speed - self.velocity[0]) * (accel * dt).min(1.0);
        self.velocity[2] += (wish[2] * speed - self.velocity[2]) * (accel * dt).min(1.0);

        if self.flying {
            // Flight: no gravity. Space ascends, Shift/Ctrl descends. Vertical
            // velocity eases toward the requested direction for smooth motion.
            let mut vy = 0.0f32;
            if self.keys.contains(&KeyCode::Space) {
                vy += speed * 0.8;
            }
            if self.keys.contains(&KeyCode::ShiftLeft)
                || self.keys.contains(&KeyCode::ControlLeft)
            {
                vy -= speed * 0.8;
            }
            self.velocity[1] += (vy - self.velocity[1]) * (accel * dt).min(1.0);
            self.on_ground = false;
            self.move_with_collision(dt);
            return;
        }

        // Gravity.
        self.velocity[1] -= 28.0 * dt;
        if self.velocity[1] < -60.0 {
            self.velocity[1] = -60.0;
        }

        // Jump / swim.
        let feet = self.camera[1] - self.eye_height;
        let in_water = {
            let Some(world) = &self.world else { return };
            world.get(
                self.camera[0].floor() as i32,
                (feet + 0.5).floor() as i32,
                self.camera[2].floor() as i32,
            ) == world::Block::Water as u8
        };
        if in_water {
            // Buoyancy + swim up with space.
            self.velocity[1] += 40.0 * dt;
            self.velocity[1] = self.velocity[1].clamp(-6.0, 6.0);
            if self.keys.contains(&KeyCode::Space) {
                self.velocity[1] = 4.0;
            }
        } else if self.keys.contains(&KeyCode::Space) && self.on_ground {
            self.velocity[1] = 9.0;
            self.on_ground = false;
        }

        // Integrate with axis-separated collision.
        self.move_with_collision(dt);
    }

    /// Move the player with AABB-vs-voxel collision, resolving each axis
    /// separately so we slide along walls instead of sticking.
    fn move_with_collision(&mut self, dt: f32) {
        let Some(world) = &self.world else { return };
        let r = self.player_radius;
        let h = self.player_height;

        let mut feet = [self.camera[0], self.camera[1] - self.eye_height, self.camera[2]];

        let collides = |feet: [f32; 3]| -> bool {
            let min = [feet[0] - r, feet[1], feet[2] - r];
            let max = [feet[0] + r, feet[1] + h, feet[2] + r];
            let x0 = min[0].floor() as i32;
            let y0 = min[1].floor() as i32;
            let z0 = min[2].floor() as i32;
            let x1 = max[0].floor() as i32;
            let y1 = max[1].floor() as i32;
            let z1 = max[2].floor() as i32;
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        if world::Block::from_u8(world.get(x, y, z)).is_solid() {
                            return true;
                        }
                    }
                }
            }
            false
        };

        // Un-stick: if the current position already collides (e.g. a teleport
        // landed inside freshly streamed terrain, or a block was placed on the
        // player), push the player upward until there is room to move again.
        // Without this every axis move is rejected and the player is frozen.
        if collides(feet) {
            let mut lifted = feet[1];
            for _ in 0..world::WORLD_HEIGHT as i32 {
                lifted += 1.0;
                let test = [feet[0], lifted, feet[2]];
                if !collides(test) {
                    feet[1] = lifted;
                    self.velocity[1] = 0.0;
                    self.on_ground = false;
                    break;
                }
            }
        }

        // X axis.
        let dx = self.velocity[0] * dt;
        let mut test = feet;
        test[0] += dx;
        if !collides(test) {
            feet[0] = test[0];
        } else {
            self.velocity[0] = 0.0;
        }
        // Z axis.
        let dz = self.velocity[2] * dt;
        test = feet;
        test[2] += dz;
        if !collides(test) {
            feet[2] = test[2];
        } else {
            self.velocity[2] = 0.0;
        }
        // Y axis.
        let dy = self.velocity[1] * dt;
        test = feet;
        test[1] += dy;
        if !collides(test) {
            feet[1] = test[1];
            self.on_ground = false;
        } else {
            if dy < 0.0 {
                self.on_ground = true;
            }
            self.velocity[1] = 0.0;
        }

        self.camera = [feet[0], feet[1] + self.eye_height, feet[2]];
    }

    /// Break the block the player is looking at.
    fn break_block(&mut self) {
        let dir = self.look_dir();
        let hit = {
            let Some(world) = &self.world else { return };
            match world.raycast(self.camera, dir, 6.0) {
                Some((hit, _normal)) => hit,
                None => return,
            }
        };
        let changed = {
            let Some(world) = &mut self.world else { return };
            let b = world::Block::from_u8(world.get(hit[0], hit[1], hit[2]));
            if b == world::Block::Bedrock {
                return; // indestructible
            }
            world.set_block(hit[0], hit[1], hit[2], world::Block::Air)
        };
        if changed {
            self.mark_dirty_around(hit);
        }
    }

    /// Place the selected hotbar block against the face the player is looking at.
    fn place_block(&mut self) {
        let dir = self.look_dir();
        let hit = {
            let Some(world) = &self.world else { return };
            match world.raycast(self.camera, dir, 6.0) {
                Some((hit, normal)) => (hit, normal),
                None => return,
            }
        };
        let (h, normal) = hit;
        let px = h[0] + normal[0];
        let py = h[1] + normal[1];
        let pz = h[2] + normal[2];
        // Don't place inside the player.
        let feet = [self.camera[0], self.camera[1] - self.eye_height, self.camera[2]];
        let r = self.player_radius;
        let hgt = self.player_height;
        let overlaps_player = (px as f32) < feet[0] + r
            && (px as f32 + 1.0) > feet[0] - r
            && (py as f32) < feet[1] + hgt
            && (py as f32 + 1.0) > feet[1]
            && (pz as f32) < feet[2] + r
            && (pz as f32 + 1.0) > feet[2] - r;
        if overlaps_player {
            return;
        }
        let block = HOTBAR_PAGES[self.hotbar_page.min(HOTBAR_PAGES.len() - 1)][self.hotbar_index];
        let changed = {
            let Some(world) = &mut self.world else { return };
            world.set_block(px, py, pz, block)
        };
        if changed {
            self.mark_dirty_around([px, py, pz]);
        }
    }

    /// Mark the chunk containing `pos` (and neighbours if on a border) dirty.
    fn mark_dirty_around(&mut self, pos: [i32; 3]) {
        let cx = (pos[0] as f32 / world::CHUNK_SIZE as f32).floor() as i32;
        let cz = (pos[2] as f32 / world::CHUNK_SIZE as f32).floor() as i32;
        for ox in -1..=1 {
            for oz in -1..=1 {
                self.dirty_chunks.insert((cx + ox, cz + oz));
            }
        }
    }

    /// Stream chunks around the player and remesh dirty/new chunks.
    fn update_chunks(&mut self) {
        let Some(world) = &mut self.world else { return };
        let pcx = (self.camera[0] / world::CHUNK_SIZE as f32).floor() as i32;
        let pcz = (self.camera[2] / world::CHUNK_SIZE as f32).floor() as i32;
        // A `/render` change takes effect immediately: force a re-stream
        // even if the player hasn't moved a chunk.
        let radius_changed = world.view_radius_chunks != self.last_stream_radius;
        if radius_changed {
            self.last_stream_radius = world.view_radius_chunks;
            self.last_player_chunk = (i32::MIN, i32::MIN);
        }
        if (pcx, pcz) == self.last_player_chunk {
            // Still handle dirty edits and any chunks delivered by the worker.
            let drained = world.poll_worker();
            for c in drained {
                self.dirty_chunks.insert(c);
            }
            self.remesh_dirty();
            return;
        }
        let prev_chunk = self.last_player_chunk;
        self.last_player_chunk = (pcx, pcz);
        vlog!("[stream] entering chunk ({},{}) from ({},{})", pcx, pcz, prev_chunk.0, prev_chunk.1);

        let t0 = crate::time::Instant::now();
        let generated = world.stream_around(self.camera[0], self.camera[2]);
        let stream_ms = t0.elapsed().as_secs_f32() * 1000.0;
        for c in generated {
            self.dirty_chunks.insert(c);
        }
        // Drop GPU meshes for chunks that were unloaded.
        let live: HashSet<(i32, i32)> = world.chunks.keys().copied().collect();
        self.chunk_meshes.retain(|k, _| live.contains(k));
        if stream_ms > 5.0 || log::verbose() {
            vlog!(
                "[stream] chunk ({},{}) stream {:.1} ms, chunks={} meshes={}",
                pcx, pcz, stream_ms, world.chunks.len(), self.chunk_meshes.len()
            );
        }

        self.remesh_dirty();
    }

    fn remesh_dirty(&mut self) {
        const REMESH_BUDGET: crate::time::Duration = crate::time::Duration::from_millis(6);
        self.remesh_dirty_budgeted(REMESH_BUDGET);
    }

    /// Rebuild dirty chunk meshes, stopping once `budget` has elapsed (at least
    /// one chunk is always rebuilt if any are pending). Remaining chunks stay in
    /// `dirty_chunks` for later frames.
    fn remesh_dirty_budgeted(&mut self, budget: crate::time::Duration) {
        if self.dirty_chunks.is_empty() {
            return;
        }
        let t0 = crate::time::Instant::now();
        let dirty_count = self.dirty_chunks.len();
        let pcx = (self.camera[0] / world::CHUNK_SIZE as f32).floor() as i32;
        let pcz = (self.camera[2] / world::CHUNK_SIZE as f32).floor() as i32;
        // Work through dirty chunks nearest-first, and cap the time spent per
        // frame so a burst of newly streamed chunks doesn't stall the frame.
        let mut dirty: Vec<(i32, i32)> = self.dirty_chunks.drain().collect();
        dirty.sort_by_key(|&(cx, cz)| (cx - pcx).pow(2) + (cz - pcz).pow(2));
        let mut deferred: Vec<(i32, i32)> = Vec::new();
        let Some(device) = &self.device else { return };
        let Some(queue) = &self.queue else { return };
        let Some(world) = &self.world else { return };

        let mut done = 0usize;
        for (idx, (cx, cz)) in dirty.iter().copied().enumerate() {
            if done > 0 && t0.elapsed() >= budget {
                deferred.extend(dirty[idx..].iter().copied());
                break;
            }
            done += 1;
            if !world.chunks.contains_key(&(cx, cz)) {
                self.chunk_meshes.remove(&(cx, cz));
                continue;
            }
            let t1 = crate::time::Instant::now();
            let chunk_mesh = mesh::build_chunk_mesh(world, cx, cz);
            let opaque = build_gpu_mesh(device, queue, &chunk_mesh.opaque);
            let water = build_gpu_mesh(device, queue, &chunk_mesh.water);
            let transparent = build_gpu_mesh(device, queue, &chunk_mesh.transparent);
            self.chunk_meshes.insert((cx, cz), ChunkGpu { opaque, water, transparent });
            let ms = t1.elapsed().as_secs_f32() * 1000.0;
            if ms > 30.0 {
                vlog!("[mesh] chunk ({},{}) took {:.1} ms", cx, cz, ms);
            }
        }
        for c in deferred {
            self.dirty_chunks.insert(c);
        }
        let total_ms = t0.elapsed().as_secs_f32() * 1000.0;
        if total_ms > 25.0 || log::verbose() {
            vlog!(
                "[mesh] remeshed {}/{} chunks in {:.1} ms",
                done, dirty_count, total_ms
            );
        }
    }
}

/// Rebuild and upload the animal herd mesh. Free function taking the disjoint
/// fields so it can be called while `res` (a borrow of `self.resources`) is
/// alive in the render function.
fn upload_animal_mesh(
    herd: &animals::Herd,
    vertex_buffer: &mut Option<wgpu::Buffer>,
    index_buffer: &mut Option<wgpu::Buffer>,
    vertex_capacity: &mut usize,
    index_capacity: &mut usize,
    index_count: &mut u32,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) {
    let (verts, indices) = herd.build_mesh();
    *index_count = indices.len() as u32;
    if verts.is_empty() || indices.is_empty() {
        return;
    }
    let vbytes = bytemuck::cast_slice(&verts);
    if *vertex_capacity < vbytes.len() || vertex_buffer.is_none() {
        let cap = (vbytes.len() * 2).max(64 * 1024);
        *vertex_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("animal_vertices"),
            size: cap as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        *vertex_capacity = cap;
    }
    queue.write_buffer(vertex_buffer.as_ref().unwrap(), 0, vbytes);
    let ibytes = bytemuck::cast_slice(&indices);
    if *index_capacity < ibytes.len() || index_buffer.is_none() {
        let cap = (ibytes.len() * 2).max(32 * 1024);
        *index_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("animal_indices"),
            size: cap as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        *index_capacity = cap;
    }
    queue.write_buffer(index_buffer.as_ref().unwrap(), 0, ibytes);
}

/// Build a low-detail mesh for the far-distance terrain from the coarse LOD
/// heightmap. Cells that fall inside the loaded detailed chunk window are
/// skipped (the detailed meshes cover them). The grid is continuous (sloped
/// quads, no gaps) and uses the same textured vertex format as chunks, so the
/// scene/water pipelines draw it with real sun shading and aerial perspective.
fn build_far_mesh(
    world: &world::World,
    lod: &world::FarLod,
) -> (mesh::MeshBuffers, mesh::MeshBuffers) {
    let mut opaque = mesh::MeshBuffers::default();
    let mut water = mesh::MeshBuffers::default();
    let n = lod.size;
    let cell = lod.cell;
    let not_loaded = |cx: i32, cz: i32| -> bool {
        let wx = lod.origin[0] + cx * cell + cell / 2;
        let wz = lod.origin[1] + cz * cell + cell / 2;
        !world.chunk_loaded(wx >> 4, wz >> 4)
    };
    // Continuous grid vertex heights: min over the 4 adjacent cells.
    let mut gh = vec![f32::NAN; (n + 1) * (n + 1)];
    let mut gtop = vec![0u8; (n + 1) * (n + 1)];
    let mut gwater = vec![false; (n + 1) * (n + 1)];
    for gz in 0..=n {
        for gx in 0..=n {
            let mut mh = i16::MAX;
            let mut wt = false;
            let mut top = 0u8;
            let mut any = false;
            for dz in -1..=1i32 {
                for dx in -1..=1i32 {
                    let cx = gx as i32 + dx;
                    let cz = gz as i32 + dz;
                    if cx < 0 || cz < 0 || cx >= n as i32 || cz >= n as i32 {
                        continue;
                    }
                    let i = cx as usize + cz as usize * n;
                    let h = lod.heights[i];
                    if h == i16::MIN {
                        continue;
                    }
                    any = true;
                    if h < mh {
                        mh = h;
                        wt = lod.water[i];
                        top = lod.top[i];
                    }
                }
            }
            if any {
                gh[gx + gz * (n + 1)] = mh as f32 + 1.0;
                gtop[gx + gz * (n + 1)] = top;
                gwater[gx + gz * (n + 1)] = wt;
            }
        }
    }
    for cz in 0..n {
        for cx in 0..n {
            if !not_loaded(cx as i32, cz as i32) {
                continue;
            }
            let i = cx + cz * n;
            let h = lod.heights[i];
            if h == i16::MIN {
                continue;
            }
            if lod.water[i] {
                // Flat water quad at the cell's water height.
                let y = h as f32 + 0.9;
                let x0 = (lod.origin[0] + cx as i32 * cell) as f32;
                let z0 = (lod.origin[1] + cz as i32 * cell) as f32;
                let x1 = x0 + cell as f32;
                let z1 = z0 + cell as f32;
                let vi = water.vertices.len() as u32;
                for (p, uv) in [
                    ([x0, y, z0], [0.0f32, 0.0f32]),
                    ([x1, y, z0], [1.0, 0.0]),
                    ([x1, y, z1], [1.0, 1.0]),
                    ([x0, y, z1], [0.0, 1.0]),
                ] {
                    water.vertices.push(mesh::Vertex {
                        pos: p,
                        normal: [0.0, 1.0, 0.0],
                        uv,
                        block_type: world::Block::Water as u8 as f32,
                        ao: 1.0,
                    });
                }
                water.indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi, vi + 2, vi + 3]);
                continue;
            }
            let (gx, gz) = (cx, cz);
            let h00 = gh[gx + gz * (n + 1)];
            let h10 = gh[gx + 1 + gz * (n + 1)];
            let h01 = gh[gx + (gz + 1) * (n + 1)];
            let h11 = gh[gx + 1 + (gz + 1) * (n + 1)];
            if h00.is_nan() || h10.is_nan() || h01.is_nan() || h11.is_nan() {
                continue;
            }
            // Pick the atlas tile from height and the recorded top block.
            let top = lod.top[i] as u8;
            let minh = h00.min(h10).min(h01).min(h11);
            let maxh = h00.max(h10).max(h01).max(h11);
            let tile = if top == world::Block::Water as u8 {
                textures::TILE_SAND
            } else if top == world::Block::Snow as u8 || maxh > 222.0 {
                textures::TILE_SNOW
            } else if minh > 186.0 {
                textures::TILE_STONE
            } else if top == world::Block::Sand as u8 {
                textures::TILE_SAND
            } else {
                textures::TILE_GRASS_TOP
            };
            let bt = if tile == textures::TILE_SNOW {
                world::Block::Snow as u8
            } else if tile == textures::TILE_STONE {
                world::Block::Stone as u8
            } else if tile == textures::TILE_SAND {
                world::Block::Sand as u8
            } else {
                world::Block::Grass as u8
            };
            let [u0, v0, u1, v1] = textures::tile_uv(tile);
            let x0 = (lod.origin[0] + cx as i32 * cell) as f32;
            let z0 = (lod.origin[1] + cz as i32 * cell) as f32;
            let x1 = x0 + cell as f32;
            let z1 = z0 + cell as f32;
            let vi = opaque.vertices.len() as u32;
            let pts = [
                ([x0, h00, z0], [u0, v1]),
                ([x1, h10, z0], [u1, v1]),
                ([x1, h11, z1], [u1, v0]),
                ([x0, h01, z1], [u0, v0]),
            ];
            // Per-vertex slope normals from the height field so the terrain is
            // lit by the sun instead of looking flat.
            let cellf = cell as f32;
            for (pi, (p, uv)) in pts.iter().enumerate() {
                let (vgx, vgz) = match pi {
                    0 => (gx, gz),
                    1 => (gx + 1, gz),
                    2 => (gx + 1, gz + 1),
                    _ => (gx, gz + 1),
                };
                let hc = gh[vgx + vgz * (n + 1)];
                let hl = if vgx > 0 { gh[vgx - 1 + vgz * (n + 1)] } else { hc };
                let hr = if vgx < n { gh[vgx + 1 + vgz * (n + 1)] } else { hc };
                let hu = if vgz > 0 { gh[vgx + (vgz - 1) * (n + 1)] } else { hc };
                let hd = if vgz < n { gh[vgx + (vgz + 1) * (n + 1)] } else { hc };
                if hl.is_nan() { }
                let dx = (hr - hl) / (cellf * 1.0);
                let dz = (hd - hu) / (cellf * 1.0);
                let len = (dx * dx + 1.0 + dz * dz).sqrt();
                let nrm = [(-dx / len), 1.0 / len, (-dz / len)];
                opaque.vertices.push(mesh::Vertex {
                    pos: *p,
                    normal: nrm,
                    uv: *uv,
                    block_type: bt as f32,
                    ao: 1.0,
                });
            }            opaque.indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi, vi + 2, vi + 3]);
        }
    }
    (opaque, water)
}

/// Build the very-far continental backdrop: a coarse terrain mesh sampled
/// from the European continent model (continuous Alpine belt near the Swiss
/// regions, then foothills/plains, then an irregular coastline and open sea
/// out to the horizon). Cells inside the detailed far-LOD window are skipped
/// so the two layers meet without overlapping.
fn build_continent_mesh(
    center: [i32; 2],
    lod: &world::FarLod,
) -> (mesh::MeshBuffers, mesh::MeshBuffers) {
    const CELL: i32 = 64;
    const RAD: i32 = 112; // 112 * 64 = 7168 blocks in every direction
    let mut opaque = mesh::MeshBuffers::default();
    let mut water = mesh::MeshBuffers::default();
    let origin = [
        (center[0] - RAD * CELL).div_euclid(CELL) * CELL,
        (center[1] - RAD * CELL).div_euclid(CELL) * CELL,
    ];
    // Window covered by the detailed far LOD (leave a small margin). Only skip
    // it when the build centre actually lies inside it; after a long world-map
    // jump the stale LOD may be elsewhere, so the backdrop must fill the gap.
    let lx0 = lod.origin[0] as f32 + 8.0;
    let lz0 = lod.origin[1] as f32 + 8.0;
    let lx1 = lod.origin[0] as f32 + (lod.size as i32 * lod.cell) as f32 - 8.0;
    let lz1 = lod.origin[1] as f32 + (lod.size as i32 * lod.cell) as f32 - 8.0;
    let cf = [center[0] as f32, center[1] as f32];
    let lod_covers_center = cf[0] > lx0 && cf[0] < lx1 && cf[1] > lz0 && cf[1] < lz1;
    let (lod_x0, lod_z0, lod_x1, lod_z1) = if lod_covers_center {
        (lx0, lz0, lx1, lz1)
    } else {
        (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY)
    };
    let n = (RAD * 2) as usize;
    let mut hs = vec![f32::NAN; (n + 1) * (n + 1)];
    let mut ws = vec![false; (n + 1) * (n + 1)];
    let mut tops = vec![0u8; (n + 1) * (n + 1)];
    for gz in 0..=n {
        for gx in 0..=n {
            let wx = origin[0] + gx as i32 * CELL;
            let wz = origin[1] + gz as i32 * CELL;
            let wxf = wx as f32;
            let wzf = wz as f32;
            let inside_lod = (wxf > lod_x0) && (wxf < lod_x1) && (wzf > lod_z0) && (wzf < lod_z1);
            if inside_lod {
                continue;
            }
            let h = europe::height(wx as f32, wz as f32);
            let hi = h.round() as i32;
            let water = hi < world::SEA_LEVEL;
            hs[gx + gz * (n + 1)] = if water { world::SEA_LEVEL as f32 } else { hi as f32 + 1.0 };
            ws[gx + gz * (n + 1)] = water;
            tops[gx + gz * (n + 1)] = europe::top_block(h, wx, wz) as u8;
        }
    }
    let cellf = CELL as f32;
    for cz in 0..n {
        for cx in 0..n {
            let i00 = cx + cz * (n + 1);
            let i10 = cx + 1 + cz * (n + 1);
            let i01 = cx + (cz + 1) * (n + 1);
            let i11 = cx + 1 + (cz + 1) * (n + 1);
            if hs[i00].is_nan() || hs[i10].is_nan() || hs[i01].is_nan() || hs[i11].is_nan() {
                continue;
            }
            let x0 = (origin[0] + cx as i32 * CELL) as f32;
            let z0 = (origin[1] + cz as i32 * CELL) as f32;
            let x1 = x0 + cellf;
            let z1 = z0 + cellf;
            // Any corner underwater -> water quad at sea level.
            if ws[i00] || ws[i10] || ws[i01] || ws[i11] {
                let (mut mn, mut mx) = (f32::MAX, f32::MIN);
                for &h in &[hs[i00], hs[i10], hs[i01], hs[i11]] {
                    mn = mn.min(h);
                    mx = mx.max(h);
                }
                // Only fully submerged cells get a flat sea quad; coastal
                // mixed cells keep their terrain (beach appears at sea level).
                if mx <= world::SEA_LEVEL as f32 + 0.5 {
                    let y = world::SEA_LEVEL as f32 + 0.9;
                    let vi = water.vertices.len() as u32;
                    for (p, uv) in [
                        ([x0, y, z0], [0.0f32, 0.0f32]),
                        ([x1, y, z0], [1.0, 0.0]),
                        ([x1, y, z1], [1.0, 1.0]),
                        ([x0, y, z1], [0.0, 1.0]),
                    ] {
                        water.vertices.push(mesh::Vertex {
                            pos: p,
                            normal: [0.0, 1.0, 0.0],
                            uv,
                            block_type: world::Block::Water as u8 as f32,
                            ao: 1.0,
                        });
                    }
                    water.indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi + 2, vi + 3, vi]);
                    let _ = mn;
                    continue;
                }
            }
            let minh = hs[i00].min(hs[i10]).min(hs[i01]).min(hs[i11]);
            let maxh = hs[i00].max(hs[i10]).max(hs[i01]).max(hs[i11]);
            let top = tops[i00];
            let (tile, bt) = if minh <= world::SEA_LEVEL as f32 + 1.0 {
                (textures::TILE_SAND, world::Block::Sand as u8)
            } else if maxh > 222.0 || top == world::Block::Snow as u8 {
                (textures::TILE_SNOW, world::Block::Snow as u8)
            } else if minh > 186.0 || top == world::Block::Stone as u8 {
                (textures::TILE_STONE, world::Block::Stone as u8)
            } else {
                (textures::TILE_GRASS_TOP, world::Block::Grass as u8)
            };
            let [u0, v0, u1, v1] = textures::tile_uv(tile);
            let vi = opaque.vertices.len() as u32;
            let pts = [
                ([x0, hs[i00], z0], [u0, v1], cx, cz),
                ([x1, hs[i10], z0], [u1, v1], cx + 1, cz),
                ([x1, hs[i11], z1], [u1, v0], cx + 1, cz + 1),
                ([x0, hs[i01], z1], [u0, v0], cx, cz + 1),
            ];
            for (p, uv, vx, vz) in pts {
                let hc = hs[vx + vz * (n + 1)];
                let hl = if vx > 0 { hs[vx - 1 + vz * (n + 1)] } else { hc };
                let hr = if vx < n { hs[vx + 1 + vz * (n + 1)] } else { hc };
                let hu = if vz > 0 { hs[vx + (vz - 1) * (n + 1)] } else { hc };
                let hd = if vz < n { hs[vx + (vz + 1) * (n + 1)] } else { hc };
                let hl = if hl.is_nan() { hc } else { hl };
                let hr = if hr.is_nan() { hc } else { hr };
                let hu = if hu.is_nan() { hc } else { hu };
                let hd = if hd.is_nan() { hc } else { hd };
                let dx = (hr - hl) / (cellf * 2.0);
                let dz = (hd - hu) / (cellf * 2.0);
                let len = (dx * dx + 1.0 + dz * dz).sqrt();
                opaque.vertices.push(mesh::Vertex {
                    pos: p,
                    normal: [-dx / len, 1.0 / len, -dz / len],
                    uv,
                    block_type: bt as f32,
                    ao: 1.0,
                });
            }
            opaque.indices.extend_from_slice(&[vi, vi + 1, vi + 2, vi, vi + 2, vi + 3]);
        }
    }
    (opaque, water)
}

/// Build an RGBA minimap image from the far LOD heightmap, centered on
/// `center` (world block coords) and covering `span` blocks across. Cells
/// outside the LOD are filled with a dark blue.
fn build_minimap_image(
    lod: &world::FarLod,
    center: [i32; 2],
    span: i32,
    size: usize,
) -> Vec<u8> {
    let mut img = vec![0u8; size * size * 4];
    let sea = world::SEA_LEVEL as f32;
    for py in 0..size {
        for px in 0..size {
            let fx = px as f32 / (size - 1) as f32 - 0.5;
            let fz = py as f32 / (size - 1) as f32 - 0.5;
            let wx = center[0] as f32 + fx * span as f32;
            let wz = center[1] as f32 + fz * span as f32;
            let (r, g, b) = match lod.cell_at(wx.floor() as i32, wz.floor() as i32) {
                Some((cx, cz)) => {
                    let i = lod.idx(cx, cz);
                    let h = lod.heights[i];
                    if h == i16::MIN {
                        (18, 32, 56)
                    } else if lod.water[i] {
                        // Water: soft depth shade by distance from land, with
                        // round falloff so lakes and coasts read organically
                        // instead of as square pools.
                        let gx = cx as i32;
                        let gz = cz as i32;
                        let mut shore = 24.0f32;
                        for dz in -6..=6i32 {
                            for dx in -6..=6i32 {
                                let nx = gx + dx;
                                let nz = gz + dz;
                                if nx >= 0 && nz >= 0 && nx < lod.size as i32 && nz < lod.size as i32 {
                                    let j = nx as usize + nz as usize * lod.size;
                                    if !lod.water[j] {
                                        let d = (dx as f32).hypot(dz as f32);
                                        shore = shore.min(d);
                                    }
                                }
                            }
                        }
                        let t = (shore / 6.0).clamp(0.0, 1.0);
                        let t = t * t * (3.0 - 2.0 * t);
                        (
                            (36.0 + 22.0 * (1.0 - t)) as u8,
                            (94.0 + 40.0 * (1.0 - t)) as u8,
                            (118.0 + 34.0 * (1.0 - t)) as u8,
                        )
                    } else {
                        let hf = h as f32;
                        let top = lod.top[i];
                        if top == world::Block::Snow as u8 || hf > 222.0 {
                            let t = ((hf - 222.0) / 50.0).clamp(0.0, 1.0);
                            ((238.0 - 20.0 * t) as u8, (240.0 - 16.0 * t) as u8, (246.0 - 6.0 * t) as u8)
                        } else if hf > 186.0 {
                            let t = ((hf - 158.0) / 32.0).clamp(0.0, 1.0);
                            (
                                (120.0 + 70.0 * t) as u8,
                                (116.0 + 70.0 * t) as u8,
                                (106.0 + 74.0 * t) as u8,
                            )
                        } else {
                            // Lowland: lighten with height, darken near water.
                            let t = ((hf - (sea + 1.0)) / 30.0).clamp(0.0, 1.0);
                            let dir = (((wx * 0.05).sin() + (wz * 0.05).cos()) * 0.5 + 0.5) * 10.0;
                            (
                                (74.0 + 30.0 * t + dir) as u8,
                                (120.0 + 26.0 * t + dir * 1.2) as u8,
                                (62.0 + 8.0 * t) as u8,
                            )
                        }
                    }
                }
                None => {
                    // Beyond the detailed LOD: sample the continental Europe
                    // model so zooming out shows the Alps, plains and sea.
                    let h = europe::height(wx, wz);
                    if h < sea {
                        let t = ((-(h - sea)) / 30.0).clamp(0.0, 1.0);
                        (
                            (26.0 + 36.0 * t) as u8,
                            (74.0 + 42.0 * t) as u8,
                            (104.0 + 40.0 * t) as u8,
                        )
                    } else {
                        let kind = if wx.abs() > 4000.0 || wz.abs() > 4000.0 {
                            worldmap::surface_kind(h, wx, wz)
                        } else {
                            europe::top_block(h, wx.floor() as i32, wz.floor() as i32) as u8
                        };
                        match kind {
                            0 => (34, 86, 112),
                            1 => (212, 196, 142),
                            4 => (236, 240, 248),
                            3 => (146, 142, 132),
                            _ => {
                                let t = ((h - sea) / 40.0).clamp(0.0, 1.0);
                                (
                                    (78.0 + 24.0 * t) as u8,
                                    (126.0 + 20.0 * t) as u8,
                                    (66.0 + 8.0 * t) as u8,
                                )
                            }
                        }
                    }
                }
            };
            let i = (px + py * size) * 4;
            img[i] = r;
            img[i + 1] = g;
            img[i + 2] = b;
            img[i + 3] = 255;
        }
    }
    img
}

/// Build the whole-world map image (equirectangular, 2:1) from the Earth
/// land/sea mask and terrain model: oceans with depth shading, continents,
/// deserts, mountain ranges, snow and polar ice. Used by the expanded N map.
fn build_worldmap_image() -> (usize, usize, Vec<u8>) {
    let w = 768usize;
    let h = 384usize;
    let mut img = vec![0u8; w * h * 4];
    for py in 0..h {
        let lat = worldmap::LAT_TOP
            - (py as f32 + 0.5) / h as f32 * (worldmap::LAT_TOP - worldmap::LAT_BOT);
        for px in 0..w {
            let lon = -180.0 + (px as f32 + 0.5) / w as f32 * 360.0;
            let (wx, wz) = worldmap::geo_to_world(lon, lat);
            let hh = worldmap::terrain_height(wx, wz);
            let sea = world::SEA_LEVEL as f32;
            let (r, g, b) = if hh < sea {
                let t = ((sea - hh) / 30.0).clamp(0.0, 1.0);
                (
                    (40.0 + 18.0 * (1.0 - t)) as u8,
                    (92.0 + 26.0 * (1.0 - t)) as u8,
                    (128.0 + 26.0 * (1.0 - t)) as u8,
                )
            } else if lat > 70.0 || lat < -61.0 {
                (232, 238, 246)
            } else {
                // Hillshade from the terrain gradient so ranges read clearly.
                let e = 60.0f32;
                let hx = worldmap::terrain_height(wx + e, wz) - worldmap::terrain_height(wx - e, wz);
                let hz = worldmap::terrain_height(wx, wz + e) - worldmap::terrain_height(wx, wz - e);
                let shade: f32 = (0.5f32 - (hx * 0.6 + hz * 0.4) * 0.045).clamp(0.35, 1.35);
                let kind = worldmap::surface_kind(hh, wx, wz);
                let base: (f32, f32, f32) = match kind {
                    4 => (232.0, 238.0, 246.0),
                    3 => (150.0, 144.0, 132.0),
                    1 => (206.0, 184.0, 128.0),
                    _ => {
                        // Biome colouring: desert belts in the subtropics,
                        // temperate forest/meadow in mid-latitudes, taiga and
                        // tundra toward the poles.
                        let alat = lat.abs();
                        let patch = (worldmap::terrain_height(wx * 0.6, wz * 0.6) / 40.0).fract();
                        let dry = ((alat - 15.0) / 8.0).clamp(0.0, 1.0)
                            * ((32.0 - alat) / 8.0).clamp(0.0, 1.0)
                            * (0.75 + 0.25 * (patch.sin().abs()));
                        let tundra = ((alat - 52.0) / 14.0).clamp(0.0, 1.0);
                        let green = (
                            84.0 - 22.0 * tundra,
                            134.0 - 26.0 * tundra - 14.0 * (1.0 - dry),
                            68.0 - 10.0 * tundra,
                        );
                        let desert = (208.0, 186.0, 132.0);
                        let taiga = (86.0, 108.0, 78.0);
                        let mixed = (
                            green.0 * (1.0 - dry) + desert.0 * dry,
                            green.1 * (1.0 - dry) + desert.1 * dry,
                            green.2 * (1.0 - dry) + desert.2 * dry,
                        );
                        (
                            mixed.0 * (1.0 - tundra * 0.3) + taiga.0 * tundra * 0.3,
                            mixed.1 * (1.0 - tundra * 0.3) + taiga.1 * tundra * 0.3,
                            mixed.2 * (1.0 - tundra * 0.3) + taiga.2 * tundra * 0.3,
                        )
                    }
                };
                (
                    (base.0 * shade).clamp(0.0, 255.0) as u8,
                    (base.1 * shade).clamp(0.0, 255.0) as u8,
                    (base.2 * shade).clamp(0.0, 255.0) as u8,
                )
            };
            let i = (px + py * w) * 4;
            img[i] = r;
            img[i + 1] = g;
            img[i + 2] = b;
            img[i + 3] = 255;
        }
    }
    (w, h, img)
}

fn build_gpu_mesh(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffers: &mesh::MeshBuffers,
) -> Option<GpuMesh> {
    if buffers.is_empty() {
        return None;
    }
    let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("chunk_vertices"),
        size: (buffers.vertices.len() * std::mem::size_of::<mesh::Vertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&vertex_buffer, 0, bytemuck::cast_slice(&buffers.vertices));

    let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("chunk_indices"),
        size: (buffers.indices.len() * std::mem::size_of::<u32>()) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&index_buffer, 0, bytemuck::cast_slice(&buffers.indices));

    Some(GpuMesh {
        vertex_buffer,
        index_buffer,
        index_count: buffers.indices.len() as u32,
    })
}

impl VoxelApp {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        let attrs = {
            #[allow(unused_mut)]
            let mut a = WindowAttributes::default()
                .with_title("VoxelGame Ã¢â‚¬â€ Rust + Vulkan + SEUS shaders + DLSS")
                .with_inner_size(winit::dpi::PhysicalSize::new(
                    env_var("VOXEL_W").and_then(|s| s.parse().ok()).unwrap_or(1280u32),
                    env_var("VOXEL_H").and_then(|s| s.parse().ok()).unwrap_or(720u32),
                ));
            // Use the page's #voxel-canvas element instead of winit creating
            // and appending its own (which would hide the game off-screen).
            #[cfg(target_arch = "wasm32")]
            {
                use wasm_bindgen::JsCast;
                use winit::platform::web::WindowAttributesExtWebSys;
                if let Some(canvas) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("voxel-canvas"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
                {
                    a = a.with_canvas(Some(canvas));
                }
            }
            a
        };
        let window = Arc::new(event_loop.create_window(attrs).unwrap());

        #[cfg(target_arch = "wasm32")]
        {
            // pollster::block_on waits on a Condvar, which wasm doesn't have.
            // Kick off the async adapter/device request and pick the result up
            // in `about_to_wait` once the future resolves.
            let slot: std::sync::Arc<std::sync::Mutex<Option<PendingGpu>>> =
                std::sync::Arc::new(std::sync::Mutex::new(None));
            let slot2 = std::sync::Arc::clone(&slot);
            let win = Arc::clone(&window);
            wasm_bindgen_futures::spawn_local(async move {
                let gpu = renderer::create_device(&win).await;
                if let Ok(mut g) = slot2.lock() {
                    *g = Some(gpu);
                }
            });
            self.pending_gpu = Some(slot);
            self.window = Some(window);
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
        let (device, queue, surface, format, adapter, surface_config) =
            pollster::block_on(renderer::create_device(&window));
        self.finish_gpu_init(&window, device, queue, surface, format, adapter, surface_config);
        }
    }
}

impl VoxelApp {
    fn finish_gpu_init(
        &mut self,
        window: &Arc<Window>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        surface: wgpu::Surface<'static>,
        format: wgpu::TextureFormat,
        adapter: wgpu::Adapter,
        surface_config: wgpu::SurfaceConfiguration,
    ) {
        // Remember the adapter details for the on-screen system-info report.
        {
            let info = adapter.get_info();
            self.gpu_name = info.name.clone();
            self.gpu_backend = format!("{:?}", info.backend);
        }

        #[cfg(target_arch = "wasm32")]
        let size = wasm_canvas_size();
        #[cfg(not(target_arch = "wasm32"))]
        let size = window.inner_size();
        let resources = renderer::create_resources(&device, &queue, format, size.width, size.height);

        let dlss_ok = if cfg!(target_arch = "wasm32") {
            false // NGX/Vulkan DLLs don't exist on the web; DLSS is off.
        } else {
            renderer::init_dlss_vulkan(&device, &adapter, &mut self.dlss)
        };
        eprintln!("[dlss] init_vulkan => {}", dlss_ok);
        eprintln!("[dlss] {}", dlss::status_string());
        // The DLSS feature is created lazily on the first frame that has a real
        // Vulkan command buffer (NGX rejects a null one).

        let startup_t0 = crate::time::Instant::now();
        let mut world = world::World::new();
        // Generate the initial area around the spawn: hand the request to the
        // worldgen worker, then wait until the local chunk window is filled so
        // spawn selection has terrain to inspect.
        world.stream_around(0.0, 0.0);
        let want_initial = ((world.view_radius_chunks * 2 + 1) * (world.view_radius_chunks * 2 + 1)) as usize;
        let got = world.wait_for_initial_chunks(want_initial, crate::time::Duration::from_secs(90));
        logline!(
            "[boot] initial worldgen: {} chunks ready in {:.0} ms",
            world.chunks.len(),
            startup_t0.elapsed().as_secs_f32() * 1000.0
        );
        let _ = got;

        // Spawn on land, standing on the surface.
        let (spawn_pos, spawn_pitch, spawn_yaw) = find_land_spawn(&world);
        logline!("[spawn] pos {:?} pitch {} yaw {}", spawn_pos, spawn_pitch, spawn_yaw);
        self.camera = spawn_pos;
        self.pitch = spawn_pitch;
        self.yaw = spawn_yaw;
        // Hand-made Swiss alpine lake near the spawn (VOXEL_NO_POND=1 skips it
        // to get the pure procedural world back). The player spawns on the
        // lakeshore looking across the water.
        if !env_is("VOXEL_NO_POND") {
            if let Some((pond, remeshed, (shore_pos, shore_yaw, shore_pitch))) =
                world.design_pond(spawn_pos)
            {
                eprintln!(
                    "[pond] Swiss lake at ({}, {}), water level {}, {} chunks reshaped, spawn {:?}",
                    pond.center[0], pond.center[1], pond.wy, remeshed.len(), shore_pos
                );
                for c in remeshed {
                    self.dirty_chunks.insert(c);
                }
                self.camera = shore_pos;
                self.yaw = shore_yaw;
                self.pitch = shore_pitch;
                self.pond_center = Some((pond.center, pond.wy));
                // Safety: if the spawn column is somehow blocked (e.g. a
                // plant/tree grown there), lift the camera until the player's
                // bounding box is free so movement/collision can't wedge us.
                let mut lifts = 0;
                while self.spawn_blocked(&world) && lifts < 16 {
                    self.camera[1] += 1.0;
                    lifts += 1;
                }
            } else {
                eprintln!("[pond] no suitable site near spawn; world stays procedural");
            }
            // Region #2: Zermatt / Matterhorn, placed away from the valley.
            if world.zermatt().is_none() {
                let remeshed = world.design_zermatt();
                if let Some(z) = world.zermatt() {
                    eprintln!(
                        "[region] Zermatt at ({}, {}), water level {}, {} chunks reshaped",
                        z.center[0],
                        z.center[1],
                        z.wy(),
                        remeshed.len()
                    );
                    for c in remeshed {
                        self.dirty_chunks.insert(c);
                    }
                }
            }
            // Region #3: Paris, at its real geographic spot on the world map.
            if world.paris().is_none() {
                let remeshed = world.design_paris();
                if let Some(p) = world.paris() {
                    eprintln!(
                        "[region] Paris at ({}, {}), ground level {}, {} chunks reshaped, {} landmarks",
                        p.center[0],
                        p.center[1],
                        p.wy,
                        remeshed.len(),
                        p.landmarks.len()
                    );
                    for c in remeshed {
                        self.dirty_chunks.insert(c);
                    }
                }
            }
            // Region #4: the imported Medieval City (Minecraft save), rebuilt
            // on a coastal spot of the whole-Earth map.
            if world.medieval().is_none() {
                let remeshed = world.design_medieval();
                if let Some(m) = world.medieval() {
                    eprintln!(
                        "[region] Medieval City at ({}, {}), ground level {}, {} chunks reshaped",
                        m.center[0],
                        m.center[1],
                        m.wy(),
                        remeshed.len()
                    );
                    for c in remeshed {
                        self.dirty_chunks.insert(c);
                    }
                }
            }
        }
        // Debug: VOXEL_AIR lifts the camera high above the terrain for an
        // overview (used to check chunk seams and worldgen quality).
        if env_is("VOXEL_AIR") {
            let top = column_top(&world, self.camera[0] as i32, self.camera[2] as i32);
            self.camera[1] = top as f32 + 40.0;
            self.pitch = -0.95;
            self.flying = true;
            eprintln!("[spawn] AIR overview -> {:?}", self.camera);
        }
        // Debug: VOXEL_DEEP raises the camera high over the deepest water so the
        // deep-ocean swirl can be inspected.
        if env_is("VOXEL_DEEP") {
            let mut best = (0i32, 0i32, 0i32);
            for x in -100..100 {
                for z in -100..100 {
                    let mut d = 0;
                    for y in 1..world::SEA_LEVEL {
                        if world.get(x, y, z) == world::Block::Water as u8 {
                            d += 1;
                        }
                    }
                    if d > best.2 {
                        best = (x, z, d);
                    }
                }
            }
            self.camera = [best.0 as f32 + 0.5, world::SEA_LEVEL as f32 + 3.0, best.1 as f32 + 0.5];
            self.pitch = -0.22;
            eprintln!("[spawn] DEEP override -> {:?} depth {}", self.camera, best.2);
        }
        // Debug: VOXEL_UNDER submerges the camera just below the surface over the
        // deepest water so the underwater caustics can be inspected.
        if env_is("VOXEL_UNDER") {
            let mut best = (0i32, 0i32, 0i32);
            for x in -100..100 {
                for z in -100..100 {
                    let mut d = 0;
                    for y in 1..world::SEA_LEVEL {
                        if world.get(x, y, z) == world::Block::Water as u8 {
                            d += 1;
                        }
                    }
                    if d > best.2 {
                        best = (x, z, d);
                    }
                }
            }
            self.camera = [best.0 as f32 + 0.5, world::SEA_LEVEL as f32 - 2.0, best.1 as f32 + 0.5];
            self.pitch = -0.35;
            eprintln!("[spawn] UNDER override -> {:?} depth {}", self.camera, best.2);
        }
        // Debug: VOXEL_CMD="/time 18; /weather storm" runs slash commands at boot
        // (used for command-system screenshots).
        if let Some(cmds) = env_var("VOXEL_CMD") {
            // The world isn't attached to `self` yet; attach it first so
            // commands that touch it (/render, /fly, ...) work at boot too.
            self.world = Some(world);
            for c in cmds.split(';') {
                let c = c.trim();
                if c.is_empty() {
                    continue;
                }
                let msg = run_command(self, c);
                eprintln!("[cmd] {} -> {}", c, msg);
                self.chat_msg = Some((msg, 6.0));
            }
            world = self.world.take().unwrap();
        }
        // Debug: VOXEL_LOOK="yaw,pitch" sets the initial view direction
        // (radians) after any command teleport.
        if let Some(v) = env_var("VOXEL_LOOK") {
            let parts: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            if parts.len() == 2 {
                self.yaw = parts[0];
                self.pitch = parts[1];
            }
        }
        // Debug: VOXEL_CHAT="medieval" opens the slash-command bar with this
        // text typed in (for screenshots of the HUD bar).
        if let Some(v) = env_var("VOXEL_CHAT") {
            self.chat_open = true;
            self.chat_buf = v;
            eprintln!("[spawn] CHAT override -> {:?}", self.chat_buf);
        }
        // Debug: VOXEL_CAM="x,y,z,yaw,pitch" places the camera anywhere for
        // screenshots (radians for yaw/pitch).
        if let Some(v) = env_var("VOXEL_CAM") {
            let parts: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            if parts.len() == 5 {
                self.camera = [parts[0], parts[1], parts[2]];
                self.yaw = parts[3];
                self.pitch = parts[4];
                self.flying = true;
                eprintln!("[spawn] CAM override -> {:?}", self.camera);
            }
        }
        // Debug: VOXEL_PONDVIEW flies high above the Swiss lake looking down at it
        // (used to inspect the hand-made scene layout).
        if let Some(v) = env_var("VOXEL_PONDVIEW") {
            let h: f32 = v.trim().parse().unwrap_or(48.0);
            if let Some((c, wy)) = self.pond_center {
                self.camera = [c[0] as f32 + 0.5, wy as f32 + h, c[1] as f32 + 0.5];
                self.pitch = -1.2;
                self.yaw = 0.0;
                self.flying = true;
                eprintln!("[spawn] PONDVIEW -> {:?}", self.camera);
            }
        }
        // Debug: VOXEL_TOPDOWN=<height> flies the camera over the deepest water
        // looking straight down, to inspect the water surface from high altitude.
        if let Some(v) = env_var("VOXEL_TOPDOWN") {
            let height: f32 = v.trim().parse().unwrap_or(40.0);
            if let Some((x, z, depth)) = deepest_water_column(&world) {
                self.camera = [x as f32 + 0.5, world::SEA_LEVEL as f32 + height, z as f32 + 0.5];
                self.pitch = -1.5707964;
                self.yaw = 0.0;
                self.flying = true;
                eprintln!("[spawn] TOPDOWN override -> {:?} depth {}", self.camera, depth);
            }
        }

        // Populate the world with ambient wildlife around the spawn area.
        self.herd.populate(&world, self.camera);
        eprintln!("[herd] spawned {} animals", self.herd.animals.len());
        // Debug: VOXEL_ANIMALS places the camera next to the first animal and
        // looks at it, so the animal models can be inspected in screenshots.
        if env_is("VOXEL_ANIMALS") {
            // Prefer the largest animal (cow) standing under open sky so the
            // model is not hidden by a tree canopy or cliff.
            let open_sky = |a: &animals::Animal| -> bool {
                let bx = a.pos[0].floor() as i32;
                let bz = a.pos[2].floor() as i32;
                let by = a.pos[1].floor() as i32 + 1;
                (by..world::WORLD_HEIGHT as i32).all(|y| {
                    let b = world::Block::from_u8(world.get(bx, y, bz));
                    b == world::Block::Air || b.is_plant()
                })
            };
            let pick = self
                .herd
                .animals
                .iter()
                .find(|a| a.species == animals::Species::Cow && open_sky(a))
                .or_else(|| self.herd.animals.iter().find(|a| open_sky(a)))
                .or_else(|| self.herd.animals.first());
            if let Some(a) = pick {
                // Hover above and to the side of the animal, aimed straight at
                // its torso so surrounding cliffs/trees don't block the view.
                let d = 2.0;
                self.camera = [a.pos[0] + d, a.pos[1] + 5.0, a.pos[2] + d];
                let target = [a.pos[0], a.pos[1] + 0.5, a.pos[2]];
                let dx = target[0] - self.camera[0];
                let dy = target[1] - self.camera[1];
                let dz = target[2] - self.camera[2];
                self.yaw = dx.atan2(dz);
                self.pitch = dy.atan2((dx * dx + dz * dz).sqrt());
                self.flying = true;
                eprintln!("[herd] inspect {} ({:?}) at {:?}", a.species.name(), a.species, a.pos);
                let ax = a.pos[0].floor() as i32;
                let az = a.pos[2].floor() as i32;
                for dz in -2..=2i32 {
                    let mut row = String::new();
                    for dx in -2..=2i32 {
                        let (y, b) = surface_block(&world, ax + dx, az + dz);
                        row.push_str(&format!("{:>3}:{:<11}", y, format!("{:?}", b)));
                    }
                    eprintln!("[herd] survey z={:+} {}", dz, row);
                }
            }
        }

        self.device = Some(device);
        self.queue = Some(queue);
        self.surface = Some(surface);
        self.surface_config = Some(surface_config);
        self.resources = Some(resources);
        self.world = Some(world);
        self.window = Some(Arc::clone(&window));

        // Mark all loaded chunks dirty so they get meshed.
        if let Some(world) = &self.world {
            for &k in world.chunks.keys() {
                self.dirty_chunks.insert(k);
            }
        }
        let mesh_t0 = crate::time::Instant::now();
        // Mesh the whole initial window before the first frame is drawn so the
        // player never sees half-built terrain at spawn.
        self.remesh_dirty_budgeted(crate::time::Duration::from_secs(30));
        logline!(
            "[boot] initial meshing done in {:.0} ms ({} chunks)",
            mesh_t0.elapsed().as_secs_f32() * 1000.0,
            self.chunk_meshes.len()
        );
        self.last_frame = crate::time::Instant::now();
        self.last_status_log = crate::time::Instant::now();
    }
}

impl ApplicationHandler for VoxelApp {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        VoxelApp::resumed(self, event_loop);
    }

    fn window_event(&mut self, event_loop: &winit::event_loop::ActiveEventLoop, _id: winit::window::WindowId, event: WindowEvent) {
        match event {
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(keycode) = event.physical_key {
                    // Slash-command input mode: keys type into the chat bar;
                    // Enter runs the command, Escape cancels, Backspace edits.
                    if self.chat_open {
                        if event.state == ElementState::Pressed {
                            match keycode {
                                KeyCode::Enter | KeyCode::NumpadEnter => {
                                    let text = self.chat_buf.clone();
                                    self.chat_open = false;
                                    self.chat_buf.clear();
                                    if !text.trim().is_empty() {
                                        let msg = run_command(self, &text);
                                        eprintln!("[cmd] {} -> {}", text, msg);
                                        self.chat_msg = Some((msg, 6.0));
                                    }
                                }
                                KeyCode::Escape => {
                                    self.chat_open = false;
                                    self.chat_buf.clear();
                                }
                                KeyCode::Backspace => {
                                    self.chat_buf.pop();
                                }
                                _ => {
                                    if let Some(t) = &event.text {
                                        for ch in t.chars() {
                                            if ch >= ' ' && ch != '\u{7f}' && self.chat_buf.len() < 96 {
                                                self.chat_buf.push(ch);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        return;
                    }
                    match event.state {
                        ElementState::Pressed => {
                            // `insert` returns true when the key was newly added
                            // (a fresh press), false on OS key-repeat. Only fire
                            // the press action on the fresh press.
                            let was = self.keys.insert(keycode);
                            if was {
                                self.on_key_press(keycode);
                            }
                            if keycode == KeyCode::Escape && self.grabbed {
                                self.grabbed = false;
                                if let Some(window) = &self.window {
                                    let _ = window.set_cursor_grab(CursorGrabMode::None);
                                    window.set_cursor_visible(true);
                                }
                            }
                        }
                        ElementState::Released => {
                            self.keys.remove(&keycode);
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_px = (position.x, position.y);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Pressed {
                    if !self.grabbed {
                        // A click inside the expanded world map or the minimap
                        // teleports there; any other click grabs the cursor.
                        if button == MouseButton::Left
                            && self.map_click(self.cursor_px.0, self.cursor_px.1)
                        {
                            return;
                        }
                        self.grabbed = true;
                        if let Some(window) = &self.window {
                            let _ = window.set_cursor_grab(CursorGrabMode::Locked);
                            window.set_cursor_visible(false);
                        }
                    } else {
                        match button {
                            MouseButton::Left => self.break_block(),
                            MouseButton::Right => self.place_block(),
                            _ => {}
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32 / 50.0,
                };
                if dy > 0.0 {
                    self.hotbar_index = (self.hotbar_index + 1) % HOTBAR.len();
                } else if dy < 0.0 {
                    self.hotbar_index = (self.hotbar_index + HOTBAR.len() - 1) % HOTBAR.len();
                }
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    vlog!("[resize] to {}x{}", size.width, size.height);
                    let t0 = crate::time::Instant::now();
                    if let (Some(surface), Some(device), Some(config), Some(queue)) =
                        (&self.surface, &self.device, &mut self.surface_config, &self.queue)
                    {
                        config.width = size.width;
                        config.height = size.height;
                        surface.configure(device, config);
                        let format = config.format;
                        self.resources = Some(renderer::create_resources(
                            device, queue, format, size.width, size.height,
                        ));
                        // The DLSS feature was created for the old resolution and
                        // its output texture no longer matches the new one. Release
                        // it and update the sizes so it is recreated for the new
                        // window size on the next frame.
                        self.dlss.reset_feature();
                        let scale = self.dlss.mode.scale();
                        self.dlss.input_size = (
                            ((size.width as f32 * scale) as u32).max(1),
                            ((size.height as f32 * scale) as u32).max(1),
                        );
                        self.dlss.output_size = (size.width, size.height);
                    }
                    vlog!("[resize] done in {:.1} ms", t0.elapsed().as_secs_f32() * 1000.0);
                }
            }
            WindowEvent::RedrawRequested => {
                let now = crate::time::Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().min(0.1);
                self.last_frame = now;
                self.elapsed += dt;
                // On-screen FPS / frame-time readout (averaged over ~0.5 s) and
                // periodic rebuild of the text lines for the info report.
                self.hud_frames += 1;
                self.hud_time += dt;
                if self.hud_time >= 0.5 {
                    self.hud_fps = self.hud_frames as f32 / self.hud_time.max(0.001);
                    self.hud_frame_ms = self.hud_time * 1000.0 / self.hud_frames.max(1) as f32;
                    self.hud_frames = 0;
                    self.hud_time = 0.0;
                    if self.show_hud_info {
                        self.hud_info_lines = self.build_hud_info_lines();
                    }
                }
                // FPS report (VOXEL_FPS=1).
                if env_is("VOXEL_FPS") {
                    self.frame_count += 1;
                    self.fps_accum += dt;
                    if self.fps_accum >= 1.0 {
                        eprintln!(
                            "[fps] {:.1}  cpu_render_ms {:.2}  size {}x{}",
                            self.frame_count as f32 / self.fps_accum,
                            self.cpu_ms_accum / self.frame_count.max(1) as f32,
                            self.window.as_ref().map(|w| w.inner_size().width).unwrap_or(0),
                            self.window.as_ref().map(|w| w.inner_size().height).unwrap_or(0),
                        );
                        self.frame_count = 0;
                        self.fps_accum = 0.0;
                        self.cpu_ms_accum = 0.0;
                    }
                }
                // Periodic status line every 10 s (always on, to diagnose hangs).
                if now.duration_since(self.last_status_log).as_secs_f32() >= 10.0 {
                    let secs = now.duration_since(self.last_status_log).as_secs_f32().max(0.001);
                    let fps = (self.status_frame_count + 1) as f32 / secs;
                    self.last_status_log = now;
                    self.status_frame_count = 0;
                    let chunks = self.world.as_ref().map_or(0, |w| w.chunks.len());
                    let mem_mb = current_rss_mb();
                    logline!(
                        "[status] fps~{:.0} pos={:.0},{:.0} chunks={} meshes={} animals={} mem={}MB",
                        fps,
                        self.camera[0].floor() as i32,
                        self.camera[2].floor() as i32,
                        chunks,
                        self.chunk_meshes.len(),
                        self.herd.animals.len(),
                        mem_mb,
                    );
                }
                self.status_frame_count += 1;
                // Advance time of day: a full day cycle in ~10 minutes, unless the
                // user pinned it with `/time`.
                if !self.time_pinned {
                    self.time_of_day = (self.time_of_day + dt / 600.0) % 1.0;
                }
                // Debug: VOXEL_DAY pins the clock, disabling the night cycle so
                // the scene stays bright for inspecting water. Bare VOXEL_DAY=1
                // pins morning (0.3); VOXEL_DAY=<0..1> pins that time of day.
                if let Some(v) = env_var("VOXEL_DAY") {
                    let t: f32 = v.trim().parse().unwrap_or(1.0);
                    self.time_of_day = if t > 0.0 && t < 1.0 { t } else { 0.3 };
                }
                // Weather eases toward the target set by `/weather`; VOXEL_RAIN
                // forces full rain for screenshots.
                if env_is("VOXEL_RAIN") {
                    self.weather = 1.0;
                } else {
                    self.weather += (self.weather_target - self.weather)
                        * (1.0 - (-1.5 * dt).exp());
                }
                if let Some((_, t)) = &mut self.chat_msg {
                    *t -= dt;
                    if *t <= 0.0 {
                        self.chat_msg = None;
                    }
                }
                self.update_player(dt);
                self.update_teleport_landing();
                // Debug: VOXEL_UNDER freezes the camera underwater so the
                // caustics can be inspected without buoyancy floating it up.
                if env_is("VOXEL_UNDER") {
                    self.camera[1] = world::SEA_LEVEL as f32 - 2.0;
                }
                // Debug: VOXEL_LOOK=<yaw>,<pitch> overrides the view direction
                // so screenshots can frame terrain/trees instead of water.
                if let Some(v) = env_var("VOXEL_LOOK") {
                    let parts: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                    if parts.len() == 2 {
                        self.yaw = parts[0];
                        self.pitch = parts[1];
                    }
                }
                // Debug: VOXEL_WALK auto-walks forward to prove chunk streaming.
                if env_is("VOXEL_WALK") {
                    self.keys.insert(KeyCode::KeyW);
                }
                self.update_chunks();
                // Ambient wildlife simulation (wander, gravity, respawn near the player).
                if let Some(world) = &self.world {
                    self.herd.update(world, dt, self.camera);
                }
                let t0 = crate::time::Instant::now();
                self.render();
                if env_is("VOXEL_FPS") {
                    let cpu_ms = t0.elapsed().as_secs_f32() * 1000.0;
                    self.cpu_ms_accum += cpu_ms;
                }
            }
            WindowEvent::Focused(false) => {
                // Losing focus (alt-tab, overlay, ...) can swallow the key-up
                // events; clear held keys so nothing stays stuck and the next
                // fresh press still fires.
                self.keys.clear();
            }
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop, _device_id: winit::event::DeviceId, event: DeviceEvent) {
        match event {
            DeviceEvent::MouseMotion { delta: _delta } => {
                // Mouse look is replaced by arrow-key look control (see
                // update_player). Kept here so the cursor grab still works.
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop) {
        // wasm: the async GPU init task may have finished; continue the boot.
        #[cfg(target_arch = "wasm32")]
        if self.device.is_none() {
            let ready = self.pending_gpu.as_ref().and_then(|slot| slot.lock().ok().and_then(|mut g| g.take()));
            if let Some((device, queue, surface, format, adapter, config)) = ready {
                self.pending_gpu = None;
                if let Some(window) = self.window.clone() {
                    self.finish_gpu_init(&window, device, queue, surface, format, adapter, config);
                }
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

impl VoxelApp {
    fn on_key_press(&mut self, keycode: KeyCode) {
        // Number keys select the hotbar slot.
        match keycode {
            KeyCode::Digit1 => self.hotbar_index = 0,
            KeyCode::Digit2 => self.hotbar_index = 1,
            KeyCode::Digit3 => self.hotbar_index = 2,
            KeyCode::Digit4 => self.hotbar_index = 3,
            KeyCode::Digit5 => self.hotbar_index = 4,
            KeyCode::Digit6 => self.hotbar_index = 5,
            KeyCode::Digit7 => self.hotbar_index = 6,
            KeyCode::Digit8 => self.hotbar_index = 7,
            KeyCode::Digit9 => self.hotbar_index = 8,
            KeyCode::KeyF => {
                // Toggle flight-ish: teleport up a little (debug).
                self.camera[1] += 5.0;
            }
            KeyCode::Tab => {
                // Cycle the hotbar page to reach the extended block palette.
                self.hotbar_page = (self.hotbar_page + 1) % HOTBAR_PAGES.len();
            }
            KeyCode::F3 => {
                // Toggle the on-screen FPS / system-info report.
                self.show_hud_info = !self.show_hud_info;
            }
            KeyCode::KeyM => {
                // Toggle the minimap.
                self.minimap_visible = !self.minimap_visible;
            }
            KeyCode::KeyN => {
                // Toggle the whole-world map overlay.
                self.worldmap_visible = !self.worldmap_visible;
                eprintln!(
                    "[worldmap] {}",
                    if self.worldmap_visible { "shown" } else { "hidden" }
                );
            }
            KeyCode::KeyR => {
                // Jump to Swiss region #1: Interlaken lake valley.
                if let Some((c, _)) = self.pond_center {
                    self.teleport_to(c[0] as f32 + 0.5, c[1] as f32 + 0.5);
                }
            }
            KeyCode::KeyT => {
                // Jump to Swiss region #2: Zermatt / Matterhorn.
                if let Some(z) = self.world.as_ref().and_then(|w| w.zermatt()) {
                    let zc = z.center;
                    self.teleport_to(zc[0] as f32 + 0.5, zc[1] as f32 + 0.5);
                }
            }
            KeyCode::KeyG => {
                // Land from flight / snap to the ground under the player.
                self.flying = false;
                self.velocity[1] = 0.0;
            }
            KeyCode::Slash => {
                // Open the slash-command bar.
                self.chat_open = true;
                self.chat_buf.clear();
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                // Enter also opens the command bar when it is closed.
                if !self.grabbed {
                    self.chat_open = true;
                    self.chat_buf.clear();
                }
            }
            KeyCode::KeyP => {
                // Jump to Paris (region #3): stand on the Champ de Mars
                // looking at the Eiffel Tower.
                let c = europe::SITE_PARIS;
                self.teleport_to(c[0] as f32 - 12.5, c[1] as f32 + 150.5);
                self.yaw = -2.46;
                self.pitch = 0.16;
            }
            KeyCode::KeyB => {
                // Jump to the imported Medieval City (region #4): stand on the
                // harbour quay south of the town looking north at the cathedral.
                let m = medieval::SITE_MEDIEVAL;
                let t = self
                    .world
                    .as_ref()
                    .and_then(|w| w.medieval())
                    .map(|r| r.spawn_target())
                    .unwrap_or([m[0] as f32 - 321.5, m[1] as f32 + 94.5]);
                self.teleport_to(t[0], t[1]);
                let (yaw, pitch) = medieval::Medieval::spawn_look();
                self.yaw = yaw;
                self.pitch = pitch;
            }
            KeyCode::Equal | KeyCode::NumpadAdd => {
                // Zoom the minimap out (up to the whole-world scale).
                self.minimap_span = (self.minimap_span * 2).min(262144);
            }
            KeyCode::Minus | KeyCode::NumpadSubtract => {
                // Zoom the minimap in.
                self.minimap_span = (self.minimap_span / 2).max(256);
            }
            KeyCode::F4 => {
                // Toggle the water look: forest-green lake <-> turquoise.
                self.water_style_target = if self.water_style_target < 0.5 { 1.0 } else { 0.0 };
                eprintln!(
                    "[water] style -> {}",
                    if self.water_style_target > 0.5 { "turquoise" } else { "forest-green lake" }
                );
            }
            KeyCode::Space => {
                // Double-tap space toggles flight mode.
                let now = crate::time::Instant::now();
                let double_tap = self
                    .last_space_press
                    .map(|t| now.duration_since(t).as_millis() < 450)
                    .unwrap_or(false);
                if double_tap {
                    self.flying = !self.flying;
                    self.velocity[1] = 0.0;
                    self.last_space_press = None;
                } else {
                    self.last_space_press = Some(now);
                }
            }
            _ => {}
        }
    }

    /// Keep the far-distance LOD terrain and the minimap image up to date:
    /// request a coarse heightmap around the player (built on a helper thread),
    /// upload the far terrain mesh, and refresh the minimap texture when the
    /// player has moved far enough.
    fn update_far_system(&mut self) {
        if self.device.is_none() || self.queue.is_none() || self.resources.is_none() {
            return;
        }
        let cx = self.camera[0].floor() as i32;
        let cz = self.camera[2].floor() as i32;
        let mut lod_updated = false;
        if let Some(world) = &mut self.world {
            world.request_far_lod([cx, cz]);
            if world.poll_far_lod() {
                lod_updated = true;
            }
        }
        // Rebuild the minimap when a new LOD arrived or the player moved a
        // quarter of the map span away from the map centre.
        let moved = (cx - self.minimap_center[0]).abs() > self.minimap_span / 4
            || (cz - self.minimap_center[1]).abs() > self.minimap_span / 4;
        let want_minimap = self.minimap_visible
            && (lod_updated || self.minimap_image.is_none() || moved)
            && self.far_mesh_time.elapsed().as_secs_f32() > 0.2;
        // Whole-world map overlay image: built once on first use (so startup is
        // not slowed down until the map is opened).
        if self.worldmap_image.is_none() && self.worldmap_visible {
            let t0 = crate::time::Instant::now();
            self.worldmap_image = Some(build_worldmap_image());
            eprintln!(
                "[worldmap] image built in {:.0} ms",
                t0.elapsed().as_secs_f32() * 1000.0
            );
        }
        let rebuild_far = lod_updated || self.far_opaque.is_none();
        // Continental backdrop (very far Alps / plains / coast and sea): build
        // once at startup and refresh only after the player travels far.
        let need_continent = self.continent_opaque.is_none()
            || self
                .continent_center
                .map_or(true, |c| (c[0] - cx).abs() > 1800 || (c[1] - cz).abs() > 1800);
        let need_worldmap_upload = self.worldmap_visible
            && self.worldmap_image.is_some()
            && self.map_tex_mode != 2;
        let restore_minimap = !self.worldmap_visible
            && self.minimap_visible
            && self.minimap_image.is_some()
            && self.map_tex_mode != 1;
        if !(want_minimap || rebuild_far || need_continent || need_worldmap_upload || restore_minimap) {
            return;
        }
        let Some(world) = &self.world else { return };
        let Some(lod) = world.far_lod() else { return };
        let device = self.device.as_ref().unwrap();
        let queue = self.queue.as_ref().unwrap();
        if need_continent {
            let (cop, cwa) = build_continent_mesh([cx, cz], lod);
            self.continent_opaque = build_gpu_mesh(device, queue, &cop);
            self.continent_water = build_gpu_mesh(device, queue, &cwa);
            self.continent_center = Some([cx, cz]);
        }
        if rebuild_far && self.far_mesh_time.elapsed().as_secs_f32() > 0.2 {
            let (op, wa) = build_far_mesh(world, lod);
            self.far_opaque = build_gpu_mesh(device, queue, &op);
            self.far_water = build_gpu_mesh(device, queue, &wa);
            self.far_mesh_time = crate::time::Instant::now();
        }
        // Upload whichever map the HUD currently shows into the shared map
        // texture: the expanded whole-world map takes priority when open.
        if self.worldmap_visible {
            if let Some((ww, wh, wimg)) = &self.worldmap_image {
                if self.map_tex_mode != 2 {
                    if let Some(res) = &self.resources {
                        queue.write_texture(
                            wgpu::ImageCopyTexture {
                                texture: &res.minimap_texture,
                                mip_level: 0,
                                origin: wgpu::Origin3d::ZERO,
                                aspect: wgpu::TextureAspect::All,
                            },
                            wimg,
                            wgpu::ImageDataLayout {
                                offset: 0,
                                bytes_per_row: Some((*ww * 4) as u32),
                                rows_per_image: Some(*wh as u32),
                            },
                            wgpu::Extent3d {
                                width: *ww as u32,
                                height: *wh as u32,
                                depth_or_array_layers: 1,
                            },
                        );
                    }
                    self.map_tex_mode = 2;
                }
            }
        } else if want_minimap || restore_minimap {
            let size = 768usize;
            let center = [cx, cz];
            let img = build_minimap_image(lod, center, self.minimap_span, size);
            if let Some(res) = &self.resources {
                queue.write_texture(
                    wgpu::ImageCopyTexture {
                        texture: &res.minimap_texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &img,
                    wgpu::ImageDataLayout {
                        offset: 0,
                        bytes_per_row: Some((size * 4) as u32),
                        rows_per_image: Some(size as u32),
                    },
                    wgpu::Extent3d {
                        width: size as u32,
                        height: size as u32,
                        depth_or_array_layers: 1,
                    },
                );
            }
            self.minimap_image = Some((size, img));
            self.minimap_center = center;
            self.map_tex_mode = 1;
            self.far_mesh_time = crate::time::Instant::now();
        }
    }
    /// World-space target for a click at physical pixel (px, py) on the minimap,
    /// if the click is inside the minimap. Returns None otherwise.
    fn minimap_click_target(&self, px: f64, py: f64) -> Option<[f32; 2]> {
        if !self.minimap_visible {
            return None;
        }
        let (rx, ry, rw, rh) = self.minimap_screen_rect;
        if rw <= 1.0 || rh <= 1.0 {
            return None;
        }
        let fx = (px as f32 - rx) / rw;
        let fy = (py as f32 - ry) / rh;
        if !(0.0..=1.0).contains(&fx) || !(0.0..=1.0).contains(&fy) {
            return None;
        }
        // North-up map: +x is east, +y is south.
        let sx = fx * 2.0 - 1.0;
        let sy = fy * 2.0 - 1.0;
        let wx = self.minimap_center[0] as f32 + sx * 0.5 * self.minimap_span as f32;
        let wz = self.minimap_center[1] as f32 + sy * 0.5 * self.minimap_span as f32;
        Some([wx, wz])
    }

    /// World-space target for a click at physical pixel (px, py) on the
    /// expanded whole-world map. The map is the full Earth (-180..180 lon,
    /// 80N..68S lat); any click travels to that latitude/longitude.
    fn worldmap_click_target(&self, px: f64, py: f64) -> Option<[f32; 2]> {
        if !self.worldmap_visible {
            return None;
        }
        let (rx, ry, rw, rh) = self.worldmap_screen_rect;
        if rw <= 1.0 || rh <= 1.0 {
            return None;
        }
        let fx = (px as f32 - rx) / rw;
        let fy = (py as f32 - ry) / rh;
        if !(0.0..=1.0).contains(&fx) || !(0.0..=1.0).contains(&fy) {
            return None;
        }
        let lon = -180.0 + fx * 360.0;
        let lat = worldmap::LAT_TOP - fy * (worldmap::LAT_TOP - worldmap::LAT_BOT);
        let (wx, wz) = worldmap::geo_to_world(lon, lat);
        Some([wx, wz])
    }

    /// Click handling for the maps (used by the real mouse handler and the
    /// VOXEL_MAPCLICK debug path): the expanded world map takes priority,
    /// then the minimap. Returns true when a teleport was started.
    fn map_click(&mut self, px: f64, py: f64) -> bool {
        if let Some(t) = self.worldmap_click_target(px, py) {
            self.teleport_to(t[0], t[1]);
            return true;
        }
        if let Some(t) = self.minimap_click_target(px, py) {
            self.teleport_to(t[0], t[1]);
            return true;
        }
        false
    }

    /// Minimap orientation in quarter-turns clockwise. The map is always
    /// north-up (0) so the heading is shown by the arrow on the player marker.
    fn minimap_rot(&self) -> i32 {
        0
    }

    /// Teleport the player to a world (x, z) on the minimap, landing on the
    /// surface (or keeping the current height if the area isn't loaded yet).
    fn teleport_to(&mut self, x: f32, z: f32) {
        let ix = x.floor() as i32;
        let iz = z.floor() as i32;
        let world = self.world.as_mut();
        let mut y = None;
        if world.is_none() {
            // Called at boot before the world is attached (VOXEL_CMD): sample
            // the terrain model directly.
            let (hh, ww, _) = europe::sample(ix, iz);
            y = Some(if ww {
                hh as f32 + self.eye_height + 1.0
            } else {
                hh as f32 + 2.0 + self.eye_height
            });
        }
        if let Some(w) = world {
            w.request_far_lod([ix, iz]);
            // If the target chunk is already loaded, use the real surface.
            if w.chunk_loaded(ix >> 4, iz >> 4) {
                let feet = stand_height(w, ix, iz);
                y = Some(feet + self.eye_height);
            } else if let Some(lod) = w.far_lod() {
                if let Some(h) = lod.height_at(ix, iz) {
                    y = Some(h + 2.0);
                }
            }
            if y.is_none() {
                // Far beyond the local LOD (world-map jump): sample the
                // continental/whole-Earth terrain model for a guess; the true
                // surface is snapped once the chunk streams in.
                let (hh, ww, _) = europe::sample(ix, iz);
                y = Some(if ww {
                    hh as f32 + self.eye_height + 1.0
                } else {
                    hh as f32 + 2.0 + self.eye_height
                });
            }
        }
        self.camera[0] = ix as f32 + 0.5;
        self.camera[2] = iz as f32 + 0.5;
        if let Some(y) = y {
            self.camera[1] = y.max(self.eye_height + 1.0);
        }
        self.velocity = [0.0; 3];
        // Refresh the coarse heightmap around the destination immediately (fast
        // procedural/pond fill) so the minimap and far terrain don't show stale
        // terrain while the target chunks stream in, and re-centre the map.
        if let Some(w) = self.world.as_mut() {
            // Drop any in-flight build from the old location; the next
            // update_far_system requests one for the destination and the old
            // LOD is patched in place meanwhile.
            w.cancel_far_lod();
            w.patch_far_lod_fast([ix, iz]);
        }
        self.minimap_center = [ix, iz];
        self.minimap_image = None;
        if self.map_tex_mode == 1 {
            self.map_tex_mode = 0;
        }
        self.far_opaque = None;
        self.far_water = None;
        self.continent_center = None;
        self.far_mesh_time = crate::time::Instant::now();
        // Force the streaming code to notice the jump and load the area.
        self.last_player_chunk = (i32::MIN, i32::MIN);
        self.teleport_landing = Some((ix, iz));
        eprintln!("[minimap] teleport -> ({:.1}, {:.1}, {:.1})", self.camera[0], self.camera[1], self.camera[2]);
    }

    /// Once the chunk under the player has really loaded after a teleport,
    /// snap the player onto the true surface (the coarse LOD height can differ
    /// from the final chunk terrain by many blocks, which could leave the
    /// player buried in stone â€” frozen because every move collides).
    fn update_teleport_landing(&mut self) {
        let Some((tx, tz)) = self.teleport_landing else { return };
        // Only apply once the player is still right on the target column.
        if (self.camera[0].floor() as i32 - tx).abs() > 2
            || (self.camera[2].floor() as i32 - tz).abs() > 2
        {
            self.teleport_landing = None;
            return;
        }
        let Some(world) = &self.world else { return };
        if !world.chunk_loaded(tx >> 4, tz >> 4) {
            return;
        }
        if world.surface_height(tx, tz) <= 0 {
            return;
        }
        // Stand on the true surface: on top of the ground, or on the water
        // surface when the target column is sea/lake (never on the seabed).
        let yf = stand_height(world, tx, tz);
        self.camera[0] = tx as f32 + 0.5;
        self.camera[2] = tz as f32 + 0.5;
        self.camera[1] = yf + self.eye_height;
        self.velocity = [0.0; 3];
        self.on_ground = false;
        self.teleport_landing = None;
        eprintln!(
            "[minimap] landed -> ({:.1}, {:.1}, {:.1})",
            self.camera[0], self.camera[1], self.camera[2]
        );
    }

    fn render(&mut self) {
        self.update_far_system();
        // Debug: simulate a minimap click once the map rect from a previous
        // frame is known (VOXEL_MAPCLICK="px,py").
        if let Some((px, py)) = self.map_click_pending {
            // Wait until the HUD has been laid out at least once, then fire.
            if self.hud_laid_out {
                self.map_click_pending = None;
                self.map_click(px, py);
                // Debug convenience: VOXEL_MAPCLICK_REVEAL=1 closes the
                // world map right after the scripted click so the shot shows
                // the destination terrain.
                if env_is("VOXEL_MAPCLICK_REVEAL") {
                    self.worldmap_visible = false;
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            // Keep the surface + render resources in sync with the DOM canvas
            // backing-store size (winit's Resized event isn't reliable on web).
            let csize = wasm_canvas_size();
            let changed = self
                .surface_config
                .as_ref()
                .map_or(false, |c| c.width != csize.width || c.height != csize.height);
            if changed {
                if let (Some(device), Some(queue), Some(surface), Some(cfg)) = (
                    &self.device,
                    &self.queue,
                    &self.surface,
                    &mut self.surface_config,
                ) {
                    cfg.width = csize.width;
                    cfg.height = csize.height;
                    let format = cfg.format;
                    surface.configure(device, cfg);
                    self.resources = Some(renderer::create_resources(
                        device, queue, format, csize.width, csize.height,
                    ));
                }
            }
        }
        let Some(window) = &self.window else { return };
        let Some(device) = &self.device else { return };
        let Some(queue) = &self.queue else { return };
        let Some(surface) = &self.surface else { return };
        let Some(res) = &self.resources else { return };
        let frame_t0 = crate::time::Instant::now();

        let mut size = window.inner_size();
        #[cfg(target_arch = "wasm32")]
        {
            size = wasm_canvas_size();
        }
        if size.width == 0 || size.height == 0 {
            return;
        }

        let surface_texture = match surface.get_current_texture() {
            Ok(t) => t,
            Err(e) => {
                // Log only the first few failures so a persistent surface
                // error is visible without flooding.
                if self.surface_err_logged < 3 {
                    self.surface_err_logged += 1;
                    logline!(
                        "[surface] get_current_texture failed: {:?} (size {}x{}, config {}x{})",
                        e,
                        size.width,
                        size.height,
                        self.surface_config.as_ref().map(|c| c.width).unwrap_or(0),
                        self.surface_config.as_ref().map(|c| c.height).unwrap_or(0),
                    );
                }
                return;
            }
        };
        let surface_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        // Sun direction from time of day. The sun rises in the east (+X) and
        // sets in the west; at night it's below the horizon.
        let sun = sun_dir(self.time_of_day);
        let daylight = (sun[1] * 1.5 + 0.2).clamp(0.0, 1.0);
        // Sun angle for the shader (same formula as sun_dir).
        // The shader's sun_direction() multiplies this by 2*pi itself, so upload
        // the fraction (time_of_day - 0.25), not the pre-scaled radians.
        let sun_angle = self.time_of_day - 0.25;
        // Ease the water style blend toward the toggle target so F4 fades.
        let dt_w = crate::time::Instant::now()
            .duration_since(self.last_frame)
            .as_secs_f32()
            .clamp(0.0001, 0.1);
        self.water_style += (self.water_style_target - self.water_style)
            * (1.0 - (-6.0 * dt_w).exp());

        let aspect = size.width as f32 / size.height as f32;
        let view_proj = camera_matrix(self.camera, self.yaw, self.pitch, aspect, 1.0, 12000.0);
        let inv_view_proj = renderer::invert4(view_proj);
        // Build the sun's orthographic view-projection for the shadow map. The
        // shadow frustum is centred on the player and covers a generous area so
        // nearby trees/terrain cast visible shadows.
        let light_view_proj = light_matrix(self.camera, sun);
        let sw = res.scene_size.0 as f32;
        let sh = res.scene_size.1 as f32;
        let cam = renderer::CameraUniform {
            view_proj,
            inv_view_proj,
            cam_pos: [self.camera[0], self.camera[1], self.camera[2], 1.0],
            // x=time, y=daylight, z=weather, w=sun angle
            time: [self.elapsed, daylight, self.weather, sun_angle],
            screen: [sw, sh, 1.0 / sw, 1.0 / sh],
            light_view_proj,
            water_style: [self.water_style, 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&res.camera_buffer, 0, bytemuck::cast_slice(&[cam]));

        // Rebuild/upload the animal herd mesh before any pass borrows `self`
        // through `res`.
        let t_herd_mesh = crate::time::Instant::now();
        upload_animal_mesh(
            &self.herd,
            &mut self.animal_vertex_buffer,
            &mut self.animal_index_buffer,
            &mut self.animal_vertex_capacity,
            &mut self.animal_index_capacity,
            &mut self.animal_index_count,
            device,
            queue,
        );
        let herd_mesh_ms = t_herd_mesh.elapsed().as_secs_f32() * 1000.0;

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("frame_encoder"),
        });

        // Clear the DLSS motion-vector target to zero (no motion) before DLSS
        // reads it. The game does not yet render real per-pixel motion vectors,
        // so leaving this texture uninitialised made DLSS read garbage and
        // produce a black/garbage frame. Zero motion is a valid, stable input.
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("motion_clear_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &res.dlss_motion_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }

        // Sky colour depends on daylight.
        let sky = sky_color(daylight);

        // Shadow pass: render opaque geometry from the sun's point of view into
        // the shadow map. This must run before the scene pass so the scene can
        // sample the finished shadow map.
        if daylight > 0.05 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &res.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&res.shadow_pipeline);
            pass.set_bind_group(0, &res.shadow_bind_group, &[]);
            for chunk in self.chunk_meshes.values() {
                if let Some(m) = &chunk.opaque {
                    pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                    pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..m.index_count, 0, 0..1);
                }
                // Leaves (and plants/glass) live in the transparent/cutout
                // mesh, not the opaque one: draw them too, or tree canopies
                // cast no shadow at all and the ground stays bright under
                // the crown.
                if let Some(m) = &chunk.transparent {
                    pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                    pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..m.index_count, 0, 0..1);
                }
            }
            // Far LOD terrain casts shadows too.
            if let Some(m) = &self.far_opaque {
                pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, 0..1);
            }
            // Animals cast shadows too.
            if let Some((vb, ib)) = self.animal_vertex_buffer.as_ref().zip(self.animal_index_buffer.as_ref()) {
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.animal_index_count, 0, 0..1);
            }
        }

        // Pass 1: opaque scene into offscreen texture.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &res.scene_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(sky),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &res.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            // Plume directional sky behind the geometry.
            pass.set_pipeline(&res.sky_pipeline);
            pass.set_bind_group(0, &res.sky_bind_group, &[]);
            pass.draw(0..3, 0..1);

            pass.set_pipeline(&res.scene_pipeline);
            pass.set_bind_group(0, &res.scene_bind_group, &[]);
            for chunk in self.chunk_meshes.values() {
                if let Some(m) = &chunk.opaque {
                    pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                    pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..m.index_count, 0, 0..1);
                }
            }
            // Far LOD terrain (distant horizon).
            if let Some(m) = &self.far_opaque {
                pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, 0..1);
            }
            // Very-far continental backdrop (Alpine range -> plains -> coast).
            if let Some(m) = &self.continent_opaque {
                pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, 0..1);
            }
            // Cutout pass (leaves/glass/plants) with alpha blending, same target.
            pass.set_pipeline(&res.cutout_pipeline);
            for chunk in self.chunk_meshes.values() {
                if let Some(m) = &chunk.transparent {
                    pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                    pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..m.index_count, 0, 0..1);
                }
            }
            // Animals use the opaque scene pipeline (solid textured boxes).
            if let Some((vb, ib)) = self.animal_vertex_buffer.as_ref().zip(self.animal_index_buffer.as_ref()) {
                pass.set_pipeline(&res.scene_pipeline);
                pass.set_bind_group(0, &res.scene_bind_group, &[]);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.animal_index_count, 0, 0..1);
            }
        }

        // Copy the scene depth into the sampleable depth texture for the water SSR.
        encoder.copy_texture_to_texture(
            wgpu::ImageCopyTexture {
                texture: &res.depth_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyTexture {
                texture: &res.depth_sample_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d { width: res.scene_size.0, height: res.scene_size.1, depth_or_array_layers: 1 },
        );

        // Pass 1b: water into the water target, sampling the scene for SSR.
        encoder.copy_texture_to_texture(
            wgpu::ImageCopyTexture {
                texture: &res.scene_view_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyTexture {
                texture: &res.water_view_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d { width: res.scene_size.0, height: res.scene_size.1, depth_or_array_layers: 1 },
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("water_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &res.water_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &res.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&res.water_pipeline);
            pass.set_bind_group(0, &res.water_bind_group, &[]);
            if !env_is("VOXEL_NOWATER") {
            for chunk in self.chunk_meshes.values() {
                if let Some(m) = &chunk.water {
                    pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                    pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..m.index_count, 0, 0..1);
                }
            }
            // Far LOD water (distant ocean/lake surfaces).
            if let Some(m) = &self.far_water {
                pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, 0..1);
            }
            // Distant sea on the continental backdrop.
            if let Some(m) = &self.continent_water {
                pass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                pass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, 0..1);
            }
            }
        }

        // Pass 2: SEUS-style post-processing into the low-res output, then blit to
        // the surface (DLSS-off path). When DLSS is active, the post output is
        // instead fed to DLSS and the upscaled result is blitted.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &res.post_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&res.post_pipeline);
            pass.set_bind_group(0, &res.post_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        // DLSS upscale (if active): evaluate the feature to reconstruct the
        // full-res image from the low-res post output + depth + motion vectors.
        // The feature is created lazily inside run_dlss on the first frame.
        let dlss_ran = if !cfg!(target_arch = "wasm32") && self.dlss.active() {
            run_dlss(&mut self.dlss, &mut encoder, res)
        } else {
            false
        };

        // Present: blit the DLSS output (if it ran) or the plain post output to
        // the surface.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("present_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &surface_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&res.blit_pipeline);
            if dlss_ran {
                pass.set_bind_group(0, &res.blit_bind_group, &[]);
            } else {
                pass.set_bind_group(0, &res.blit_bind_group_post, &[]);
            }
            pass.draw(0..3, 0..1);
        }

        // Pass 3: HUD overlay (crosshair + hotbar + FPS/system info) on top of the
        // post output.
        {
            let info_lines = if self.show_hud_info {
                self.hud_info_lines.clone()
            } else {
                Vec::new()
            };
            let minimap_state = if self.worldmap_visible && self.worldmap_image.is_some() {
                Some(HudMinimap {
                    image: self.worldmap_image.as_ref().map(|(w, _, v)| (*w, v.as_slice())),
                    center: self.minimap_center,
                    span: self.minimap_span,
                    player: self.camera,
                    yaw: self.yaw,
                    rot: self.minimap_rot(),
                    worldmap: true,
                    places: &self.places,
                })
            } else if self.minimap_visible && self.minimap_image.is_some() {
                Some(HudMinimap {
                    image: self.minimap_image.as_ref().map(|(s, v)| (*s, v.as_slice())),
                    center: self.minimap_center,
                    span: self.minimap_span,
                    player: self.camera,
                    yaw: self.yaw,
                    rot: self.minimap_rot(),
                    worldmap: false,
                    places: &self.places,
                })
            } else {
                None
            };
            let chat_msg_txt = self.chat_msg.as_ref().map(|(m, _)| m.as_str());
            let (instances, map_rect) = build_hud_instances(
                self.hotbar_index,
                aspect,
                size.width,
                size.height,
                &info_lines,
                minimap_state.as_ref(),
                self.chat_open,
                &self.chat_buf,
                chat_msg_txt,
                &self.places,
            );
            if minimap_state.as_ref().map_or(false, |m| m.worldmap) {
                self.worldmap_screen_rect = map_rect;
            } else {
                self.minimap_screen_rect = map_rect;
            }
            self.hud_laid_out = true;
            let count = instances.len().min(res.hud_instance_capacity as usize) as u32;
            if count > 0 {
                queue.write_buffer(
                    &res.hud_instance_buffer,
                    0,
                    bytemuck::cast_slice(&instances[..count as usize]),
                );
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hud_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &surface_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&res.hud_pipeline);
                pass.set_bind_group(0, &res.hud_bind_group, &[]);
                pass.set_vertex_buffer(0, res.hud_instance_buffer.slice(..));
                pass.draw(0..6, 0..count);
            }
        }

        queue.submit(std::iter::once(encoder.finish()));
        surface_texture.present();
        if self.frames_presented < 3 {
            self.frames_presented += 1;
            logline!(
                "[present] frame {} presented (size {}x{}, config {}x{}, fmt {:?})",
                self.frames_presented,
                size.width,
                size.height,
                self.surface_config.as_ref().map(|c| c.width).unwrap_or(0),
                self.surface_config.as_ref().map(|c| c.height).unwrap_or(0),
                self.surface_config.as_ref().map(|c| c.format).unwrap_or(wgpu::TextureFormat::Bgra8Unorm),
            );
        }
        vlog!(
            "[frame] animal_mesh {:.2} ms total {:.2} ms",
            herd_mesh_ms,
            frame_t0.elapsed().as_secs_f32() * 1000.0,
        );

        if let Some(path) = self.screenshot_path.clone() {
            self.frame_count += 1;
            // Wait until the initial meshing backlog has drained so screenshots
            // show fully built terrain rather than floating plants on the fog.
            if self.frame_count >= 30 && self.dirty_chunks.is_empty() && self.elapsed > 12.0 {
                self.capture_screenshot(&path, size.width, size.height);
                self.screenshot_path = None;
            }
        }
    }

    /// Run the DLSS upscale for this frame. Extracts the raw Vulkan command
    /// buffer and texture handles from wgpu and calls NGX EvaluateFeature.
    /// Returns true if DLSS produced output.
    fn capture_screenshot(&self, path: &str, width: u32, height: u32) {
        let (Some(device), Some(queue), Some(surface), Some(config)) =
            (&self.device, &self.queue, &self.surface, &self.surface_config)
        else {
            return;
        };

        let bytes_per_pixel = 4u32;
        let unpadded = width * bytes_per_pixel;
        let align = 256u32;
        let padded = unpadded.div_ceil(align) * align;

        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screenshot_buffer"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("screenshot_encoder"),
        });

        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screenshot_tex"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let tex_view = tex.create_view(&wgpu::TextureViewDescriptor::default());

        if let Some(res) = &self.resources {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("screenshot_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &tex_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&res.blit_pipeline);
            // Capture what is actually presented: the DLSS output when DLSS is
            // active, otherwise the plain post output. (Previously this always
            // captured the non-DLSS path, which hid a black DLSS frame.)
            if self.dlss.active() && self.dlss.feature_ready() {
                pass.set_bind_group(0, &res.blit_bind_group, &[]);
            } else {
                pass.set_bind_group(0, &res.blit_bind_group_post, &[]);
            }
            pass.draw(0..3, 0..1);
        }

        // Draw the HUD into the screenshot too, so it matches the live window.
        if let Some(res) = &self.resources {
            let aspect = width as f32 / height as f32;
            let info_lines = if self.show_hud_info {
                self.hud_info_lines.clone()
            } else {
                Vec::new()
            };
            let minimap_state = if self.worldmap_visible && self.worldmap_image.is_some() {
                Some(HudMinimap {
                    image: self.worldmap_image.as_ref().map(|(w, _, v)| (*w, v.as_slice())),
                    center: self.minimap_center,
                    span: self.minimap_span,
                    player: self.camera,
                    yaw: self.yaw,
                    rot: self.minimap_rot(),
                    worldmap: true,
                    places: &self.places,
                })
            } else if self.minimap_visible && self.minimap_image.is_some() {
                Some(HudMinimap {
                    image: self.minimap_image.as_ref().map(|(s, v)| (*s, v.as_slice())),
                    center: self.minimap_center,
                    span: self.minimap_span,
                    player: self.camera,
                    yaw: self.yaw,
                    rot: self.minimap_rot(),
                    worldmap: false,
                    places: &self.places,
                })
            } else {
                None
            };
            let chat_msg_txt = self.chat_msg.as_ref().map(|(m, _)| m.as_str());
            let (instances, _map_rect) = build_hud_instances(
                self.hotbar_index,
                aspect,
                width,
                height,
                &info_lines,
                minimap_state.as_ref(),
                self.chat_open,
                &self.chat_buf,
                chat_msg_txt,
                &self.places,
            );
            let count = instances.len().min(res.hud_instance_capacity as usize) as u32;
            if count > 0 {
                queue.write_buffer(
                    &res.hud_instance_buffer,
                    0,
                    bytemuck::cast_slice(&instances[..count as usize]),
                );
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("screenshot_hud_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &tex_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&res.hud_pipeline);
                pass.set_bind_group(0, &res.hud_bind_group, &[]);
                pass.set_vertex_buffer(0, res.hud_instance_buffer.slice(..));
                pass.draw(0..6, 0..count);
            }
        }

        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );

        queue.submit(std::iter::once(encoder.finish()));

        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = device.poll(wgpu::Maintain::Wait);
        let _ = rx.recv();

        let data = slice.get_mapped_range();
        let mut tight = Vec::with_capacity((unpadded * height) as usize);
        for row in 0..height {
            let start = (row * padded) as usize;
            tight.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        buffer.unmap();

        let is_bgra = matches!(
            config.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        if is_bgra {
            for px in tight.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
        }
        write_bmp(path, width, height, &tight);
        let _ = surface;
        eprintln!("screenshot written to {}", path);
    }
}

/// 5x7 bitmap font glyphs for the on-screen HUD report (rows of '#'/'/').
fn glyph_rows(c: char) -> Option<[&'static str; 7]> {
    // Lowercase letters reuse the uppercase glyphs (the command bar types
    // lowercase commands like /medieval, which previously rendered blank).
    let c = c.to_ascii_uppercase();
    let rows: [&'static str; 7] = match c {
        'A' => [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'B' => ["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."],
        'C' => [".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."],
        'D' => ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."],
        'E' => ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
        'F' => ["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
        'G' => [".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".###."],
        'H' => ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'I' => ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####"],
        'J' => ["..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."],
        'K' => ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
        'L' => ["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
        'M' => ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
        'N' => ["#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#"],
        'O' => [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'P' => ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
        'Q' => [".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"],
        'R' => ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
        'S' => [".####", "#....", "#....", ".###.", "....#", "....#", "####."],
        'T' => ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."],
        'U' => ["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'V' => ["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
        'W' => ["#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#"],
        'X' => ["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"],
        'Y' => ["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."],
        'Z' => ["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"],
        '0' => [".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."],
        '1' => ["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."],
        '2' => [".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"],
        '3' => ["####.", "....#", "....#", ".###.", "....#", "....#", "####."],
        '4' => ["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."],
        '5' => ["#####", "#....", "####.", "....#", "....#", "#...#", ".###."],
        '6' => [".###.", "#....", "#....", "####.", "#...#", "#...#", ".###."],
        '7' => ["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."],
        '8' => [".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."],
        '9' => [".###.", "#...#", "#...#", ".####", "....#", "....#", ".###."],
        '.' => [".....", ".....", ".....", ".....", ".....", "..##.", "..##."],
        ':' => [".....", "..##.", "..##.", ".....", "..##.", "..##.", "....."],
        '/' => ["....#", "....#", "...#.", "..#..", ".#...", "#....", "#...."],
        '-' => [".....", ".....", ".....", "#####", ".....", ".....", "....."],
        '_' => [".....", ".....", ".....", ".....", ".....", ".....", "#####"],
        '(' => ["...#.", "..#..", ".#...", ".#...", ".#...", "..#..", "...#."],
        ')' => [".#...", "..#..", "...#.", "...#.", "...#.", "..#..", ".#..."],
        '[' => [".###.", ".#...", ".#...", ".#...", ".#...", ".#...", ".###."],
        ']' => [".###.", "...#.", "...#.", "...#.", "...#.", "...#.", ".###."],
        '+' => [".....", "..#..", "..#..", "#####", "..#..", "..#..", "....."],
        '%' => ["##..#", "##.#.", "..#..", ".#...", "#..##", "#..##", "....."],
        '>' => [".#...", "..#..", "...#.", "....#", "...#.", "..#..", ".#..."],
        '<' => ["...#.", "..#..", ".#...", "#....", ".#...", "..#..", "...#."],
        '!' => ["..#..", "..#..", "..#..", "..#..", "..#..", ".....", "..#.."],
        '?' => [".###.", "#...#", "....#", "...#.", "..#..", ".....", "..#.."],
        ',' => [".....", ".....", ".....", ".....", "..##.", "..##.", ".#..."],
        '*' => [".....", "#.#.#", ".###.", "#####", ".###.", "#.#.#", "....."],
        ' ' => [".....", ".....", ".....", ".....", ".....", ".....", "....."],
        _ => [".....", ".....", ".....", ".....", ".....", ".....", "....."],
    };
    Some(rows)
}

/// Append bitmap-font text quads to a HUD instance list. `x`/`y` are the
/// top-left corner of the first glyph in NDC (-1..1); `px` is the width of one
/// glyph pixel in NDC x units (glyph pixels are kept square on screen using
fn push_hud_text(
    v: &mut Vec<[f32; 12]>,
    text: &str,
    x: f32,
    y: f32,
    px: f32,
    aspect: f32,
    rgba: [f32; 4],
) -> f32 {
    let glyph_w = px * 6.0;
    let glyph_py = px * aspect;
    let mut cursor = x;
    for ch in text.chars() {
        if let Some(rows) = glyph_rows(ch) {
            for (r, row) in rows.iter().enumerate() {
                for (c, cell) in row.bytes().enumerate() {
                    if cell == b'#' {
                        let cx = cursor + (c as f32 + 0.5) * px;
                        let cy = y - (r as f32 + 0.5) * glyph_py;
                        v.push([cx, cy, px * 0.5, glyph_py * 0.5, rgba[0], rgba[1], rgba[2], rgba[3], -1.0, 0.0, 0.0, 0.0]);
                    }
                }
            }
        }
        cursor += glyph_w;
    }
    cursor - x
}

/// Transform a point (px, py) in minimap-normalized space (0..1 across) by
/// rotating `rot` quarter-turns clockwise and return the distance from the
/// centre in half-extents (for the player arrow).
fn minimap_rot(x: f32, y: f32, quarter: i32) -> (f32, f32) {
    // (x, y) relative to center in -1..1.
    let (mut rx, mut ry) = (x * 2.0 - 1.0, y * 2.0 - 1.0);
    for _ in 0..quarter.rem_euclid(4) {
        let nx = -ry;
        let ny = rx;
        rx = nx;
        ry = ny;
    }
    (rx, ry)
}

/// The HUD's minimap image and state, passed to `build_hud_instances`.
pub struct HudMinimap<'a> {
    pub image: Option<(usize, &'a [u8])>,
    pub center: [i32; 2],
    pub span: i32,
    pub player: [f32; 3],
    pub yaw: f32,
    pub rot: i32,
    /// True when the expanded whole-world map is open (the shared texture
    /// holds the Earth map, drawn large and centred instead of the minimap).
    pub worldmap: bool,
    /// Built places: (short label, world x, z, icon colour).
    pub places: &'a [(&'static str, [i32; 2], [f32; 3])],
}

fn build_hud_instances(
    selected: usize,
    aspect: f32,
    width: u32,
    height: u32,
    info_lines: &[String],
    minimap: Option<&HudMinimap>,
    chat_open: bool,
    chat_buf: &str,
    chat_msg: Option<&str>,
    places: &[(&'static str, [i32; 2], [f32; 3])],
) -> (Vec<[f32; 12]>, (f32, f32, f32, f32)) {
    let mut v = Vec::new();
    let mut map_rect = (0.0f32, 0.0f32, 0.0f32, 0.0f32);

    // Crosshair: two thin bars at the centre.
    let ch = 0.012;
    let len = 0.03;
    v.push([0.0, 0.0, len, ch / aspect, 1.0, 1.0, 1.0, 0.85, -1.0, 0.0, 0.0, 0.0]);
    v.push([0.0, 0.0, ch, len, 1.0, 1.0, 1.0, 0.85, -1.0, 0.0, 0.0, 0.0]);

    // Hotbar: 9 slots along the bottom.
    let slots = 9;
    let slot_w = 0.055;
    let slot_h = 0.055 * aspect; // keep square in screen space
    let gap = 0.006;
    let total = slots as f32 * (slot_w * 2.0 + gap) - gap;
    let start_x = -total / 2.0 + slot_w;
    let y = -0.92;
    for i in 0..slots {
        let cx = start_x + i as f32 * (slot_w * 2.0 + gap);
        // Slot background (dark translucent).
        v.push([cx, y, slot_w, slot_h, 0.0, 0.0, 0.0, 0.45, -1.0, 0.0, 0.0, 0.0]);
        // Slot border.
        let bw = 0.004;
        let bc = if i == selected { [1.0, 1.0, 1.0, 0.95] } else { [0.3, 0.3, 0.3, 0.8] };
        v.push([cx, y + slot_h, slot_w, bw, bc[0], bc[1], bc[2], bc[3], -1.0, 0.0, 0.0, 0.0]);
        v.push([cx, y - slot_h, slot_w, bw, bc[0], bc[1], bc[2], bc[3], -1.0, 0.0, 0.0, 0.0]);
        v.push([cx - slot_w, y, bw, slot_h, bc[0], bc[1], bc[2], bc[3], -1.0, 0.0, 0.0, 0.0]);
        v.push([cx + slot_w, y, bw, slot_h, bc[0], bc[1], bc[2], bc[3], -1.0, 0.0, 0.0, 0.0]);
    }

    // Slash-command bar / chat response (bottom, above the hotbar).
    if chat_open || chat_msg.is_some() {
        if width > 0 && height > 0 {
            let scale = (height as f32 / 360.0).clamp(1.0, 4.0);
            let px = 2.0 * scale / width as f32;
            let glyph_py = px * aspect;
            let line_h = glyph_py * 10.0;
            let bar_w = 0.72f32;
            // 7 glyph rows of glyph_py each: the bar exactly fits the text.
            let bar_h = glyph_py * 7.0;
            let bar_y = -0.62f32;
            if chat_open {
                // The bar background is one instance (a rect of half-size
                // bar_w*0.5 x bar_h); the left edge of the rect is at
                // -bar_w*0.5 in NDC, i.e. x = -bar_w*0.5.
                v.push([0.0, bar_y, bar_w * 0.5, bar_h, 0.02, 0.03, 0.05, 0.86, -1.0, 0.0, 0.0, 0.0]);
                // Text: push_hud_text draws downward from `y` (top of glyph 0)
                // by glyph_py per row. The bar rect is centred at bar_y with
                // height bar_h == glyph_py * 7, so anchor y at its top edge
                // (bar_y + bar_h * 0.5) so the 7-row glyph fills it.
                let left = -bar_w * 0.5 + px * 8.0;
                let top = bar_y + bar_h * 0.5;
                let text = format!("/{}_", chat_buf);
                push_hud_text(&mut v, &text, left, top, px, aspect, [1.0, 1.0, 1.0, 0.98]);
            }
            if let Some(msg) = chat_msg {
                // Response sits just above the command bar (its top edge is
                // bar_y + bar_h * 0.5); push_hud_text draws downward from y.
                let y = bar_y + bar_h * 0.5 + glyph_py * 7.0 + glyph_py * 1.0;
                let mw = (msg.chars().count() as f32 * px * 6.0 + px * 14.0).min(1.92);
                v.push([-0.96 + mw * 0.5, y - glyph_py * 3.5, mw * 0.5, glyph_py * 3.5, 0.02, 0.03, 0.05, 0.78, -1.0, 0.0, 0.0, 0.0]);
                push_hud_text(&mut v, msg, -0.96 + px * 7.0, y, px, aspect, [0.85, 0.96, 1.0, 0.98]);
            }
        }
    }

    // On-screen FPS / system-info report (top-left), with a dark translucent
    // backdrop panel so it stays readable over bright sky and water.
    if !info_lines.is_empty() && width > 0 && height > 0 {
        // Scale the glyph pixels with resolution (2 screen px per glyph pixel at
        // 720p) so the text stays legible at any window size.
        let scale = (height as f32 / 360.0).clamp(1.0, 4.0);
        let px = 2.0 * scale / width as f32;
        let glyph_py = px * aspect;
        let line_h = glyph_py * 9.5;
        let max_cols = info_lines.iter().map(|s| s.chars().count()).max().unwrap_or(0) as f32;
        let pad = px * 5.0;
        let left = -1.0 + px * 8.0;
        let top = 1.0 - glyph_py * 8.0;
        let panel_w = max_cols * px * 6.0 + pad * 2.0;
        let panel_h = line_h * info_lines.len() as f32 + pad * 2.0;
        // Backdrop.
        v.push([
            left - pad + panel_w * 0.5,
            top + pad - panel_h * 0.5,
            panel_w * 0.5,
            panel_h * 0.5,
            0.0,
            0.0,
            0.0,
            0.42,
            -1.0, 0.0, 0.0, 0.0,
        ]);
        // Accent bar on the left edge.
        v.push([
            left - pad + px * 2.0,
            top + pad - panel_h * 0.5,
            px * 1.5,
            panel_h * 0.5,
            0.35,
            0.85,
            1.0,
            0.85,
            -1.0, 0.0, 0.0, 0.0,
        ]);
        for (i, line) in info_lines.iter().enumerate() {
            let y = top - i as f32 * line_h;
            let rgba = if i == 0 {
                [0.55, 0.95, 1.0, 0.98]
            } else {
                [0.95, 0.97, 1.0, 0.95]
            };
            push_hud_text(&mut v, line, left, y, px, aspect, rgba);
        }
    }

    // Minimap (top-right): a square panel with the heightmap image, a border,
    // the player's position/direction marker and a compass hint.
    if let Some(mm) = minimap {
        if width > 0 && height > 0 && mm.worldmap {
            // Expanded whole-world map: a large 2:1 panel centred on screen
            // showing the entire Earth map; clicking anywhere travels there.
            let map_h_px = (height as f32 * 0.86).min(width as f32 * 0.86 / 2.0);
            let map_w_px = map_h_px * 2.0;
            let half_x = map_w_px / width as f32;
            let half_y = map_h_px / height as f32;
            let cx = 0.0f32;
            let cy = 0.0f32;
            let rx = (cx - half_x) * 0.5 * width as f32 + width as f32 * 0.5;
            let ry = (1.0 - (cy + half_y)) * 0.5 * height as f32;
            map_rect = (rx, ry, map_w_px, map_h_px);
            // Dark translucent backdrop frame.
            let pad_x = 10.0 / width as f32;
            let pad_y = 10.0 / height as f32;
            v.push([cx, cy, half_x + pad_x, half_y + pad_y, 0.02, 0.04, 0.08, 0.88, -1.0, 0.0, 0.0, 0.0]);
            // Border.
            let bw = 2.5 / width as f32;
            let bh_x = 2.5 / height as f32;
            let bcol = [0.92, 0.95, 1.0, 0.95];
            v.push([cx, cy + half_y + bh_x, half_x + bw, bh_x, bcol[0], bcol[1], bcol[2], bcol[3], -1.0, 0.0, 0.0, 0.0]);
            v.push([cx, cy - half_y - bh_x, half_x + bw, bh_x, bcol[0], bcol[1], bcol[2], bcol[3], -1.0, 0.0, 0.0, 0.0]);
            v.push([cx - half_x - bw, cy, bw, half_y + bh_x, bcol[0], bcol[1], bcol[2], bcol[3], -1.0, 0.0, 0.0, 0.0]);
            v.push([cx + half_x + bw, cy, bw, half_y + bh_x, bcol[0], bcol[1], bcol[2], bcol[3], -1.0, 0.0, 0.0, 0.0]);
            // Map image (full texture).
            if mm.image.is_some() {
                // The Earth image is 2:1 stored in the top half of the square
                // map texture (the rest is unused), so sample v in 0..0.5.
                v.push([cx, cy, half_x, half_y, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.5]);
            }
            // Player marker at the player's longitude/latitude.
            let (plon, plat) = worldmap::world_to_geo(mm.player[0], mm.player[2]);
            let fx = ((plon + 180.0) / 360.0).clamp(0.0, 1.0);
            let fy = ((worldmap::LAT_TOP - plat) / (worldmap::LAT_TOP - worldmap::LAT_BOT)).clamp(0.0, 1.0);
            let mx = cx + (fx * 2.0 - 1.0) * half_x;
            let my = cy + (1.0 - fy * 2.0) * half_y;
            let angle = std::f32::consts::PI - mm.yaw;
            let uy = 2.0 / height as f32;
            let ux = 2.0 / width as f32;
            v.push([mx, my, 22.0 * uy, 9.0 * uy, 0.04, 0.04, 0.07, 0.95, -2.0, angle, 0.0, 0.0]);
            v.push([mx, my, 18.0 * uy, 7.0 * uy, 1.0, 0.24, 0.16, 1.0, -2.0, angle, 0.0, 0.0]);
            v.push([mx, my, 10.0 * uy, 3.5 * uy, 1.0, 0.92, 0.38, 1.0, -2.0, angle, 0.0, 0.0]);
            v.push([mx, my, 6.0 * ux, 6.0 * uy, 1.0, 1.0, 1.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
            v.push([mx, my, 4.0 * ux, 4.0 * uy, 0.95, 0.2, 0.15, 1.0, -1.0, 0.0, 0.0, 0.0]);
            // Built-place icons: coloured diamonds for the hand-built places
            // (Interlaken, Zermatt, Paris) on top of the Earth map.
            for &(_tag, pc, col) in places {
                let (glon, glat) = worldmap::world_to_geo(pc[0] as f32, pc[1] as f32);
                let gx = ((glon + 180.0) / 360.0).clamp(0.0, 1.0);
                let gy = ((worldmap::LAT_TOP - glat) / (worldmap::LAT_TOP - worldmap::LAT_BOT)).clamp(0.0, 1.0);
                let ix = cx + (gx * 2.0 - 1.0) * half_x;
                let iy = cy + (1.0 - gy * 2.0) * half_y;
                let s = 6.0 * uy;
                // Thin dark outline and a coloured diamond for each built place.
                v.push([ix, iy, s * 1.35, s * 1.35, 0.03, 0.05, 0.08, 0.95, -2.0, 0.0, 0.0, 0.0]);
                v.push([ix, iy, s, s, col[0], col[1], col[2], 1.0, -2.0, 0.0, 0.0, 0.0]);
                v.push([ix, iy, s * 0.36, s * 0.36, 1.0, 1.0, 1.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
            }
            // Compass N at the top edge and the title at the bottom.
            let npx = 2.0 * (height as f32 / 360.0).clamp(1.0, 4.0) / width as f32;
            push_hud_text(&mut v, "N", cx - npx * 3.0, cy + half_y - 4.0 * uy, npx, aspect, [1.0, 0.95, 0.4, 0.98]);
            let label = "EARTH MAP  -  CLICK TO TRAVEL  -  N TO CLOSE";
            let lw = label.chars().count() as f32 * npx * 6.0;
            push_hud_text(&mut v, label, cx - lw * 0.5, cy - half_y - npx * 8.0, npx, aspect, [0.95, 0.97, 1.0, 0.95]);
            let legend = "RED: INTERLAKEN / ZERMATT   BLUE: PARIS   GREEN: MEDIEVAL";
            let lpx = npx * 0.72;
            push_hud_text(&mut v, legend, cx - half_x + npx * 5.0, cy + half_y - npx * 4.0, lpx, aspect, [1.0, 0.92, 0.75, 0.98]);
            return (v, map_rect);
        }
        if width > 0 && height > 0 {
            let size_px = (height as f32 * 0.36).clamp(140.0, 420.0);
            let half_ndc_x = size_px / width as f32;
            let half_ndc_y = size_px / height as f32;
            let margin_px = (height as f32 * 0.025).max(10.0);
            let cx = 1.0 - margin_px / width as f32 - half_ndc_x;
            let cy = 1.0 - margin_px / height as f32 - half_ndc_y;
            // Store the rect (in physical pixels) for click handling.
            let rx = (cx - half_ndc_x) * 0.5 * width as f32 + width as f32 * 0.5;
            let ry = (1.0 - (cy + half_ndc_y)) * 0.5 * height as f32;
            map_rect = (rx, ry, size_px, size_px);
            // Outer border.
            let bw = 2.0 / width as f32;
            let bcol = [0.92, 0.95, 1.0, 0.9];
            let bh_x = 2.0 / height as f32;
            v.push([cx, cy + half_ndc_y + bh_x, half_ndc_x + bw, bh_x, bcol[0], bcol[1], bcol[2], bcol[3], -1.0, 0.0, 0.0, 0.0]);
            v.push([cx, cy - half_ndc_y - bh_x, half_ndc_x + bw, bh_x, bcol[0], bcol[1], bcol[2], bcol[3], -1.0, 0.0, 0.0, 0.0]);
            v.push([cx - half_ndc_x - bw, cy, bw, half_ndc_y + bh_x, bcol[0], bcol[1], bcol[2], bcol[3], -1.0, 0.0, 0.0, 0.0]);
            v.push([cx + half_ndc_x + bw, cy, bw, half_ndc_y + bh_x, bcol[0], bcol[1], bcol[2], bcol[3], -1.0, 0.0, 0.0, 0.0]);
            // Map image (rotated by quarter turns via the uv rect).
            if let Some((size, _)) = mm.image {
                let rot = mm.rot.rem_euclid(4);
                // uv rect of the visible portion: full image, rotated.
                let (uvx, uvy, uvw, uvh) = match rot {
                    0 => (0.0, 0.0, 1.0, 1.0),
                    1 => (1.0, 0.0, -1.0, 1.0),
                    2 => (1.0, 1.0, -1.0, -1.0),
                    _ => (0.0, 1.0, 1.0, -1.0),
                };
                let _ = size;
                v.push([cx, cy, half_ndc_x, half_ndc_y, 1.0, 1.0, 1.0, 1.0, uvx, uvy, uvw, uvh]);
            }
            // Player marker: a bold heading arrow (dark outline + bright fill)
            // anchored on the player's position, pointing in the facing
            // direction. North-up map: +z (south) is down, so the screen angle
            // from up is (PI - yaw).
            let sx = ((mm.player[0] - mm.center[0] as f32) / mm.span as f32 * 2.0).clamp(-0.94, 0.94);
            let sz = ((mm.player[2] - mm.center[1] as f32) / mm.span as f32 * 2.0).clamp(-0.94, 0.94);
            let mx = cx + sx * half_ndc_x;
            let my = cy - sz * half_ndc_y;
            let angle = std::f32::consts::PI - mm.yaw;
            // px -> NDC units: y half-extent is height/2 px, x is width/2 px.
            let uy = 2.0 / height as f32;
            let ux = 2.0 / width as f32;
            // Arrow (outline, then bright fill): same aspect ratio for both so the
            // outline stays an even border around the dart.
            v.push([mx, my, 42.0 * uy, 16.0 * uy, 0.04, 0.04, 0.07, 0.95, -2.0, angle, 0.0, 0.0]);
            v.push([mx, my, 34.0 * uy, 12.4 * uy, 1.0, 0.24, 0.16, 1.0, -2.0, angle, 0.0, 0.0]);
            v.push([mx, my, 20.0 * uy, 6.0 * uy, 1.0, 0.92, 0.38, 1.0, -2.0, angle, 0.0, 0.0]);
            // Position dot (white ring, red core).
            v.push([mx, my, 10.0 * ux, 10.0 * uy, 1.0, 1.0, 1.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
            v.push([mx, my, 7.0 * ux, 7.0 * uy, 0.95, 0.2, 0.15, 1.0, -1.0, 0.0, 0.0, 0.0]);
            // Built-place icons on the minimap (clamped to the edge when off
            // the map, so the direction to a built city stays visible).
            let ppx = 1.4 * (height as f32 / 360.0).clamp(1.0, 4.0) / width as f32;
            for &(tag, pc, col) in places {
                let psx = ((pc[0] as f32 - mm.center[0] as f32) / mm.span as f32 * 2.0).clamp(-0.94, 0.94);
                let psz = ((pc[1] as f32 - mm.center[1] as f32) / mm.span as f32 * 2.0).clamp(-0.94, 0.94);
                let ix = cx + psx * half_ndc_x;
                let iy = cy - psz * half_ndc_y;
                let s = 5.5 * uy;
                v.push([ix, iy, s * 1.35, s * 1.35, 0.03, 0.05, 0.08, 0.95, -2.0, 0.0, 0.0, 0.0]);
                v.push([ix, iy, s, s, col[0], col[1], col[2], 1.0, -2.0, 0.0, 0.0, 0.0]);
                v.push([ix, iy, s * 0.36, s * 0.36, 1.0, 1.0, 1.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
                if (psx.abs() < 0.86) && (psz.abs() < 0.86) {
                    push_hud_text(&mut v, tag, ix - ppx * 6.0 * 0.5, iy - 7.5 * uy, ppx, aspect, [1.0, 1.0, 1.0, 0.98]);
                }
            }
            // Compass N at the top edge of the map.
            let npx = 2.0 * (height as f32 / 360.0).clamp(1.0, 4.0) / width as f32;
            push_hud_text(
                &mut v,
                "N",
                cx - npx * 3.0,
                cy + half_ndc_y - 8.0 * uy,
                npx,
                aspect,
                [1.0, 0.95, 0.4, 0.98],
            );
        }
    }

    (v, map_rect)
}
/// Run the DLSS upscale for this frame. Extracts the raw Vulkan command buffer
/// and texture handles from wgpu and calls NGX EvaluateFeature. Returns true if
/// DLSS produced output.
fn run_dlss(
    dlss: &mut dlss::DlssInstance,
    encoder: &mut wgpu::CommandEncoder,
    res: &renderer::RenderResources,
) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (dlss, encoder, res);
        return false; // NGX/Vulkan DLLs don't exist on the web.
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
    use wgpu::hal::api::Vulkan;
    use ash::vk::Handle;

    // Helper: (view, image, format, w, h) for a texture + its view.
    let img = |tex: &wgpu::Texture, view: &wgpu::TextureView, fmt: i32, w: u32, h: u32| unsafe {
        let image = tex.as_hal::<Vulkan, _, _>(|t| t.map(|t| t.raw_handle().as_raw() as u64));
        let view_h = view.as_hal::<Vulkan, _, _>(|v| v.map(|v| v.raw_handle().as_raw() as u64));
        match (image, view_h) {
            (Some(i), Some(v)) => Some((v, i, fmt, w, h)),
            _ => None,
        }
    };

    let (rw, rh) = res.dlss_render_size;
    let (ow, oh) = res.dlss_output_size;
    // VK_FORMAT_R8G8B8A8_UNORM = 37, VK_FORMAT_D32_SFLOAT = 126, VK_FORMAT_R16G16_SFLOAT = 103.
    let color = img(&res.post_texture, &res.post_view, 37, rw, rh);
    let depth = img(&res.depth_texture, &res.depth_view, 126, rw, rh);
    let motion = img(&res.dlss_motion_texture, &res.dlss_motion_view, 103, rw, rh);
    let output = img(&res.dlss_output_texture, &res.dlss_output_view, 37, ow, oh);
    let (Some(color), Some(depth), Some(motion), Some(output)) = (color, depth, motion, output) else {
        return false;
    };

    let mut ok = false;
    unsafe {
        encoder.as_hal_mut::<Vulkan, _, _>(|enc| {
            let Some(enc) = enc else { return };
            let cmd = enc.raw_handle().as_raw() as *mut std::ffi::c_void;
            // NGX requires a real command buffer to create the feature, so we
            // create it on the first frame that has one.
            if !dlss.feature_ready() {
                dlss.create_feature(std::ptr::null_mut(), cmd, rw, rh, ow, oh);
            }
            if dlss.feature_ready() {
                ok = dlss.evaluate(cmd, color, depth, motion, output, 0.0, 0.0, false);
            }
        });
    }
    ok
    }
    #[cfg(target_arch = "wasm32")]
    false
}

/// Sun direction for a given time of day. Returns a normalized direction toward
/// the sun. At 0.25 it's on the horizon (east), 0.5 overhead, 0.75 west horizon.
fn sun_dir(time_of_day: f32) -> [f32; 3] {
    let angle = (time_of_day - 0.25) * std::f32::consts::TAU;
    // Sun travels in the X-Y plane: east(+X) at sunrise, up at noon, west(-X).
    let x = angle.cos();
    let y = angle.sin();
    let len = (x * x + y * y + 0.09).sqrt();
    [x / len, y / len, 0.3 / len]
}

/// Sky clear colour for a given daylight factor (0 = night, 1 = day).
fn sky_color(daylight: f32) -> wgpu::Color {
    let night = [0.02, 0.03, 0.07];
    let day = [0.55, 0.72, 1.0];
    let t = daylight.clamp(0.0, 1.0);
    wgpu::Color {
        r: (night[0] + (day[0] - night[0]) * t) as f64,
        g: (night[1] + (day[1] - night[1]) * t) as f64,
        b: (night[2] + (day[2] - night[2]) * t) as f64,
        a: 1.0,
    }
}

/// Feet height for standing at (x, z) in a loaded chunk: top of the highest
/// solid/plant block, or the water surface when the column is sea/lake (so a
/// world-map jump onto the ocean floats on the water, not on the seabed).
fn stand_height(world: &world::World, x: i32, z: i32) -> f32 {
    let mut y = world::WORLD_HEIGHT as i32 - 1;
    while y > 0 {
        let b = world::Block::from_u8(world.get(x, y, z));
        if b.is_solid() {
            return y as f32 + 1.01;
        }
        if b == world::Block::Water {
            // Topmost non-air block is water: stand on the surface, not the
            // seabed (the player swims/floats instead of sinking to the bottom).
            return y as f32 + 0.9;
        }
        y -= 1;
    }
    world::SEA_LEVEL as f32 + 1.0
}

/// Topmost non-air block height in a column (0 if empty).
fn column_top(world: &world::World, x: i32, z: i32) -> i32 {
    let mut y = world::WORLD_HEIGHT as i32 - 1;
    while y > 0 && world.get(x, y, z) == world::Block::Air as u8 {
        y -= 1;
    }
    y
}

/// Find the (x, z) column with the deepest water in the searched area.
fn deepest_water_column(world: &world::World) -> Option<(i32, i32, i32)> {
    let mut best = (0i32, 0i32, 0i32);
    for x in -100..100 {
        for z in -100..100 {
            let mut d = 0;
            for y in 1..world::SEA_LEVEL {
                if world.get(x, y, z) == world::Block::Water as u8 {
                    d += 1;
                }
            }
            if d > best.2 {
                best = (x, z, d);
            }
        }
    }
    if best.2 == 0 {
        None
    } else {
        Some(best)
    }
}

/// Find the topmost solid (or water) block in a column, skipping plants like
/// tall grass and flowers that sit on top of the ground. Returns (y, block).
fn surface_block(world: &world::World, x: i32, z: i32) -> (i32, world::Block) {
    let mut y = world::WORLD_HEIGHT as i32 - 1;
    while y > 0 {
        let b = world::Block::from_u8(world.get(x, y, z));
        if b != world::Block::Air && !b.is_plant() {
            return (y, b);
        }
        y -= 1;
    }
    (0, world::Block::Air)
}

/// True if this column is open water at the surface.
fn is_water_column(world: &world::World, x: i32, z: i32) -> bool {
    let (_, b) = surface_block(world, x, z);
    b == world::Block::Water
}

/// Find a shoreline spawn: a calm grass column next to open water, facing the
/// water so the shader's water fills the view (like the reference screenshot).
/// Avoids cliff tops by requiring the surrounding terrain to be fairly flat.
fn find_land_spawn(world: &world::World) -> ([f32; 3], f32, f32) {
    let mut best: Option<([f32; 3], f32, i32)> = None; // pos, yaw, score
    let mut best_score = i32::MIN;
    // Search every loaded chunk for a land column that has open water a short
    // distance away. (A fixed +-110 box missed land near islands that sit just
    // outside it, leaving the spawn in open ocean.)
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_z = i32::MAX;
    let mut max_z = i32::MIN;
    for &(cx, cz) in world.chunks.keys() {
        let bx = cx * world::CHUNK_SIZE as i32;
        let bz = cz * world::CHUNK_SIZE as i32;
        min_x = min_x.min(bx);
        max_x = max_x.max(bx + world::CHUNK_SIZE as i32 - 1);
        min_z = min_z.min(bz);
        max_z = max_z.max(bz + world::CHUNK_SIZE as i32 - 1);
    }
    if min_x > max_x {
        return ([8.0, world::SEA_LEVEL as f32 + 10.0, 8.0], -0.35, 0.0);
    }
    // Keep a small margin so the candidate's neighbourhood is inside loaded chunks.
    let margin = 20;
    let x0 = min_x + margin;
    let x1 = max_x - margin;
    let z0 = min_z + margin;
    let z1 = max_z - margin;
    let mut land_count = 0u32;
    let mut flat_count = 0u32;
    let mut best_any: Option<([f32; 3], f32, i32)> = None;
    for x in x0..=x1 {
        for z in z0..=z1 {
            let (sy, block) = surface_block(world, x, z);
            if block != world::Block::Grass
                && block != world::Block::Snow
                && block != world::Block::MossBlock
                && block != world::Block::Sand
            {
                continue;
            }
            // Land can be an elevated island/cliff far above the waterline, so
            // allow anything above sea level up to the upper hills.
            if sy <= world::SEA_LEVEL || sy > world::SEA_LEVEL + 28 {
                continue;
            }
            land_count += 1;
            // Reject cliff tops / steep slopes: require the 3x3 around the feet
            // to be within 4 blocks of each other (the Vanilla terrain here is
            // rugged, so a strict flatness test rejects every column).
            let mut flat = true;
            for ox in -1..=1i32 {
                for oz in -1..=1i32 {
                    let (h, _) = surface_block(world, x + ox, z + oz);
                    if (h - sy).abs() > 4 {
                        flat = false;
                        break;
                    }
                }
                if !flat {
                    break;
                }
            }
            if !flat {
                continue;
            }
            flat_count += 1;
            if best_any.is_none() {
                let feet_y = sy as f32 + 1.0;
                best_any = Some(([x as f32 + 0.5, feet_y + 1.62, z as f32 + 0.5], 0.0, 0));
            }
            // For each direction, find how far the water starts. We want water
            // close (a few blocks) so we stand at the shore, but a decent body of
            // water beyond it so the view is water, not a puddle.
            let dirs = [(0.0f32, 1.0f32), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)];
            for (dx, dz) in dirs {
                // Distance to first water.
                let mut water_start = -1i32;
                let mut d = 1i32;
                while d < 30 {
                    let sx = (x as f32 + dx * d as f32) as i32;
                    let sz = (z as f32 + dz * d as f32) as i32;
                    if is_water_column(world, sx, sz) {
                        water_start = d;
                        break;
                    }
                    d += 1;
                }
                if water_start < 2 || water_start > 10 {
                    continue; // want to be close to the shore
                }
                // How much water is beyond the shore (up to 40 blocks)?
                let mut water_extent = 0i32;
                let mut wd = water_start;
                while wd < 40 {
                    let sx = (x as f32 + dx * wd as f32) as i32;
                    let sz = (z as f32 + dz * wd as f32) as i32;
                    if is_water_column(world, sx, sz) {
                        water_extent += 1;
                    } else if water_extent > 0 {
                        break;
                    }
                    wd += 1;
                }
                // Score: prefer a big body of water close to the shore, and a
                // view slightly above the water rather than a tall cliff.
                let score = water_extent * 4 - water_start * 2 - (sy - world::SEA_LEVEL) * 3;
                if score > best_score {
                    best_score = score;
                    let feet_y = sy as f32 + 1.0;
                    let yaw = dx.atan2(dz);
                    let yaw = if env_is("VOXEL_FACE_WATER") {
                        // Face straight at the water (the shoreline may be
                        // diagonal; the weighted probe still finds the body).
                        ((x as f32 + dx * 16.0) - x as f32).atan2((z as f32 + dz * 16.0) - z as f32)
                    } else {
                        yaw
                    };
                    best = Some(([x as f32 + 0.5, feet_y + 1.62, z as f32 + 0.5], yaw, score));
                }
            }
        }
    }
    match best {
        Some((pos, yaw, score)) => {
            eprintln!("[spawn] land candidate {:?} yaw {} score {} (land {}, flat {})", pos, yaw, score, land_count, flat_count);
            // Look slightly down across the water.
            (pos, -0.18, yaw)
        }
        None => {
            if let Some((pos, _, _)) = best_any {
                eprintln!("[spawn] no shoreline candidate (land {}, flat {}); using best land {:?}", land_count, flat_count, pos);
                return (pos, -0.18, 0.5);
            }
            eprintln!("[spawn] no land candidate found; using fallback (land {}, flat {})", land_count, flat_count);
            ([8.0, world::SEA_LEVEL as f32 + 10.0, 8.0], -0.35, 0.0)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let event_loop = EventLoop::new().unwrap();
    let mut app = VoxelApp::new();
    event_loop.run_app(&mut app).unwrap();
}

#[cfg(target_arch = "wasm32")]
fn main() {
    // winit's wasm backend needs a canvas in the DOM; trunk injects one via
    // the <link data-trunk rel="rust"> tag in index.html. The event loop
    // runs inside the browser's JS event loop, so main() returns immediately
    // after starting it.
    // Report Rust panics to the browser console with their message and source
    // location (the default wasm panic just throws `unreachable`).
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {info}");
        web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&msg));
    }));
    wasm_bindgen_futures::spawn_local(async {
        let event_loop = EventLoop::new().unwrap();
        let mut app = VoxelApp::new();
        event_loop.run_app(&mut app).unwrap();
    });
}

/// Write a 24-bit BMP from an RGBA8 buffer (no external crates).
fn write_bmp(path: &str, width: u32, height: u32, rgba: &[u8]) {
    use std::io::Write;
    let row_size = (width * 3).div_ceil(4) * 4;
    let pixel_data_size = row_size * height;
    let file_size = 54 + pixel_data_size;

    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&pixel_data_size.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for y in (0..height).rev() {
        let mut row = Vec::with_capacity(row_size as usize);
        for x in 0..width {
            let i = ((y * width + x) * 4) as usize;
            row.push(rgba[i + 2]);
            row.push(rgba[i + 1]);
            row.push(rgba[i]);
        }
        while row.len() < row_size as usize {
            row.push(0);
        }
        out.extend_from_slice(&row);
    }

    if let Ok(mut f) = std::fs::File::create(path) {
        let _ = f.write_all(&out);
    }
}

/// Build the view-projection matrix from camera position, yaw, and pitch.
fn camera_matrix(
    position: [f32; 3],
    yaw: f32,
    pitch: f32,
    aspect: f32,
    near: f32,
    far: f32,
) -> [[f32; 4]; 4] {
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let (sin_yaw, cos_yaw) = yaw.sin_cos();

    let forward = [cos_pitch * sin_yaw, sin_pitch, cos_pitch * cos_yaw];

    // right = forward x world_up. When looking straight up/down the forward
    // axis is parallel to world_up and that cross product collapses to zero
    // (the whole view basis degenerates and the scene renders as slivers), so
    // pick a horizontal up vector in that case, like light_matrix does.
    let world_up = if forward[1].abs() > 0.95 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let right_raw = [
        forward[1] * world_up[2] - forward[2] * world_up[1],
        forward[2] * world_up[0] - forward[0] * world_up[2],
        forward[0] * world_up[1] - forward[1] * world_up[0],
    ];
    let rlen = (right_raw[0] * right_raw[0] + right_raw[1] * right_raw[1] + right_raw[2] * right_raw[2]).sqrt().max(1e-6);
    let right = [right_raw[0] / rlen, right_raw[1] / rlen, right_raw[2] / rlen];

    let up = [
        right[1] * forward[2] - right[2] * forward[1],
        right[2] * forward[0] - right[0] * forward[2],
        right[0] * forward[1] - right[1] * forward[0],
    ];

    let view = [
        [right[0], right[1], right[2], -(right[0] * position[0] + right[1] * position[1] + right[2] * position[2])],
        [up[0], up[1], up[2], -(up[0] * position[0] + up[1] * position[1] + up[2] * position[2])],
        [-forward[0], -forward[1], -forward[2], forward[0] * position[0] + forward[1] * position[1] + forward[2] * position[2]],
        [0.0, 0.0, 0.0, 1.0],
    ];

    let f = 1.0 / (0.78539816339f32 / 2.0).tan();
    let proj = [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, -f, 0.0, 0.0],
        [0.0, 0.0, far / (near - far), (far * near) / (near - far)],
        [0.0, 0.0, -1.0, 0.0],
    ];

    let mut vp = [[0.0f32; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += proj[i][k] * view[k][j];
            }
            vp[i][j] = sum;
        }
    }

    let mut out = [[0.0f32; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] = vp[j][i];
        }
    }
    out
}

/// Build the sun's view-projection matrix for the shadow map. The light looks
/// from high above along `-sun` toward the player, with an orthographic
/// projection covering a box around the player. Returns the matrix in the same
/// transposed (column-major) form the shader expects.
fn light_matrix(player: [f32; 3], sun: [f32; 3]) -> [[f32; 4]; 4] {
    // Light direction (from sun toward scene) = -sun.
    let l = {
        let len = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt().max(1e-6);
        [-sun[0] / len, -sun[1] / len, -sun[2] / len]
    };
    // Place the light "eye" far back along the sun direction from the player.
    let dist = 120.0;
    let eye = [
        player[0] - l[0] * dist,
        player[1] - l[1] * dist,
        player[2] - l[2] * dist,
    ];
    // Look-at basis (light looks along l).
    let forward = l;
    // Choose an up vector that isn't parallel to forward.
    let world_up = if forward[1].abs() > 0.95 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let right_raw = [
        world_up[1] * forward[2] - world_up[2] * forward[1],
        world_up[2] * forward[0] - world_up[0] * forward[2],
        world_up[0] * forward[1] - world_up[1] * forward[0],
    ];
    let rlen = (right_raw[0] * right_raw[0] + right_raw[1] * right_raw[1] + right_raw[2] * right_raw[2]).sqrt().max(1e-6);
    let right = [right_raw[0] / rlen, right_raw[1] / rlen, right_raw[2] / rlen];
    let up = [
        right[1] * forward[2] - right[2] * forward[1],
        right[2] * forward[0] - right[0] * forward[2],
        right[0] * forward[1] - right[1] * forward[0],
    ];
    let view = [
        [right[0], right[1], right[2], -(right[0] * eye[0] + right[1] * eye[1] + right[2] * eye[2])],
        [up[0], up[1], up[2], -(up[0] * eye[0] + up[1] * eye[1] + up[2] * eye[2])],
        [-forward[0], -forward[1], -forward[2], forward[0] * eye[0] + forward[1] * eye[1] + forward[2] * eye[2]],
        [0.0, 0.0, 0.0, 1.0],
    ];
    // Orthographic projection covering a box around the player. The shadow
    // map spans ±110 blocks: at 2048 texels that is ~9 texels per block, so
    // a 1-block tall-grass quad covers ~9 texels and actually darkens the
    // ground (at ±200 it was ~5 texels and PCF averaged the shadow away).
    // Tree canopies farther than 110 blocks fall outside the map and are
    // fully lit, which is fine — nearby grass/trees are what read.
    let extent = 110.0;
    let near = 1.0;
    let far = 500.0;
    let proj = [
        [1.0 / extent, 0.0, 0.0, 0.0],
        [0.0, 1.0 / extent, 0.0, 0.0],
        [0.0, 0.0, 1.0 / (near - far), near / (near - far)],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut vp = [[0.0f32; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += proj[i][k] * view[k][j];
            }
            vp[i][j] = sum;
        }
    }
    // Transpose for WGSL column-major.
    let mut out = [[0.0f32; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] = vp[j][i];
        }
    }
    out
}






