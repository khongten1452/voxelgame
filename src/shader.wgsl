// Voxel scene shader — wgpu/WGSL.
//
// Lighting and atmosphere are ported from Plume Shader (by coke) for Horizon
// Shader API 0.2: golden-hour directional sky palette, aerial perspective,
// foliage/leaf shading, real cast shadows, and a clean shadowed surface model.
// The math below mirrors Plume's `common.wgsl`, `lighting.wgsl`, `shadow.wgsl`
// and `fog.wgsl`, adapted to this engine's world coordinates and lightmap-free
// geometry (per-vertex AO stands in for the sky-light channel).

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) block_type: f32,
    @location(4) ao: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) block_type: f32,
    @location(3) world_pos: vec3<f32>,
    @location(4) ao: f32,
};

struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    // x=time, y=daylight(0..1), z=weather(0..1), w=sun angle
    time: vec4<f32>,
    screen: vec4<f32>,
    light_view_proj: mat4x4<f32>,
    // x = water style: 0 = forest-green lake, 1 = turquoise.
    water_style: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
@group(0) @binding(3) var normal_tex: texture_2d<f32>;
@group(0) @binding(4) var shadow_tex: texture_depth_2d;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;

// Must match world::SEA_LEVEL on the CPU side.
const SEA_LEVEL: f32 = 126.0;

// ---------------------------------------------------------------------------
// Plume palette / atmosphere constants
// ---------------------------------------------------------------------------
const GOLDEN_WARMTH: f32 = 1.0;
const NIGHT_BRIGHTNESS: f32 = 0.10;
const DAY_AMBIENT: vec3<f32> = vec3<f32>(0.24, 0.27, 0.32);
const NIGHT_AMBIENT: vec3<f32> = vec3<f32>(0.46, 0.58, 0.82);
const NOON_SUN: vec3<f32> = vec3<f32>(1.0, 0.96, 0.86);
const AFTERNOON_SUN: vec3<f32> = vec3<f32>(1.0, 0.78, 0.44);
const SUNRISE_SUN: vec3<f32> = vec3<f32>(1.0, 0.60, 0.17);
const SUNSET_SUN: vec3<f32> = vec3<f32>(1.0, 0.44, 0.09);
const NEUTRAL_SUN: vec3<f32> = vec3<f32>(1.0, 0.98, 0.94);
const MOONLIGHT: vec3<f32> = vec3<f32>(0.80, 0.88, 1.0);
const AIR_LAYER_BASE: f32 = 126.0;
const AIR_LAYER_HEIGHT: f32 = 160.0;

fn saturate(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }
fn safe_direction(p: vec3<f32>) -> vec3<f32> { return p / max(length(p), 0.0001); }
fn sanitize_rgb(c: vec3<f32>) -> vec3<f32> { return select(vec3<f32>(0.0), c, c > vec3<f32>(0.0)); }

fn sun_direction() -> vec3<f32> {
    let a = camera.time.w * 6.2831853;
    return normalize(vec3<f32>(cos(a), sin(a), 0.3));
}
fn moon_direction() -> vec3<f32> {
    return normalize(-sun_direction());
}

fn daylight_amt(sun: vec3<f32>) -> f32 {
    return smoothstep(-0.10, 0.14, sun.y);
}
fn twilight_daylight_amt(sun: vec3<f32>) -> f32 {
    return mix(0.20, 1.0, smoothstep(-0.035, 0.37, sun.y));
}
fn golden_hour_amt(sun: vec3<f32>) -> f32 {
    return 1.0 - smoothstep(0.32, 0.78, sun.y);
}
fn sun_presence_amt(sun: vec3<f32>) -> f32 {
    return smoothstep(-0.015, 0.045, sun.y);
}
fn clear_weather_amt() -> f32 {
    return (1.0 - 0.65 * camera.time.z) * (1.0 - 0.55 * camera.time.z);
}
fn twilight_weather_amt() -> f32 {
    return clear_weather_amt();
}
fn sunrise_weight_amt(sun: vec3<f32>) -> f32 {
    return smoothstep(-0.6, 0.6, sun.x);
}
fn sunset_weight_amt(sun: vec3<f32>) -> f32 {
    return (1.0 - sunrise_weight_amt(sun)) * (1.0 - smoothstep(0.20, 0.52, sun.y));
}
fn moonlight_presence_amt(sun: vec3<f32>, moon: vec3<f32>) -> f32 {
    return (1.0 - smoothstep(-0.22, -0.04, sun.y)) * smoothstep(0.01, 0.16, moon.y);
}
fn moonlight_colour_amt(sun: vec3<f32>, moon: vec3<f32>) -> vec3<f32> {
    return MOONLIGHT * (0.82 * NIGHT_BRIGHTNESS * moonlight_presence_amt(sun, moon));
}

