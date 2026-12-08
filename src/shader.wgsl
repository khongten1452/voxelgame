// Voxel scene shader — wgpu/WGSL.
// Samples the Stratum 128x block atlas and its normal map, applies PBR-style
// directional lighting with normal mapping, ambient occlusion approximation and
// distance fog. The SEUS-derived GLSL post-process runs after this pass.

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) block_type: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // Flat interpolation: block_type must be exact, not interpolated, or the
    // `== 5.0` water check fails on fragments and water falls through to the
    // textured path (sampling the whole atlas -> checkerboard garbage).
    @location(2) @interpolate(flat) block_type: f32,
    @location(3) world_pos: vec3<f32>,
};

struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    // x=time, y=daylight(0..1), z=weather(0..1), w=sun angle
    time: vec4<f32>,
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniform;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
@group(0) @binding(3) var normal_tex: texture_2d<f32>;

// Must match world::SEA_LEVEL on the CPU side.
const SEA_LEVEL: f32 = 22.0;

// Smooth geometric wave displacement for the water surface. Used by the vertex
// shader to bend the (subdivided) water grid into real waves.
fn water_wave(p: vec3<f32>, time: f32) -> f32 {
    return sin(p.x * 0.6 + time * 1.4) * 0.06
         + sin(p.z * 0.8 - time * 1.1) * 0.05
         + sin((p.x + p.z) * 0.4 + time * 0.9) * 0.035;
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    var pos = input.position;
    // Displace the water surface into geometric waves.
    if (input.block_type == 5.0) {
        pos.y += water_wave(pos, camera.time.x);
    }
    out.position = camera.view_proj * vec4<f32>(pos, 1.0);
    out.normal = input.normal;
    out.uv = input.uv;
    out.block_type = input.block_type;
    out.world_pos = pos;
    return out;
}

