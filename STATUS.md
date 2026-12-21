# VoxelGame Ã¢â‚¬â€ Project Status & Handoff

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

## Current status Ã¢â‚¬â€ WORKING, real Stratum textures + SEUS post-process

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
  (raycast via AmanatidesÃ¢â‚¬â€œWoo DDA); right-click places the selected hotbar block
  against the hit face. Edited chunks are remeshed immediately.
- **Hotbar / inventory selection.** 9-slot hotbar (grass, dirt, stone,
  cobblestone, sand, wood, planks, leaves, glass) drawn as a HUD overlay; number
  keys 1Ã¢â‚¬â€œ9 and the mouse wheel select the slot.
- **Player physics.** Gravity, jumping, swimming/buoyancy in water, and
  axis-separated AABB-vs-voxel collision so the player walks on terrain and
  slides along walls instead of falling through.
- **New block types** with real Stratum textures: cobblestone, oak log (side +
  top), oak leaves, oak planks, glass. The atlas grew to 4Ãƒâ€”4 tiles; leaves and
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

- Terrain base lowered (`SEA_LEVEL + 2`) so valleys fill with water Ã¢â‚¬â€ the world
  now generates ~94k water blocks (was 0 before, since everything sat above sea
  level).
- `World::find_water_spawn()` scans the world, scores candidate water-surface
  columns by how much open water surrounds them, and returns the best viewpoint
  (hovering ~2.5 blocks above the surface, pitched down). The app spawns there on
  launch so the water shader is immediately visible.
- Water shader refined: layered multi-frequency wave normals (no more horizontal
  banding), deeper blue, stronger fresnel/sun glint.

### Water rendering Ã¢â‚¬â€ faithful SEUS port (2026-12-08)

The water shading is now a **direct port of SEUS Renewed's own water code**, not
an approximation. The functions and constants are taken verbatim from the shader
pack (`shaders/gbuffers_water.fsh` and `shaders/composite2.fsh`):

- **`get_waves()`** Ã¢â‚¬â€ SEUS's `GetWaves()`: the 6-octave scrolling noise wave
  field, with SEUS's exact weights (1.0, 4.1, 17.25, 15.25, 29.25, 15.25),
  scales, speeds and `AlmostIdentity()` curve.
- **`get_waves_normal()`** Ã¢â‚¬â€ SEUS's `GetWavesNormal()`: the finite-difference
  gradient of the wave field, returned as a Y-up world normal (SEUS's `.xzy`
  swizzle). The gradient scale is SEUS's `20*WAVE_HEIGHT/sampleDistance`, with a
  compensation factor because our generated noise texture is lower-frequency
  than SEUS's `noisetex`.
- **`specular_ggx()` / `g1v()`** Ã¢â‚¬â€ SEUS's `SpecularGGX` (GGX BRDF with the same
  Smith visibility term). Water uses SEUS's `smoothness = 0.0` (roughness 1.0).
- **`oren_nayar()`** Ã¢â‚¬â€ SEUS's `OrenNayar` diffuse (roughness 0.55).
- **`calculate_water_caustics()`** Ã¢â‚¬â€ SEUS's `CalculateWaterCaustics`: refracts
  the sun through the wave field to produce the caustic pattern.
- **`water_fog()`** Ã¢â‚¬â€ SEUS's `WaterFog`: the exact `waterFogColor`
  (`vec3(0.05,0.8,1.0)*2.0`), `fogDensity = 0.20`, exponential visibility, and
  the sun-scatter term. This is what gives the characteristic turquoise SEUS
  water body.
- **Constants** Ã¢â‚¬â€ `WAVE_HEIGHT 0.75`, `WATER_REFRACT_IOR 1.2`, `ANIMATION_SPEED`.

The pipeline differs from Minecraft's (SEUS shades water in a deferred composite
reading a G-buffer of material masks; we render the water surface directly and
sample the already-rendered scene colour + depth for the refracted underwater
content), but the *shading math* is SEUS's. Screen-space reflection of the real
terrain supplies the reflection, and the wave normals make it shimmer.

Known limitation: our `noisetex` is a generated 64Ãƒâ€”64 tileable noise, not SEUS's
actual noise texture, so the wave *pattern* differs in detail (the structure and
shading are the same). Swapping in SEUS's `noisetex` would make it identical.

### Earlier water notes (superseded)

- Water top surfaces are subdivided and displaced; the old forward-pass water
  gradient was replaced by the deferred shader above.

### Assets

- `assets/blocks/` Ã¢â‚¬â€ real Stratum 128x textures extracted from
  `resourcepacks/stratum-128x.zip`: `grass_block_top.png`,
  `grass_block_side_overlay.png`, `dirt.png`, `stone.png`, `sand.png`,
  `bedrock.png` plus `_n` normal maps.
- `src/textures.rs` decodes these PNGs (RGB/RGBA/grayscale/indexed) and packs
  them into a colour atlas + normal atlas with a full CPU-generated mip chain.
  `png` crate added.
- Grass is tinted green in-shader (Stratum's grass is an olive tint-mask, as in
  Minecraft's biome colourization).

### What was built this session (major)

- `src/textures.rs` Ã¢â‚¬â€ real Stratum texture atlas + normal atlas (was procedural).
- `src/mesh.rs` Ã¢â‚¬â€ per-face atlas UVs; water is top-surface-only (no z-fighting).
- `src/world.rs` Ã¢â‚¬â€ multi-octave terrain, bedrock, sea-level water, 20x20 chunks,
  fixed seed for reproducible terrain.
- `src/shader.wgsl` Ã¢â‚¬â€ normal-mapped PBR lighting, animated water with fresnel +
  sun glint, distance fog.
- `src/renderer.rs` Ã¢â‚¬â€ depth buffer, colour + normal atlases, opaque + transparent
  passes, scene/post pipelines.
- `shaders/post_process.fsh` Ã¢â‚¬â€ real SEUS-style final pass: bloom, ACES tonemap,
  filmic colour grade, vignette, chromatic aberration.
- `src/main.rs` Ã¢â‚¬â€ depth/water passes, free-fly camera, BMP screenshot harness.

### Renderer fixes that made it work

- Surface configuration (was panicking "Surface was not configured?").
- Correct view-projection: standard lookAt, wgpu 0..1 depth range, and a
  column-major transpose for WGSL's `mat4x4` (the earlier row-major upload put
  all geometry off-screen Ã¢â‚¬â€ the "blank screen" bug).