fn sun_palette(sun: vec3<f32>) -> vec3<f32> {
    let away_from_noon = 1.0 - smoothstep(0.86, 0.955, sun.y);
    let daylight_hue = mix(NOON_SUN, AFTERNOON_SUN, away_from_noon);
    let low_sun = mix(SUNSET_SUN, SUNRISE_SUN, sunrise_weight_amt(sun));
    let warmth = mix(GOLDEN_WARMTH, 1.0, sunset_weight_amt(sun));
    return mix(NEUTRAL_SUN, mix(daylight_hue, low_sun, golden_hour_amt(sun)), warmth);
}
fn sun_colour(sun: vec3<f32>) -> vec3<f32> {
    return sun_palette(sun);
}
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
    let storm = smoothstep(0.04, 95.0 * 0.01, camera.time.z);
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

fn solar_radiance(sun: vec3<f32>) -> vec3<f32> {
    let clear = clear_weather_amt();
    let sunset = sunset_weight_amt(sun);
    let warm_day = 1.0 - smoothstep(0.86, 0.955, sun.y);
    let hue = mix(NEUTRAL_SUN, sun_palette(sun), max(clear, sunset));
    let low_sun_energy = mix(0.50, 1.0, smoothstep(-0.015, 0.12, sun.y));
    return hue * low_sun_energy
        * (1.0 + 0.08 * warm_day * clear + 0.42 * golden_hour_amt(sun) * clear + 0.12 * sunset);
}

fn underwater_haze_amt(sun: vec3<f32>) -> vec3<f32> {
    let sky = smoothstep(0.12, 0.82, 1.0) * daylight_amt(sun) * mix(0.65, 1.0, clear_weather_amt());
    // Murky forest-green underwater haze (green mode) or grey-teal (turquoise).
    let haze_day = mix(vec3<f32>(0.030, 0.062, 0.040), vec3<f32>(0.088, 0.096, 0.098),
        camera.water_style.x);
    return mix(vec3<f32>(0.002, 0.003, 0.002), haze_day, sky);
}

// Tileable water caustic network (after David Hoskins' "Tileable Water
// Caustic", MIT). Warps an iterated lattice into bright focused filaments —
// the light-refraction web sunlight leaves on water and underwater surfaces.
fn caustic_pattern(uv: vec2<f32>, time: f32) -> f32 {
    let TAU = 6.2831853;
    let p = fract(uv) * TAU - vec2<f32>(250.0);
    var i = p;
    var c = 1.0;
    let inten = 0.005;
    for (var n = 0; n < 5; n = n + 1) {
        let t = time * (1.0 - (3.5 / f32(n + 1)));
        i = p + vec2<f32>(cos(t - i.x) + sin(t + i.y), sin(t - i.y) + cos(t + i.x));
        let d = vec2<f32>(
            p.x / (sin(i.x + t) / inten),
            p.y / (cos(i.y + t) / inten),
        );
        c += 1.0 / max(length(d), 0.00001);
    }
    c /= 5.0;
    c = 1.17 - pow(c, 1.4);
    return clamp(pow(abs(c), 8.0), 0.0, 1.0);
}

// Break up the repeat of the tileable pattern with one rotated,
// incommensurately scaled layer at a different time phase and reduced
// weight. Kept to two layers (max, not sum) so the web stays sparse and
// readable instead of collapsing into a dense mesh.
fn caustic_web(uv: vec2<f32>, time: f32) -> f32 {
    let a = caustic_pattern(uv, time);
    let uvb = vec2<f32>(uv.x * 0.80 - uv.y * 0.60, uv.x * 0.60 + uv.y * 0.80) * 1.37
        + vec2<f32>(11.3, 7.7);
    let b = caustic_pattern(uvb, time * 0.83 + 0.37);
    // Thin the filaments out (pow > 1) and let the second layer only fill in
    // gaps, so directly sunlit water stays clean instead of a double mesh.
    return clamp(pow(max(a, b * 0.62), 1.35), 0.0, 1.0);
}

// ---------------------------------------------------------------------------
// Aerial perspective (Plume fog.wgsl)
// ---------------------------------------------------------------------------
fn air_density(normalized_height: f32) -> f32 {
    return mix(0.0045, 0.0085, camera.time.z) * mix(1.0, 0.18, normalized_height);
}

fn air_height_integral(height: f32) -> f32 {
    let ramp = clamp(height, 0.0, 1.0);
    return 0.5 * ramp * ramp + max(height - 1.0, 0.0);
}

