// Final composite — ported from Plume Shader (by coke) `tonemap.wgsl`.
//
// Plume's artistic grade: clean natural contrast, balanced saturation, warm
// midtones, a golden-hour split-tone in the shadows, and a shared highlight
// roll-off that preserves colour ratios up to display peak.

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    time: vec4<f32>,
    screen: vec4<f32>,
    light_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var scene_tex: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;
@group(0) @binding(2) var<uniform> camera: CameraUniform;

fn sun_direction() -> vec3<f32> {
    let a = camera.time.w * 6.2831853;
    return normalize(vec3<f32>(cos(a), sin(a), 0.3));
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOutput {
    var out: VertexOutput;
    let x = f32((vi << 1u) & 2u);
    let y = f32(vi & 2u);
    out.position = vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

// Cheap Plume-style highlight bloom: bright-pass + 9-tap blur added back
// before grading so the sun, glints and lit foliage glow softly.
fn bloom(uv: vec2<f32>) -> vec3<f32> {
    let radius = vec2<f32>(2.5 / 720.0, 2.5 / 405.0);
    var sum = vec3<f32>(0.0);
    for (var x = -1; x <= 1; x = x + 1) {
        for (var y = -1; y <= 1; y = y + 1) {
            let off = vec2<f32>(f32(x), f32(y)) * radius;
            let s = textureSampleLevel(scene_tex, scene_sampler, uv + off, 0.0).rgb;
            let luma = dot(s, vec3<f32>(0.2126, 0.7152, 0.0722));
            sum += s * smoothstep(0.55, 1.0, luma);
        }
    }
    return sum / 9.0;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let base = textureSampleLevel(scene_tex, scene_sampler, input.uv, 0.0).rgb;
    let sun = sun_direction();
    let bloomed = bloom(input.uv);
    let src = base + bloomed * 0.55;
    let c = max(src * 1.0, vec3<f32>(0.0));
    let peak = max(1.0, 1.0);

    // Clean natural contrast, balanced saturation, warm midtones.
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let toe = smoothstep(0.015, 0.14, luma);
    let mid = smoothstep(0.05, 0.48, luma);
    let graded_scalar = mix(0.86, 0.95, toe) + 0.07 * mid;
    var graded = c * graded_scalar;
    let sat_weight = 1.0 - smoothstep(0.50, 0.98, luma);
    let g_luma = luma * graded_scalar;
    graded = max(mix(vec3<f32>(g_luma), graded, 1.0 + 0.14 * sat_weight), vec3<f32>(0.0));
    let warm_weight = smoothstep(0.025, 0.24, luma) * (1.0 - smoothstep(0.55, 0.98, luma));
    graded *= mix(vec3<f32>(1.0), vec3<f32>(1.03, 1.005, 0.955), warm_weight);

    // Golden-hour split-tone.
    let sun_y = sun.y;
    let sun_horiz = length(sun.xz);
    let golden_band = smoothstep(-0.08, 0.05, sun_y) * (1.0 - smoothstep(0.24, 0.56, sun_y))
        * smoothstep(0.10, 0.50, sun_horiz);
    let golden_grade = golden_band;
    if (golden_grade > 0.0) {
        let sunset_t = 1.0 - smoothstep(-0.55, 0.55, sun.x);
        let grade_mask = smoothstep(0.004, 0.08, luma) * (1.0 - smoothstep(0.58, 0.96, luma));
        let sunrise_tint = vec3<f32>(1.14, 0.99, 0.78);
        let sunset_tint = vec3<f32>(1.24, 0.91, 0.66);
        graded *= mix(vec3<f32>(1.0), mix(sunrise_tint, sunset_tint, sunset_t), golden_grade * grade_mask);
        let shadow_mask = smoothstep(0.002, 0.03, luma) * (1.0 - smoothstep(0.04, 0.34, luma));
        let shadow_tint = mix(vec3<f32>(1.08, 0.99, 0.86), vec3<f32>(1.16, 0.92, 0.76), sunset_t);
        graded *= mix(vec3<f32>(1.0), shadow_tint, golden_grade * shadow_mask * 0.75);
    }

    // Shared highlight roll-off (preserves colour ratios).
    let brightest = max(graded.r, max(graded.g, graded.b));
    let shoulder = peak * 0.54;
    var mapped = graded;
    if (brightest > shoulder) {
        let room = peak - shoulder;
        let highlight = shoulder + room * (1.0 - exp((shoulder - brightest) / room));
        mapped *= highlight / brightest;
    }
    return vec4<f32>(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}