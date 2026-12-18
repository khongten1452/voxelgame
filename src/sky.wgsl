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
@group(0) @binding(1) var cloud_noise: texture_2d<f32>;
@group(0) @binding(2) var cloud_noise_sampler: sampler;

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

// ---------------------------------------------------------------------------
// Plume cloud layer (common.wgsl, single-plane fallback used by Lite preset)
// ---------------------------------------------------------------------------
// Must match world::SEA_LEVEL on the CPU side.
const CLOUD_SEA_LEVEL: f32 = 126.0;
const CLOUD_PLANET_RADIUS: f32 = 28000.0;
const CLOUD_L1_BASE: f32 = 150.0;
const CLOUD_L1_THICKNESS: f32 = 70.0;
const CLOUD_PERIOD: f32 = 4096.0;
const CLOUD_REACH: f32 = 7600.0;

fn cloud_weather() -> f32 { return clamp(camera.time.z, 0.0, 1.0); }
fn overcast_weight() -> f32 { return smoothstep(0.04, 0.95, cloud_weather()); }
fn sun_presence() -> f32 { return smoothstep(-0.015, 0.045, sun_direction().y); }

fn cloud_sphere_hit(h0: f32, ray_y: f32, target_h: f32) -> vec2<f32> {
    let r0 = CLOUD_PLANET_RADIUS + h0;
    let b = r0 * ray_y;
    let c = (h0 - target_h) * (2.0 * CLOUD_PLANET_RADIUS + h0 + target_h);
    let disc = b * b - c;
    if disc <= 0.0 { return vec2<f32>(-1.0, -1.0); }
    let root = sqrt(disc);
    return vec2<f32>(-b - root, -b + root);
}

fn cloud_layer_interval(origin_y: f32, ray_y: f32, base_y: f32, thickness: f32) -> vec2<f32> {
    let h0 = origin_y - CLOUD_SEA_LEVEL;
    let h_base = base_y - CLOUD_SEA_LEVEL;
    let h_top = base_y + thickness - CLOUD_SEA_LEVEL;
    let base_hit = cloud_sphere_hit(h0, ray_y, h_base);
    let top_hit = cloud_sphere_hit(h0, ray_y, h_top);
    if h0 < h_base {
        if ray_y <= 0.002 || base_hit.y <= 0.0 { return vec2<f32>(0.0, 0.0); }
        let near = min(max(base_hit.y, 0.0), CLOUD_REACH);
        let far = min(max(top_hit.y, near), CLOUD_REACH);
        return vec2<f32>(near, far);
    }
    if h0 <= h_top {
        let exit_t = select(top_hit.y, base_hit.x, base_hit.x > 0.0 && base_hit.x < top_hit.y);
        return vec2<f32>(0.0, min(max(exit_t, 0.0), CLOUD_REACH));
    }
    if ray_y >= -0.002 || top_hit.x <= 0.0 { return vec2<f32>(0.0, 0.0); }
    let near = min(top_hit.x, CLOUD_REACH);
    let far_hit = select(top_hit.y, base_hit.x, base_hit.x > 0.0);
    return vec2<f32>(near, min(max(far_hit, near), CLOUD_REACH));
}

fn cloud_coordinates(world_xz: vec2<f32>) -> vec2<f32> {
    let wind = vec2<f32>(2.0, -2.0) * fract(camera.time.x / 3600.0);
    return world_xz / CLOUD_PERIOD + vec2<f32>(0.625, 0.575) - wind;
}

fn cloud_macro_uv(u: vec2<f32>) -> vec2<f32> {
    return u + vec2<f32>(0.0, 1.0) * fract(camera.time.x / 3600.0);
}

fn cloud_base_uv(u: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(3.0 * u.x + u.y, -u.x + 3.0 * u.y);
}

fn cloud_time_coverage() -> f32 {
    let phase = 18.849556 * fract(camera.time.x / 3600.0) + 0.65;
    return 0.5 + 0.5 * sin(phase);
}