// Build a tangent frame from the geometric normal for normal mapping.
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

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let daylight = camera.time.y;
    let weather = camera.time.z;
    // Sun direction follows the day/night cycle (matches the CPU sun_dir).
    let sun_angle = (camera.time.w) * 6.2831853;
    let sun_dir = normalize(vec3<f32>(cos(sun_angle), sin(sun_angle), 0.3));
    let dist = length(input.world_pos - camera.cam_pos.xyz);
    let fog = clamp((dist - 120.0) / 120.0, 0.0, 1.0);
    // Sky colour darkens at night and greys out in rain.
    let day_sky = vec3<f32>(0.55, 0.72, 1.0);
    let night_sky = vec3<f32>(0.02, 0.03, 0.07);
    var sky = mix(night_sky, day_sky, daylight);
    sky = mix(sky, vec3<f32>(0.45, 0.48, 0.52), weather * 0.7);

    // --- Water: geometric waves lit by their own gradient + fine ripple ---
    // Checked BEFORE the atlas sample/discard: water is procedural and has no
    // texture, and its UVs span the whole atlas (so parts would be discarded).
    if (input.block_type == 5.0) {
        let time = camera.time.x;
        let p = input.world_pos;

        // Surface normal from the gradient of the geometric wave (matches the
        // vertex displacement), plus several fine ripple octaves for sparkle.
        let dx = cos(p.x * 0.6 + time * 1.4) * 0.6 * 0.16
               + cos((p.x + p.z) * 0.4 + time * 0.9) * 0.4 * 0.09;
        let dz = cos(p.z * 0.8 - time * 1.1) * 0.8 * 0.13
               + cos((p.x + p.z) * 0.4 + time * 0.9) * 0.4 * 0.09;
        let ripple = sin(p.x * 3.7 + time * 2.6) * cos(p.z * 3.1 - time * 2.2) * 0.09
                   + sin((p.x - p.z) * 5.3 - time * 3.4) * 0.06
                   + sin(p.x * 9.1 - time * 4.7) * cos(p.z * 8.3 + time * 4.1) * 0.035;
        let wn = normalize(vec3<f32>(-(dx + ripple), 1.0, -(dz + ripple)));

        let view_dir = normalize(camera.cam_pos.xyz - p);
        let ndv = clamp(dot(wn, view_dir), 0.0, 1.0);
        // Schlick fresnel: mostly reflective at grazing, dark when looking down.
        let fresnel = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);

        // Deep water body colour (dark blue-teal). Real water is dark; the
        // brightness comes from sky reflection and sun glints, not the body.
        let deep = vec3<f32>(0.008, 0.045, 0.075);
        let shallow = vec3<f32>(0.02, 0.11, 0.15);
        var water = mix(deep, shallow, 0.3 + 0.2 * ndv);

        // Sky reflection only at grazing angles, and tinted (not pure white).
        let sky_reflect = sky * vec3<f32>(0.7, 0.82, 0.95);
        water = mix(water, sky_reflect, fresnel * 0.6);

        // Sun glints — tight, bright speculars on the ripples.
        let h = normalize(sun_dir + view_dir);
        let spec = pow(max(dot(wn, h), 0.0), 220.0);
        water += vec3<f32>(1.0, 0.95, 0.82) * spec * 3.0;
        // A broader sheen so crests catch light.
        let sheen = pow(max(dot(wn, h), 0.0), 24.0);
        water += vec3<f32>(0.3, 0.45, 0.5) * sheen * 0.35;

        // Slight ambient scatter.
        water += vec3<f32>(0.01, 0.03, 0.04) * max(dot(wn, sun_dir), 0.0);

        // Deep water is opaque (realistic for a lake/ocean) so the terraced
        // carved floor doesn't show through. The sense of depth comes from the
        // colour gradient and reflections, not from seeing the bottom.
        let alpha = 1.0;
        let fogged = mix(water, sky, fog);
        return vec4<f32>(fogged, alpha);
    }

    let tex = textureSample(atlas_tex, atlas_sampler, input.uv);
    // Alpha-tested cutout for leaves and glass: discard fully transparent
    // texels so the block silhouette shows through, but keep partial alpha.
    if (tex.a < 0.1) {
        discard;
    }
    // Glass renders mostly transparent with a faint tint; leaves keep their
    // texture alpha so gaps between leaves show the sky.
    var out_alpha = 1.0;
    if (input.block_type == 9.0) {
        // Leaves: use texture alpha for the cutout look.
        out_alpha = clamp(tex.a, 0.0, 1.0);
    } else if (input.block_type == 11.0) {
        // Glass: mostly see-through with a slight tint.
        out_alpha = 0.35;
    }

    // Normal mapping from the PBR normal atlas (reduced strength to avoid
    // the side faces going black).
    let nm = textureSample(normal_tex, atlas_sampler, input.uv).rgb * 2.0 - 1.0;
    let frame = tangent_frame(input.normal);
    let n = normalize(frame.t * nm.x * 0.4 + frame.b * nm.y * 0.4 + input.normal * (0.6 + nm.z * 0.4));

    // --- Opaque blocks: PBR-ish lighting with normal map ---
    // Hemisphere ambient (sky above, ground bounce below) so vertical faces
    // aren't black, plus a soft sun term and a fill light. Ambient and sun
    // both scale with daylight so night is genuinely dark.
    let up = clamp(input.normal.y * 0.5 + 0.5, 0.0, 1.0);
    let sky_amb = vec3<f32>(0.85, 0.92, 1.05);
    let ground_amb = vec3<f32>(0.60, 0.55, 0.48);
    let ambient_base = mix(ground_amb, sky_amb, up);
    // Night ambient is dim and blue; day ambient is bright.
    let ambient = ambient_base * mix(0.18, 1.0, daylight);

    let ndl = max(dot(n, sun_dir), 0.0);
    // Sun only lights the world when it's above the horizon.
    let sun_strength = clamp(daylight, 0.0, 1.0) * (1.0 - weather * 0.6);
    let sun = vec3<f32>(1.0, 0.96, 0.88) * ndl * 0.55 * sun_strength;

    // Cheap specular for stone-like surfaces.
    let view_dir = normalize(camera.cam_pos.xyz - input.world_pos);
    let h = normalize(sun_dir + view_dir);
    let spec = pow(max(dot(n, h), 0.0), 32.0) * 0.10 * sun_strength;

    // Grass tiles are authored as olive tint-masks; convert to luminance then
    // apply Minecraft's green biome tint to the *top* faces only.
    var albedo = tex.rgb;
    if (input.block_type == 1.0 && input.normal.y > 0.5) {
        let luma = dot(tex.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let grass_tint = vec3<f32>(0.32, 0.60, 0.24);
        albedo = mix(tex.rgb, vec3<f32>(luma) * grass_tint * 1.7, 0.85);
    }

    var color = albedo * (ambient + sun) + vec3<f32>(spec);
    color = mix(color, sky, fog);

    // Underwater: if the camera is submerged, tint everything blue-green and
    // darken with distance (a cheap water-fog). We approximate "submerged" by
    // checking whether the camera is below the sea surface and the fragment is
    // near/below it.
    let cam_below_sea = camera.cam_pos.y < f32(SEA_LEVEL) + 0.9;
    if (cam_below_sea) {
        let water_tint = vec3<f32>(0.10, 0.35, 0.45);
        let uw_fog = clamp(dist / 30.0, 0.0, 1.0);
        color = mix(color * water_tint, water_tint * 0.4, uw_fog);
    }

    return vec4<f32>(color, out_alpha);
}