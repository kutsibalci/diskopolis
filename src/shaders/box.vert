// SPDX-License-Identifier: GPL-3.0-or-later
// One unit cube, drawn once per instance.
in vec3 a_pos;
in vec3 a_normal;
in vec3 i_min;
in vec3 i_size;
in vec4 i_color; // rgb, y of the building's foot
in vec4 i_meta;  // seed, kind, id, category (+50: dimmed, +100: being demolished)

uniform mat4 u_view_proj;
uniform mat4 u_light;
uniform float u_mirror; // water level to mirror at, or a huge number for "off"
uniform float u_grow;
uniform float u_sink;    // 0..1

out vec3 v_world;
out vec3 v_local;
out vec3 v_normal;
out vec4 v_shadow;
flat out vec3 v_size;
flat out vec4 v_color;
flat out vec4 v_meta;

void main() {
    vec3 lo = i_min;
    vec3 size = i_size;
    float kind = i_meta.y;
    if (kind == 0.0 || kind >= 3.0) {
        // Buildings rise in a wave from the middle of town.
        float start = length(lo.xz + size.xz * 0.5) / 70.0;
        float g = clamp(u_grow * 2.0 - start, 0.0, 1.0);
        g = 1.0 - pow(1.0 - g, 3.0);
        if (i_meta.w > 99.0) g *= 1.0 - u_sink;
        lo.y = i_color.w + (lo.y - i_color.w) * g;
        size.y *= g;
    }
    vec3 world = lo + a_pos * size;
    v_local = a_pos * size;
    v_size = size;
    v_color = i_color;
    v_meta = i_meta;
    v_normal = a_normal;
    v_shadow = u_light * vec4(world, 1.0);
    if (u_mirror < 1e5) {
        world.y = 2.0 * u_mirror - world.y;
        v_normal.y = -v_normal.y;
    }
    v_world = world;
    gl_Position = u_view_proj * vec4(world, 1.0);
}