- Disabled back-face culling (mesh quad winding was inconsistent; interior faces
  are already culled by the neighbour check).
- Fog pushed out to 120..240 units so terrain is visible.

### Panic history (chronological) Ã¢â‚¬â€ all resolved

1. `cast_slice>TargetAlignmentGreaterAndInputNotAligned` Ã¢â‚¬â€ bytemuck alignment on
   `include_bytes!` SPIR-V. **Fixed** by switching to `wgpu::util::make_spirv`.
2. `wrong magic word 10500` Ã¢â‚¬â€ build.rs was writing glslang's `-H` *disassembly*
   instead of binary. **Fixed** by using `-o <file>` (binary output).
3. `InvalidId(45)` Ã¢â‚¬â€ naga (wgpu's SPIR-V parser) rejected glslang's SPIR-V.
   **Fixed** by switching the post-process shaders to naga's native GLSL frontend
   (`wgpu::ShaderSource::Glsl`, `"glsl"` feature in Cargo.toml), bypassing
   glslang entirely.
4. `Surface was not configured?` Ã¢â‚¬â€ the surface was created but never configured.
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
(WGSL) is known good Ã¢â‚¬â€ it's only the post-process that's problematic.

## Plan C (most reliable shader reuse)

Write the post-process shader in **WGSL** (naga's native format, guaranteed to
work), but keep the SEUS-derived GLSL in `shaders/` and document that the WGSL
is a direct port of it. This still "reuses the shader" in spirit and always
runs. The GLSLÃ¢â€ â€™SPIR-V path can be kept as an optional/experimental feature.

## Code layout

```
voxelgame/
Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Cargo.toml          # wgpu 0.20 (vulkan-portability, spirv, glsl), winit 0.30, bytemuck
Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ build.rs            # glslang GLSLÃ¢â€ â€™SPIR-V (currently unused by renderer; see Plan C)
Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ shaders/
Ã¢â€â€š   Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ post_process.vert   # fullscreen triangle (SEUS-derived)
Ã¢â€â€š   Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ post_process.fsh    # ACES tonemap/gamma/saturation (SEUS final.fsh derived)
Ã¢â€â€š   Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬ atmospheric.fsh     # Rayleigh scattering (SEUS composite.fsh derived)
Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬ src/
    Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ main.rs         # winit app, camera, input, render loop (2 passes)
    Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ renderer.rs     # device/pipeline creation, post-process pipeline
    Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ world.rs        # procedural voxel world gen
    Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ mesh.rs         # chunk meshing (face culling)
    Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ shader.wgsl     # scene shader (WGSL Ã¢â‚¬â€ atlas, lighting, fog, water)
    Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ textures.rs     # procedural block texture atlas (no external assets)
    Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ shader.rs       # glslang GLSLÃ¢â€ â€™SPIR-V helper (currently unused by renderer)
    Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬ dlss.rs         # DLSS module Ã¢â‚¬â€ real NGX runtime FFI, initialises on Vulkan
```

## Known-good components

- `world.rs` Ã¢â‚¬â€ procedural terrain generation (sin-based heightmap)
- `mesh.rs` Ã¢â‚¬â€ chunk meshing with face culling
- `shader.wgsl` Ã¢â‚¬â€ scene vertex/fragment shader (WGSL)
- `main.rs` Ã¢â‚¬â€ winit event loop, WASD+mouse camera, cursor grab, two-pass render
  structure
- `dlss.rs` Ã¢â‚¬â€ real NVIDIA NGX FFI: loads the driver's NGX Core, initialises
  DLSS on the Vulkan device (returns Success), and exposes quality modes.

## Known-broken component

- Nothing currently panics. The remaining open question is **visual
  correctness** Ã¢â‚¬â€ whether the terrain actually appears on screen and is framed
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
    device, device, version) Ã¢â‚¬â€ **not** the 9-argument SDK-dispatcher form. Using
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
   Ã¢â‚¬â€ **DONE** (verified by screenshot: textured terrain + water render).
2. Camera controls work (WASD, mouse-look, Esc to release). Ã¢â‚¬â€ implemented;
   free-fly (no collision). Works but not formally verified interactively.
3. Post-process pass either works (SEUS tonemap visible) or is cleanly skipped
   with a logged warning Ã¢â‚¬â€ no panic. Ã¢â‚¬â€ **DONE** (pass runs, no panic).
4. `cargo build --release` succeeds with no errors. Ã¢â‚¬â€ **DONE.**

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
## DLSS status (2026-12-09) Ã¢â‚¬â€ WORKING

Real DLSS super-resolution now works end-to-end. The NGX log confirms the full
pipeline: the signed DLSS snippet (310.1.0) loads, `CreateFeature` succeeds, and
`NgxDltss::EvaluateDltss` runs every frame, upscaling 853Ãƒâ€”480 Ã¢â€ â€™ 1280Ãƒâ€”720.

Two independent blockers had to be fixed:

1. **Application ID.** The current DLSS snippet carries the `REQUIRE_CMSID`
   flag, which rejects `ApplicationId = 0` ("Invalid app id was passed in" in
   the NGX log), so `CreateFeature` returned `0xBAD0000B`
   (FAIL_UnableToInitializeFeature). Fixed by initialising with
   `NVSDK_NGX_VULKAN_Init_ProjectID` using a GUID-like project ID and
   `NVSDK_NGX_ENGINE_TYPE_CUSTOM` Ã¢â‚¬â€ the documented path for apps without an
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

