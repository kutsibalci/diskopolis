// SPDX-License-Identifier: GPL-3.0-or-later
// Sky above the horizon, water below it. The water is blended over the
// mirrored city that was drawn first, so alpha means "how opaque".
in vec2 v_uv;
uniform mat4 u_inverse;
uniform mat4 u_view_proj;
uniform vec3 u_eye;
uniform vec3 u_sun_dir;
uniform vec3 u_sun;
uniform vec3 u_sky_top;
uniform vec3 u_horizon;
uniform vec3 u_water;
uniform float u_night;
uniform float u_fog;
uniform float u_time;
uniform float u_level;
uniform float u_pass; // 0: sky, 1: water
out vec4 o_color;

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
float noise(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x),
               mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
vec3 tone(vec3 c) {
    c *= 1.05;
    c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    return pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2));
}
vec3 sky(vec3 d) {
    float up = max(d.y, 0.0);
    vec3 c = mix(u_horizon, u_sky_top, 1.0 - exp(-up * 4.5));
    float s = max(dot(d, u_sun_dir), 0.0);
    c += u_sun * (pow(s, 24.0) * 0.10 + pow(s, 900.0) * 2.0);
    return c;
}
void main() {
    vec4 far = u_inverse * vec4(v_uv * 2.0 - 1.0, 1.0, 1.0);
    vec3 d = normalize(far.xyz / far.w - u_eye);
    if (u_pass < 0.5) {
        vec3 c = sky(d);
        // Stars live on a grid around the dome.
        if (d.y > 0.02 && u_night > 0.3) {
            vec2 g = vec2(atan(d.z, d.x) * 90.0, d.y * 130.0);
            vec2 cell = floor(g);
            float r = hash(cell);
            float dist = length(fract(g) - 0.5);
            float tw = 0.7 + 0.3 * sin(u_time * 1.5 + r * 90.0);
            c += vec3(0.8, 0.88, 1.0) * step(0.982, r) * smoothstep(0.22, 0.0, dist) * tw
                 * u_night * smoothstep(0.02, 0.3, d.y) * 0.8;
        }
        o_color = vec4(tone(c), 0.0);
        gl_FragDepth = 1.0;
        return;
    }
    if (d.y >= -1e-4) discard;
    float t = (u_level - u_eye.y) / d.y;
    if (t <= 0.0) discard;
    vec3 p = u_eye + d * t;
    vec4 clip = u_view_proj * vec4(p, 1.0);
    gl_FragDepth = clamp(clip.z / clip.w * 0.5 + 0.5, 0.0, 1.0);

    float calm = exp(-t * 0.010);
    vec2 q = p.xz * 0.8;
    float a = noise(q + vec2(u_time * 0.25, u_time * 0.1));
    float b = noise(q * 2.3 - vec2(u_time * 0.2, u_time * 0.31));
    vec3 n = normalize(vec3((a - 0.5) * 0.10 * calm, 1.0, (b - 0.5) * 0.10 * calm));
    float facing = max(dot(n, -d), 0.0);
    float fresnel = 0.04 + 0.96 * pow(1.0 - facing, 5.0);
    vec3 r = reflect(d, n);
    r.y = abs(r.y);
    vec3 c = mix(u_water, sky(r), fresnel);
    float fog = 1.0 - exp(-pow(t * u_fog, 1.6));
    c = mix(c, u_horizon, fog);
    // Streaks: ripples hide and reveal the reflection.
    float opaque = mix(0.86, 0.30, sqrt(fresnel)) + (a * b - 0.25) * 0.55 * calm;
    opaque = mix(clamp(opaque, 0.25, 0.95), 1.0, fog);
    o_color = vec4(tone(c) * opaque, opaque);
}
