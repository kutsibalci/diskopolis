// SPDX-License-Identifier: GPL-3.0-or-later
// A single triangle that covers the screen.
out vec2 v_uv;
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    v_uv = p * 0.5 + 0.5;
    gl_Position = vec4(p, 0.9999999, 1.0);
}