## Water disappears when looking straight down (2026-12-18) â€” FIXED

Symptom: flying high and looking straight down showed no water (the surface
collapsed into slivers / looked hollow).

Root cause: `camera_matrix()` in `src/main.rs` built the view basis with
`right = forward x [0,1,0]`. When the pitch reaches +/-90 degrees (looking
straight down/up) forward is parallel to world-up, so the cross product is zero
and the whole view basis degenerates â€” the terrain/water project to slivers.
`light_matrix()` already had a fallback for vertical forward; `camera_matrix`
did not.

Fix: pick a horizontal up vector (`[0,0,1]`) when `|forward.y| > 0.95` so the
basis stays orthonormal, exactly like `light_matrix`. Also added a
`VOXEL_TOPDOWN=<height>` debug spawn flag (camera over the deepest water
looking straight down) plus a `deepest_water_column()` helper for reproving
the fix. Verified with `shot_topdown_before.png` (broken) and
`shot_topdown_fixed.png` (water fills the view from high altitude).

Follow-up (same session): the sun angle was converted twice â€” main.rs uploaded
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

## World visuals expansion + wildlife (2026-12-18) â€” DONE (uncommitted, not yet fully verified in screenshots)

Branch: working tree is **uncommitted** in `C:\Users\khong\Documents\Qwen\voxelgame`.

### Water colour matched to "lake 2 images.jfif" (muted glacial teal)
- `AQUATIC_WATER_SCATTER` in `src/water.wgsl` retuned to `vec3(0.45, 0.63, 0.80)`
  (was 0.48, 0.85, 1.01), rendering approximately `#A6D5CE`/`#A7D3CD` â€” closer
  to the muted reference `#AEC3C4` than the brighter previous tone.

### Resource-pack block expansion
- Extracted 72 additional 128Ã—128 Stratum textures (and normal maps) from
  `%APPDATA%\.minecraft\resourcepacks\stratum-128x.zip` into `assets/blocks/`.
  Total assets there: 97 PNGs.
- `src/textures.rs`: atlas is now **8Ã—8 tiles** (64 tiles, 128 px each with 8 px
  gutters). New tile constants for snow, sand variants, deepslate, terracotta,
  birch/spruce wood + leaves, moss, mud, ice, coral, seagrass, kelp, sugar cane,
  lily pad, etc. `oak_leaves.png` and `grass.png` replaced with Stratum
  `leaves_oak_06` and `tall_grass_top`.
- `src/world.rs`: `Block` enum extended (Snow=16 â€¦ SugarCane=50) with matching
  `is_leaves`, `is_tall_plant`, `is_water_plant`, `is_plant` helpers.
- `src/vanilla.rs`: `map_block` maps all new vanilla block names (including
  birch/spruce logs and leaves) to the new block IDs.
- `src/shader.wgsl`: block-id ranges updated for the new plant/leaf blocks;
  lily pads cut out properly; plant/leaf albedo tint reworked to keep texture
  colour; foliage shading flags added.

### Plants, trees and underwater growth
- `src/mesh.rs`: plant emitter reworked (random rotation/inset, taller
  variants); new flat lily-pad quad emitter; tile mapping extended for all new
  blocks.
- Cutout render pipeline (`src/renderer.rs`) now writes depth, so leaves,
  lily pads and plants occlude correctly and the water pass depth-tests against
  them.

### Animals
- `src/textures.rs`: procedural animal skin tiles (2Ã—2 quadrants:
  body/face/leg/accent) via `build_animal_tile()`; tiles
  `TILE_ANIMAL_COW=56 â€¦ TILE_ANIMAL_RABBIT=60` (Stratum has no entity
  textures, so skins are generated).
- `src/animals.rs` (new): `Herd` of boxy cow/sheep/pig/chicken/rabbit models
  (torso/head/legs + species details) with roaming AI (wander, graze, obstacle
  turn, gravity), population top-up/recycling around the player.
- `src/main.rs`: herd populated at spawn and updated per frame; animal mesh
  uploaded via free function `upload_animal_mesh(...)` (takes disjoint fields
  to avoid a borrow conflict with `res`); drawn in both the opaque scene pass
  and the shadow pass as block_type 100+.
- Animals only spawn on dry land (`standable_y` now rejects columns whose
  topmost non-plant block is water, so they no longer land on the seabed).

### Quality-of-life / debug
- Hotbar now pages through extended blocks with `Tab` (`HOTBAR_PAGES`).
- `find_land_spawn()` now scans all loaded chunks for a shoreline candidate
  (relaxed terrain flatness tolerances and a `best_any` land fallback), so the
  default spawn lands on a shore looking across water instead of ocean fallback
  `[8,40,8]`.
- Debug flags: `VOXEL_ANIMALS=1` places the camera aimed at a spawned cow for
  model inspection; existing `VOXEL_DAY`, `VOXEL_CAM`, `VOXEL_TOPDOWN`,
  `VOXEL_LOOK`, `VOXEL_SCREENSHOT` remain.

### Verification state
- Build succeeds (`cargo build --release`).
- Confirmed via `view_spawn6.png`: spawn is on land at the shore looking over
  the glacial-teal water.
- Confirmed via `view_animals.png`: new underwater plants (seagrass/kelp),
  sand/gravel textures and lily pads render in the world.
- Confirmed via `view_animals5.png`: cow and pig models render with procedural
  skins, legs, faces and species details standing on terrain.
- Confirmed via `view_animals3.png` and `view_aerial.png`: Stratum trees
  (oak/spruce texture leaves and logs), grass, flowers, snow biome and
  mountains render cleanly at the 8Ã—8 atlas.
- `VOXEL_ANIMALS=1` now picks an animal under open sky (no canopy/cliff above)
  and hovers above it (with a `[herd] survey` heightmap printout).

## 2026-12-18 (evening) â€” Deep sea/ground fix, background worldgen, hang logging

