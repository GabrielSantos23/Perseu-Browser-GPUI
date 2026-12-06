// A theme change carried across the window by a distortion wave: Ask's kit/theme_swipe, from Libraries.dev's
// Distortion Waves (DistortionWavesKit, https://github.com/Jakubantalik/Libraries.dev, MIT,
// Copyright (c) 2026 Jakub Antalik), ported from its WGSL to GLSL, maths and palette as they are. The notice:
//
//   Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
//   documentation files (the "Software"), to deal in the Software without restriction, including without limitation
//   the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
//   permit persons to whom the Software is furnished to do so, subject to the following conditions: The above
//   copyright notice and this permission notice shall be included in all copies or substantial portions of the
//   Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
//   LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
//   SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
//   OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
//   DEALINGS IN THE SOFTWARE.
//
// Parameters as Ask's: u_params[0] the progress (linear), the front's way (eased) and the two wipes (eased);
// [1].xy the origin in points (x below 0: the left edge's middle), [1].zw half the control's size; [2].xyz the new
// theme's accent in OKLab, [2].w the hole's corner radius; [3] the hole's box (no hole here: the pages are windows
// of their own over this one). The picture is u_tex, the window as it last showed, gamma-encoded, opaque.

uniform sampler2D u_tex;
uniform vec4 u_params[4];
uniform vec2 u_size;     // the window in points
uniform float u_ppp;     // pixels per point
uniform vec2 u_screen;   // the framebuffer in pixels

out vec4 f_color;

const float DW_ANTICIPATION = 0.0;
const float DW_TRAVEL = 2.28;
const float DW_INHALE = 56.0;
const float DW_GATHER_GLOW = 0.33;
const float DW_AMPLITUDE = 34.0;
const float DW_LENS = 150.0;
const float DW_ABERRATION = 0.78;
const float DW_SWELL = 22.0;
const float DW_BLUR = 18.0;
const float DW_BLUR_AHEAD = 90.0;
const float DW_BLUR_BEHIND = 240.0;
const float DW_LEAD = 130.0;
const float DW_TAIL = 300.0;
const float DW_STRENGTH = 0.92;
const float DW_RIM_WIDTH = 14.0;
const float DW_RIM_UNEVEN = 1.0;
const float DW_RIM_STRENGTH = 0.82;
const float DW_RIM_SOFT = 343.0;
const float DW_RIM_PULSE = 0.6;
const float DW_HAIR_WIDTH = 1.5;
const float DW_HAIR_OPACITY = 0.9;
const float DW_HAIR_WHITE = 0.95;
const float DW_PARTICLE_SIZE = 1.8;
const float DW_PARTICLE_LIFE = 2.19;
const float DW_COVER = 60.0;
const float DW_ARC_SQUASH = 1.4;
const float DW_GATHERED_GLOW = 0.5;
const float DW_OVERSHOOT = 100.0;
const float DW_SETTLE_START = 0.2;
const float DW_SETTLE_END = 0.55;
const float DW_DURATION = 2.19;
const float DW_BIAS = 0.08;
const float DW_CORNER = 12.0;
const vec3 DW_PALETTE[9] = vec3[9](
    vec3(0.8597, 0.0043, 0.1727), vec3(0.7967, -0.0461, -0.0999), vec3(0.5886, 0.1866, -0.1896),
    vec3(0.6875, 0.1765, -0.0154), vec3(0.8215, 0.0669, 0.0947), vec3(0.7398, 0.0231, -0.1346),
    vec3(0.8365, -0.0750, -0.0515), vec3(0.7505, 0.1722, -0.0188), vec3(0.7685, -0.0657, -0.1144));
const vec3 DW_SPECTRUM[5] = vec3[5](
    vec3(0.571, 0.0, 0.0), vec3(0.343, 0.206, 0.0), vec3(0.086, 0.588, 0.086),
    vec3(0.0, 0.206, 0.343), vec3(0.0, 0.0, 0.571));
const int DW_COLS = 10;
const int DW_ROWS = 8;

