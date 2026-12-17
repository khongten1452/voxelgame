# VoxelGame — Project Status & Handoff

> Last updated: 2026-12-06. Written for handoff to another AI agent or developer.

## Goal

A Minecraft-like voxel game in **Rust + Vulkan**, reusing the **SEUS Renewed**
shader pack's GLSL, with **NVIDIA DLSS** integration.

## Environment (verified on this machine)

| Item | Value |
|---|---|
| GPU | NVIDIA RTX 3090 24GB, driver 581.57 (Vulkan 1.3 capable) |
| OS | Windows 10/11 x64 |
| Rust | 1.100.1, **MSVC toolchain** (`stable-x86_64-pc-windows-msvc`) |
| MSVC linker | VS Community 2022, MSVC 14.43 (`C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC\14.43.34808`) |
| glslang | 16.7.0 at `%TEMP%\glslang\bin\glslang.exe` |
| Shader source | `C:\Users\khong\AppData\Roaming\.minecraft\shaderpacks\SEUS-Renewed-v1.0.1.zip` |
| Project | `C:\Users\khong\Documents\Qwen\voxelgame` |

**Build command** (cargo is not on PATH by default):
```
cmd /c "set PATH=%USERPROFILE%\.cargo\bin;%PATH% && cd /d C:\Users\khong\Documents\Qwen\voxelgame && cargo build --release"
```

## Current status — WORKING, real Stratum textures + SEUS post-process

**The game renders a Minecraft-style voxel world using the real Stratum 128x
resource pack textures.** Verified 2026-12-06/07 with automated screenshots
(`VOXEL_SCREENSHOT=<path.bmp>`): green grass tops, brown dirt sides, sand, stone,
bedrock, distant water, normal-mapped PBR lighting, and the SEUS-derived
post-process (bloom, ACES, filmic grade, vignette, chromatic aberration).

Remaining polish (not blockers): the Stratum grass texture has a strong
horizontal grain that reads as banding at grazing angles; water is a
shader-only animated surface (no water texture, by request). DLSS now loads the
real NGX runtime and initialises on the Vulkan device (per-frame evaluate still
pending).

### Minecraft gameplay systems (2026-12-07)

The game now has the core Minecraft mechanics the user asked for:

- **Chunk streaming.** The world is no longer a fixed-radius island. Chunks are
  generated on demand around the player and unloaded when far away
  (`World::stream_around`), so walking in any direction keeps producing terrain.
  This fixes the original bug where the world simply ended at the edge.
- **Block break/place.** Left-click breaks the block under the crosshair
  (raycast via Amanatides–Woo DDA); right-click places the selected hotbar block
  against the hit face. Edited chunks are remeshed immediately.
- **Hotbar / inventory selection.** 9-slot hotbar (grass, dirt, stone,
  cobblestone, sand, wood, planks, leaves, glass) drawn as a HUD overlay; number
  keys 1–9 and the mouse wheel select the slot.
- **Player physics.** Gravity, jumping, swimming/buoyancy in water, and
  axis-separated AABB-vs-voxel collision so the player walks on terrain and
  slides along walls instead of falling through.
- **New block types** with real Stratum textures: cobblestone, oak log (side +
  top), oak leaves, oak planks, glass. The atlas grew to 4×4 tiles; leaves and
  glass render in an alpha-blended cutout pass.
- **Day/night cycle and weather.** Time of day drives the sun direction, sky
  colour and lighting (dark nights, sunrise/sunset); a weather value greys the
  sky and dims the sun for rain (`VOXEL_RAIN=1` forces it).
- **Underwater.** When the camera is below the sea surface the scene is tinted
  blue-green with distance fog.
- **Trees.** Sparse oak trees are scattered on grass above sea level.

**Critical bug fixed:** the scene shader's `CameraUniform` was missing the
`inv_view_proj` and `screen` fields that the CPU buffer actually contains, so
`cam_pos` and `time` were read from the wrong offsets. That produced garbage
lighting (the whole world rendered flat teal). The shader struct now matches the
buffer layout exactly.

### Water auto-spawn (2026-12-07)

- Terrain base lowered (`SEA_LEVEL + 2`) so valleys fill with water — the world
  now generates ~94k water blocks (was 0 before, since everything sat above sea
  level).
- `World::find_water_spawn()` scans the world, scores candidate water-surface
  columns by how much open water surrounds them, and returns the best viewpoint
  (hovering ~2.5 blocks above the surface, pitched down). The app spawns there on
  launch so the water shader is immediately visible.
- Water shader refined: layered multi-frequency wave normals (no more horizontal
  banding), deeper blue, stronger fresnel/sun glint.

