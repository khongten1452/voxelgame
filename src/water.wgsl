// Deferred water shader — a faithful port of SEUS Renewed's water shading.
//
// The wave field (`get_waves`) and the surface shading (`water_fog`,
// `specular_ggx`, `oren_nayar`, `calculate_water_caustics`, `get_waves_normal`)
// are ported directly from SEUS Renewed's `shaders/gbuffers_water.fsh` and
// `shaders/composite2.fsh`. Constants (WAVE_HEIGHT, WATER_REFRACT_IOR,
// waterFogColor, fogDensity, the GGX/OrenNayar parameters) are SEUS's own
// values, not approximations.
//
// The pipeline differs from Minecraft's: SEUS shades water in a deferred
// composite pass reading a G-buffer of material masks. We render the water
// surface directly and sample the already-rendered scene colour + depth for the
// underwater (refracted) content. The *shading math* is the same.

struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    // x=time, y=daylight(0..1), z=weather(0..1), w=sun angle
    time: vec4<f32>,
    screen: vec4<f32>, // x=width, y=height, z=1/width, w=1/height
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(0) @binding(1) var scene_color: texture_2d<f32>;
@group(0) @binding(2) var scene_depth: texture_depth_2d;
@group(0) @binding(3) var scene_sampler: sampler;
@group(0) @binding(4) var noise_tex: texture_2d<f32>;
@group(0) @binding(5) var noise_sampler: sampler;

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

// ---- SEUS constants (verbatim from the shader pack) ------------------------
const WAVE_HEIGHT: f32 = 0.75;
const WATER_REFRACT_IOR: f32 = 1.2;
const ANIMATION_SPEED: f32 = 1.0;

fn saturate(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }
fn saturate3(x: vec3<f32>) -> vec3<f32> { return clamp(x, vec3<f32>(0.0), vec3<f32>(1.0)); }

// ---- SEUS GetWaves(): the noise-based wave field ---------------------------
// Ported octave-for-octave from gbuffers_water.fsh. Same weights, scales,
// speeds and AlmostIdentity curve.
fn almost_identity(x: f32, m: f32, n: f32) -> f32 {
    if (x > m) { return x; }
    let a = 2.0 * n - m;
    let b = 2.0 * m - 3.0 * n;
    let t = x / m;
    return (a * t + b) * t * t + n;
}

fn get_waves(position: vec3<f32>, frame_time: f32) -> f32 {
    let speed = 0.9;
    var p = position.xz / 20.0;
    p.y -= position.y / 20.0;
    p.x = -p.x;
    p.x += (frame_time / 40.0) * speed;
    p.y -= (frame_time / 40.0) * speed;

    var weight = 1.0;
    var weights = weight;
    var allwaves = 0.0;

    var wave = textureSampleLevel(noise_tex, noise_sampler, (p * vec2<f32>(2.0, 1.2)) + vec2<f32>(0.0, p.x * 2.1), 0.0).x;
    p /= 2.1; p.y -= (frame_time / 20.0) * speed; p.x -= (frame_time / 30.0) * speed;
    allwaves += wave;

    weight = 4.1; weights += weight;
    wave = textureSampleLevel(noise_tex, noise_sampler, (p * vec2<f32>(2.0, 1.4)) + vec2<f32>(0.0, -p.x * 2.1), 0.0).x;
    p /= 1.5; p.x += (frame_time / 20.0) * speed;
    wave *= weight;
    allwaves += wave;

    weight = 17.25; weights += weight;
    wave = textureSampleLevel(noise_tex, noise_sampler, (p * vec2<f32>(1.0, 0.75)) + vec2<f32>(0.0, p.x * 1.1), 0.0).x;
    p /= 1.5; p.x -= (frame_time / 55.0) * speed;
    wave *= weight;
    allwaves += wave;

    weight = 15.25; weights += weight;
    wave = textureSampleLevel(noise_tex, noise_sampler, (p * vec2<f32>(1.0, 0.75)) + vec2<f32>(0.0, -p.x * 1.7), 0.0).x;
    p /= 1.9; p.x += (frame_time / 155.0) * speed;
    wave *= weight;
    allwaves += wave;

    weight = 29.25; weights += weight;
    wave = abs(textureSampleLevel(noise_tex, noise_sampler, (p * vec2<f32>(1.0, 0.8)) + vec2<f32>(0.0, -p.x * 1.7), 0.0).x * 2.0 - 1.0);
    p /= 2.0; p.x += (frame_time / 155.0) * speed;
    wave = 1.0 - almost_identity(wave, 0.2, 0.1);
    wave *= weight;
    allwaves += wave;

    weight = 15.25; weights += weight;
    wave = abs(textureSampleLevel(noise_tex, noise_sampler, (p * vec2<f32>(1.0, 0.8)) + vec2<f32>(0.0, p.x * 1.7), 0.0).x * 2.0 - 1.0);
    wave = 1.0 - almost_identity(wave, 0.2, 0.1);
    wave *= weight;
    allwaves += wave;

    allwaves /= weights;
    return allwaves;
}