float dw_smooth(float a, float b, float x) {
    float t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
float dw_sq(float x) { return x * x; }
float dw_dither(vec2 p) { return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))) - 0.5; }
float dw_hash2(float i, float a, float b) { return fract(sin(i * a + b) * 43758.5453); }
vec4 dw_at(vec2 p, vec2 size) {
    vec2 uv = vec2(1.0) - abs(vec2(1.0) - abs(p / size));
    return texture(u_tex, clamp(uv, vec2(0.0), vec2(1.0)));
}
vec3 dw_oklab_to_srgb(vec3 c) {
    float l = c.x + 0.3963377774 * c.y + 0.2158037573 * c.z;
    float m = c.x - 0.1055613458 * c.y - 0.0638541728 * c.z;
    float s = c.x - 0.0894841775 * c.y - 1.2914855480 * c.z;
    l = l * l * l; m = m * m * m; s = s * s * s;
    vec3 lin = clamp(vec3(
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s), vec3(0.0), vec3(1.0));
    return mix(12.92 * lin, 1.055 * pow(lin, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), lin));
}
float dw_rect_sdf(vec2 p, vec2 half_, float radius) {
    float a = min(radius * 1.528665, min(half_.x, half_.y));
    vec2 q = abs(p) - (half_ - vec2(a));
    if (q.x <= 0.0 || q.y <= 0.0) {
        return max(abs(p.x) - half_.x, abs(p.y) - half_.y);
    }
    float n = 3.26;
    vec2 u = q / a;
    float norm = pow(pow(u.x, n) + pow(u.y, n), 1.0 / n);
    vec2 g = pow(u / max(norm, 1e-4), vec2(n - 1.0));
    return (norm - 1.0) * a / max(length(g), 1e-3);
}
vec2 dw_perimeter_at(vec2 p, vec2 half_, float r) {
    float ex = max(half_.x - r, 0.0);
    float ey = max(half_.y - r, 0.0);
    float arc = 0.5 * 3.14159265 * r;
    float P = 4.0 * (ex + ey + arc);
    float ax = abs(p.x);
    float ay = abs(p.y);
    if (ax > ex && ay > ey) {
        vec2 v = p - vec2(sign(p.x) * ex, sign(p.y) * ey);
        float a = 0.0;
        float base = 0.0;
        if (p.x >= 0.0 && p.y < 0.0) {
            a = atan(v.x, -v.y); base = ex;
        } else if (p.x >= 0.0) {
            a = atan(v.y, v.x); base = ex + arc + 2.0 * ey;
        } else if (p.y >= 0.0) {
            a = atan(-v.x, v.y); base = 3.0 * ex + 2.0 * arc + 2.0 * ey;
        } else {
            a = atan(-v.y, -v.x); base = 3.0 * ex + 3.0 * arc + 4.0 * ey;
        }
        return vec2(base + r * clamp(a, 0.0, 0.5 * 3.14159265), P);
    }
    bool side = false;
    if (ax > ex) {
        side = true;
    } else if (ay > ey) {
        side = false;
    } else {
        side = (half_.x - ax) < (half_.y - ay);
    }
    if (side) {
        return vec2(p.x >= 0.0 ? ex + arc + (p.y + ey) : 3.0 * ex + 3.0 * arc + 2.0 * ey + (ey - p.y), P);
    }
    return vec2(p.y < 0.0 ? (p.x >= 0.0 ? p.x : P + p.x) : ex + 2.0 * arc + 2.0 * ey + (ex - p.x), P);
}
float dw_rim_thickness(float s, float P, float time, float k) {
    float t = 0.08;
    for (int i = 0; i < 7; i++) {
        float fi = float(i);
        float a = dw_hash2(fi, 12.9898, 1.3);
        float b = dw_hash2(fi, 78.233, 4.1);
        float c = dw_hash2(fi, 39.425, 2.7);
        float centre = P * (fi + 0.35 * a) / 7.0 + time * (-22.0 + 44.0 * b) * k * (1.0 + 2.0 * DW_RIM_PULSE);
        float len = P / 7.0 * (0.2 + 0.25 * c);
        float breath = (0.25 + 0.3 * DW_RIM_PULSE) * sin(time * (1.1 + 1.2 * a) * (1.0 + DW_RIM_PULSE) + fi * 2.4);
        float depth = (0.2 + 2.6 * b) * (1.0 + breath);
        float ds = s - centre;
        ds = ds - P * floor(ds / P + 0.5);
        t = t + depth * exp(-dw_sq(ds / len));
    }
    return t / 1.0498;
}
vec3 dw_palette_at(float u) {
    float x = fract(u) * 7.0;
    int i = min(int(x), 6);
    int j = (i + 1) % 7;
    float m = fract(x);
    m = m * m * (3.0 - 2.0 * m);
    return mix(DW_PALETTE[i], DW_PALETTE[j], m);
}