fn cloud_macro_coverage(world_xz: vec2<f32>, weather: f32) -> f32 {
    let u = cloud_coordinates(world_xz);
    let macro_field = textureSampleLevel(cloud_noise, cloud_noise_sampler, cloud_macro_uv(u), 0.0).a;
    let fair_base = mix(0.28, 0.54, cloud_time_coverage());
    let fair_cov = clamp(fair_base + (macro_field - 0.5) * 0.48, 0.14, 0.74);
    let storm_cov = clamp(0.88 + (macro_field - 0.5) * 0.12, 0.80, 0.96);
    return mix(fair_cov, storm_cov, smoothstep(0.06, 0.90, weather));
}

fn cloud_column_layer(u: vec2<f32>, coverage: f32, weather: f32, footprint: f32) -> vec4<f32> {
    let uv = cloud_base_uv(u);
    let base_tex = textureSampleLevel(cloud_noise, cloud_noise_sampler, uv, 0.0);
    let filter_w = smoothstep(18.0, 82.0, footprint);
    let base_shape = mix(base_tex.r, 0.50, filter_w * 0.62);
    let shaped = mix(base_shape, 0.50 + (base_shape - 0.50) * 0.45, weather);
    let edge_soft = mix(0.055, 0.19, filter_w) + 0.10 * weather;
    let threshold = 1.0 - coverage;
    let column = smoothstep(threshold - edge_soft, min(threshold + mix(0.32, 0.46, weather) + edge_soft, 1.0), shaped);
    return vec4<f32>(column, base_tex.g, base_tex.b, shaped);
}

fn cloud_horizon_weight(entry: f32) -> f32 {
    return 1.0 - smoothstep(3800.0, CLOUD_REACH, entry);
}

fn cloud_twilight_weight() -> f32 {
    let sun_y = sun_direction().y;
    return smoothstep(-0.16, -0.02, sun_y) * (1.0 - smoothstep(0.06, 0.22, sun_y));
}

fn cloud_plane_opacity(world_origin: vec3<f32>, direction: vec3<f32>, weather: f32) -> f32 {
    let interval = cloud_layer_interval(world_origin.y, direction.y, CLOUD_L1_BASE, CLOUD_L1_THICKNESS);
    if interval.y <= interval.x { return 0.0; }
    let travel = 0.5 * (interval.x + interval.y);
    let col = cloud_column_layer(cloud_coordinates(world_origin.xz + direction.xz * travel),
        cloud_macro_coverage(world_origin.xz + direction.xz * travel, weather), weather, 0.0).x;
    let opacity = 1.0 - exp(-col * mix(1.85, 3.10, weather));
    return opacity * cloud_horizon_weight(travel) * smoothstep(0.008, 0.06, abs(direction.y));
}

fn cloud_sun_tint(facing: f32) -> vec3<f32> {
    let dusk = cloud_twilight_weight();
    let rose = smoothstep(0.24, 0.86, facing) * (1.0 - 0.58 * smoothstep(0.95, 1.0, facing));
    let col = mix(sun_colour(sun_direction()), twilight_sun_colour(sun_direction()), clamp(rose, 0.0, 1.0));
    return col * mix(vec3<f32>(1.0), vec3<f32>(1.04, 0.94, 1.06), 0.35 * dusk);
}

fn cloud_fill_tint(facing: f32, weather: f32) -> vec3<f32> {
    let warm_day = 1.0 - smoothstep(0.86, 0.955, sun_direction().y);
    let dusk = cloud_twilight_weight();
    let warmth = max(golden_hour_amt(sun_direction()), 0.35 * warm_day) * sun_presence() * (1.0 - weather)
        * (0.16 + 0.84 * facing * facing) * (1.0 - 0.55 * dusk);
    let warm_tint = mix(vec3<f32>(1.0), vec3<f32>(1.08, 0.82, 0.52), warmth);
    let violet_tint = mix(vec3<f32>(1.0), vec3<f32>(1.10, 0.72, 1.24), dusk * (1.0 - 0.65 * weather));
    return warm_tint * violet_tint;
}