fn aerial_opacity(rel_pos: vec3<f32>) -> f32 {
    let distance = length(rel_pos);
    if (distance <= 16.0) { return 0.0; }
    let cam_y = camera.cam_pos.y;
    let start_height = (cam_y + rel_pos.y * (16.0 / distance) - AIR_LAYER_BASE) / AIR_LAYER_HEIGHT;
    let end_height = (cam_y + rel_pos.y - AIR_LAYER_BASE) / AIR_LAYER_HEIGHT;
    let rise = end_height - start_height;
    var average_height = clamp((start_height + end_height) * 0.5, 0.0, 1.0);
    if (abs(rise) > 0.001 && min(start_height, end_height) < 1.0
        && max(start_height, end_height) > 0.0
        && (min(start_height, end_height) < 0.0 || max(start_height, end_height) > 1.0)) {
        average_height = (air_height_integral(end_height) - air_height_integral(start_height)) / rise;
    }
    let density = air_density(average_height);
    let path = (distance - 16.0) * smoothstep(16.0, 80.0, distance);
    // Thinner haze so the distant European coast/sea (several km out) stays
    // readable while the near valley keeps its soft aerial perspective.
    let optical_depth = density * path * 0.14 * 1.0 * 1.0;
    return 1.0 - exp(-optical_depth);
}

fn aerial_radiance(rel_pos: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let direction = safe_direction(rel_pos);
    let horizon = vec3<f32>(direction.x, clamp(direction.y, 0.0, 0.14), direction.z);
    let warm_day = 1.0 - smoothstep(0.86, 0.955, sun.y);
    let sunward = pow(max(dot(direction, sun), 0.0), 5.0) * sun_presence_amt(sun) * clear_weather_amt() * warm_day;
    let glow = golden_sky_glow(horizon, sun);
    let dome = overworld_sky_dome(horizon, clamp(glow.r * 0.45, 0.0, 1.0), sun);
    let sunlight = sun_colour(sun);
    let sun_luma = dot(sunlight, vec3<f32>(0.2126, 0.7152, 0.0722));
    let airy_sun = mix(vec3<f32>(sun_luma), sunlight, 0.58);
    let night_mist = (1.0 - daylight_amt(sun)) * moonlight_presence_amt(sun, moon_direction()) * clear_weather_amt();
    let moonward = pow(max(dot(direction, moon_direction()), 0.0), 4.0);
    let night_target = vec3<f32>(0.0085, 0.0105, 0.0145) + MOONLIGHT * (0.010 * moonward);
    let base_radiance = mix(dome, night_target, night_mist * 0.85);
    return base_radiance + glow * 0.36 + airy_sun * (0.24 * sunward * twilight_daylight_amt(sun));
}

// ---------------------------------------------------------------------------
// Shadow visibility (Plume shadow.wgsl, adapted to world-space light matrix)
// ---------------------------------------------------------------------------
fn shadow_edge_fade(clip_xy: vec2<f32>) -> f32 {
    let edge = max(abs(clip_xy.x), abs(clip_xy.y));
    return smoothstep(0.88, 1.0, edge);
}

fn shadow_visibility(world_pos: vec3<f32>, normal: vec3<f32>, sun: vec3<f32>) -> f32 {
    let light_dir = select(moon_direction(), sun, sun.y >= 0.0);
    // Shadow frustum is centred on the player; use the offset from the camera's
    // horizontal position for the texel-size ramp.
    let rel = world_pos - camera.cam_pos.xyz;
    let radius = length(rel.xz) / 96.0;
    let texel_world = 0.031 * (1.0 + radius * 3.0);
    let ndl = dot(normal, light_dir);
    let slope = 1.0 - abs(ndl);
    let vertical = 1.0 - abs(normal.y);
    let away = 1.0 - max(ndl, 0.0);
    let normal_scale = mix(0.26 + 0.36 * slope, 0.75 + 1.50 * slope, vertical);
    let sun_pullback = vertical * (0.35 + 1.25 * away);
    let offset = normal * (texel_world * normal_scale) + light_dir * (texel_world * sun_pullback);
    let clip = camera.light_view_proj * vec4<f32>(world_pos + offset, 1.0);
    let ndc = clip.xyz / clip.w;
    // Convert clip space to shadow-map UV (wgpu depth 0..1, y-up).
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let edge_fade = shadow_edge_fade(ndc.xy);
    let low_sun = sun_presence_amt(sun) * (1.0 - smoothstep(0.14, 0.36, sun.y));
    let fallback = mix(1.0, 0.28, low_sun);
    if (edge_fade >= 1.0 || ndc.z >= 1.0) { return fallback; }
    if (ndc.z <= 0.0) { return 1.0; }
    let margin = 2.0 / 2048.0;
    if (uv.x <= margin || uv.x >= 1.0 - margin || uv.y <= margin || uv.y >= 1.0 - margin) {
        return fallback;
    }
    let texel_scale = clamp(0.031 / 0.031, 0.5, 4.0);
    let wall_bias = vertical * (0.00006 + 0.00080 * slope * slope) * (0.65 + 0.35 * 1.45) * texel_scale;
    let z = ndc.z - (0.00009 + wall_bias);
    let step_uv = 1.0 / 2048.0;
    var lit = textureSampleCompareLevel(shadow_tex, shadow_sampler, uv, z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(step_uv, 0.0), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv - vec2<f32>(step_uv, 0.0), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(0.0, step_uv), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv - vec2<f32>(0.0, step_uv), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(step_uv, step_uv), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(-step_uv, step_uv), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(step_uv, -step_uv), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv - vec2<f32>(step_uv, step_uv), z);
    lit = lit / 9.0;
    if (edge_fade <= 0.0) { return lit; }
    return mix(lit, fallback, edge_fade);
}

