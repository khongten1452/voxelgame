// Deferred water shader — ported from Plume Shader (by coke) `water.wgsl` for
// Horizon Shader API 0.2, adapted to this engine's single-pass water surface.
//
// Uses Plume's directional wave normal map, depth absorption
// (WATER_ABSORPTION), aquatic scatter, clear-water transmission, Fresnel
// reflection, SSR and sun glint.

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
@group(0) @binding(1) var scene_color: texture_2d<f32>;
@group(0) @binding(2) var scene_depth: texture_depth_2d;
@group(0) @binding(3) var scene_sampler: sampler;
@group(0) @binding(4) var water_normal: texture_2d<f32>;
@group(0) @binding(5) var water_normal_sampler: sampler;
@group(0) @binding(6) var shadow_tex: texture_depth_2d;
@group(0) @binding(7) var shadow_sampler: sampler_comparison;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) block_type: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

// ---- Plume constants --------------------------------------------------------
// Must match world::SEA_LEVEL on the CPU side.
const SEA_LEVEL: f32 = 126.0;
// Absorption: red dies fastest, green next, blue last -> murky green depth
// rather than cyan/blue transparency.
const WATER_ABSORPTION: vec3<f32> = vec3<f32>(0.62, 0.24, 0.17);


// Deep forest-green lake colour inspired by the reference footage: near-shore
// water reads emerald, deep water sinks to a dark moss/charcoal green.
const AQUATIC_WATER_SCATTER: vec3<f32> = vec3<f32>(0.042, 0.120, 0.062);


// Muted glacial-lake teal body colour (target ~#AEC3C4 on screen), solved
// back through the tonemap chain (neutral light, 0.82 scatter mix).
//const AQUATIC_WATER_SCATTER: vec3<f32> = vec3<f32>(0.45, 0.63, 0.80);


const WATER_AIR_IOR_RATIO: f32 = 1.0 / 1.333;
const WATER_RIPPLES: f32 = 1.0;
const WATER_SPEED: f32 = 2.0;
const WATER_CLARITY: f32 = 0.55;
const NIGHT_BRIGHTNESS: f32 = 0.10;
const MOONLIGHT: vec3<f32> = vec3<f32>(0.80, 0.88, 1.0);
const NOON_SUN: vec3<f32> = vec3<f32>(1.0, 0.96, 0.86);
const AFTERNOON_SUN: vec3<f32> = vec3<f32>(1.0, 0.78, 0.44);
const SUNRISE_SUN: vec3<f32> = vec3<f32>(1.0, 0.60, 0.17);
const SUNSET_SUN: vec3<f32> = vec3<f32>(1.0, 0.44, 0.09);
const NEUTRAL_SUN: vec3<f32> = vec3<f32>(1.0, 0.98, 0.94);

fn saturate(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }
fn safe_direction(p: vec3<f32>) -> vec3<f32> { return p / max(length(p), 0.0001); }

fn sun_direction() -> vec3<f32> {
    let a = camera.time.w * 6.2831853;
    return normalize(vec3<f32>(cos(a), sin(a), 0.3));
}
fn moon_direction() -> vec3<f32> { return normalize(-sun_direction()); }

fn daylight_amt(sun: vec3<f32>) -> f32 { return smoothstep(-0.10, 0.14, sun.y); }
fn twilight_daylight_amt(sun: vec3<f32>) -> f32 { return mix(0.20, 1.0, smoothstep(-0.035, 0.37, sun.y)); }
fn golden_hour_amt(sun: vec3<f32>) -> f32 { return 1.0 - smoothstep(0.32, 0.78, sun.y); }
fn sun_presence_amt(sun: vec3<f32>) -> f32 { return smoothstep(-0.015, 0.045, sun.y); }
fn clear_weather_amt() -> f32 { return (1.0 - 0.65 * camera.time.z) * (1.0 - 0.55 * camera.time.z); }
fn sunrise_weight_amt(sun: vec3<f32>) -> f32 { return smoothstep(-0.6, 0.6, sun.x); }
fn sunset_weight_amt(sun: vec3<f32>) -> f32 {
    return (1.0 - sunrise_weight_amt(sun)) * (1.0 - smoothstep(0.20, 0.52, sun.y));
}
fn moonlight_presence_amt(sun: vec3<f32>, moon: vec3<f32>) -> f32 {
    return (1.0 - smoothstep(-0.22, -0.04, sun.y)) * smoothstep(0.01, 0.16, moon.y);
}
fn moon_dir_y() -> f32 { return moon_direction().y; }