struct Front {
    vec2 o; vec2 d; vec2 n;
    float spine; float radius; float squash; float time; float energy; float swell; float gravity; float glow;
    float clear; float hairClear; float rim; float moved; float flying; float startRadius; float half_; float face;
};
struct Field { float d; vec2 n; vec2 q; vec2 raw; float g; };

Field dw_field(vec2 p, Front f, float k) {
    vec2 raw = p - f.o;
    vec2 q = vec2(dot(raw, f.n), dot(raw, f.d));
    float mx = q.x * f.squash;
    vec2 v = vec2(max(abs(mx) - f.spine, 0.0), q.y);
    float l = max(length(v), 1e-3);
    vec2 grad = vec2(v.x * sign(q.x) * f.squash, v.y) / l;
    float g = max(length(grad), 1e-3);
    float s = mx * 0.0058 / k;
    float bend = 0.62 * sin(s + f.time * 1.1) + 0.38 * sin(s * 2.1 - f.time * 1.5 + 1.7);
    vec2 nn = grad / g;
    Field o;
    o.d = (l - f.radius) / g + f.swell * bend;
    o.n = nn.x * f.n + nn.y * f.d;
    o.q = q;
    o.raw = raw;
    o.g = g;
    return o;
}

float dw_dot(vec2 p, vec2 centre, float size, float opacity) {
    float r = size * 0.5;
    return opacity * (1.0 - smoothstep(r - 0.3, r + 0.7, length(p - centre)));
}
// The dots thrown out with the front (Ask's launched branch alone: there is no anticipation).
float dw_particles(vec2 p, Front f, float k, float time) {
    vec2 raw = p - f.o;
    float xw = dot(raw, f.n);
    float hw = dot(raw, f.d);
    float lit = 0.0;
    if (hw < f.startRadius * 0.5 || hw > f.radius * 1.1 + 70.0 * k * f.flying + 20.0 * k) {
        return 0.0;
    }
    float widening = 1.0 + 0.22 * f.moved;
    float span = f.half_ * widening + 20.0 * k;
    if (abs(xw) > span) {
        return 0.0;
    }
    int ci = int(floor((xw / span * 0.5 + 0.5) * float(DW_COLS)));
    float rise = max(f.radius - f.startRadius, 1.0);
    float pace0 = clamp((hw - f.startRadius) / rise, 0.0, 1.07);
    float u0 = clamp(dw_sq((pace0 - 0.35) / 0.72), 0.0, 0.999);
    int rj = int(floor(u0 * float(DW_ROWS)));
    for (int dj = -1; dj <= 1; dj++) {
        for (int di = -1; di <= 1; di++) {
            int i = ci + di;
            int j = rj + dj;
            if (i < 0 || i >= DW_COLS || j < 0 || j >= DW_ROWS) {
                continue;
            }
            float index = float(i * DW_ROWS + j + 1);
            float column = ((float(i) + fract(index * 0.7548776662)) / float(DW_COLS) * 2.0 - 1.0) * 0.92;
            float pace = 0.35 + 0.72 * sqrt((float(j) + fract(index * 0.8191725134)) / float(DW_ROWS));
            float drift = (15.0 + 50.0 * fract(index * 0.6710436067)) * k;
            float sway = (3.0 + 11.0 * fract(index * 0.4142135624)) * k;
            float swayRate = 2.5 + 3.5 * fract(index * 0.7320508076);
            float phase = fract(index * 0.6180339887) * 6.2832;
            float swaying = sway * sin(swayRate * f.flying + phase) * min(f.flying / 0.25, 1.0);
            float x = column * f.half_ * (1.0 + 0.22 * f.moved * pace) + swaying;
            float height = (f.startRadius + rise * pace) * (1.0 - 0.3 * column * column) + drift * f.flying;
            vec2 centre = f.o + f.n * x + f.d * height;
            float small = fract(index * 0.5497004779);
            float size = DW_PARTICLE_SIZE * k * (0.55 + 0.45 * small * small);
            if (length(p - centre) >= size * 0.5 + 0.7) {
                continue;
            }
            float twinkle = 0.5 + 0.5 * sin(time * (8.0 + 12.0 * fract(index * 0.2360679775)) + phase);
            float glint = (0.3 + 0.7 * fract(index * 0.6055512755)) * (0.7 + 0.3 * twinkle);
            float life = DW_PARTICLE_LIFE * (0.4 + 0.6 * fract(index * 0.6457513111));
            float burning = 1.0 - dw_smooth(life * 0.55, life, f.flying);
            lit = max(lit, dw_dot(p, centre, size, burning * glint));
        }
    }
    return lit;
}

