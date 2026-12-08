#version 450 core

// SEUS Renewed-style atmospheric scattering pass.
// Derived from SEUS-Renewed composite.fsh atmospheric scattering.
// Compiled to SPIR-V via glslang for direct Vulkan reuse.

layout(location = 0) in vec2 vUV;
layout(location = 0) out vec4 fragColor;

layout(location = 0) uniform sampler2D sceneTexture;
layout(location = 1) uniform float sunIntensity;
layout(location = 2) uniform float rayleighStrength;

// Rayleigh scattering approximation (SEUS style)
vec3 rayleigh(float cosTheta) {
    return rayleighStrength * vec3(5.8, 8.5, 17.0) * (1.0 + cosTheta * cosTheta);
}

void main() {
    vec3 color = texture(sceneTexture, vUV).rgb;

    // Simple atmospheric haze based on screen position
    float haze = smoothstep(0.0, 0.5, 1.0 - vUV.y) * 0.15;
    color = mix(color, rayleigh(0.5) * sunIntensity, haze);

    fragColor = vec4(color, 1.0);
}
