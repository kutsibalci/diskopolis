// SPDX-License-Identifier: GPL-3.0-or-later
in vec3 v_world;
in vec3 v_local;
in vec3 v_normal;
in vec4 v_shadow;
flat in vec3 v_size;
flat in vec4 v_color;
flat in vec4 v_meta;

uniform mediump sampler2DShadow u_shadow;
uniform vec3 u_eye;
uniform vec3 u_sun_dir;
uniform vec3 u_sun;
uniform vec3 u_sky_light;
uniform vec3 u_ground_light;
uniform vec3 u_horizon;
uniform float u_night;     // 0 day .. 1 night
uniform float u_fog;
uniform float u_time;
uniform float u_mirror;
uniform vec3 u_pick;       // hovered id, selected id, highlighted category (-1: none)

out vec4 o_color;          // rgb + how much of it should glow

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

float sunlight() {
    vec3 p = v_shadow.xyz * 0.5 + 0.5;
    if (p.x < 0.0 || p.x > 1.0 || p.y < 0.0 || p.y > 1.0 || p.z > 1.0) return 1.0;
    p.z -= 0.0012;
    float t = 1.0 / 2048.0;
    return 0.25 * (texture(u_shadow, p + vec3(-t, -t, 0.0) * 0.7)
                 + texture(u_shadow, p + vec3( t, -t, 0.0) * 0.7)
                 + texture(u_shadow, p + vec3(-t,  t, 0.0) * 0.7)
                 + texture(u_shadow, p + vec3( t,  t, 0.0) * 0.7));
}

vec3 tone(vec3 c) {
    c *= 1.05;
    c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    return pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2));
}