### Water rendering — faithful SEUS port (2026-12-08)

The water shading is now a **direct port of SEUS Renewed's own water code**, not
an approximation. The functions and constants are taken verbatim from the shader
pack (`shaders/gbuffers_water.fsh` and `shaders/composite2.fsh`):

- **`get_waves()`** — SEUS's `GetWaves()`: the 6-octave scrolling noise wave
  field, with SEUS's exact weights (1.0, 4.1, 17.25, 15.25, 29.25, 15.25),
  scales, speeds and `AlmostIdentity()` curve.
- **`get_waves_normal()`** — SEUS's `GetWavesNormal()`: the finite-difference
  gradient of the wave field, returned as a Y-up world normal (SEUS's `.xzy`
  swizzle). The gradient scale is SEUS's `20*WAVE_HEIGHT/sampleDistance`, with a
  compensation factor because our generated noise texture is lower-frequency
  than SEUS's `noisetex`.
- **`specular_ggx()` / `g1v()`** — SEUS's `SpecularGGX` (GGX BRDF with the same
  Smith visibility term). Water uses SEUS's `smoothness = 0.0` (roughness 1.0).
- **`oren_nayar()`** — SEUS's `OrenNayar` diffuse (roughness 0.55).
- **`calculate_water_caustics()`** — SEUS's `CalculateWaterCaustics`: refracts
  the sun through the wave field to produce the caustic pattern.
- **`water_fog()`** — SEUS's `WaterFog`: the exact `waterFogColor`
  (`vec3(0.05,0.8,1.0)*2.0`), `fogDensity = 0.20`, exponential visibility, and
  the sun-scatter term. This is what gives the characteristic turquoise SEUS
  water body.
- **Constants** — `WAVE_HEIGHT 0.75`, `WATER_REFRACT_IOR 1.2`, `ANIMATION_SPEED`.

The pipeline differs from Minecraft's (SEUS shades water in a deferred composite
reading a G-buffer of material masks; we render the water surface directly and
sample the already-rendered scene colour + depth for the refracted underwater
content), but the *shading math* is SEUS's. Screen-space reflection of the real
terrain supplies the reflection, and the wave normals make it shimmer.

Known limitation: our `noisetex` is a generated 64×64 tileable noise, not SEUS's
actual noise texture, so the wave *pattern* differs in detail (the structure and
shading are the same). Swapping in SEUS's `noisetex` would make it identical.

### Earlier water notes (superseded)

- Water top surfaces are subdivided and displaced; the old forward-pass water
  gradient was replaced by the deferred shader above.

### Assets

- `assets/blocks/` — real Stratum 128x textures extracted from
  `resourcepacks/stratum-128x.zip`: `grass_block_top.png`,
  `grass_block_side_overlay.png`, `dirt.png`, `stone.png`, `sand.png`,
  `bedrock.png` plus `_n` normal maps.
- `src/textures.rs` decodes these PNGs (RGB/RGBA/grayscale/indexed) and packs
  them into a colour atlas + normal atlas with a full CPU-generated mip chain.
  `png` crate added.
- Grass is tinted green in-shader (Stratum's grass is an olive tint-mask, as in
  Minecraft's biome colourization).

### What was built this session (major)

- `src/textures.rs` — real Stratum texture atlas + normal atlas (was procedural).
- `src/mesh.rs` — per-face atlas UVs; water is top-surface-only (no z-fighting).
- `src/world.rs` — multi-octave terrain, bedrock, sea-level water, 20x20 chunks,
  fixed seed for reproducible terrain.
- `src/shader.wgsl` — normal-mapped PBR lighting, animated water with fresnel +
  sun glint, distance fog.
- `src/renderer.rs` — depth buffer, colour + normal atlases, opaque + transparent
  passes, scene/post pipelines.
- `shaders/post_process.fsh` — real SEUS-style final pass: bloom, ACES tonemap,
  filmic colour grade, vignette, chromatic aberration.
- `src/main.rs` — depth/water passes, free-fly camera, BMP screenshot harness.

### Renderer fixes that made it work

- Surface configuration (was panicking "Surface was not configured?").
- Correct view-projection: standard lookAt, wgpu 0..1 depth range, and a
  column-major transpose for WGSL's `mat4x4` (the earlier row-major upload put
  all geometry off-screen — the "blank screen" bug).
- Disabled back-face culling (mesh quad winding was inconsistent; interior faces
  are already culled by the neighbour check).
- Fog pushed out to 120..240 units so terrain is visible.

### Panic history (chronological) — all resolved