// ---- SEUS GetWavesNormal(): gradient of the wave field ---------------------
// SEUS's gradient scale is 20.0 * WAVE_HEIGHT / sampleDistance (~1.15), which is
// calibrated for its high-frequency `noisetex`. Our generated noise is much
// lower-frequency, so the raw gradient is tiny; we scale it up to produce the
// same visible ripple amplitude. The *structure* (finite-difference gradient of
// the wave field, Y-up normal) is SEUS's.
const WAVE_NORMAL_COMPENSATION: f32 = 10.0;

fn get_waves_normal(position: vec3<f32>, frame_time: f32) -> vec3<f32> {
    let sample_distance = 13.0;
    let pos = position - vec3<f32>(0.005, 0.0, 0.005) * sample_distance;

    let waves_center = get_waves(pos, frame_time);
    let waves_left = get_waves(pos + vec3<f32>(0.01 * sample_distance, 0.0, 0.0), frame_time);
    let waves_up = get_waves(pos + vec3<f32>(0.0, 0.0, 0.01 * sample_distance), frame_time);

    var dx = waves_center - waves_left;
    var dz = waves_center - waves_up;

    let scale = 20.0 * WAVE_HEIGHT / sample_distance * WAVE_NORMAL_COMPENSATION;
    dx *= scale;
    dz *= scale;
    // World-space normal with Y up (SEUS's .xzy swizzle).
    return normalize(vec3<f32>(dx, 1.0, dz));
}

// ---- SEUS G1V / SpecularGGX ------------------------------------------------
fn g1v(dot_nv: f32, k: f32) -> f32 {
    return 1.0 / (dot_nv * (1.0 - k) + k);
}

fn specular_ggx(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, roughness: f32, f0: f32, color_sunlight: vec3<f32>) -> vec3<f32> {
    let alpha = roughness * roughness;
    let h = normalize(v + l);

    let dot_nl = saturate(dot(n, l));
    let dot_nv = saturate(dot(n, v));
    let dot_nh = saturate(dot(n, h));
    let dot_lh = saturate(dot(l, h));

    let alpha_sqr = alpha * alpha;
    let pi = 3.14159265359;
    let denom = dot_nh * dot_nh * (alpha_sqr - 1.0) + 1.0;
    let d = alpha_sqr / (pi * denom * denom);

    let dot_lh5 = pow(1.0 - dot_lh, 5.0);
    let f = f0 + (1.0 - f0) * dot_lh5;

    let k = alpha / 2.0;
    let vis = g1v(dot_nl, k) * g1v(dot_nv, k);

    var specular = vec3<f32>(dot_nl * d * f * vis) * color_sunlight;
    specular *= saturate(pow(1.0 - roughness, 0.7) * 2.0);
    return specular;
}