void main() {
    if (u_mirror < 1e5 && v_world.y > u_mirror) discard;

    vec3 n = normalize(v_normal);
    float seed = v_meta.x;
    float kind = v_meta.y;
    vec3 tint = v_color.rgb;
    float h = v_world.y - v_color.w;
    if (u_mirror < 1e5) h = 2.0 * u_mirror - v_world.y - v_color.w;

    vec3 albedo = tint;
    vec3 light_out = vec3(0.0); // emitted light
    bool building = kind == 0.0;
    float extra = mod(v_meta.w, 100.0);
    bool faded = building && (extra > 49.0 || (u_pick.z >= 0.0 && extra != u_pick.z));
    if (faded) {
        float g = dot(tint, vec3(0.3, 0.6, 0.1));
        tint = mix(vec3(g), tint, 0.12) * 0.35;
        albedo = tint;
    }

    if (building) {
        float px = max(fwidth(v_world.x) + fwidth(v_world.z), fwidth(v_world.y));
        if (abs(v_normal.y) > 0.5) {
            // Roof: the category colour, with a parapet.
            vec2 e = min(v_local.xz, v_size.xz - v_local.xz);
            float edge = min(e.x, e.y);
            float rim = 1.0 - smoothstep(0.0, max(px, 0.07), edge - 0.05);
            albedo = tint * mix(0.62, 1.0, rim);
            light_out += tint * u_night * (0.16 + 0.9 * rim * step(0.5, v_size.y));
        } else {
            bool side = abs(v_normal.x) > 0.5;
            float along = side ? v_local.z : v_local.x;
            float width = side ? v_size.z : v_size.x;
            float columns = max(1.0, floor(width / 0.46));
            float rows = max(1.0, floor(v_size.y / 0.52));
            vec2 cell = vec2(along / width * columns, v_local.y / max(v_size.y, 1e-3) * rows);
            vec2 f = fract(cell);
            vec2 id = floor(cell) + vec2(side ? 57.0 : 0.0, 0.0) + seed * 311.0;
            float glass = step(0.17, f.x) * step(f.x, 0.83) * step(0.2, f.y) * step(f.y, 0.78);
            float blur = smoothstep(0.35, 1.1, max(fwidth(cell.x), fwidth(cell.y)));
            glass = mix(glass, 0.38, blur) * step(0.35, v_size.y);

            float awake = 0.16 + 0.34 * fract(seed * 7.13);
            float lit = mix(step(hash(id), awake), awake, blur);
            // A few windows switch on and off.
            float restless = step(0.985, hash(id + 9.7));
            lit = mix(lit, step(0.5, fract(u_time * 0.07 + hash(id + 3.1))), restless * (1.0 - blur));
            if (faded) lit *= 0.08;

            vec3 facade = mix(vec3(dot(tint, vec3(0.33))), tint, 0.72) * mix(0.72, 0.30, u_night);
            vec3 pane = mix(vec3(0.10, 0.16, 0.22), vec3(0.02, 0.03, 0.05), u_night);
            // By day the glass picks up the sky.
            vec3 view = normalize(v_world - u_eye);
            pane += u_horizon * (1.0 - u_night) * 0.35 * pow(1.0 - abs(dot(view, n)), 2.0);
            albedo = mix(facade, pane, glass * 0.9);
            float mood = hash(id + 1.7);
            vec3 bulb = mix(vec3(1.0, 0.56, 0.20), vec3(1.0, 0.78, 0.46), fract(mood * 5.0));
            bulb = mix(bulb, vec3(0.55, 0.75, 1.0), step(0.93, mood));
            bulb = mix(bulb, tint, 0.45) * mix(0.35 + 0.75 * fract(mood * 13.0), 0.7, blur);
            light_out += bulb * glass * lit * u_night;

            // Neon line under the roof.
            float neon = smoothstep(max(px, 0.05) + 0.05, 0.05, v_size.y - v_local.y);
            light_out += tint * neon * u_night * step(0.5, v_size.y) * (faded ? 0.1 : 1.0);
            // Street-level gloom.
            albedo *= mix(0.45, 1.0, smoothstep(0.0, 1.6, h));
        }
        float me = v_meta.z;
        if (me == u_pick.y) {
            // Yellow edges, and only a breath of light on the walls, so the
            // building keeps its windows and its colour.
            vec3 gap = min(v_local, v_size - v_local);
            float edge = abs(v_normal.x) > 0.5 ? min(gap.z, v_size.y - v_local.y)
                       : abs(v_normal.y) > 0.5 ? min(gap.x, gap.z)
                                               : min(gap.x, v_size.y - v_local.y);
            float px = fwidth(v_world.x) + fwidth(v_world.y) + fwidth(v_world.z);
            float line = 1.0 - smoothstep(px * 0.8, px * 1.8, edge);
            float pulse = 0.8 + 0.2 * sin(u_time * 4.0);
            light_out += vec3(1.0, 0.70, 0.12) * line * 1.6 * pulse + (tint + 0.12) * 0.13 * pulse;
        } else if (me == u_pick.x) {
            light_out += vec3(0.16) + tint * 0.28;
        }
    } else if (kind == 1.0) {
        // Pavement of a district, with a kerb.
        if (abs(v_normal.y) > 0.5) {
            vec2 e = min(v_local.xz, v_size.xz - v_local.xz);
            float px = fwidth(v_world.x) + fwidth(v_world.z);
            float kerb = 1.0 - smoothstep(0.0, max(px, 0.04), min(e.x, e.y) - 0.09);
            albedo = mix(tint, tint * 2.2 + 0.03, kerb);
            light_out += v_color.rgb * kerb * u_night * 0.55;
        }
    } else if (kind == 2.0) {
        light_out = tint * mix(0.25, 1.9, u_night);
    } else if (kind == 5.0) {
        // Cranes: painted steel with work lights.
        light_out = tint * 0.30 * u_night;
    } else if (kind == 4.0) {
        light_out = tint * (0.15 + 1.6 * step(0.55, fract(u_time * 0.6 + seed))) * mix(0.4, 1.0, u_night);
    }

    float direct = max(dot(n, u_sun_dir), 0.0);
    if (direct > 0.0 && u_mirror > 1e5) direct *= sunlight();
    vec3 ambient = mix(u_ground_light, u_sky_light, n.y * 0.5 + 0.5);
    vec3 c = albedo * (ambient + u_sun * direct);
    float glow = clamp(max(light_out.r, max(light_out.g, light_out.b)), 0.0, 1.0);
    c += light_out;

    float far = length(v_world - u_eye);
    float fog = 1.0 - exp(-pow(far * u_fog, 1.6));
    c = mix(c, u_horizon, fog);
    o_color = vec4(tone(c), glow * (1.0 - fog));
}
