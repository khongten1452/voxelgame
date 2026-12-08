# VoxelGame

A Minecraft-like voxel game built with **Rust + Vulkan (via wgpu)**, reusing the
**SEUS Renewed** shader pack's GLSL and integrating **NVIDIA DLSS**.
test4
## Architecture

```
src/
├── main.rs        — winit event loop + application handler
├── world.rs       — procedural voxel world generation (sin-based terrain)
├── mesh.rs        — greedy-ish chunk meshing (face culling)
├── shader.rs      — GLSL → SPIR-V compiler (via glslang) for shader reuse
├── renderer.rs    — wgpu device/pipeline setup
├── dlss.rs        — NVIDIA DLSS SDK (NGXL) integration module
└── shader.wgsl    — in-engine WGSL shader (wgpu native)
shaders/
├── post_process.fsh   — SEUS-derived tonemapping/bloom pass (→ SPIR-V)
└── atmospheric.fsh    — SEUS-derived atmospheric scattering pass (→ SPIR-V)
```

## Shader reuse

The SEUS Renewed pack (`SEUS-Renewed-v1.0.1.zip`) ships as **OptiFine GLSL**.
This project reuses its math by:

1. **`shaders/post_process.fsh`** — derived from SEUS `final.fsh` (ACES tonemapping,
   gamma, saturation). Compiled to SPIR-V at build time by `build.rs` via glslang.
2. **`shaders/atmospheric.fsh`** — derived from SEUS `composite.fsh` (Rayleigh
   scattering, atmospheric haze). Compiled to SPIR-V.

The raw GLSL from the pack is parsed and adapted — the `composite*.fsh` chain
in the pack is a ping-pong pipeline that maps onto a Vulkan render graph.

## DLSS

`src/dlss.rs` provides the integration point. When `DLSS_SDK_PATH` points to a
valid NVIDIA DLSS SDK (NGXL), the module activates FFI bindings; otherwise it
falls back to a bilinear upscale. The engine renders the scene at a lower
internal resolution (`DlssMode::scale()`) and DLSS reconstructs full-res output.

> **Note:** "DLSS 5" does not exist yet. The latest is **DLSS 4** (transformer
> model, multi-frame generation). Multi-frame generation requires an RTX 50-series;
> the RTX 3090 supports DLSS 4 super resolution + ray reconstruction via the SDK.

## Build requirements

- **Rust** (stable, MSVC toolchain) — `rustup`
- **Visual Studio Build Tools** (MSVC linker `link.exe`) — required by the GNU
  toolchain's `dlltool` dependency and the MSVC target
- **glslang** — for GLSL → SPIR-V compilation (downloaded to `%TEMP%\glslang`)

## Build

```
cargo build --release
```

## Controls

- **WASD** — move
- **Mouse** — look
- **Space** — jump / fly up
- **Shift** — fly down