fn sun_palette(sun: vec3<f32>) -> vec3<f32> {
    let away_from_noon = 1.0 - smoothstep(0.86, 0.955, sun.y);
    let daylight_hue = mix(NOON_SUN, AFTERNOON_SUN, away_from_noon);
    let low_sun = mix(SUNSET_SUN, SUNRISE_SUN, sunrise_weight_amt(sun));
    return mix(NEUTRAL_SUN, mix(daylight_hue, low_sun, golden_hour_amt(sun)), 1.0);
}
fn sun_colour(sun: vec3<f32>) -> vec3<f32> { return sun_palette(sun); }

// Sky dome, copied from Plume's common.wgsl so the water reflects the same sky
// the terrain pass renders.
fn overworld_sky_dome(direction: vec3<f32>, halo: f32, sun: vec3<f32>) -> vec3<f32> {
    let elevation = smoothstep(0.0, 0.85, direction.y);
    let clear = mix(vec3<f32>(0.44, 0.57, 0.70), vec3<f32>(0.09, 0.29, 0.74), elevation);
    let overcast = mix(vec3<f32>(0.115, 0.118, 0.124), vec3<f32>(0.072, 0.075, 0.080), elevation);
    let night = mix(vec3<f32>(0.012, 0.018, 0.037), vec3<f32>(0.004, 0.007, 0.023), elevation);
    let storm = smoothstep(0.04, 0.95, camera.time.z);
    let overcast_night = mix(vec3<f32>(0.011, 0.012, 0.014), vec3<f32>(0.004, 0.005, 0.006), elevation);
    let twilight = golden_hour_amt(sun) * (1.0 - elevation);
    let warm_air = mix(vec3<f32>(1.0, 0.88, 0.76), vec3<f32>(1.0, 0.78, 0.30), halo);
    let clear_day = clear * mix(vec3<f32>(1.0), warm_air, twilight);
    let day = mix(clear_day, overcast, storm);
    return mix(mix(night, overcast_night, storm), day * twilight_daylight_amt(sun), daylight_amt(sun));
}

// Tileable water caustic network (after David Hoskins' "Tileable Water
// Caustic", MIT). Warped iterated lattice producing sharp focused light
// filaments — the bright refraction web visible on a rippling sunlit surface
// and cast onto the sea floor.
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

// ---- Plume wave normal (water-normal.png) -----------------------------------
fn water_normal_slope(uv: vec2<f32>) -> vec2<f32> {
    let normal = textureSampleLevel(water_normal, water_normal_sampler, uv, 0.0).xyz * 2.0 - 1.0;
    return normal.xy / max(normal.z, 0.001);
}