// ---------------------------------------------------------------------------
// Surface shading (Plume lighting.wgsl, simplified for this engine)
// ---------------------------------------------------------------------------
fn leaf_light_incidence(angle: f32) -> f32 {
    let front = max(angle, 0.0);
    return max(front, (0.54 + 0.36 * abs(angle)) * (0.85 + 0.15 * front));
}

struct ShadeInput {
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    sky_light: f32,
    albedo: vec3<f32>,
    grass: bool,
    leaves: bool,
    green_receiver: bool,
    solid: bool,
};

fn shade_surface(inp: ShadeInput, sun: vec3<f32>) -> vec3<f32> {
    let day = daylight_amt(sun);
    let sky_level = clamp(inp.sky_light, 0.0, 1.0);
    let sky = sky_level * sky_level;
    let clear = clear_weather_amt();
    let day_ambient = DAY_AMBIENT;
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let fill_normal = select(inp.normal, up, inp.grass);
    let visibility = shadow_visibility(inp.world_pos, fill_normal, sun);
    let light_dir = select(moon_direction(), sun, sun.y >= 0.0);
    let light_angle = dot(inp.normal, light_dir);
    let lambert = max(light_angle, 0.0);
    let sun_p = sun_presence_amt(sun);
    let daytime_sun = smoothstep(0.30, 0.68, sun.y);
    let sunset = sunset_weight_amt(sun) * sun_p;
    let moon = (1.0 - sun_p) * moonlight_presence_amt(sun, moon_direction());
    let low_sun = golden_hour_amt(sun);
    let low_moon = 1.0 - smoothstep(0.34, 0.74, moon_direction().y);
    let open_sky = smoothstep(0.32, 0.80, sky_level);
    let leaf_exposure = select(0.0, open_sky, inp.leaves);
    let side = select(0.0, 1.0 - smoothstep(0.20, 0.86, abs(inp.normal.y)), inp.solid);
    let side_axis = smoothstep(0.95, 0.995, max(abs(inp.normal.x), abs(inp.normal.z)));
    let side_light = sun_p * mix(0.12, 1.0, low_sun) + moon * mix(0.40, 1.0, low_moon);
    let side_facing = smoothstep(select(-0.22, -0.60, inp.leaves), select(-0.02, 0.0, inp.leaves), light_angle);
    let top_light_mix = side * open_sky * side_axis * visibility * side_light * clear * side_facing;
    let side_unshade = mix(1.0 / pow(0.8, 2.2), 1.0 / pow(0.6, 2.2), abs(inp.normal.x));
    let side_skylight = side * side_axis * f32(!inp.leaves) * daytime_sun
        * smoothstep(0.48, 0.88, open_sky * sky_level);
    let ambient_side_mix = max(top_light_mix, side_skylight);
    let side_bounce = 1.0 + select(0.08, 0.68, false) * side_skylight;
    let sky_normal = mix(fill_normal, up, top_light_mix);
    let fill_direction = vec3<f32>(sky_normal.x, 0.26 + 0.74 * max(sky_normal.y, 0.0), sky_normal.z);
    let dome = overworld_sky_dome(fill_direction, 0.0, sun);
    let dome_luminance = dot(dome, vec3<f32>(0.2126, 0.7152, 0.0722));
    let clamped_dome = clamp(dome / max(dome_luminance, 0.004), vec3<f32>(0.55), vec3<f32>(1.45));
    let sky_tint = mix(vec3<f32>(1.0), clamped_dome, mix(0.32, 0.20, low_sun * sun_p));
    let facing_sky = select(0.86 + 0.28 * clamp(sky_normal.y, -1.0, 0.0),
        0.86 + 0.14 * sky_normal.y, sky_normal.y >= 0.0);
    let foliage = inp.grass || inp.green_receiver;
    let sky_level_fill = select(0.48, 1.42, foliage) * (sky_level - sky);
    let sky_energy_fill = select(0.15, 0.32, foliage) * sky;
    let crown_fill = leaf_exposure * sky * (0.30 + 0.16 * max(sky_normal.y, 0.0));
    let shade_access = open_sky * smoothstep(0.50, 0.90, sky_level) * (1.0 - visibility);
    let shaded_fill = select(0.06, 0.45, foliage || inp.leaves)
        * sky * shade_access * sun_p * (1.0 - smoothstep(0.04, 0.95, camera.time.z));
    let day_access = sky + open_sky * (sky_level_fill + sky_energy_fill) * facing_sky + crown_fill + shaded_fill;
    let ambient = mix(NIGHT_AMBIENT * (NIGHT_BRIGHTNESS * 0.18 * sky),
                      day_ambient * (day_access / 1.0) * twilight_daylight_amt(sun), day) * sky_tint * facing_sky
        * mix(1.0, side_unshade, ambient_side_mix) * side_bounce;
    let low_sun_wrap = (1.0 - smoothstep(0.20, 0.56, sun.y)) * sun_p;
    let warm_day = (1.0 - smoothstep(0.86, 0.955, sun.y)) * sun_p;
    let low_sun_fill_strength = max(sunset, 0.80 * low_sun_wrap);
    let sunset_fill = 0.52 * low_sun_fill_strength * max(inp.normal.y, 0.0) * sqrt(lambert) * (1.0 - lambert);
    var diffuse = (lambert + sunset_fill) * visibility;
    if inp.grass {
        let overhead = smoothstep(0.15, 0.80, sun.y);
        let two_sided = 0.40 + 0.45 * abs(light_angle);
        diffuse = mix(two_sided, 0.94, 0.70 * overhead) * visibility;
    }
    if inp.leaves {
        let leaf_weight = leaf_exposure * max(smoothstep(0.0, 0.10, sun.y), moon);
        let leaf_gain = visibility * (1.08 + 0.16 * mix(low_sun, low_moon, moon));
        let face_light = leaf_light_incidence(light_angle) * leaf_gain;
        let crown_light = leaf_light_incidence(light_dir.y) * leaf_gain;
        diffuse = mix(diffuse, max(diffuse, face_light), leaf_weight);
        diffuse = mix(diffuse, crown_light * side_unshade, top_light_mix);
    } else if (top_light_mix > 0.0) {
        let overhead = max(light_dir.y, 0.0);
        let top_wrap = 0.52 * low_sun_fill_strength * sqrt(overhead) * (1.0 - overhead) * (1.0 - lambert);
        let top_light = (overhead + top_wrap) * visibility;
        diffuse = mix(diffuse, max(diffuse, top_light * side_unshade), top_light_mix);
    }
    let solar = solar_radiance(sun);
    let plant_neutral = (0.64 - 0.08 * low_sun * GOLDEN_WARMTH) * mix(1.0, 0.55, daytime_sun);
    let foliage_solar = vec3<f32>(mix(solar.r, solar.g, plant_neutral),
        mix(solar.g, solar.r, 0.12 * plant_neutral), solar.b);
    var sun_spectrum = select(solar, foliage_solar, inp.green_receiver);
    if inp.leaves && inp.green_receiver && side > 0.0 {
        let pigment_ratio = inp.albedo.r / max(inp.albedo.g, 0.001);
        let red_limit = mix(1.38, 1.04, smoothstep(0.45, 0.83, pigment_ratio));
        let excess_red = max(sun_spectrum.r - red_limit * sun_spectrum.g, 0.0) * side;
        let green_gain = excess_red * (0.2126 / 0.7152) * pigment_ratio;
        sun_spectrum = vec3<f32>(sun_spectrum.r - excess_red, sun_spectrum.g + green_gain, sun_spectrum.b);
    }
    let sunlight = sun_spectrum;
    let moonlight = moonlight_colour_amt(sun, moon_direction()) * (1.0 - sun_p);
    let weather_light = clear_weather_amt();
    let cloud = 1.0;
    let direct_exposure = diffuse * sky * weather_light * cloud;
    var sky_pigment = inp.albedo;
    var highlight_weight = 0.0;
    let luma_weights = vec3<f32>(0.2126, 0.7152, 0.0722);
    if inp.green_receiver {
        let green_excess = (inp.albedo.g - max(inp.albedo.r, inp.albedo.b)) / max(inp.albedo.g, 0.001);
        let boost = 0.13 * max(daytime_sun, 0.65 * sun_p) * open_sky * mix(0.55, 1.0, clear)
            * smoothstep(0.08, 0.33, green_excess) * (1.0 - smoothstep(0.54, 0.78, green_excess));
        let luma = dot(inp.albedo, luma_weights);
        let chroma = vec3<f32>(0.55 * inp.albedo.r, inp.albedo.g - luma, inp.albedo.b - luma);
        sky_pigment = max(inp.albedo + boost * chroma, vec3<f32>(0.0));
        highlight_weight = 0.10 * smoothstep(0.42, 0.72, green_excess) * daytime_sun
            * smoothstep(0.62, 0.98, direct_exposure * visibility);
    }
    let sun_pigment = sky_pigment * sun_spectrum;
    let sun_diffuse = mix(sun_pigment, vec3<f32>(dot(sun_pigment, luma_weights)), highlight_weight);
    let direct = (inp.albedo * moonlight + sun_diffuse) * direct_exposure;
    let floor_light = 0.008 + 0.008 * 0.5;
    let sunlit_warm_fill = max(sunset, max(0.65 * low_sun_wrap, 0.35 * warm_day)) * visibility * cloud * open_sky
        * (0.35 + 0.65 * max(max(inp.normal.y, 0.0), lambert));
    let shade_warm_fill = select(0.85, 0.28, inp.green_receiver) * low_sun_wrap * open_sky * clear;
    let warm_fill = max(sunlit_warm_fill, shade_warm_fill);
    let sunlit = daytime_sun * open_sky * smoothstep(0.32, 1.05, direct_exposure);
    let sky_fill = mix(ambient, vec3<f32>(dot(ambient, luma_weights)),
        max(mix(0.32, 0.65, 0.0) * sunlit, mix(0.22, 0.57, 0.0) * side_skylight));
    let fill_tint = mix(vec3<f32>(1.14, 0.96, 0.66), vec3<f32>(1.18, 0.94, 0.56), sunset);
    let surface_ambient = sky_fill * mix(vec3<f32>(1.0), fill_tint, warm_fill);
    let sp = sun_palette(sun);
    let bounce_hue = select(sp, vec3<f32>(mix(sp.r, sp.g, 0.45), sp.g, sp.b), inp.green_receiver);
    let bounce_amount = select(0.095 + 0.145 * low_sun + 0.14 * low_sun_wrap,
        0.065 + 0.095 * low_sun + 0.12 * low_sun_wrap, inp.green_receiver);
    let warm_bounce = bounce_hue * bounce_amount
        * sun_p * sky * weather_light * mix(0.22, 1.0, clear_weather_amt()) * twilight_daylight_amt(sun);
    // Cast shadows must read clearly on the ground: the ambient/sky fill is
    // strong enough that removing only the direct sun leaves a sunlit meadow
    // and a meadow under a grass clump / canopy looking almost identical. Dim
    // the sky fill where the shadow map says the surface is occluded (leaves
    // keep their own crown-fill model).
    let shadow_dim = select(1.0, mix(0.15, 1.0, visibility), !inp.leaves);
    let env_lit = sky_pigment * ((surface_ambient + warm_bounce) * shadow_dim) + direct;
    let diffuse_lit = env_lit + inp.albedo * vec3<f32>(floor_light);
    return max(diffuse_lit, vec3<f32>(0.0));
}