vec4 fill(vec2 p) {
    vec2 size = max(u_size, vec2(1.0));
    float t01 = clamp(u_params[0].x, 0.0, 1.0);
    float moved = clamp(u_params[0].y, 0.0, 1.0);
    float rimE = clamp(u_params[0].z, 0.0, 1.0);
    float hairE = clamp(u_params[0].w, 0.0, 1.0);
    vec2 o = u_params[1].xy;
    vec2 hs = max(u_params[1].zw, vec2(0.0));
    if (o.x < 0.0) {
        o = vec2(0.0, size.y * 0.5);
        hs = vec2(0.0);
    }
    vec3 accentLab = u_params[2].xyz;
    float holeA = 1.0;

    float span = max(size.x, size.y);
    float k = clamp(span / 900.0, 0.8, 1.6);
    vec2 far = vec2(o.x < size.x * 0.5 ? size.x : 0.0, o.y < size.y * 0.5 ? size.y : 0.0);
    vec2 d = (far - o) * vec2(1.0, 0.4);
    if (dot(d, d) < 1.0) {
        d = vec2(1.0, 0.0);
    }
    d = normalize(d);
    vec2 n = vec2(-d.y, d.x);

    float time = t01 * DW_DURATION;
    float sinceLaunch = time - DW_ANTICIPATION;
    float gathered = 1.0;
    float x = clamp(sinceLaunch / DW_TRAVEL, 0.0, 1.0);
    Front f;
    f.o = o;
    f.d = d;
    f.n = n;
    f.half_ = abs(hs.x * n.x) + abs(hs.y * n.y);
    f.face = abs(hs.x * d.x) + abs(hs.y * d.y);
    f.startRadius = min(hs.x, hs.y);
    float startSpine = max(0.0, f.half_ - f.startRadius);
    vec2 c0 = vec2(dot(-o, n) * DW_ARC_SQUASH, dot(-o, d));
    vec2 c1 = vec2(dot(vec2(size.x, 0.0) - o, n) * DW_ARC_SQUASH, dot(vec2(size.x, 0.0) - o, d));
    vec2 c2 = vec2(dot(vec2(0.0, size.y) - o, n) * DW_ARC_SQUASH, dot(vec2(0.0, size.y) - o, d));
    vec2 c3 = vec2(dot(size - o, n) * DW_ARC_SQUASH, dot(size - o, d));
    float reach = max(max(length(c0), length(c1)), max(length(c2), length(c3)));
    float crossed = reach + (DW_SWELL + DW_COVER) * k * DW_ARC_SQUASH;
    float settling = 1.0 - dw_smooth(DW_SETTLE_START, DW_SETTLE_END, x);
    float opening = dw_smooth(0.0, 0.45, moved);
    f.spine = startSpine * (1.0 - opening);
    f.radius = sinceLaunch < 0.0 ? f.startRadius + DW_INHALE * k * (1.0 - gathered)
        : f.startRadius + (crossed + DW_OVERSHOOT * k - f.startRadius) * moved;
    f.moved = moved;
    f.squash = 1.0 + (DW_ARC_SQUASH - 1.0) * dw_smooth(0.0, 0.5, moved);
    f.time = time;
    f.energy = dw_smooth(0.0, 0.05, x) * settling;
    f.swell = DW_SWELL * k * dw_smooth(0.0, 0.3, moved);
    f.gravity = 0.0;
    float gatheredGlow = min(DW_GATHERED_GLOW * DW_GATHER_GLOW, 1.0);
    f.glow = sinceLaunch < 0.0 ? gatheredGlow * gathered
        : (gatheredGlow + (1.0 - gatheredGlow) * dw_smooth(0.0, 0.07, x)) * settling;
    float clearStart = f.startRadius - DW_RIM_SOFT * k;
    float clearEnd = reach + (DW_RIM_SOFT + DW_SWELL) * k * DW_ARC_SQUASH;
    f.clear = mix(clearStart, clearEnd, rimE);
    f.hairClear = mix(clearStart, clearEnd, hairE);
    f.rim = DW_RIM_STRENGTH * dw_smooth(0.0, 0.1, x) * (1.0 - dw_smooth(0.9, 1.0, t01));
    f.flying = max(sinceLaunch, 0.0);

    bool gone = (reach - f.radius) / f.squash + f.swell <= -DW_COVER * k;
    vec2 c = p - size * 0.5;
    float inset = max(-dw_rect_sdf(c, size * 0.5, DW_CORNER), 0.0);
    float rimWidth = DW_RIM_WIDTH * k;
    float hairWidth = DW_HAIR_WIDTH;
    bool nearEdge = f.rim > 0.0 && inset < max(rimWidth * 2.2 * (1.0 + 1.9 * DW_RIM_UNEVEN), hairWidth * 0.5 + 0.75);
    if (gone && f.glow <= 0.0 && !nearEdge) {
        float lone = 0.0;
        if (t01 > 0.0 && t01 < 1.0) {
            lone = dw_particles(p, f, k, time);
        }
        return lone > 0.0 ? vec4(1.0, 1.0, 1.0, lone) : vec4(0.0);
    }

    Field w = dw_field(p, f, k);
    float cover = smoothstep(-DW_COVER * k, DW_COVER * k, w.d);

    vec4 pic = vec4(0.0);
    float picA = cover * holeA;
    if (picA > 0.0) {
        float u = w.d / (DW_LENS * k * (w.d > 0.0 ? 0.85 : 1.5));
        float lift = exp(-u * u);
        vec2 swollen = w.n * f.energy * DW_AMPLITUDE * k * lift;
        vec2 s = p - swollen;
        vec2 split = swollen * DW_ABERRATION;
        float ub = w.d / (w.d > 0.0 ? DW_BLUR_AHEAD * k : DW_BLUR_BEHIND * k);
        float rb = f.energy * DW_BLUR * k * exp(-ub * ub);
        if (dot(split, split) < 0.0625 && rb < 0.5) {
            pic = dw_at(s, size);
        } else {
            float turn = dw_dither(p) * 0.7854;
            vec4 acc = vec4(0.0);
            for (int i = 0; i < 5; i++) {
                float a = float(i) * 1.256637 + turn;
                vec2 ring = vec2(cos(a), sin(a)) * rb * 0.45;
                float along = float(i) * 0.5 - 1.0;
                vec4 cc = dw_at(s + split * along + ring, size);
                acc = acc + vec4(cc.rgb * DW_SPECTRUM[i], cc.a * 0.2) * 0.5;
            }
            for (int i = 0; i < 8; i++) {
                float a = float(i) * 0.785398 + turn * 1.7;
                acc = acc + dw_at(s + vec2(cos(a), sin(a)) * rb, size) * 0.0625;
            }
            pic = acc;
        }
        pic.a = pic.a * picA;
    }

    vec4 paint = vec4(0.0);
    if (f.glow > 0.0 || nearEdge) {
        float lead = DW_LEAD * k;
        float tail = DW_TAIL * k;
        float along = w.q.x * 0.0068 / k;
        float bandA = 0.0;
        if (f.glow > 0.0 && w.d < lead && w.d > -tail * 1.3) {
            if (w.d >= 0.0) {
                float kq = 1.0 - w.d / lead;
                bandA = kq * kq * kq * (kq * (kq * 6.0 - 15.0) + 10.0);
            } else {
                float lobes = 0.5 + 0.5 * sin(along * 1.3 + time * 1.4) * cos(along * 0.6 - time * 0.7 + 1.2);
                bandA = pow(1.0 - clamp(-w.d / (tail * mix(0.6, 1.3, lobes)), 0.0, 1.0), 2.3);
            }
            bandA = bandA * f.glow * DW_STRENGTH * mix(0.6, 1.0, exp(-inset / (140.0 * k)));
        }
        float rimA = 0.0;
        float hairA = 0.0;
        float shimmer = 0.5;
        if (nearEdge) {
            float reached = 1.0 - smoothstep(-lead * 0.7, lead * 0.5, w.d);
            float soft = DW_RIM_SOFT * k;
            float kept = smoothstep(-soft, soft, w.d + (f.radius - f.clear) / w.g);
            float line = 1.0 - smoothstep(hairWidth * 0.5, hairWidth * 0.5 + 0.75, inset);
            float hairKept = smoothstep(-soft, soft, w.d + (f.radius - f.hairClear) / w.g);
            if (reached > 0.0 && (kept > 0.0 || line * hairKept > 0.0)) {
                vec2 edge = dw_perimeter_at(c, size * 0.5, DW_CORNER);
                float thickness = max(1.0 + (dw_rim_thickness(edge.x, edge.y, time, k) - 1.0) * DW_RIM_UNEVEN, 0.04);
                float hug = exp(-dw_sq(inset / (rimWidth * thickness)));
                shimmer = 0.5 + 0.5 * sin(time * 3.4 - edge.x / edge.y * 4.0 * 3.14159265);
                rimA = hug * reached * kept * f.rim * mix(1.0, 0.7 + 0.3 * shimmer, DW_RIM_PULSE);
                hairA = line * reached * hairKept * f.rim * DW_HAIR_OPACITY
                    * mix(0.5, 1.0, smoothstep(0.1, 1.5, thickness))
                    * mix(1.0, 0.55 + 0.45 * shimmer, DW_RIM_PULSE);
            }
        }
        float a = 1.0 - (1.0 - bandA) * (1.0 - rimA);
        float total = 1.0 - (1.0 - a) * (1.0 - hairA);
        if (total > 0.0005) {
            float flow = 0.62 + along * 0.2 + time * 0.13 + w.d * 0.0015 / k + 0.05 * sin(w.q.y * 0.009 / k + time);
            vec3 lab = dw_palette_at(flow);
            vec3 warm = DW_PALETTE[7];
            vec3 cool = DW_PALETTE[8];
            lab = mix(lab, warm, 0.5 * exp(-dw_sq((w.d - 30.0 * k) / (50.0 * k))));
            lab = mix(lab, cool, 0.5 * exp(-dw_sq((w.d + 84.0 * k) / (72.0 * k))));
            lab = vec3(lab.x, lab.yz * 1.22);
            lab = mix(lab, vec3(0.99, 0.0, 0.0), 0.7 * exp(-dw_sq((w.d + 8.0 * k) / (26.0 * k))));
            vec3 rimLab = vec3(0.0);
            if (rimA > 0.0 || hairA > 0.0) {
                float around = atan(c.y / size.y, c.x / size.x);
                rimLab = dw_palette_at(around / 6.2832 + time * (0.12 + 0.25 * DW_RIM_PULSE) + inset * 0.0012 / k);
                rimLab = vec3(rimLab.x, rimLab.yz * 1.1);
                lab = mix(lab, rimLab, rimA / (rimA + bandA + 1e-4));
            }
            lab = vec3(lab.x, mix(lab.yz, accentLab.yz, DW_BIAS));
            vec3 rgb = dw_oklab_to_srgb(lab);
            if (hairA > 0.0) {
                vec3 hair = mix(dw_oklab_to_srgb(rimLab), vec3(1.0), DW_HAIR_WHITE * (0.5 + 0.5 * shimmer));
                rgb = (rgb * a * (1.0 - hairA) + hair * hairA) / total;
            }
            float noise = dw_dither(p) * 2.0 / 255.0;
            paint = vec4(clamp(rgb * total + noise, vec3(0.0), vec3(1.0)), clamp(total + noise, 0.0, 1.0));
        }
    }

    float dots = 0.0;
    if (t01 > 0.0 && t01 < 1.0) {
        dots = dw_particles(p, f, k, time);
    }

    float outA = pic.a;
    vec3 outRGB = pic.rgb * pic.a;
    float paintA = paint.a;
    outRGB = paint.rgb * paintA + outRGB * (1.0 - paintA);
    outA = paintA + outA * (1.0 - paintA);
    outRGB = vec3(dots) + outRGB * (1.0 - dots);
    outA = dots + outA * (1.0 - dots);
    if (outA <= 0.0) {
        return vec4(0.0);
    }
    return vec4(outRGB / outA, outA);
}

void main() {
    vec2 p = vec2(gl_FragCoord.x, u_screen.y - gl_FragCoord.y) / u_ppp;
    vec4 c = fill(p);
    f_color = vec4(c.rgb * c.a, c.a); // egui blends premultiplied
}