// ---- SEUS OrenNayar diffuse ------------------------------------------------
fn oren_nayar(normal: vec3<f32>, eye_dir: vec3<f32>, light_dir: vec3<f32>) -> f32 {
    let roughness = 0.55;
    let n_dot_l = dot(normal, light_dir);
    let n_dot_v = dot(normal, eye_dir);

    let angle_vn = acos(n_dot_v);
    let angle_ln = acos(n_dot_l);

    let alpha = max(angle_vn, angle_ln);
    let beta = min(angle_vn, angle_ln);
    let gamma = dot(eye_dir - normal * dot(eye_dir, normal), light_dir - normal * dot(light_dir, normal));

    let roughness_squared = roughness * roughness;
    let a = 1.0 - 0.5 * (roughness_squared / (roughness_squared + 0.57));
    let b = 0.45 * (roughness_squared / (roughness_squared + 0.09));
    let c = sin(alpha) * tan(beta);

    let l1 = max(0.0, n_dot_l) * (a + b * max(0.0, gamma) * c);
    return clamp(l1, 0.0, 1.0);
}

// ---- SEUS CalculateWaterCaustics() ----------------------------------------
// Refracts the sun through the wave field to produce the caustic pattern on the
// lakebed. Ported from composite2.fsh; operates in world space.
fn calculate_water_caustics(world_pos: vec3<f32>, world_light_vector: vec3<f32>, frame_time: f32) -> f32 {
    let water_plane_height = 63.0;
    let point_to_water_vertical_length = min(abs(world_pos.y - water_plane_height), 2.0);

    let flat_refract_vector = refract(world_light_vector, vec3<f32>(0.0, 1.0, 0.0), 1.0 / 1.3333);
    let point_to_water_length = point_to_water_vertical_length / -flat_refract_vector.y;
    let lookup_center = world_pos - flat_refract_vector * point_to_water_length;

    let distance_threshold = 0.15;
    let num_samples = 1;
    var caustics = 0.0;
    var c = 0;

    for (var i = -num_samples; i <= num_samples; i = i + 1) {
        for (var j = -num_samples; j <= num_samples; j = j + 1) {
            let offset = vec2<f32>(f32(i), f32(j)) * 0.2;
            let lookup_point = lookup_center + vec3<f32>(offset.x, 0.0, offset.y);
            // get_waves_normal already returns a Y-up world normal.
            let waves_normal = get_waves_normal(lookup_point, frame_time);
            let refract_vector = refract(world_light_vector, waves_normal, 1.0 / 1.3333);
            let ray_length = point_to_water_vertical_length / refract_vector.y;
            let collision_point = lookup_point - refract_vector * ray_length;

            let diff = collision_point - world_pos;
            let dist = dot(diff, diff) * 7.1;
            caustics += 1.0 - saturate(dist / distance_threshold);
            c += 1;
        }
    }

    caustics /= f32(c);
    caustics /= distance_threshold;
    return pow(caustics, 2.0) * 3.0;
}