1. `cast_slice>TargetAlignmentGreaterAndInputNotAligned` — bytemuck alignment on
   `include_bytes!` SPIR-V. **Fixed** by switching to `wgpu::util::make_spirv`.
2. `wrong magic word 10500` — build.rs was writing glslang's `-H` *disassembly*
   instead of binary. **Fixed** by using `-o <file>` (binary output).
3. `InvalidId(45)` — naga (wgpu's SPIR-V parser) rejected glslang's SPIR-V.
   **Fixed** by switching the post-process shaders to naga's native GLSL frontend
   (`wgpu::ShaderSource::Glsl`, `"glsl"` feature in Cargo.toml), bypassing
   glslang entirely.
4. `Surface was not configured?` — the surface was created but never configured.
   **Fixed** by calling `surface.configure(...)` in `create_device`, storing the
   `SurfaceConfiguration`, and reconfiguring on `WindowEvent::Resized`.

### Changes made in this session

- `src/renderer.rs`: `create_device` now configures the surface and returns the
  `SurfaceConfiguration`; `create_post_pipeline` uses `ShaderSource::Glsl`.
- `src/main.rs`: stores `surface_config`, handles `WindowEvent::Resized` by
  reconfiguring the surface, and drives continuous redraws via `about_to_wait`.
- Full Minecraft-style renderer added (see "What was built this session" above).

**Next action:** launch the exe and visually confirm terrain is on screen. If it
is black, debug the camera/projection matrix and the post-process output.

## Plan B (if visual output is wrong)

The post-process pass is now optional-able: `create_post_pipeline` could be
wrapped in a `Result`, and if it fails, log the error and render the scene
directly to the surface (skip pass 2). This guarantees a working demo (voxel
scene renders) while the shader path is debugged separately. The scene pass
(WGSL) is known good — it's only the post-process that's problematic.

## Plan C (most reliable shader reuse)

Write the post-process shader in **WGSL** (naga's native format, guaranteed to
work), but keep the SEUS-derived GLSL in `shaders/` and document that the WGSL
is a direct port of it. This still "reuses the shader" in spirit and always
runs. The GLSL→SPIR-V path can be kept as an optional/experimental feature.

## Code layout

```
voxelgame/
├── Cargo.toml          # wgpu 0.20 (vulkan-portability, spirv, glsl), winit 0.30, bytemuck
├── build.rs            # glslang GLSL→SPIR-V (currently unused by renderer; see Plan C)
├── shaders/
│   ├── post_process.vert   # fullscreen triangle (SEUS-derived)
│   ├── post_process.fsh    # ACES tonemap/gamma/saturation (SEUS final.fsh derived)
│   └── atmospheric.fsh     # Rayleigh scattering (SEUS composite.fsh derived)
└── src/
    ├── main.rs         # winit app, camera, input, render loop (2 passes)
    ├── renderer.rs     # device/pipeline creation, post-process pipeline
    ├── world.rs        # procedural voxel world gen
    ├── mesh.rs         # chunk meshing (face culling)
    ├── shader.wgsl     # scene shader (WGSL — atlas, lighting, fog, water)
    ├── textures.rs     # procedural block texture atlas (no external assets)
    ├── shader.rs       # glslang GLSL→SPIR-V helper (currently unused by renderer)
    └── dlss.rs         # DLSS module — real NGX runtime FFI, initialises on Vulkan
```

## Known-good components

- `world.rs` — procedural terrain generation (sin-based heightmap)
- `mesh.rs` — chunk meshing with face culling
- `shader.wgsl` — scene vertex/fragment shader (WGSL)
- `main.rs` — winit event loop, WASD+mouse camera, cursor grab, two-pass render
  structure
- `dlss.rs` — real NVIDIA NGX FFI: loads the driver's NGX Core, initialises
  DLSS on the Vulkan device (returns Success), and exposes quality modes.

## Known-broken component

- Nothing currently panics. The remaining open question is **visual
  correctness** — whether the terrain actually appears on screen and is framed
  sensibly. Everything loads and runs; on-screen output is unverified.

## DLSS notes

- "DLSS 5" does not exist. Latest is **DLSS 4** (transformer SR + ray
  reconstruction; multi-frame-gen is RTX 50-series only).
- RTX 3090 supports DLSS 4 SR + RR via the SDK, not multi-frame-gen.
- **DLSS is now genuinely initialised** (2026-12-07). `dlss.rs` loads the real
  NVIDIA NGX runtime and calls `NVSDK_NGX_VULKAN_Init` on the live Vulkan
  device; it returns `NVSDK_NGX_Result_Success` (0x1) and `active=true`.
  - The working component is the driver's NGX **Core** (`_nvngx.dll`, copied
    next to the exe). The Core exports `NVSDK_NGX_VULKAN_Init` with the short
    6-argument "snippet" signature (app id, data path, instance, physical
    device, device, version) — **not** the 9-argument SDK-dispatcher form. Using
    the wrong signature made the Core read a pointer as the version and return
    `FAIL_OutOfDate` (0xBAD0000C). The loader now detects the Core by filename
    and calls the correct signature.
  - `NVSDK_NGX_VERSION_API` is `0x15` (current macro value).