// ---------------------------------------------------------------------------
// Vertex shader
// ---------------------------------------------------------------------------
struct TangentFrame {
    t: vec3<f32>,
    b: vec3<f32>,
}

fn tangent_frame(n: vec3<f32>) -> TangentFrame {
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.99);
    let t = normalize(cross(up, n));
    let b = cross(n, t);
    var frame: TangentFrame;
    frame.t = t;
    frame.b = b;
    return frame;
}

fn water_wave(p: vec3<f32>, time: f32) -> f32 {
    return sin(p.x * 0.6 + time * 1.4) * 0.06
         + sin(p.z * 0.8 - time * 1.1) * 0.05
         + sin((p.x + p.z) * 0.4 + time * 0.9) * 0.035;
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    var pos = input.position;
    if (input.block_type == 5.0) {
        pos.y += water_wave(pos, camera.time.x);
    }
    // Plume foliage wind: ground-rooted plants stay anchored at their base,
    // leaves hold the crown; travel in the breeze. Block ids: plants are
    // 12..15 and 34..50; leaves are 9, 28, 30. The sway fades out by ~48
    // blocks: from farther away the displaced faces shimmer and the crown
    // reads as thin, see-through geometry.
    let bt = input.block_type;
    let is_plant = (bt >= 12.0 && bt <= 15.0) || (bt >= 34.0 && bt <= 50.0);
    let is_leaves = bt == 9.0 || bt == 28.0 || bt == 30.0 || bt == 52.0;
    if (is_plant || is_leaves) {
        let dist_sq = dot(pos - camera.cam_pos.xyz, pos - camera.cam_pos.xyz);
        if (dist_sq < 2304.0) {
            let dist_fade = 1.0 - smoothstep(1024.0, 2304.0, dist_sq);
            let t = camera.time.x;
            // Phase tied to a 3600s wrap like Plume's wind_phase.
            let phase = fract(fract(t / 3600.0) * 1032.0) * 6.2831853;
            let gust_coord = pos.x * 0.14 - pos.z * 0.11;
            let p_gust = fract(fract(t / 3600.0) * 430.0) * 6.2831853;
            let calm_gust = 0.72 + 0.28 * sin(p_gust + gust_coord);
            let px = phase + pos.x * 0.65 + pos.z * 0.35 + pos.y * 0.25;
            let pz = phase + pos.z * 0.60 - pos.x * 0.30 + 1.1;
            let calm_xz = vec2<f32>(sin(px) * 0.055, cos(pz) * 0.038) * calm_gust;
            // Ground-rooted plants anchor at the base by making weight fade with
            // height above the block bottom; in this engine the block base is at
            // integer y so use the fractional vertical position.
            let base_w = select(smoothstep(0.0, 0.9, pos.y - floor(pos.y)), 1.0, is_leaves);
            let amp = select(0.5, 1.0, is_leaves) * dist_fade * base_w * 1.0;
            let disp = calm_xz * amp;
            let flutter = select(sin(px + 0.7) * 0.016 * calm_gust, 0.0, is_leaves);
            pos.x += disp.x;
            pos.z += disp.y;
            pos.y += flutter * amp - select(0.42 * dot(disp, disp), 0.0, !is_leaves);
        }
    }
    out.position = camera.view_proj * vec4<f32>(pos, 1.0);
    out.normal = input.normal;
    out.uv = input.uv;
    out.block_type = input.block_type;
    out.world_pos = pos;
    out.ao = input.ao;
    return out;
}