### Shallow sea / see-through water
- Root cause: the previous world slice covered only 128 blocks (Vanilla
  y=40..167), so ocean floors below Vanilla y=40 were cut off and the water
  appeared to float over the void.
- `src/world.rs`: world is now the full Vanilla overworld:
  `WORLD_HEIGHT=384`, `SEA_LEVEL=126`, `VANILLA_Y_OFFSET=-64` (game y=0 =
  Vanilla y=-64, Vanilla y=319 = game y=383, Vanilla sea level 62 = game
  y=126). Procedural fallback `height_at` uses `SEA_LEVEL+6`; block indexing
  in `get`/`set_block_raw` uses integer bit ops (`x >> 4`, `x & 15`).
- Shader constants updated: `src/shader.wgsl` SEA_LEVEL=126, AIR_LAYER_BASE=126,
  AIR_LAYER_HEIGHT=160; `src/sky.wgsl` CLOUD_SEA_LEVEL=126; `src/water.wgsl`
  SEA_LEVEL=126 (underwater camera check); `src/main.rs` fallback camera height
  uses `world::SEA_LEVEL + 10.0`.
- `src/vanilla.rs`: `extract_blocks` uses `VANILLA_Y_OFFSET`; cache entries
  track `sent`/`dirty`/`delivered_hash` so feature-spill touches only resend
  chunks whose blocks actually changed (fixes an endless remesh/resend loop).

### Hang mitigation + logging
- `src/world.rs`: Vanilla generation moved off the render thread to a
  background `worldgen` worker (`GenJob`/`GenMsg`/`GenWorker`); `stream_around`
  requests chunks around the player and `poll_worker` drains them; startup uses
  `wait_for_initial_chunks` to fill the local window before spawn selection.
- `src/main.rs`: timed logging (`mod log`, stderr + `voxelgame.log`), verbosity
  via `VOXEL_LOG=1` (`[gen]`, `[stream]`, `[mesh]`, `[resize]`, `[frame]`
  timings); always-on periodic `[status]` line every 10 s (fps, pos, chunks,
  meshes, animals, RSS) and `[boot]` initial worldgen/meshing timings.
- `remesh_dirty` now works nearest-first under a ~6 ms per-frame budget so a
  burst of streamed chunks doesn't hitch the frame; the initial boot meshes the
  whole initial window (289 chunks) before the first frame (logged `[boot]
  initial meshing done`).
- `src/mesh.rs`: chunk meshing reads the chunk's block slice directly and skips
  empty air layers above the terrain top.
- Screenshot capture now waits until the initial meshing backlog is drained.

### Verification
- GPU confirmed via log: `[gpu] backend=Vulkan name="NVIDIA GeForce RTX 3090"
  device_type=DiscreteGpu driver="NVIDIA"`; DLSS `EvaluateDltss` active
  (853x480 -> 1280x720).
- 2-minute auto-walk stress (`VOXEL_WALK=1`, 1280x720): stable ~330 FPS,
  chunks=meshes=340-366, RSS flat 466 -> 479 MB, no hang, no stalls.
- `view_depth1_conv.png`, `view_deep3.png`: deep ocean reads as solid turquoise
  at depth ~50; no see-through sea. `view_under3.png`: solid seabed/terrain
  underwater. `view_animals7.png`: cow renders on dry land with sea behind.
- `view_top1_conv.png`: top-down deep water uniformly turquoise.

### Commands
- `cargo build --release` (4.5-5 min). Kill `voxelgame.exe` first.
- Debug env: `VOXEL_DAY=1`, `VOXEL_SCREENSHOT=<file>`, `VOXEL_W`/`VOXEL_H`,
  `VOXEL_CAM`, `VOXEL_TOPDOWN=<h>`, `VOXEL_DEEP=1`, `VOXEL_UNDER=1`,
  `VOXEL_ANIMALS=1`, `VOXEL_WALK=1`, `VOXEL_FPS=1`, `VOXEL_LOG=1`.

## 2026-12-18 (night) â€” On-screen FPS/system report + water caustics

### On-screen FPS / system-info report
- `src/main.rs`: bitmap-font (5x7 glyph) text overlay drawn through the HUD
  pipeline in the top-left corner, toggled with **F3** (default on;
  `VOXEL_HUD=0` disables at launch). Shows FPS, frame time in ms, resolution,
  GPU name + backend (from the wgpu adapter), DLSS state (`QUALITY
  853x480 -> 1280x720` or off), CPU thread count, process RSS, OS, and player
  position / loaded chunk count.
- `src/main.rs`: FPS/frame-time averaged over 0.5 s and refreshed every 0.5 s;
  info lines rebuilt from live state (adapter, `current_rss_mb()`, chunks).
- `src/renderer.rs`: HUD instance buffer capacity raised 256 -> 8192 to fit the
  text glyph quads.
- Rendered in both the live HUD pass and the screenshot HUD pass.

### Water caustics (surface + underwater)
- `src/shader.wgsl`: David Hoskins-style tileable caustic network
  (`caustic_pattern`) blended through a rotated 3-layer `caustic_web` to remove
  tiling repeat. Applied to submerged geometry (`world_pos.y < SEA_LEVEL+0.35`),
  offset along the sun direction by depth so the caustic filaments slide across
  the seabed; attenuated with depth and scaled by daylight/sun presence.
- `src/water.wgsl`: caustic web on the water surface (sparkling refraction
  filaments, faded at grazing angles/distance) and projected onto the refracted
  seabed behind the surface (tinted background where the focused filaments
  land). Refraction offset increased 0.07 -> 0.11 for stronger light bending.
- Verified `view_caustic_top3.png` (top-down caustic web, no tiling),
  `view_caustic_deep3.png` (surface refraction filaments),
  `view_caustic_under3.png` (underwater seabed caustics), `view_hud3.png`
  (on-screen report).

## 2026-12-18 (night, follow-up) - White caustics

