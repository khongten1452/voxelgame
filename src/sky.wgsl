// Sky pass — ports Plume Shader's `sky.wgsl` + `common.wgsl` directional sky
// (`overworld_sky_radiance`, `golden_sky_glow`, `solar_disk_and_glare`).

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

@group(0) @binding(0) var<uniform> camera: CameraUniform;

const GOLDEN_WARMTH: f32 = 1.0;
const NOON_SUN: vec3<f32> = vec3<f32>(1.0, 0.96, 0.86);
const AFTERNOON_SUN: vec3<f32> = vec3<f32>(1.0, 0.78, 0.44);
const SUNRISE_SUN: vec3<f32> = vec3<f32>(1.0, 0.60, 0.17);
const SUNSET_SUN: vec3<f32> = vec3<f32>(1.0, 0.44, 0.09);
const NEUTRAL_SUN: vec3<f32> = vec3<f32>(1.0, 0.98, 0.94);

fn safe_direction(p: vec3<f32>) -> vec3<f32> { return p / max(length(p), 0.0001); }

fn sun_direction() -> vec3<f32> {
    let a = camera.time.w * 6.2831853;
    return normalize(vec3<f32>(cos(a), sin(a), 0.3));
}

fn daylight_amt(sun: vec3<f32>) -> f32 { return smoothstep(-0.10, 0.14, sun.y); }
fn twilight_daylight_amt(sun: vec3<f32>) -> f32 { return mix(0.20, 1.0, smoothstep(-0.035, 0.37, sun.y)); }
fn golden_hour_amt(sun: vec3<f32>) -> f32 { return 1.0 - smoothstep(0.32, 0.78, sun.y); }
fn clear_weather_amt() -> f32 { return (1.0 - 0.65 * camera.time.z) * (1.0 - 0.55 * camera.time.z); }
fn sunrise_weight_amt(sun: vec3<f32>) -> f32 { return smoothstep(-0.6, 0.6, sun.x); }
fn sunset_weight_amt(sun: vec3<f32>) -> f32 {
    return (1.0 - sunrise_weight_amt(sun)) * (1.0 - smoothstep(0.20, 0.52, sun.y));
}

fn sun_palette(sun: vec3<f32>) -> vec3<f32> {
    let away_from_noon = 1.0 - smoothstep(0.86, 0.955, sun.y);
    let daylight_hue = mix(NOON_SUN, AFTERNOON_SUN, away_from_noon);
    let low_sun = mix(SUNSET_SUN, SUNRISE_SUN, sunrise_weight_amt(sun));
    return mix(NEUTRAL_SUN, mix(daylight_hue, low_sun, golden_hour_amt(sun)), 1.0);
}
fn sun_colour(sun: vec3<f32>) -> vec3<f32> { return sun_palette(sun); }
fn twilight_sun_colour(sun: vec3<f32>) -> vec3<f32> {
    let pink = 0.82 * (1.0 - smoothstep(0.018, 0.048, sun.y));
    return mix(sun_palette(sun), vec3<f32>(1.0, 0.245, 0.54), pink * GOLDEN_WARMTH);
}

fn golden_sky_glow(direction: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let height = sun.y;
    let twilight = smoothstep(-0.22, -0.015, height) * (1.0 - smoothstep(0.24, 0.62, height));
    let horizon = exp(-abs(direction.y) * 2.1);
    let facing = max(dot(safe_direction(vec3<f32>(direction.x, 0.0, direction.z)),
                         safe_direction(vec3<f32>(sun.x, 0.0, sun.z))), 0.0);
    let solar_core = smoothstep(0.93, 0.998, dot(direction, sun));
    let upper_sunset = smoothstep(0.12, 0.56, direction.y) * smoothstep(-0.075, 0.04, height);
    let warmth = mix(0.75 * solar_core, 1.0, 0.45 * upper_sunset);
    let glow = mix(twilight_sun_colour(sun), sun_colour(sun), warmth);
    return glow * twilight * horizon * (0.14 + 0.78 * pow(facing, 2.0))
        * mix(0.42, 1.0, twilight_daylight_amt(sun))
        * GOLDEN_WARMTH * clear_weather_amt();
}

fn overworld_sky_dome(direction: vec3<f32>, halo: f32, sun: vec3<f32>) -> vec3<f32> {
    let elevation = smoothstep(0.0, 0.85, direction.y);
    let clear = mix(vec3<f32>(0.44, 0.57, 0.70), vec3<f32>(0.09, 0.29, 0.74), elevation);
    let overcast = mix(vec3<f32>(0.115, 0.118, 0.124), vec3<f32>(0.072, 0.075, 0.080), elevation);
    let night = mix(vec3<f32>(0.012, 0.018, 0.037), vec3<f32>(0.004, 0.007, 0.023), elevation);
    let storm = smoothstep(0.04, 0.95, camera.time.z);
    let overcast_night = mix(vec3<f32>(0.011, 0.012, 0.014), vec3<f32>(0.004, 0.005, 0.006), elevation);
    let twilight = golden_hour_amt(sun) * GOLDEN_WARMTH * (1.0 - elevation);
    let warm_air = mix(vec3<f32>(1.0, 0.88, 0.76), vec3<f32>(1.0, 0.78, 0.30), halo);
    let clear_day = clear * mix(vec3<f32>(1.0), warm_air, twilight);
    let day = mix(clear_day, overcast, storm);
    return mix(mix(night, overcast_night, storm), day * twilight_daylight_amt(sun), daylight_amt(sun));
}

fn overworld_sky_radiance(direction: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let glow = golden_sky_glow(direction, sun);
    return overworld_sky_dome(direction, clamp(glow.r, 0.0, 1.0), sun) + glow;
}

fn solar_disk_and_glare(direction: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let horizon = smoothstep(-0.017, 0.028, sun.y);
    let alignment = dot(direction, sun);
    if (alignment < 0.88 || horizon <= 0.0) { return vec3<f32>(0.0); }
    let radius_squared = max(2.0 * (1.0 - alignment), 0.0);
    let core = 12.0 * exp(-1000.0 * radius_squared);
    let fringe = 3.2 * exp(-180.0 * radius_squared);
    let halo = 0.85 * exp(-40.0 * radius_squared) * smoothstep(0.88, 0.95, alignment);
    let warm = sun_colour(sun);
    let core_colour = mix(vec3<f32>(1.0), warm, 0.58);
    let halo_colour = mix(warm, twilight_sun_colour(sun), 0.35);
    return (core_colour * core + warm * fringe + halo_colour * halo)
        * horizon * mix(0.28, 1.0, twilight_daylight_amt(sun));
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOutput {
    var out: VertexOutput;
    let x = f32((vi << 1u) & 2u);
    let y = f32(vi & 2u);
    out.position = vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 1.0, 1.0);
    out.uv = vec2<f32>(x, 1.0 - y);
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // Reconstruct a world-space ray from the pixel.
    // Input uv has v=0 at the top of the frame: ndc.y=+1 is up.
    let ndc = vec2<f32>(input.uv.x * 2.0 - 1.0, 1.0 - input.uv.y * 2.0);
    let far = camera.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let dir = safe_direction(far.xyz / far.w - camera.cam_pos.xyz);
    let sun = sun_direction();
    let radiance = overworld_sky_radiance(dir, sun) + solar_disk_and_glare(dir, sun);
    return vec4<f32>(radiance, 1.0);
}