// Shadow pass: render geometry from the sun's point of view into the shadow map.
// The fragment shader discards transparent (alpha < cutout) pixels so plant
// and leaf shadows match their silhouettes instead of solid slabs.
struct ShadowOutput {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) block_type: f32,
};

@vertex
fn vs_shadow(input: VertexInput) -> ShadowOutput {
    var p = input.position;
    let bt = input.block_type;
    let is_plant = (bt >= 12.0 && bt <= 15.0) || (bt >= 34.0 && bt <= 50.0);
    if (is_plant) {
        // A grass clump is a 1-block crossed quad; at the shadow map's texel
        // size its shadow gets averaged away by PCF and the meadow stays fully
        // lit. Expand the shadow-only quad around the block's base (shadow map
        // only — the visible mesh is untouched) so each clump leaves a soft
        // ~1.6-block patch of shade on the turf.
        let base = vec3<f32>(floor(p.x) + 0.5, p.y, floor(p.z) + 0.5);
        let rel = p - base;
        p = base + vec3<f32>(rel.x * 1.7, rel.y * 1.25, rel.z * 1.7);
    }
    var out: ShadowOutput;
    out.pos = camera.light_view_proj * vec4<f32>(p, 1.0);
    out.uv = input.uv;
    out.block_type = input.block_type;
    return out;
}