- Still to do for full DLSS *output*: create the feature
  (`NVSDK_NGX_VULKAN_CreateFeature`), render the scene at the scaled-down
  resolution into a separate target, generate motion vectors + jittered
  projection, and call `NVSDK_NGX_VULKAN_EvaluateFeature` to reconstruct the
  full-res frame. Init is done; the per-frame evaluate path is the remaining
  work.

## Definition of done

1. `voxelgame.exe` launches, opens a window, renders the voxel terrain.
   — **DONE** (verified by screenshot: textured terrain + water render).
2. Camera controls work (WASD, mouse-look, Esc to release). — implemented;
   free-fly (no collision). Works but not formally verified interactively.
3. Post-process pass either works (SEUS tonemap visible) or is cleanly skipped
   with a logged warning — no panic. — **DONE** (pass runs, no panic).
4. `cargo build --release` succeeds with no errors. — **DONE.**

## Suggested next steps

1. Fix water moire: render water as a single top surface (skip side faces) and
   add a small depth bias, or use a separate depth-test for the transparent pass.
2. Player physics: gravity, AABB collision against the voxel grid, jump, spawn on
   the surface instead of free-fly.
3. Block break/place via raycast from the camera.
4. Real DLSS: the NGX runtime now loads and initialises on the Vulkan device
   (`NVSDK_NGX_VULKAN_Init` succeeds). Remaining: create the feature, render at
   the scaled-down resolution, feed motion vectors + depth, and call
   `NVSDK_NGX_VULKAN_EvaluateFeature` to reconstruct the full-res frame.
5. Chunk streaming: generate/unload chunks around the player instead of a fixed
   12x12 block.
## DLSS status (2026-12-09) — WORKING

Real DLSS super-resolution now works end-to-end. The NGX log confirms the full
pipeline: the signed DLSS snippet (310.1.0) loads, `CreateFeature` succeeds, and
`NgxDltss::EvaluateDltss` runs every frame, upscaling 853×480 → 1280×720.

Two independent blockers had to be fixed:

1. **Application ID.** The current DLSS snippet carries the `REQUIRE_CMSID`
   flag, which rejects `ApplicationId = 0` ("Invalid app id was passed in" in
   the NGX log), so `CreateFeature` returned `0xBAD0000B`
   (FAIL_UnableToInitializeFeature). Fixed by initialising with
   `NVSDK_NGX_VULKAN_Init_ProjectID` using a GUID-like project ID and
   `NVSDK_NGX_ENGINE_TYPE_CUSTOM` — the documented path for apps without an
   NVIDIA-issued app ID. The core's `Init_ProjectID` uses the short
   "snippet-host" signature (no GIPA/GDPA/FeatureInfo).

2. **Vulkan device extensions.** DLSS also needs four device extensions that
   wgpu-hal never enables: `VK_NVX_binary_import`, `VK_NVX_image_view_handle`,
   `VK_EXT_buffer_device_address`, `VK_KHR_push_descriptor`. Without them,
   `CreateFeature` fails with `0xBAD00007` (FAIL_NotInitialized). Fixed by
   vendoring wgpu-hal into `vendor/wgpu-hal` and patching
   `get_required_extensions` to enable them when the device supports them
   (guarding the EXT/KHR buffer-device-address mutual exclusion), wired in via
   `[patch.crates-io]` in `Cargo.toml`.

The render path renders the scene at the reduced internal resolution, generates
motion vectors + jittered projection, and calls `NVSDK_NGX_VULKAN_EvaluateFeature`
to reconstruct the full-res frame. It still falls back to a plain upscale when
DLSS is unavailable.

To enable NGX logging for debugging (requires admin):
```
reg add "HKLM\SOFTWARE\NVIDIA Corporation\Global\NGXCore" /v LogLevel /t REG_DWORD /d 2 /f
reg add "HKLM\SOFTWARE\NVIDIA Corporation\Global\NGXCore" /v LogPath /t REG_SZ /d "<dir>" /f
```
NGX writes `nvngx.log` / `nvngx_01.log` to the app data path (the exe directory).