- User feedback: underwater caustic colour should be whiter, not blue.
- src/shader.wgsl: caustic tint changed to near-neutral warm white
  (1.0, 0.99, 0.96), caustic light mix (0.72) + albedo * 0.45 with a
  soft halo term (aw*raw*0.35 + pow(raw,2.6)*1.15) and stronger gain (4.6);
  underwater haze desaturated from (0.074, 0.095, 0.105) to
  (0.088, 0.096, 0.098) so white filaments aren't drowned in blue.
- src/water.wgsl: seabed caustic projection matched to white (0.52, 0.52, 0.50)
  and brighter (1.35), background contribution reduced (0.45), scatter mix
  0.82 -> 0.70 so the turquoise body doesn't hide the caustics, surface caustic
  light mix shifted to (0.92, 0.95, 0.98), underwater haze desaturated.
- Verified iew_caustic_under5.png (white caustic filaments on the seabed and
  submerged terrain) and iew_caustic_deep5.png (white surface caustic streaks
  on turquoise water). Build: cargo build --release OK.

### Caustic density follow-up
- User feedback: surface and underwater caustics were too dense/messy.
- src/shader.wgsl / src/water.wgsl: caustic_web reduced from three summed
  layers to two layers combined with max(a, b * 0.78), so the web is sparse
  and readable; underwater cell scale widened 0.24 -> 0.11 (surface 0.11 -> 0.075,
  seabed 0.10 -> 0.055); underwater gain softened (sharpening pow 1.35, gain
  3.2); surface gain cut 0.62 -> 0.30; seabed projection gains cut
  (background 0.45 -> 0.22, light 1.35 -> 0.70).
- Verified iew_caustic_under7.png (sparse white caustic filaments on the
  seabed) and iew_caustic_deep7.png (subtle sparse surface filaments on a
  clean turquoise surface).

### Caustic sun-facing suppression
- User feedback: under mountain shadow the caustics look decent, but where
  direct sun hits water surface or seabed they are still too strong/messy.
- src/shader.wgsl / src/water.wgsl: caustic_web now thins filaments
  (pow(max(a, b * 0.62), 1.35)) so two layers no longer form a double mesh;
  submerged caustics scale by receiver sun visibility (sun_scale =
  mix(1.0, 0.30, sunlit)); seabed projection scales by shadow_visible(p, sun)
  (mix(1.0, 0.30, ...)); surface caustic sparkle scales by water shadow
  (mix(1.0, 0.28, water_shadow)). Full strength is retained in shadow where
  it read well before, sharply reduced on directly sunlit water.
- Verified iew_caustic_under9.png, iew_caustic_deep9.png,
  iew_caustic_top9.png: clean turquoise surface with faint sparkle in direct
  sun, readable filaments in shadow.

## 2026-12-19 - Lake water restyled after reference footage

- User supplied a reference clip (dark emerald-green lake, glossy ripples,
  dense white sun glints, murky opaque deep water, emerald shallows).
- src/water.wgsl: AQUATIC_WATER_SCATTER moved from turquoise
  (0.24, 0.62, 0.78) to dark forest green (0.042, 0.120, 0.062); absorption
  rebalanced (0.62, 0.24, 0.17) so red/green die first and depth turns murky
  green; clarity 0.55; depth-graded scatter (jade-green shallow shelves fading
  to near-black moss at depth), scatter mix 0.94; dimmer, green-tinted wet
  reflection (reflection * (0.80, 0.90, 0.82), 0.72 mix).
- Glint: wider forward glitter path (pow 10/42/180 terms, x1.5) and a separate
  faceted white sparkle layer (fine 6.5x ripple scale, pow 46, x3.0, visible
  only above mid-facing angles) so sunlit water sparkles like the clip instead
  of blotchy white caustics; surface caustic reduced to 0.10 gain and 0.16 in
  direct sun.
- Underwater haze and shader haze changed to murky forest green
  (0.030, 0.062, 0.040), transmission exp(-0.045*dist).
- Verified iew_green_spawn5.png, iew_green_deep5.png,
  iew_green_top5.png: deep water ~rgb(55,93,64), shallow spawn water darker
  emerald with green glints; build OK.

### Water style toggle (F4)
- src/renderer.rs: CameraUniform gains water_style: [f32; 4] (x = 0
  forest-green lake, 1 turquoise).
- src/water.wgsl / src/shader.wgsl: body scatter, absorption, clarity,
  depth-graded shallow tint, night/night-light, scatter mix, reflection tint
  and gain, and both underwater hazes now blend between the green-lake and
  turquoise parameter sets from camera.water_style.x.
- src/main.rs: water_style eased toward water_style_target each frame;
  **F4** toggles the look in game (smooth fade, logs to console);
  VOXEL_WATER=1 starts in turquoise (default green). HUD report gains a
  WATER: FOREST GREEN / TURQUOISE  [F4 TOGGLES] line.
- Verified iew_toggle_green.png and iew_toggle_turquoise.png (same scene,
  both styles; HUD line reflects current style). Build OK.

### Hand-made Swiss alpine lake near spawn (pond scene)
- New `src/pond.rs`: deterministic Swiss-lake scene derived from the
  reference short (calm emerald lake, sandy shore, wildflower meadow, spruce
  ring, alpine chalets). Scene = lake basin (R 30, depth ~11, water at site
  level), 1-block sand beach, 2-4 block grassy bank, wide smoothstep blend
  back to natural terrain; lily pads + seagrass in the shallows; 16 spruces;
  2 chalets (plank walls, glass windows, 1x2 door, stepped spruce-wood roof
  with hay ridge, stone chimney, interior bookshelf/pumpkin/hay) on graded
  pads; alpine flowers and tall grass on the meadow.
- `src/world.rs`: `World` gains `pond` + `pond_applied`; `poll_worker` and
  the procedural `generate_chunk` apply the scene on delivery (region R 80),
  so chunks streamed in later still match; `design_pond` scores candidate
  sites around spawn (landlocked, grass, flat, near the original spawn
  heading) and picks a shore spawn with an open view. VOXEL_NO_POND=1
  disables the scene (pure procedural world); VOXEL_PONDVIEW=<h> debug
  camera over the lake; VOXEL_LOG lists top candidates.