fn water_ripple_slope(position: vec2<f32>, seconds: f32, footprint: f32) -> vec2<f32> {
    let swell_scale = 0.0425;
    let broad_scale = 0.085;
    let detail_scale = 0.17;
    let cross_scale = detail_scale * 1.25;
    let w_cross = 1.0 - smoothstep(0.040, 0.185, footprint * cross_scale);
    let w_detail = 1.0 - smoothstep(0.048, 0.215, footprint * detail_scale);
    let w_broad = 1.0 - smoothstep(0.055, 0.210, footprint * broad_scale);
    let w_swell = 1.0 - smoothstep(0.045, 0.122, footprint * swell_scale);
    if (w_swell <= 0.0 && w_broad <= 0.0 && w_detail <= 0.0 && w_cross <= 0.0) {
        return vec2<f32>(0.0);
    }
    let phase = round(vec2<f32>(36.0, 12.0) * WATER_SPEED) * (seconds / 3600.0);
    var combined = vec2<f32>(0.0);
    if (w_swell > 0.0) {
        let swell = water_normal_slope(vec2<f32>(position.y, position.x) * swell_scale
            + vec2<f32>(0.19, 0.53) + fract(vec2<f32>(phase.y, phase.x)));
        combined += swell.yx * (0.34 * w_swell);
    }
    if (w_broad > 0.0) {
        let forward_broad = water_normal_slope(position * broad_scale - fract(2.0 * phase));
        combined += forward_broad * (0.56 * w_broad);
    }
    if (w_detail > 0.0) {
        let forward_detail = water_normal_slope(vec2<f32>(position.y, position.x) * detail_scale
            + vec2<f32>(0.41, 0.73) - fract(4.0 * vec2<f32>(phase.y, phase.x)));
        combined += forward_detail.yx * (0.36 * w_detail);
    }
    if (w_cross > 0.0) {
        let rotated = vec2<f32>(0.6 * position.x - 0.8 * position.y,
            0.8 * position.x + 0.6 * position.y);
        let cross_phase = vec2<f32>(3.0 * phase.x - 4.0 * phase.y, 4.0 * phase.x + 3.0 * phase.y);
        let cross_uv = rotated * cross_scale + vec2<f32>(0.37, 0.61) + fract(cross_phase);
        let cross_sample = water_normal_slope(cross_uv);
        let backward = vec2<f32>(0.6 * cross_sample.x + 0.8 * cross_sample.y,
            -0.8 * cross_sample.x + 0.6 * cross_sample.y);
        combined += backward * (0.56 * w_cross);
    }
    return combined * (0.95 * WATER_RIPPLES);
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let pos = input.position;
    out.position = camera.view_proj * vec4<f32>(pos, 1.0);
    out.world_pos = pos;
    out.normal = input.normal;
    return out;
}

// Reconstruct world position from screen UV and depth.
// Input uv has v=0 at the top of the frame (ndc.y=+1 is up).
fn world_from_depth(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let clip = vec4<f32>(ndc, depth, 1.0);
    let world = camera.inv_view_proj * clip;
    return world.xyz / world.w;
}

fn water_plane_distance(direction: vec3<f32>, position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let denominator = dot(direction, normal);
    if (abs(denominator) < 0.0001) { return length(position); }
    return max(dot(position, normal) / denominator, 0.0);
}

fn water_column(behind_rel: vec3<f32>, position_rel: vec3<f32>, normal: vec3<f32>) -> f32 {
    let interface_distance = water_plane_distance(safe_direction(behind_rel), position_rel, normal);
    return clamp(length(behind_rel) - interface_distance, 0.0, 32.0);
}

// Screen-space reflection: march the reflection ray through the depth buffer.
fn trace_ssr(origin: vec3<f32>, dir: vec3<f32>, sky: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    var pos = origin;
    let screen = camera.screen.xy;
    var step = 0.6;
    for (var i = 0; i < 24; i = i + 1) {
        pos += dir * step;
        step *= 1.12;
        let clip = camera.view_proj * vec4<f32>(pos, 1.0);
        if (clip.w <= 0.0) { break; }
        let ndc = clip.xyz / clip.w;
        if (ndc.z < 0.0 || ndc.z > 1.0) { break; }
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { break; }
        let coord = vec2<i32>(clamp(uv * screen, vec2<f32>(0.0), screen - 1.0));
        let scene_d = textureLoad(scene_depth, coord, 0);
        if (scene_d < 0.9999) {
            let dz = ndc.z - scene_d;
            if (dz > 0.001 && dz < 0.05) {
                let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
                let edge_fade = smoothstep(0.0, 0.12, edge);
                let step_fade = 1.0 - smoothstep(16.0, 24.0, f32(i));
                let hit = textureSampleLevel(scene_color, scene_sampler, uv, 0.0).rgb;
                return mix(sky, hit, edge_fade * step_fade);
            }
        }
    }
    return sky;
}