fn blend_storm_deck(base: vec3<f32>, ray: vec3<f32>, opacity: f32) -> vec3<f32> {
    let thickness = smoothstep(0.18, 0.70, opacity);
    let sun_y = sun_direction().y;
    let dusk = smoothstep(-0.16, -0.02, sun_y) * (1.0 - smoothstep(0.05, 0.22, sun_y));
    let day_sheet = mix(vec3<f32>(0.245, 0.252, 0.265), vec3<f32>(0.115, 0.120, 0.130), thickness);
    let dusk_sheet = mix(vec3<f32>(0.22, 0.14, 0.26), vec3<f32>(0.095, 0.068, 0.125), thickness);
    let sheet_day = mix(day_sheet, dusk_sheet, 0.50 * dusk);
    let sheet_night = vec3<f32>(0.009, 0.011, 0.015);
    let facing = max(dot(ray, sun_direction()), 0.0);
    let sun_luma = dot(sun_colour(sun_direction()), vec3<f32>(0.2126, 0.7152, 0.0722));
    let overcast_sun = mix(vec3<f32>(sun_luma), sun_colour(sun_direction()), 0.22) * vec3<f32>(1.0, 0.99, 0.97);
    let glow = overcast_sun * (0.24 * pow(facing, 8.0) + 0.48 * pow(facing, 36.0))
        * (1.0 - 0.55 * thickness) * sun_presence();
    let sheet = mix(sheet_night, sheet_day * twilight_daylight_amt(sun_direction()), daylight_amt(sun_direction())) + glow;
    return mix(base, sheet, opacity);
}

fn storm_deck_opacity(origin: vec3<f32>, ray: vec3<f32>, weather: f32) -> f32 {
    let strength = smoothstep(0.08, 1.0, weather);
    if strength <= 0.0 { return 0.0; }
    let h0 = origin.y - CLOUD_SEA_LEVEL;
    let h_deck = 220.0 - CLOUD_SEA_LEVEL;
    let ahead = select(h0 - h_deck, h_deck - h0, ray.y >= 0.0);
    let crossing = smoothstep(-28.0, 28.0, ahead) * smoothstep(0.010, 0.080, abs(ray.y));
    if crossing <= 0.0 { return 0.0; }
    let hit = cloud_sphere_hit(h0, ray.y, h_deck);
    let travel = min(max(select(hit.x, hit.y, h0 < h_deck), 0.0), CLOUD_REACH);
    if travel <= 0.0 { return 0.0; }
    let u = cloud_coordinates(origin.xz + ray.xz * travel);
    let layer = textureSampleLevel(cloud_noise, cloud_noise_sampler, cloud_macro_uv(u) * 2.0, 0.0).r;
    let thickness = mix(0.46, layer, cloud_horizon_weight(travel));
    return strength * crossing * mix(0.26, 0.70, smoothstep(0.18, 0.82, thickness));
}

fn clouded_sky(base: vec3<f32>, world_origin: vec3<f32>, direction: vec3<f32>, weather: f32) -> vec3<f32> {
    var colour = base;
    let opacity = cloud_plane_opacity(world_origin, direction, weather);
    if opacity > 0.0 {
        let toward_sun = max(dot(direction, sun_direction()), 0.0);
        let dusk = cloud_twilight_weight();
        let sunlit = mix(vec3<f32>(0.76, 0.80, 0.86), vec3<f32>(0.54, 0.30, 0.58), 0.65 * dusk)
            * cloud_fill_tint(toward_sun, weather);
        let sunlight = cloud_sun_tint(toward_sun) * (0.24 + 0.52 * golden_hour_amt(sun_direction()))
            * pow(toward_sun, 3.0) * mix(0.32, 1.0, 1.0 - weather);
        let overcast = vec3<f32>(0.18, 0.186, 0.196);
        let night = vec3<f32>(0.018, 0.024, 0.042);
        let cloud = mix(night, mix(sunlit, overcast, weather) * twilight_daylight_amt(sun_direction()),
            daylight_amt(sun_direction()))
            + sunlight * smoothstep(-0.14, 0.06, sun_direction().y)
            * mix(0.42, 1.0, twilight_daylight_amt(sun_direction()));
        colour = mix(colour, cloud, opacity);
    }
    let deck_opacity = storm_deck_opacity(world_origin, direction, weather);
    if deck_opacity > 0.0 {
        colour = blend_storm_deck(colour, direction, deck_opacity);
    }
    return colour;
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
    let sky = clouded_sky(radiance, camera.cam_pos.xyz, dir, cloud_weather());
    return vec4<f32>(sky, 1.0);
}