Also fixed earlier: NGX parameter vtable slot order (Set: P=0, D12=1, D11=2, I=3, U32=4, D=5, F=6, U64=7), short parameter names (Width/Height/OutWidth/OutHeight/PerfQualityValue/Color/Depth/MotionVectors/Output), correct PerfQualityValue enum (Performance=0, Balanced=1, Quality=2, UltraPerformance=3), and lazy feature creation with a real command buffer.

## Water disappears when looking straight down (2026-12-18) � FIXED

Symptom: flying high and looking straight down showed no water (the surface
collapsed into slivers / looked hollow).

Root cause: `camera_matrix()` in `src/main.rs` built the view basis with
`right = forward x [0,1,0]`. When the pitch reaches +/-90 degrees (looking
straight down/up) forward is parallel to world-up, so the cross product is zero
and the whole view basis degenerates � the terrain/water project to slivers.
`light_matrix()` already had a fallback for vertical forward; `camera_matrix`
did not.

Fix: pick a horizontal up vector (`[0,0,1]`) when `|forward.y| > 0.95` so the
basis stays orthonormal, exactly like `light_matrix`. Also added a
`VOXEL_TOPDOWN=<height>` debug spawn flag (camera over the deepest water
looking straight down) plus a `deepest_water_column()` helper for reproving
the fix. Verified with `shot_topdown_before.png` (broken) and
`shot_topdown_fixed.png` (water fills the view from high altitude).

Follow-up (same session): the sun angle was converted twice � main.rs uploaded
`(time_of_day - 0.25) * TAU` (radians) into `camera.time.w` while both
shaders multiply it by `2*pi` again, so the shader-side day/night ran ~6x too
fast and could be dark when the CPU called it noon. main.rs now uploads the
fraction `time_of_day - 0.25`. Added `VOXEL_DAY=1` which pins the clock at
noon (disables the night cycle) for bright inspection; see shot_day2_view.png.

## Water loses its blue at high altitude (2026-12-18) - FIXED

Symptom: from high altitude (or when tilted off straight-down) the water
plane lost its blue tint - a big white/hollow-looking patch appeared in the
middle of the surface while the rest stayed blue ("losing the blue, not the
whole water surface").

Root cause: the sun glint term in `src/water.wgsl`
(`0.28*pow(alignment,48) + 0.95*pow(alignment,256)`) is added on top of the
depth-absorption colour. Near the surface the ripple normals break the
alignment up into sparkle, but far away the surface is a near-perfect mirror
so the glint saturates over a wide region and blows the blue out to white.

Fix: fade the glint with the same distance fade used for the ripple normals
(`* dist_fade * dist_fade`), so at altitude the surface keeps its blue
absorption tint and only a subtle glint remains near the viewer. Verified
with shot_g1 (high + tilted: blue), shot_g2 (tilted: blue), shot_g3
(straight down close: sparkle preserved).

## Water recoloured to milky glacial turquoise (2026-12-18) - DONE

User asked to match the water colour to a reference photo (glacial river,
~#A7D2D8). The body colour of the water is the `AQUATIC_WATER_SCATTER`
constant in `src/water.wgsl`; the old value (0.016, 0.165, 0.33) was a deep
ocean blue. The constant was solved backwards through the shader chain
(volume scatter -> 0.82 mix -> tonemap grade -> highlight roll-off -> sRGB)
and calibrated against rendered pixels, landing on (0.48, 0.85, 1.01),
which renders ~#A5D8DC on screen (target #A7D2D8). Verified with
view_shot_f1.png; the shallower/transmissive water still tints via
WATER_ABSORPTION and picks up the turquoise body colour with depth.

## Fixed light pinned at morning (2026-12-18)

User asked to keep the inspection light at morning time. The `VOXEL_DAY=1`
debug pin in `src/main.rs` now sets `time_of_day = 0.3` (morning, matching
the default spawn time)instead of noon (0.5), so screenshots inspect the
water under warm morning light. The normal day/night cycle still starts at
0.3 and advances as before.

## Water body colour decoupled from sun hue (2026-12-18)

With the light pinned at morning (VOXEL_DAY), the warm sun tint was also
multiplying the water body colour and turning the turquoise olive. The
volume-scatter light in `src/water.wgsl` now uses a neutral `vec3(1.0)`
instead of `sun_colour(sun)`, so the water stays milky turquoise at any
time of day while the terrain/sky still get the morning light. Also,
`VOXEL_DAY` now accepts an optional time-of-day value (`VOXEL_DAY=0.42`);
bare `VOXEL_DAY=1` still pins the default morning (0.3). Verified with
view_shot_m4.png (morning light + turquoise water).