- `src/main.rs`: spawns the player on the lake shore facing the water;
  chalets/trees/plants decorated per chunk to stay seam-free.
- `src/mesh.rs`: water top face is now also emitted under a lily pad (at the
  pad's block level) so lily pads no longer punch 1-block holes into the
  water surface.
- Verified view_pond_spawn (shore view: pond, lily pads, far-shore chalet,
  spruce) and view_pond_top (overview). Build OK.

### Fix: player stuck at lake spawn
- The pond shore spawn placed the camera at `gy + 1.7`, so with eye height
  1.62 the player's feet landed at `gy + 0.08` â€” inside the solid ground
  block (its top is `gy + 1.0`). Every collision test failed, so neither
  walking nor flying worked. Spawn now uses `gy + 1.0 + 1.62` (feet on the
  surface), plus a `spawn_blocked` lift loop so a blocked spawn column can
  never wedge the player again.
- Verified with VOXEL_WALK: position advances (43,-101) -> (7,-149). Build OK.

### Swiss valley scene: railway, river, snow-capped peaks, village
- `src/pond.rs` rewritten from a round pond into a full alpine valley scene:
  irregular lake (angle-varying radius, sand beach, gravel river mouth),
  a winding river leaving the lake and cutting a valley corridor, a
  narrow-gauge rail loop around the lake (~R45, height follows the valley
  floor) with ballast/sleepers/rail blocks, a station building + platform
  canopy + brick clock tower on the far shore, a parked steam train, and
  fence posts along both sides of the track.
- 6 chalets (4 in a snow-roofed hamlet on the far hillside facing the
  lake, 2 hay-roof huts elsewhere), ~390 spruce trees on the slopes,
  flower/tall-grass meadow on the valley floor, stone/snow mountain ring
  (snow line uses a high-amplitude low-frequency noise so caps stay
  coherent), all blended back into the procedural/Vanilla world outside
  radius 100-128.
- `src/world.rs`: spawn placed on the beach facing the far snow massif
  (slightly upward pitch), VIEW_RADIUS_CHUNKS raised 8->10 (201 chunks)
  so the station/train and peaks are within the loaded window. River/rail
  path helpers shared by terrain shaping and decor.
- Verified view_valley_spawn (lake + shore + chalets + snow peaks across
  the water), view_valley_top (full valley layout: irregular lake, river,
  rail loop, station, train, chalets, forest) and VOXEL_WALK (walking
  moves, ~100 fps, 548 chunks). Build OK.

### Swiss valley scene expansion (village, road, funicular, waterfall, island, pier, boat, bridge)
- `src/pond.rs`: added a paved village street + lakeside promenade with
  lamp posts, benches and flower beds, a funicular track with station huts
  climbing the massif, a waterfall cascade on the far face, a stone viaduct
  where the rail crosses the river (parapet walls, piers), a wooden pier with
  mooring posts and a moored motor launch, a stone chateau tower with
  crenellations/flag on a lake islet, full rail track (ballast, sleepers,
  rails), fence posts/rails along the track, and a longer steam train
  (locomotive, tender, two glass-windowed coaches). Expanded the village to
  ~23 houses (lakefront townhouses, mid-hill hamlet, upper terrace, near-shore
  chalets, outer barns) and ~735 trees (spruce/birch/oak). Snow caps now use
  a low-frequency noise offset; sand only on the narrow shoreline; the spawn
  beach is rotated slightly so the pier no longer blocks the view.
- Constants: CORE 118, BLEND 150, REGION 150; pond view debug camera height
  150. Build OK; verified spawn (lake, village, chateau, snow peaks) and
  overview (lake, river, rail loop, station, train, village, forest).

## Far-distance horizon terrain + clickable minimap (2026-12-20)

- src/world.rs: new FarLod coarse heightmap (cell 4 blocks, radius 192 samples ≈ 768 blocks around the player, background thread, parallel column sampling; uses loaded chunks where present, the pond scene's ar_info, the Vanilla generator ase_height or the procedural fallback). equest_far_lod / poll_far_lod / patch_far_lod_fast (instant refresh around a teleport target). Disable with VOXEL_NO_FAR=1. VanillaWorld::handle() + height_at() give the worker's Arc<TerrainGenerator> to the LOD thread (all generator caches are mutex-guarded).
- src/main.rs: uild_far_mesh turns the LOD into a continuous sloped-quad mesh (per-vertex slope normals, snow/rock/grass/sand tiles) drawn with the scene + water + shadow passes outside the loaded chunk window; uild_minimap_image paints a top-down RGBA map (water depth shade, snow, rock, lowland) from the LOD.
- Minimap: top-right HUD panel drawn from a 384² minimap_texture (new hud.wgsl samples it, quads carry a uv rect; solid quads use negative uv.x). Rotates with the player (up = facing), player marker + heading dots, N compass letter. Keys: M toggle, +/- zoom (span 256..4096; default 1024). Clicking the minimap while the cursor is free (not grabbed) teleports to that world position (	eleport_to: loads/uses real surface if the chunk is loaded, else LOD height; lifts above blocks/water; re-centres map and re-streams chunks). CursorMoved position is tracked; first click outside the map still grabs the cursor.
- Debug: VOXEL_MAPCLICK="px,py" simulates a minimap click; VOXEL_NOMAP=1 hides the map.
- Verified in ar_spawn_view.png, ar_aerial_view.png, ar_tele_view.png (spawn with minimap + far peaks, aerial horizon, teleport to (-190,-106) with recentred map). Build OK.

## Alpine look aligned with reference (2026-12-20)

- Defaults now match the Swiss short: clear midday sky (	ime_of_day = 0.5) and turquoise glacial lake water (water_style = 1.0). F5/VOXEL_DAY change the time; F4 toggles dark forest-green water, VOXEL_WATER=0 forces green.
- Hand-made alpine lake valley (lake, chateau islet, village, railway, funicular, waterfall, snow massif) remains the spawn area; everything outside the ~150-block region stays Vanilla/procedural. Verified in lpine_default_view.png.

## Minimap player marker fix + Switzerland region #2 Zermatt (2026-12-20)

- Minimap fix (src/main.rs, src/hud.wgsl): the map is now always north-up and the old UV-rect quarter-turn rotation (which mirrored east/west headings) was removed. The player is drawn as a large high-contrast position dot (white ring + red core) with a bold dart-shaped heading arrow (dark outline + red/yellow fill) pointing in the real look direction; new arrow primitive in hud.wgsl (uv.x < -1.5). Default zoom span 512 so the scene fills the map; click-to-teleport simplified to direct east/south mapping. Verified in minimap_fixed_view.png (red arrow clearly visible, north-up compass N).
- Switzerland built region-by-region, starting from the most famous (Interlaken / Jungfrau): region #1 is the existing hand-built Interlaken lake valley at spawn (lake, chateau islet, village, railway/station, funicular, waterfall, snow massif). New region #2: Zermatt / Matterhorn in src/zermatt.rs (deterministic chunk post-pass like the pond: twin snow horn peaks, river from the glacier through the valley, Valais timber chalets with snow roofs and bell towers, mountain railway + station, spruce forest, meadows/flowers; far-LOD info too), placed at (509, -379) ~430,260 blocks from the valley. Press 1 to jump to Interlaken, 2 to Zermatt (teleports via the minimap teleport path); reachable by minimap clicks as well.
- Verified in shot_map / minimap_fixed_view.png (spawn + fixed minimap) and zermatt_view.png (Matterhorn peaks from the village), zermatt_top.png (village, river, railway). Build OK.

## Minimap teleport stuck fix (2026-12-20)

- Bug: clicking the minimap to teleport could land the player inside the newly streamed terrain (the LOD height used at the click differs from the real chunk surface), and since every axis move collided, walking/flying was frozen.
- Fix (src/main.rs): teleport now records the target column and, once the real chunk has loaded, snaps the player onto the true surface (update_teleport_landing); move_with_collision also lifts the player out of any solid overlap (un-stick) so movement always recovers. Region keys moved from 1/2 (conflicted with hotbar) to R (Interlaken) and T (Zermatt); G exits flight. Verified: simulated minimap click + VOXEL_WALK -> landed on surface at (-15.5, 183.6, -224.5), then walked to x=2, ~290 fps.

## Blended valley, continuous Alps and distant European coast (2026-12-20)

- New continental terrain model src/europe.rs: continuous ridged multifractal Alpine belt along the Interlaken (-136, -102) to Zermatt (509, -379) axis (meandered, range-height massifs, saddle elongated along the belt around both hand-built sites so valleys run along the range instead of a circular bowl), rolling foothills and plains with deterministic spruce/ground cover (decorate), and a subside-to-sea coast (~3-6 km out) to the south (Mediterranean), north and ends. VOXEL_NO_EUROPE=1 disables. Replaces Vanilla/procedural terrain in every chunk before the region passes so chunks, far LOD, backdrop and minimap agree.
- src/pond.rs and src/zermatt.rs now crossfade valley heights into the Europe terrain from CORE to MERGE (196 / 190), decor blocks are shifted vertically by the blend delta in the rim, and their far_info blends the same way. Spawn/pond site selection now works on the new terrain (pond at (-136, -128), water 152); Zermatt uses the fixed site (509, -379) matching the belt saddle.
- src/main.rs: build_continent_mesh (cell 64, +-7168 blocks) draws the very-far Alps, plains, coast and flat sea quads beyond the detailed far-LOD window; view far plane 12000; rebuilt when the player travels >1800 blocks. Aerial haze thinned (shader.wgsl 0.14) so the distant coast stays readable; leaves now use the cutout threshold instead of ghosting.
- Verification screenshots: spawn view (valley blends into forested foothills), aerial (Alps + foothills + coast + sea visible at the horizon), Zermatt from the ridge (snow range continuing to the coast), zoomed minimap (VOXEL_MAPSPAN=4096 shows the Alps and plains). Removed the rectangular lake look on the minimap (6-cell shore depth shading + Europe fallback beyond the LOD).

## Simple whole-Earth map + expandable world-map minimap (2026-12-20)

- New src/worldmap.rs: coarse whole-Earth land/sea mask (144x66 cells, equirectangular 80N..68S) generated from hand-drawn continent polygons, with the Interlaken valley anchored at 8E 46.8N at 1300 blocks/degree so the hand-built Swiss regions sit at their real geographic spot. `land_cover` (bilinear + coastline noise), `terrain_height` (sea floor, continental lowland/hills, sparse mountain ranges), `surface_kind` (water/sand/grass/stone/snow by height and latitude), `world_to_geo` / `geo_to_world`.
- src/europe.rs now crossfades into the world map beyond the detailed Alpine model (dist to sites 1900..3600 blocks) for height and surface type, so every chunk, far LOD, continent backdrop and minimap sample the same whole-Earth terrain. Distant continents show forests, hills, deserts, ranges and snow. `worldmap::surface_kind` / `terrain_height` feed `europe::sample` and `top_block`.
- Expandable world map: key N toggles a large centred 2:1 Earth map overlay (768x384 CPU image built once in ~0.2 s from the terrain model: ocean depth shading, hillshade terrain, biome colours for deserts/tundra/forest, polar ice, player marker + heading dart, N compass, title). The shared HUD map texture (now 768x768) switches between the local minimap and the world map; `map_tex_mode` tracks which is uploaded. Clicking anywhere on the Earth map teleports to that latitude/longitude (`worldmap_click_target` -> `teleport_to`); `teleport_to` falls back to `europe::sample` for far positions, cancels stale far-LOD builds (keeping the old LOD visible instead of blanking the horizon), patches it and re-requests one at the destination; the continent backdrop skips the LOD window only when the centre really lies inside it, so the new area is filled after a long jump. Minimap zoom clamp raised to 262144. `VOXEL_WORLDMAP=1` opens the map, `VOXEL_MAPCLICK="px,py"` + `VOXEL_MAPCLICK_REVEAL=1` script a click and close the map for screenshots.
- Verified: worldmap_earth.png (whole Earth map with player marker over Switzerland), worldmap_click.png (clicked Siberia, marker moved), worldmap_landfall.png (inland North America forest after a jump), spawn_worldmap_check.png (Swiss spawn unchanged). Build OK.

## North America landmask, Paris, map icons, sea fix, grass texture, slash commands (2026-12-21)

- Whole-Earth land/sea mask replaced with a Natural Earth 110m raster (144x66, 6x6 supersampled per cell), so North America, Europe, Asia, Africa, South America and Australia all show real coastlines and land (the previous hand-drawn mask had the US interior as sea, which made North America read as empty blue ocean on the minimap/world map). Land terrain now has macro relief, more/larger mountain ranges, crags and raised snow/rock thresholds (snow >268, stone >228) plus deeper seas (sea floor ~ -38..-60 below sea level, full chunks dig min depth 3+3x) so ocean jumps show real deep blue water instead of brown shallow ground.
- Region #3 Paris (src/paris.rs): fixed at its real map spot (2.35E, 48.86N, SITE_PARIS = (-7345, -2678)), chunk post-pass + far LOD + minimap. Seine with banks/quays, Haussmann blocks with cream stone facades, glass shopfronts, balconies, slate mansard roofs, dormers and chimneys, Eiffel Tower (splayed lattice legs, arches, two platforms, shaft, antenna), Arc de Triomphe with radiating avenues, Champ de Mars lawn and plane trees, kiosks. Key P or `/paris` travels there; the ParIS quick-travel spots stand on the Champ de Mars facing the tower.
- Small-map and world-map built-place icons: red diamonds for Interlaken/Zermatt and a blue diamond for Paris, drawn on both the minimap (clamped to the edge when out of range, with a tag) and the Earth map (with a legend line). Map click-to-travel to sea now lands on the water surface (stand_height) so you float/swim instead of sinking to the seabed.
- Grass texture: the old Stratum grass_block_top.png was an olive tint-mask (mean RGB 109,98,28) that rendered as flat dark brown. It now uses the lush Stratum moss_block.png / moss_block_n.png with a brightening pass, the side overlay recoloured to match, and the shader's heavy luma tint replaced by a light saturation/brightness boost. North America and other far regions also get dense forest belts, broadleaf oak/birch trees, ferns and more flowers via the Europe decorate pass.
- Slash command system: press `/` to open the command bar (Esc cancels, Backspace edits), Enter runs:
  `/time <0-24|day|noon|morning|sunset|night>`, `/weather <clear|cloudy|rain|storm|snow>`,
  `/water <turquoise|green>`, `/fly <on|off>`, `/tp <lat> <lon>`, `/home`, `/swiss`,
  `/zermatt`, `/paris`, `/help`. Time/weather pinning stops the auto cycle; weather eases smoothly to the target; responses show in the HUD chat line (fade after 6 s). `VOXEL_CMD="/time 18; /weather rain"` scripts commands at boot for screenshots.
- Verified screenshots: landmark_worldmap.png (new Earth map with real continents + red/blue place diamonds), paris_view.png / paris_rooftops.png (Eiffel Tower, boulevard blocks, Seine), worldmap_ocean_landfall.png (ocean click floats on blue water), north_america_forest.png (dense American broadleaf forest), spawn_green_grass.png (lush green grass at the Swiss spawn), command_sunset_rain.png (`/time 18.5; /weather rain; /water green`). Build OK.

## Imported Medieval City region (2026-12-21)

- Imported the user's Minecraft "Medieval City" save (harbour town with a twin-spired Gothic cathedral, palace, canal quarter, docks, ships and farms) as hand-built region #4. `tools/import_mc_city.py` reads the Anvil region files and exports the visible block shell of the built area (crop MC x -540..160, z -455..265, y 60..234) into `assets/medieval_city.bin` (zlib, ~1.6 MB; header `MCRG` + game palette; per-column `(dy, palette_idx)` streams; MC y -> game y +64). Block names are mapped onto the game palette, with new block ids 51-62 (dark oak planks/log/leaves, slate, white/red/blue/yellow/orange/green/black/light-gray wool) backed by Stratum textures/normals extracted from the resource pack; the atlas grew to 8x10 tiles.
- `src/medieval.rs` decodes the asset at startup (`design_medieval`, wired into world.rs chunk post-pass, worker chunks and far LOD/minimap like Paris) and rebuilds the town on a coastal spot at Patras, Greece (21.73E, 38.25N, SITE_MEDIEVAL = (17849, 11115)) where the world map has open sea to the west and south-east around the town, matching the original bay. The crop's ground/water replace the continental terrain; a 220-block blend band rises into the surrounding hills. The city floor is at game y 128, sea at 126, the cathedral spires reach game y ~293. Outside the crop the export's eastern/southern bay stays sea (copy of the original water layout; the crop's own water columns at y 62 keep harbour water to the sea surface).
- Quick travel: key B, `/medieval` (aliases `/city`, `/med`, `/cathedral`), green "MED" diamond + tag on minimap and world map ("GREEN: MEDIEVAL"), `/help` updated. Teleport lands on the open square at the west end of the old town looking at the cathedral; hotbar page 6 holds the new dark oak / slate / wool blocks.
- Verified screenshots: med_spawn.png (square + timbered houses + cathedral spires), med_spawn2.png (Gothic cathedral facade), med_quay.png (gate tower view), med_aerial.png (harbour and town), med_harbor2.png (ships/masts in the bay), med_c2.png / med_v1.png (spires). Build OK.