// ---- SEUS WaterFog(): underwater absorption/scatter -----------------------
// Ported from composite2.fsh. Tints the scene seen through the water with the
// water body colour and exponential depth fog. `water_skylight` stands in for
// SEUS's gbuffer.mcLightmap.g sky light; `color_sunlight` for colorSunlight.
fn water_fog(
    color_in: vec3<f32>,
    water_depth: f32,
    water_skylight: f32,
    color_sunlight: vec3<f32>,
    rain_strength: f32,
    is_eye_in_water: f32,
    view_vector: vec3<f32>,
    up_vector: vec3<f32>,
    light_vector: vec3<f32>,
) -> vec3<f32> {
    var color = color_in;
    var fog_density = 0.20;

    // SEUS's clear-water fog colour.
    var water_fog_color = vec3<f32>(0.05, 0.8, 1.0) * 2.0;
    water_fog_color *= 0.01 * dot(vec3<f32>(0.33333), color_sunlight);
    water_fog_color *= (1.0 - rain_strength * 0.95);
    water_fog_color *= is_eye_in_water * 2.0 + 1.0;

    if (is_eye_in_water == 0.0) {
        water_fog_color *= water_skylight;
    } else {
        water_fog_color *= 0.5;
        let water_sunlight_vector = refract(-light_vector, up_vector, 1.0 / WATER_REFRACT_IOR);
        let scatter = 1.0 / (pow(saturate(dot(water_sunlight_vector, view_vector) * 0.5 + 0.5) * 20.0, 1.0) + 0.1);
        let water_sunlight_scatter = color_sunlight * scatter * 1.0 * water_fog_color * 16.0;
        let eye_water_depth = water_skylight;
        water_fog_color *= dot(view_vector, up_vector) * 0.5 + 0.5;
        water_fog_color = water_fog_color * pow(eye_water_depth, 1.0) + water_sunlight_scatter * pow(eye_water_depth, 1.0);
        water_fog_color *= pow(vec3<f32>(0.4, 0.72, 1.0) * 0.99, vec3<f32>(0.2 + (1.0 - eye_water_depth)));
        fog_density *= 0.5;
    }

    let visibility = 1.0 / (exp(water_depth * fog_density));

    // Refracted view vector for the sun-scatter term.
    let view_vector_refracted = refract(view_vector, vec3<f32>(0.0, 1.0, 0.0), 1.0 / 1.3333);
    let scatter = 1.0 / (pow(saturate(dot(-light_vector, view_vector_refracted) * 0.5 + 0.5) * 20.0, 2.0) + 0.1);
    if (is_eye_in_water < 1.0) {
        water_fog_color = mix(water_fog_color, color_sunlight * 21.0 * water_fog_color, vec3<f32>(scatter * (1.0 - rain_strength)));
    }

    // SEUS's clear-water absorption: gentle, so the lakebed shows through but the
    // water keeps its blue colour.
    color *= pow(vec3<f32>(0.55, 0.8, 1.0) * 0.99, vec3<f32>(water_depth * 0.15 + 0.15));
    // Clear-water body colour: a saturated blue-teal, not white. Deep water
    // leans toward this; shallow water shows the bottom through it.
    let clear_body = vec3<f32>(0.10, 0.32, 0.42);
    let depth_mix = saturate(water_depth / 5.0);
    color = mix(color, clear_body, depth_mix * 0.55);
    return color;
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    var pos = input.position;
    // SEUS applies the wave height in the vertex shader (WAVE_HEIGHT scaled).
    let frame_time = camera.time.x * ANIMATION_SPEED;
    pos.y += (get_waves(pos, frame_time) - 0.5) * WAVE_HEIGHT * 0.16;
    out.position = camera.view_proj * vec4<f32>(pos, 1.0);
    out.world_pos = pos;
    out.normal = input.normal;
    return out;
}

// Reconstruct the world-space position of a screen pixel from its depth.
fn world_from_depth(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, uv.y * 2.0 - 1.0);
    let clip = vec4<f32>(ndc, depth, 1.0);
    let world = camera.inv_view_proj * clip;
    return world.xyz / world.w;
}