@fragment
fn fs_shadow(input: ShadowOutput) -> @location(0) vec4<f32> {
    let is_plant = (input.block_type >= 12.0 && input.block_type <= 15.0)
        || (input.block_type >= 34.0 && input.block_type <= 50.0);
    let is_leaves = input.block_type == 9.0 || input.block_type == 28.0
        || input.block_type == 30.0 || input.block_type == 52.0;
    // Plants cast a solid shadow: the tall-grass tile is only ~2% opaque (thin
    // blades), so alpha-testing it in the shadow map throws almost every texel
    // away and the ground under a meadow stays fully lit. A solid crossed quad
    // reads as a soft grass clump shadow, like foliage in Minecraft.
    // Leaves still alpha-test on the canopy silhouette.
    let threshold = select(0.1, 0.2, is_leaves);
    let alpha = textureSample(atlas_tex, atlas_sampler, input.uv).a;
    if (!is_plant && alpha < threshold) {
        discard;
    }
    return vec4<f32>(1.0);
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // Sample before any non-uniform branch: WebGPU (Tint) rejects
    // textureSample calls inside non-uniform control flow.
    let tex = textureSample(atlas_tex, atlas_sampler, input.uv);
    let nm = textureSample(normal_tex, atlas_sampler, input.uv).rgb * 2.0 - 1.0;
    if (input.block_type == 5.0) {
        // Water is handled by the deferred water pass; return the sky here so
        // the scene target has something sensible underneath it.
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let sun = sun_direction();
    let bt = input.block_type;
    let is_plant = (bt >= 12.0 && bt <= 15.0) || (bt >= 34.0 && bt <= 50.0);
    let is_lily = bt == 36.0;
    let is_leaves = bt == 9.0 || bt == 28.0 || bt == 30.0 || bt == 52.0;
    // Leaves use a low cutout threshold (0.2): at distance the mips dilute
    // the mostly-semi-transparent leaf texture's alpha, and a high
    // threshold discards the canopy entirely. Plants keep 0.42.
    let cutout_threshold = select(0.1, select(0.2, 0.42, is_plant || is_lily), is_leaves);
    if (tex.a < cutout_threshold) {
        discard;
    }
    var out_alpha = 1.0;
    if (bt == 11.0) {
        out_alpha = 0.35;
    }
    if (is_plant || is_lily || is_leaves) {
        out_alpha = 1.0;
    }

    // Subtle normal mapping (nm sampled above, before the early-return branch).
    let frame = tangent_frame(input.normal);
    let n = normalize(frame.t * nm.x * 0.10 + frame.b * nm.y * 0.10 + input.normal * (0.95 + nm.z * 0.05));

    // Albedo + grass/foliage tint (Stratum grass tiles are olive masks).
    // Leaves and plants keep their rich painted texture colour; only the bare
    // grass top gets a gentle olive-green tint.
    var albedo = tex.rgb;
    let is_grass_top = bt == 1.0 && input.normal.y > 0.5;
    let is_tall_grass = bt == 12.0 || bt == 37.0 || bt == 34.0;
    if (is_grass_top) {
        // The grass tile is already a detailed lush green texture: keep its
        // colour, just a touch of saturation and brightness so it reads vividly
        // in sunlight instead of flattening into a tint mask.
        let luma = dot(tex.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let vivid = mix(vec3<f32>(luma), tex.rgb, 1.18) * 1.12;
        albedo = mix(tex.rgb, vivid, 0.75);
    } else if (is_tall_grass) {
        // The tall-grass tile is a pale olive fringe; pull it strongly toward
        // the lush grass tint so ground cover reads as green blades instead of
        // washed-out straw.
        let luma = dot(tex.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let lush = vec3<f32>(0.17, 0.37, 0.11) * (0.36 + luma * 1.05);
        albedo = mix(tex.rgb, lush, 0.70);
    } else if (is_leaves) {
        // Slightly richer leaf colour, but keep the texture's own detail.
        let luma = dot(tex.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let lush = vec3<f32>(0.19, 0.40, 0.13) * (0.35 + luma * 1.25);
        albedo = mix(tex.rgb, lush, 0.35);
    }

    let ao = clamp(input.ao, 0.0, 1.0);
    // Approximate sky exposure from AO; open faces get full skylight.
    // Leaves have no AO (their faces are built with ao=1.0); keep their
    // skylight at full strength so they stay bright in the sun and the
    // shadow map alone darkens them, instead of the AO pass flattening the
    // canopy into a uniform grey.
    let sky_light = select(
        clamp(ao * mix(0.70, 1.0, clamp(input.normal.y * 0.5 + 0.5, 0.0, 1.0)), 0.0, 1.0),
        1.0,
        is_leaves,
    );

    let green_receiver = is_grass_top || is_tall_grass || is_leaves || is_plant || is_lily;
    let grass = is_plant || is_lily;
    let leaves = is_leaves;
    let solid = !grass && !leaves;

    let shade_in = ShadeInput(
        input.world_pos,
        n,
        sky_light,
        albedo,
        grass,
        leaves,
        green_receiver,
        solid,
    );
    var color = shade_surface(shade_in, sun);

    // Aerial perspective: distant terrain takes on the horizon colour.
    let rel = input.world_pos - camera.cam_pos.xyz;
    let ap = aerial_opacity(rel);
    if (ap > 0.0) {
        color = mix(color, aerial_radiance(rel, sun), ap);
    }

    // Underwater sun caustics: focused light filaments refracted through the
    // rippling sea surface onto submerged terrain, plants and the seabed.
    // The pattern is offset along the sun direction by the receiver depth, so
    // it slides across the bottom as the waves move.
    if (input.world_pos.y < SEA_LEVEL + 0.35) {
        let sun_p = sun_presence_amt(sun);
        let day_caustic = daylight_amt(sun) * clear_weather_amt();
        if (day_caustic > 0.01) {
            let depth = clamp(SEA_LEVEL - input.world_pos.y, 0.0, 64.0);
            let refract_offset = sun.xz / max(sun.y, 0.12) * depth;
            // Larger cells (one tile spans ~9 blocks) so the filaments read as a
            // pattern rather than fine noise.
            let cuv = (input.world_pos.xz + refract_offset) * 0.11;
            let raw_caustic = caustic_web(cuv, camera.time.x * 0.65);
            // Mild sharpening keeps distinct filaments without turning the
            // whole web into a dense mesh.
            let caustic = pow(raw_caustic, 1.35);
            // Deeper water absorbs the focused light faster; attenuate on steep faces.
            let facing_sun = max(dot(input.normal, sun), 0.15);
            let atten = exp(-depth * 0.032) * (0.35 + 0.65 * sun_p) * facing_sun;
            // Sunlight focused through the surface is white: keep the caustic
            // filaments near-neutral, independent of the sun hue and block colour.
            let caustic_tint = vec3<f32>(1.0, 0.99, 0.96);
            // Direct sunlight already lifts the terrain bright, so the additive
            // caustic quickly reads as white noise. In the mountain shadow there
            // is little competing light, so keep the full (decent) strength there
            // and back off sharply where the sun hits the receiver directly.
            let sunlit = shadow_visibility(input.world_pos, input.normal, sun);
            let sun_scale = mix(1.0, 0.30, sunlit);
            color += (vec3<f32>(0.50) + albedo * 0.35)
                * caustic * atten * day_caustic * caustic_tint * 3.2 * sun_scale;
        }
    }

    // Underwater: tint and haze when the camera is submerged.
    let cam_below_sea = camera.cam_pos.y < SEA_LEVEL + 0.9;
    if (cam_below_sea) {
        let dist = length(rel);
        let haze = underwater_haze_amt(sun);
        let transmission = exp(-mix(0.045, 0.032, camera.water_style.x) * dist);
        color = mix(haze, color, transmission);
    }

    return vec4<f32>(color, out_alpha);
}