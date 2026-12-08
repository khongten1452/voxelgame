#version 450 core

// SEUS Renewed-style final composite pass.
// Derived from SEUS-Renewed final.fsh: bloom, ACES tonemapping, filmic colour
// grading, vignette and subtle chromatic aberration. Compiled to SPIR-V via
// glslang for direct Vulkan/wgpu reuse.

layout(location = 0) in vec2 vUV;
layout(location = 0) out vec4 fragColor;

layout(set = 0, binding = 0) uniform texture2D sceneTexture;
layout(set = 0, binding = 1) uniform sampler sceneSampler;
layout(set = 0, binding = 2) uniform PostUniforms {
    float exposure;
    float gamma;
    float saturation;
} params;

// ACES filmic tonemapping (from SEUS final.fsh).
vec3 acesApprox(vec3 color) {
    const float a = 2.51;
    const float b = 0.03;
    const float c = 2.43;
    const float d = 0.59;
    const float e = 0.14;
    return clamp((color * (a * color + b)) / (color * (c * color + d) + e), 0.0, 1.0);
}

// Cheap 9-tap bloom: bright-pass + blur, added back for the SEUS glow.
vec3 bloom(vec2 uv) {
    vec3 sum = vec3(0.0);
    float radius = 2.0 / 720.0;
    for (int x = -1; x <= 1; ++x) {
        for (int y = -1; y <= 1; ++y) {
            vec2 off = vec2(float(x), float(y)) * radius;
            vec3 s = texture(sampler2D(sceneTexture, sceneSampler), uv + off).rgb;
            // Bright-pass: only the highlights bloom.
            float luma = dot(s, vec3(0.2126, 0.7152, 0.0722));
            sum += s * smoothstep(0.6, 1.0, luma);
        }
    }
    return sum / 9.0;
}

void main() {
    // Chromatic aberration: sample R/G/B at slightly different offsets.
    vec2 dir = vUV - vec2(0.5);
    float ca = 0.0012;
    vec3 color;
    color.r = texture(sampler2D(sceneTexture, sceneSampler), vUV + dir * ca).r;
    color.g = texture(sampler2D(sceneTexture, sceneSampler), vUV).g;
    color.b = texture(sampler2D(sceneTexture, sceneSampler), vUV - dir * ca).b;

    // SEUS bloom (subtle).
    color += bloom(vUV) * 0.18;

    // Exposure.
    color *= params.exposure;

    // Filmic tonemapping.
    color = acesApprox(color);

    // NOTE: the scene texture and the surface are both sRGB, so sampling
    // already decoded to linear and the surface re-encodes on write. Applying
    // gamma here would double-correct, so we skip it.

    // Gentle colour grading: cool shadows, neutral highlights.
    float luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    vec3 shadows = vec3(0.96, 0.99, 1.04);
    vec3 highlights = vec3(1.02, 1.0, 0.98);
    color *= mix(shadows, highlights, smoothstep(0.2, 0.8, luma));

    // Saturation.
    luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    color = mix(vec3(luma), color, params.saturation);

    // Mild contrast S-curve.
    color = clamp((color - 0.5) * 1.05 + 0.5, 0.0, 1.0);

    // Vignette.
    float vig = smoothstep(0.9, 0.4, length(dir));
    color *= mix(0.82, 1.0, vig);

    fragColor = vec4(color, 1.0);
}