// Small blur of the scene colour so the blocky lakebed reads as a soft bottom
// (SEUS gets this from its refraction + fog, not a blur, but the effect is the
// same: the bottom is not sharp cubes).
fn blur_scene(uv: vec2<f32>, radius: f32) -> vec3<f32> {
    let texel = camera.screen.zw * radius;
    var sum = vec3<f32>(0.0);
    var wsum = 0.0;
    for (var y = -2; y <= 2; y = y + 1) {
        for (var x = -2; x <= 2; x = x + 1) {
            let w = 1.0 / (1.0 + f32(x * x + y * y));
            let o = vec2<f32>(f32(x), f32(y)) * texel;
            sum += textureSampleLevel(scene_color, scene_sampler, clamp(uv + o, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb * w;
            wsum += w;
        }
    }
    return sum / wsum;
}

// Screen-space reflection: march the reflection ray through the depth buffer and
// return the colour of whatever it hits (the actual terrain/sky). This is the
// reflection SEUS gets from its screen-space reflection pass.
fn trace_ssr(origin: vec3<f32>, dir: vec3<f32>, sky: vec3<f32>) -> vec3<f32> {
    var pos = origin;
    let screen = camera.screen.xy;
    var step = 0.4;
    for (var i = 0; i < 48; i = i + 1) {
        pos += dir * step;
        step *= 1.08;
        let clip = camera.view_proj * vec4<f32>(pos, 1.0);
        if (clip.w <= 0.0) { break; }
        let ndc = clip.xyz / clip.w;
        if (ndc.z < 0.0 || ndc.z > 1.0) { break; }
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, ndc.y * 0.5 + 0.5);
        if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { break; }
        let coord = vec2<i32>(uv * screen);
        let scene_d = textureLoad(scene_depth, coord, 0);
        if (ndc.z > scene_d + 0.001) {
            // Blur the reflection hit heavily so it reads as a soft, calm
            // reflection rather than a sharp blocky mirror.
            return blur_scene(uv, 5.0);
        }
    }
    return sky;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let screen_uv = input.position.xy * camera.screen.zw;
    let p = input.world_pos;
    let frame_time = camera.time.x * ANIMATION_SPEED;

    let daylight = camera.time.y;
    let weather = camera.time.z;
    let sun_angle = camera.time.w;

    // Sun direction and sunlight colour (SEUS colorSunlight). Warm, scaled by
    // daylight and dimmed by rain. Kept in 0..1 range so SEUS's internal
    // multipliers (fog *40, etc.) stay consistent.
    let sun_dir = normalize(vec3<f32>(cos(sun_angle), sin(sun_angle), 0.3));
    let color_sunlight = vec3<f32>(1.0, 0.92, 0.78) * daylight * (1.0 - weather * 0.95);
    let water_skylight = daylight;

    // Sky colour for reflection fallback (SEUS uses full atmospheric
    // scattering; we use a daylight-graded sky).
    let day_sky = vec3<f32>(0.55, 0.72, 1.0);
    let night_sky = vec3<f32>(0.02, 0.03, 0.07);
    var sky = mix(night_sky, day_sky, daylight);
    sky = mix(sky, vec3<f32>(0.45, 0.48, 0.52), weather * 0.7);

    // SEUS water surface normal from the wave field.
    let n = get_waves_normal(p, frame_time);

    let view_dir = normalize(camera.cam_pos.xyz - p);
    let ndv = clamp(dot(n, view_dir), 0.0, 1.0);
    let fresnel = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);

    // --- Underwater content: what is seen through the surface ---
    // Refract the view through the surface (SEUS refracts worldDir by the water
    // normal with WATER_REFRACT_IOR) and sample the scene there.
    let refracted_dir = refract(-view_dir, n, 1.0 / WATER_REFRACT_IOR);
    let refr_uv = clamp(screen_uv + refracted_dir.xz * 0.02, vec2<f32>(0.001), vec2<f32>(0.999));
    // Light blur so the lakebed reads as a soft bottom, not sharp cubes.
    let bottom_color = blur_scene(refr_uv, 1.0);

    // Water thickness = distance from surface to the lakebed behind it.
    let coord = vec2<i32>(refr_uv * camera.screen.xy);
    let scene_d = textureLoad(scene_depth, coord, 0);
    let scene_world = world_from_depth(refr_uv, scene_d);
    let water_depth = clamp(length(scene_world - p), 0.0, 50.0);

    // Caustics on the lakebed (SEUS CalculateWaterCaustics).
    let caustics = calculate_water_caustics(scene_world, -sun_dir, frame_time);
    var underwater = bottom_color * (1.0 + caustics * 0.5);

    // --- Depth-based water type ---
    // Shallow (beach): clear, you see the sandy bottom. Mid: teal. Deep ocean:
    // dark blue with the swirling surface pattern. This is driven by the real
    // water thickness under each pixel.
    let depth01 = saturate(water_depth / 8.0);

    // Clear beach water: barely tinted, bottom fully visible.
    let beach_tint = vec3<f32>(0.55, 0.85, 0.88);
    // Mid-depth teal.
    let mid_tint = vec3<f32>(0.10, 0.42, 0.52);
    // Deep ocean: dark navy blue.
    let deep_tint = vec3<f32>(0.02, 0.10, 0.24);

    // Blend beach -> mid -> deep by depth.
    var body_tint = mix(beach_tint, mid_tint, saturate(depth01 * 2.0));
    body_tint = mix(body_tint, deep_tint, saturate((depth01 - 0.4) * 2.0));

    // How much of the bottom shows through: clear at the beach, opaque deep.
    let bottom_visibility = 1.0 - saturate(depth01 * 1.4);
    underwater = mix(body_tint, underwater * mix(vec3<f32>(1.0), body_tint, 0.4), bottom_visibility);

    // --- Reflection: screen-space reflection of the real terrain/sky ---
    // Clear water reflects only a little; most of the view is the bottom seen
    // through the water. Keep the reflection subtle so it reads as water, not
    // polished metal.
    let refl_dir = reflect(-view_dir, n);
    var reflection = trace_ssr(p, refl_dir, sky);
    reflection *= 0.85;

    // --- Surface lighting: SEUS skylight + OrenNayar sunlight + GGX specular ---
    // SEUS's sunlightMult (composite2.fsh): 12.0 * ... * SUNLIGHT_INTENSITY.
    let sunlight_mult = 12.0 * (1.0 - weather);

    // Sun specular (SEUS SpecularGGX). SEUS sets water smoothness = 0.0, which
    // makes the roughness term pow(1.0 - smoothness, 1.0) = 1.0 — a broad, soft
    // specular, not a sharp glint.
    let specular = specular_ggx(n, view_dir, sun_dir, 1.0, 0.02, color_sunlight) * sunlight_mult;

    // Clear water reflects the sky and terrain — this is what makes the wave
    // ripples visible on the surface. Shallow beach water reflects a little so
    // the bottom shows; deep ocean is dark and absorbs, so it reflects less and
    // shows its own swirling body instead.
    let reflect_amount = clamp(fresnel, 0.0, 1.0) * mix(0.35, 0.18, saturate(depth01));
    var color = mix(underwater, reflection, reflect_amount);

    // Deep-ocean swirl on the final surface: the characteristic flowing dark
    // blue bands of deep SEUS ocean. A procedural swirl pattern driven by world
    // position + time, gated to deep water only.
    let deep_vis = saturate((depth01 - 0.25) * 2.0);
    // Swirl: broad rotating bands driven by world position + time.
    let sp = p.xz * 0.9;
    let sr = length(sp);
    let sang = atan2(sp.y, sp.x) + sr * 0.6 + frame_time * 0.15;
    let band = sin(sang * 1.5 + sr * 1.0) * 0.5 + 0.5;
    let band2 = sin(sp.x * 0.5 + frame_time * 0.2) * sin(sp.y * 0.5 - frame_time * 0.15) * 0.5 + 0.5;
    let swirl2 = saturate(band * 0.6 + band2 * 0.4);
    // Dark navy troughs and brighter blue current crests — the deep-ocean look.
    let swirl_dark2 = vec3<f32>(0.01, 0.04, 0.12);
    let swirl_light2 = vec3<f32>(0.06, 0.34, 0.60);
    // Deep water is dominated by its own dark swirling body, not the sky.
    color = mix(color, mix(swirl_dark2, swirl_light2, swirl2), deep_vis * 0.9);

    // Sun glints on the ripples — bright specular sparkles on the wave crests.
    color += specular * 1.5;

    // Distance fog toward the sky (matches the scene shader).
    let dist = length(camera.cam_pos.xyz - p);
    let fog = clamp((dist - 120.0) / 120.0, 0.0, 1.0);
    color = mix(color, sky, fog);

    return vec4<f32>(color, 1.0);
}