// SPDX-License-Identifier: GPL-3.0-or-later
in vec2 v_uv;
uniform sampler2D u_image;
uniform vec2 u_step;
uniform float u_extract; // 1: keep only what glows
out vec4 o_color;
vec3 at(vec2 uv) {
    vec4 c = texture(u_image, uv);
    return u_extract > 0.5 ? c.rgb * c.a : c.rgb;
}
void main() {
    vec3 c = at(v_uv) * 0.227;
    c += (at(v_uv + u_step * 1.385) + at(v_uv - u_step * 1.385)) * 0.316;
    c += (at(v_uv + u_step * 3.231) + at(v_uv - u_step * 3.231)) * 0.0703;
    o_color = vec4(c, 1.0);
}
