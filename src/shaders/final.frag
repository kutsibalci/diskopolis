// SPDX-License-Identifier: GPL-3.0-or-later
in vec2 v_uv;
uniform sampler2D u_image;
uniform sampler2D u_glow_near;
uniform sampler2D u_glow_far;
uniform float u_bloom;
out vec4 o_color;
void main() {
    vec3 c = texture(u_image, v_uv).rgb;
    vec3 g = texture(u_glow_near, v_uv).rgb * 0.55 + texture(u_glow_far, v_uv).rgb * 0.75;
    c = 1.0 - (1.0 - c) * (1.0 - clamp(g * u_bloom, 0.0, 1.0));
    vec2 q = v_uv - 0.5;
    c *= 1.0 - dot(q, q) * 0.35;
    o_color = vec4(c, 1.0);
}
