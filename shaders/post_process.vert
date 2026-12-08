#version 450 core

// SEUS Renewed-style post-processing vertex shader.
// Renders a fullscreen triangle for the post-process pass.

layout(location = 0) out vec2 vUV;

void main() {
    // Fullscreen triangle: vertices at (-1,-1), (3,-1), (-1,3)
    const vec2 positions[3] = vec2[3](
        vec2(-1.0, -1.0),
        vec2(3.0, -1.0),
        vec2(-1.0, 3.0)
    );
    vec2 pos = positions[gl_VertexIndex];
    vUV = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}