fn shadow_visible(world_pos: vec3<f32>, sun: vec3<f32>) -> f32 {
    let light_dir = select(moon_direction(), sun, sun.y >= 0.0);
    let clip = camera.light_view_proj * vec4<f32>(world_pos + vec3<f32>(0.0, 0.12, 0.0), 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (ndc.z >= 1.0 || ndc.z <= 0.0) { return select(0.28, 1.0, sun.y > 0.12); }
    if (uv.x < 0.002 || uv.x > 0.998 || uv.y < 0.002 || uv.y > 0.998) { return 1.0; }
    let z = ndc.z - 0.0008;
    var lit = 0.0;
    let step_uv = 1.0 / 2048.0;
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv, z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(step_uv, 0.0), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv - vec2<f32>(step_uv, 0.0), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(0.0, step_uv), z);
    lit += textureSampleCompareLevel(shadow_tex, shadow_sampler, uv - vec2<f32>(0.0, step_uv), z);
    return lit / 5.0;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let screen_uv = input.position.xy * camera.screen.zw;
    let p = input.world_pos;
    let rel = p - camera.cam_pos.xyz;
    let sun = sun_direction();
    let day = daylight_amt(sun);
    let weather = camera.time.z;
    let clear = clear_weather_amt();
    let sky_access = smoothstep(0.28, 0.92, 1.0);

    let geometric = normalize(input.normal);
    let view = safe_direction(-rel);
    let facing = clamp(dot(view, geometric), 0.0, 1.0);
    let distance = length(rel);
    let focal_pixels = max(camera.screen.y * 0.5, 1.0);
    let footprint = distance / (focal_pixels * pow(max(facing, 0.04), 0.52));
    let dist_fade = exp(-max(distance - 18.0, 0.0) * 0.008) * (1.0 - smoothstep(130.0, 260.0, distance));
    let grazing_damp = mix(0.45, 1.0, smoothstep(0.015, 0.18, facing));
    let slope = water_ripple_slope(p.xz, camera.time.x, footprint)
        * mix(0.75, 1.0 + 0.3 * weather, sky_access) * dist_fade * grazing_damp * 1.45;
    let normal = safe_direction(geometric + vec3<f32>(slope.x, 0.0, slope.y) * geometric.y);

    // --- Underwater content (clear transmission) ---
    let original_uv = screen_uv;
    let edge = min(min(original_uv.x, 1.0 - original_uv.x), min(original_uv.y, 1.0 - original_uv.y));
    let screen_fade = smoothstep(0.002, 0.06, edge);
    let original_texel = vec2<i32>(clamp(original_uv * camera.screen.xy, vec2<f32>(0.0), camera.screen.xy - 1.0));
    let depth = textureLoad(scene_depth, original_texel, 0);
    var refracted_uv = original_uv;
    var thickness = 32.0;
    if (depth > 0.0 && depth < 1.0) {
        let behind_rel = world_from_depth(original_uv, depth) - camera.cam_pos.xyz;
        thickness = water_column(behind_rel, rel, geometric);
        let flat_ray = refract(-view, geometric, WATER_AIR_IOR_RATIO);
        let wave_ray = refract(-view, normal, WATER_AIR_IOR_RATIO);
        let refracted_uv_guess = original_uv + vec2<f32>(wave_ray.x - flat_ray.x, -(wave_ray.y - flat_ray.y)) * 0.11
            * smoothstep(0.0, 3.0, thickness) * screen_fade;
        let candidate = vec2<i32>(clamp(refracted_uv_guess * camera.screen.xy, vec2<f32>(0.0), camera.screen.xy - 1.0));
        let refracted_depth = textureLoad(scene_depth, candidate, 0);
        if (refracted_depth > 0.0 && refracted_depth < 1.0) {
            let behind2 = world_from_depth(refracted_uv_guess, refracted_depth) - camera.cam_pos.xyz;
            if (!(dot(behind2 - rel, geometric) > 0.015)) {
                refracted_uv = refracted_uv_guess;
                thickness = water_column(behind2, rel, geometric);
            }
        }
    }
    let refr_texel = vec2<i32>(clamp(refracted_uv * camera.screen.xy, vec2<f32>(0.0), camera.screen.xy - 1.0));
    var background = textureLoad(scene_color, refr_texel, 0).rgb;

    // Focused sunlight refracted through the waves: a caustic web that both
    // catches the surface highlights and, projected down onto the seabed,
    // creates the moving light network of shallow clear water.
    let surface_caustic = caustic_web(p.xz * 0.075, camera.time.x * 0.55);
    // Project the same pattern onto the submerged bed along the sun ray and
    // tint the refracted background where the focused filaments land.
    if (thickness > 0.05 && depth > 0.0 && depth < 1.0) {
        let sun_p = sun_presence_amt(sun);
        let day_caustic = day * clear * (0.25 + 0.75 * sun_p);
        let depth_b = clamp(thickness, 0.0, 64.0);
        let refract_offset = sun.xz / max(sun.y, 0.12) * depth_b;
        let cuv = (p.xz + refract_offset) * 0.055;
        let bed_caustic = caustic_web(cuv, camera.time.x * 0.55);
        let bed_atten = exp(-depth_b * 0.026);
        // White focused sunlight on the seabed. Direct sun already brightens the
        // water body, so back the projection off there and keep the full
        // strength under the mountain shadow. Only shallow beds show it (the
        // reference's deeper water is opaque green).
        let bed_shadow = shadow_visible(p, sun);
        let bed_sun_scale = mix(1.0, 0.22, bed_shadow);
        let bed_shallow = 1.0 - smoothstep(1.5, 7.0, depth_b);
        background += background * bed_caustic * bed_atten * day_caustic * 0.14 * bed_sun_scale * bed_shallow
            + vec3<f32>(0.42, 0.46, 0.40) * bed_caustic * bed_atten * day_caustic * 0.45 * bed_sun_scale * bed_shallow;
    }

    // --- Water style: 0 = forest-green lake (default), 1 = turquoise. ---
    let ws = camera.water_style.x;

    // --- Plume depth absorption + aquatic scatter ---
    // Deeper water turns opaque dark moss-green (reference look); shallow water
    // stays clear enough to see the bed tinted emerald.
    let water_absorption = mix(vec3<f32>(0.62, 0.24, 0.17), vec3<f32>(0.34, 0.095, 0.036), ws);
    let water_clarity = mix(0.55, 1.0, ws);
    let water_scatter = mix(vec3<f32>(0.042, 0.120, 0.062), vec3<f32>(0.24, 0.62, 0.78), ws);
    let water_scatter_shallow = mix(vec3<f32>(0.070, 0.20, 0.10), vec3<f32>(0.45, 0.63, 0.80), ws);
    let absorption = max(1.0 / water_clarity - 0.25, 0.0);
    let optical_depth = thickness * absorption;
    var colour = background * exp(-water_absorption * optical_depth);
    if (sky_access > 0.0) {
        let scatter_ramp = mix(0.48, 0.22, ws);
        let scatter_amount = mix(0.22, 1.0, 1.0 - exp(-scatter_ramp * optical_depth)) * sky_access;
        let water_shadow = shadow_visible(p, sun);
        let sun_shade = mix(0.35, 1.0, water_shadow);
        // Body colour with its own depth gradient: green mode is jade-green in
        // shallow water fading to near-black moss; turquoise mode is bright
        // glacial teal up top fading to deep teal.
        let shallow_tint = exp(-thickness * 0.28);
        let scatter_colour = mix(water_scatter, water_scatter_shallow, shallow_tint);
        // Neutral light: the body colour is a constant green/teal, not tinted
        // by the sun hue, so it stays the same under morning light.
        let aquatic_day = (mix(0.26, 0.32, ws) + 0.74 * sun_shade * clear)
            * vec3<f32>(1.0) * twilight_daylight_amt(sun) * day;
        let aquatic_night = mix(vec3<f32>(0.07, 0.12, 0.09), vec3<f32>(0.18, 0.28, 0.42), ws)
            * max(NIGHT_BRIGHTNESS, 0.10);
        let aquatic_light = mix(aquatic_night, aquatic_day, day);
        let volume_colour = scatter_colour * aquatic_light;
        colour = mix(colour, volume_colour, scatter_amount * mix(0.94, 0.70, ws));
    }

    // --- Reflection + glint ---
    let water_shadow = shadow_visible(p, sun);
    let reflected_direction = reflect(-view, normal);
    let above_horizon = smoothstep(-0.10, 0.14, reflected_direction.y);
    let sky = overworld_sky_dome(reflected_direction, 0.0, sun) + vec3<f32>(0.9, 0.95, 1.0) * 0.0;
    // Soft SSR of the real terrain/sky at grazing angles.
    var reflection = trace_ssr(p, reflected_direction, sky, sun);
    reflection *= 0.85;
    let fresnel = 0.03 + 0.97 * pow(1.0 - clamp(dot(view, normal), 0.0, 1.0), 4.4);
    let reflected_visibility = sky_access * above_horizon;
    // Dark glossy mirror in green mode (dimmer, slightly green) vs a brighter
    // neutral mirror in turquoise mode.
    let wet_reflection = reflection * mix(vec3<f32>(0.80, 0.90, 0.82), vec3<f32>(0.98, 0.99, 1.0), ws);
    colour = mix(colour, wet_reflection, fresnel * reflected_visibility * mix(0.72, 0.85, ws));

    // Sun / moon glint: broad forward glitter path like the reference footage,
    // where the sun-facing swell is covered in bright broken sparkles.
    let light_dir = select(moon_direction(), sun, sun.y >= 0.0);
    let alignment = max(dot(reflected_direction, light_dir), 0.0);
    let glint = (0.55 * pow(alignment, 10.0) + 0.80 * pow(alignment, 42.0)
        + 1.20 * pow(alignment, 180.0)) * dist_fade;
    let moonlight = MOONLIGHT * (0.82 * NIGHT_BRIGHTNESS * moonlight_presence_amt(sun, moon_direction()));
    let light_colour = mix(moonlight, vec3<f32>(1.0, 0.98, 0.94), sun_presence_amt(sun));
    let glint_fade = smoothstep(0.0, 0.22, facing);
    colour += light_colour * glint * sky_access * clear * glint_fade
        * max(dot(normal, light_dir), 0.0) * water_shadow * 1.5;

    // Individual white sparkles: a finer, faster ripple layer produces tiny
    // faceted mirror hits toward the sun, like the choppy glints in the clip.
    let sparkle_slope = water_ripple_slope(p.xz * 6.5 + vec2<f32>(31.7, 17.3),
        camera.time.x * 1.9, footprint * 0.28);
    let sparkle_normal = safe_direction(geometric + vec3<f32>(sparkle_slope.x, 0.0, sparkle_slope.y) * 3.4);
    let sparkle_ref = reflect(-view, sparkle_normal);
    let sparkle_align = max(dot(sparkle_ref, light_dir), 0.0);
    let sparkle = pow(sparkle_align, 46.0) * 3.0 * dist_fade
        * smoothstep(0.15, 0.55, facing);
    colour += vec3<f32>(1.08, 1.08, 1.04) * sparkle * sky_access * clear * water_shadow
        * (0.35 + 0.65 * day);

    // Surface caustic web: kept very subtle so the reference's calm, glossy
    // dark water isn't cluttered (fuller only in the mountain shadow).
    let caustic_vis = sky_access * clear * dist_fade
        * smoothstep(0.02, 0.30, facing) * (0.35 + 0.65 * sun_presence_amt(sun));
    let caustic_light = mix(vec3<f32>(0.92, 0.95, 0.98), sun_colour(sun), 0.45);
    let surf_sun_scale = mix(1.0, 0.16, water_shadow);
    colour += caustic_light * surface_caustic * caustic_vis * water_shadow * 0.10
        * (0.35 + 0.65 * day) * surf_sun_scale;

    // Underwater camera: murky forest-green haze (green mode) or grey-teal
    // (turquoise mode).
    if (camera.cam_pos.y < SEA_LEVEL + 0.9) {
        let transmission = exp(-mix(0.045, 0.032, ws) * length(rel));
        let haze_day = mix(vec3<f32>(0.030, 0.062, 0.040), vec3<f32>(0.088, 0.096, 0.098), ws);
        let haze = mix(vec3<f32>(0.002, 0.003, 0.002), haze_day, day * mix(0.65, 1.0, clear));
        colour = mix(haze, colour, transmission);
    }

    return vec4<f32>(max(colour, vec3<f32>(0.0)), 1.0);
}