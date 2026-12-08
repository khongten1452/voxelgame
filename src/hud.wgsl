// Minimal 2D HUD: crosshair + hotbar. Drawn as screen-space quads with flat
// colours. Coordinates are in normalized device space (-1..1).

struct HudUniform {
    // x = selected hotbar slot (0..8), y = aspect ratio, z/w unused
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> hud: HudUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

// Each instance is a coloured quad: centre (xy), half-size (zw) in NDC.
struct Instance {
    @location(0) center: vec2<f32>,
    @location(1) half: vec2<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    // Unit quad corners.
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let c = corners[vi];
    var out: VsOut;
    out.pos = vec4<f32>(inst.center + c * inst.half, 0.0, 1.0);
    out.color = inst.color;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    return input.color;
}