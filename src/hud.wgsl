// Minimal 2D HUD: crosshair + hotbar + minimap. Drawn as screen-space quads in
// normalized device space (-1..1). Solid-colour quads carry a negative uv.x;
// quads with a valid uv rect sample the minimap texture. Instances with
// uv.x < -1.5 are arrow/dart primitives pointing local +Y rotated by uv.y
// (clockwise, radians); half.x = length and half.y = half-width in half-height
// screen units.

struct HudUniform {
    // x = selected hotbar slot (0..8), y = aspect ratio, z/w unused
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> hud: HudUniform;
@group(0) @binding(1) var hud_tex: texture_2d<f32>;
@group(0) @binding(2) var hud_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
};

// Each instance is a quad: centre (xy), half-size (zw) in NDC, colour, and a
// texture uv rect (uv0.xy = top-left, uv0.zw = size). uv0.x < 0 = solid colour.
struct Instance {
    @location(0) center: vec2<f32>,
    @location(1) half: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) uv0: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    var out: VsOut;
    if (inst.uv0.x < -1.5) {
        // Dart-shaped heading arrow: tip, left barb, notch, tip, notch, right barb.
        var pts = array<vec2<f32>, 6>(
            vec2<f32>(0.0, 1.0),
            vec2<f32>(-0.62, -0.78),
            vec2<f32>(0.0, -0.36),
            vec2<f32>(0.0, 1.0),
            vec2<f32>(0.0, -0.36),
            vec2<f32>(0.62, -0.78),
        );
        var p = pts[vi];
        p = vec2<f32>(p.x * inst.half.y, p.y * inst.half.x);
        let a = inst.uv0.y;
        let ca = cos(a);
        let sa = sin(a);
        // Clockwise rotation from screen-up.
        let rp = vec2<f32>(p.x * ca + p.y * sa, -p.x * sa + p.y * ca);
        let ndc = inst.center + vec2<f32>(rp.x / hud.params.y, rp.y);
        out.pos = vec4<f32>(ndc, 0.0, 1.0);
        out.color = inst.color;
        out.uv = vec2<f32>(-1.0, 0.0);
        return out;
    }
    // Unit quad corners (0,0 top-left .. 1,1 bottom-right).
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let c = corners[vi];
    let ndc = inst.center + vec2<f32>(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0) * inst.half;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.color = inst.color;
    out.uv = inst.uv0.xy + c * inst.uv0.zw;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    // Negative uv.x marks a solid-colour quad / primitive. Sample the texture
    // before branching (uniform control flow requirement on WebGPU).
    let t = textureSample(hud_tex, hud_sampler, input.uv);
    if (input.uv.x < 0.0) {
        return input.color;
    }
    return vec4<f32>(t.rgb, 1.0) * input.color;
}