--!nocheck
-- A theme change carried across the window by a wave (the egui shell's swipe.rs, after ask's kit/theme_swipe): the
-- window is pictured as it showed, the new palette applies at once under the picture, and the picture goes out
-- through a rainbow-rimmed front from the control that changed it, its dots thrown ahead and the window's edge lit as
-- it passes (swipe.glsl's, whole). Reduce motion fades it in 150 ms instead.
local Tk = require("./tokens")
local SW = {}

local WAVE = [==[
// The theme wave, src/swipe.glsl ported to a zgx layer shader (WGSL): Ask's kit/theme_swipe, from Libraries.dev's
// Distortion Waves (DistortionWavesKit, https://github.com/Jakubantalik/Libraries.dev, MIT, Copyright (c) 2026 Jakub
// Antalik); the notice is swipe.glsl's. Maths and palette as there. params[0]: the progress (linear), the front's
// way (eased) and the two wipes (eased); [1].xy the origin in points (x below 0: the left edge's middle), [1].zw half
// the control's size; [2].xyz the new theme's accent in OKLab. The picture is the layer, opaque.

const DW_TRAVEL: f32 = 2.28;
const DW_INHALE: f32 = 56.0;
const DW_GATHER_GLOW: f32 = 0.33;
const DW_AMPLITUDE: f32 = 34.0;
const DW_LENS: f32 = 150.0;
const DW_ABERRATION: f32 = 0.78;
const DW_SWELL: f32 = 22.0;
const DW_BLUR: f32 = 18.0;
const DW_BLUR_AHEAD: f32 = 90.0;
const DW_BLUR_BEHIND: f32 = 240.0;
const DW_LEAD: f32 = 130.0;
const DW_TAIL: f32 = 300.0;
const DW_STRENGTH: f32 = 0.92;
const DW_RIM_WIDTH: f32 = 14.0;
const DW_RIM_UNEVEN: f32 = 1.0;
const DW_RIM_STRENGTH: f32 = 0.82;
const DW_RIM_SOFT: f32 = 343.0;
const DW_RIM_PULSE: f32 = 0.6;
const DW_HAIR_WIDTH: f32 = 1.5;
const DW_HAIR_OPACITY: f32 = 0.9;
const DW_HAIR_WHITE: f32 = 0.95;
const DW_PARTICLE_SIZE: f32 = 1.8;
const DW_PARTICLE_LIFE: f32 = 2.19;
const DW_COVER: f32 = 60.0;
const DW_ARC_SQUASH: f32 = 1.4;
const DW_GATHERED_GLOW: f32 = 0.5;
const DW_OVERSHOOT: f32 = 100.0;
const DW_SETTLE_START: f32 = 0.2;
const DW_SETTLE_END: f32 = 0.55;
const DW_DURATION: f32 = 2.19;
const DW_BIAS: f32 = 0.08;
const DW_CORNER: f32 = 12.0;
const DW_COLS: i32 = 10;
const DW_ROWS: i32 = 8;
var<private> DW_PALETTE: array<vec3<f32>, 9> = array<vec3<f32>, 9>(
	vec3<f32>(0.8597, 0.0043, 0.1727), vec3<f32>(0.7967, -0.0461, -0.0999), vec3<f32>(0.5886, 0.1866, -0.1896),
	vec3<f32>(0.6875, 0.1765, -0.0154), vec3<f32>(0.8215, 0.0669, 0.0947), vec3<f32>(0.7398, 0.0231, -0.1346),
	vec3<f32>(0.8365, -0.0750, -0.0515), vec3<f32>(0.7505, 0.1722, -0.0188), vec3<f32>(0.7685, -0.0657, -0.1144));
var<private> DW_SPECTRUM: array<vec3<f32>, 5> = array<vec3<f32>, 5>(
	vec3<f32>(0.571, 0.0, 0.0), vec3<f32>(0.343, 0.206, 0.0), vec3<f32>(0.086, 0.588, 0.086),
	vec3<f32>(0.0, 0.206, 0.343), vec3<f32>(0.0, 0.0, 0.571));

fn dw_smooth(a: f32, b: f32, x: f32) -> f32 {
	let t = clamp((x - a) / (b - a), 0.0, 1.0);
	return t * t * (3.0 - 2.0 * t);
}
fn dw_sq(x: f32) -> f32 { return x * x; }
fn dw_dither(p: vec2<f32>) -> f32 { return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715)))) - 0.5; }
fn dw_hash2(i: f32, a: f32, b: f32) -> f32 { return fract(sin(i * a + b) * 43758.5453); }
fn dw_at(p: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
	let uv = vec2<f32>(1.0) - abs(vec2<f32>(1.0) - abs(p / size));
	// Opaque, as swipe.rs makes its picture: the window's shot keeps some see-through pixels.
	return vec4<f32>(zgx_sample(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * size).rgb, 1.0);
}
fn dw_oklab_to_srgb(c: vec3<f32>) -> vec3<f32> {
	var l = c.x + 0.3963377774 * c.y + 0.2158037573 * c.z;
	var m = c.x - 0.1055613458 * c.y - 0.0638541728 * c.z;
	var s = c.x - 0.0894841775 * c.y - 1.2914855480 * c.z;
	l = l * l * l; m = m * m * m; s = s * s * s;
	let lin = clamp(vec3<f32>(
		4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
		-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
		-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s), vec3<f32>(0.0), vec3<f32>(1.0));
	return select(12.92 * lin, 1.055 * pow(max(lin, vec3<f32>(1e-7)), vec3<f32>(1.0 / 2.4)) - 0.055, lin > vec3<f32>(0.0031308));
}
fn dw_rect_sdf(p: vec2<f32>, half_: vec2<f32>, radius: f32) -> f32 {
	let a = min(radius * 1.528665, min(half_.x, half_.y));
	let q = abs(p) - (half_ - vec2<f32>(a));
	if (q.x <= 0.0 || q.y <= 0.0) {
		return max(abs(p.x) - half_.x, abs(p.y) - half_.y);
	}
	let n = 3.26;
	let u = q / a;
	let norm = pow(pow(u.x, n) + pow(u.y, n), 1.0 / n);
	let g = pow(u / max(norm, 1e-4), vec2<f32>(n - 1.0));
	return (norm - 1.0) * a / max(length(g), 1e-3);
}
fn dw_perimeter_at(p: vec2<f32>, half_: vec2<f32>, r: f32) -> vec2<f32> {
	let ex = max(half_.x - r, 0.0);
	let ey = max(half_.y - r, 0.0);
	let arc = 0.5 * 3.14159265 * r;
	let P = 4.0 * (ex + ey + arc);
	let ax = abs(p.x);
	let ay = abs(p.y);
	if (ax > ex && ay > ey) {
		let v = p - vec2<f32>(sign(p.x) * ex, sign(p.y) * ey);
		var a = 0.0;
		var base = 0.0;
		if (p.x >= 0.0 && p.y < 0.0) {
			a = atan2(v.x, -v.y); base = ex;
		} else if (p.x >= 0.0) {
			a = atan2(v.y, v.x); base = ex + arc + 2.0 * ey;
		} else if (p.y >= 0.0) {
			a = atan2(-v.x, v.y); base = 3.0 * ex + 2.0 * arc + 2.0 * ey;
		} else {
			a = atan2(-v.y, -v.x); base = 3.0 * ex + 3.0 * arc + 4.0 * ey;
		}
		return vec2<f32>(base + r * clamp(a, 0.0, 0.5 * 3.14159265), P);
	}
	var side = false;
	if (ax > ex) {
		side = true;
	} else if (ay > ey) {
		side = false;
	} else {
		side = (half_.x - ax) < (half_.y - ay);
	}
	if (side) {
		return vec2<f32>(select(3.0 * ex + 3.0 * arc + 2.0 * ey + (ey - p.y), ex + arc + (p.y + ey), p.x >= 0.0), P);
	}
	return vec2<f32>(select(ex + 2.0 * arc + 2.0 * ey + (ex - p.x), select(P + p.x, p.x, p.x >= 0.0), p.y < 0.0), P);
}
fn dw_rim_thickness(s: f32, P: f32, time: f32, k: f32) -> f32 {
	var t = 0.08;
	for (var i = 0; i < 7; i++) {
		let fi = f32(i);
		let a = dw_hash2(fi, 12.9898, 1.3);
		let b = dw_hash2(fi, 78.233, 4.1);
		let c = dw_hash2(fi, 39.425, 2.7);
		let centre = P * (fi + 0.35 * a) / 7.0 + time * (-22.0 + 44.0 * b) * k * (1.0 + 2.0 * DW_RIM_PULSE);
		let len = P / 7.0 * (0.2 + 0.25 * c);
		let breath = (0.25 + 0.3 * DW_RIM_PULSE) * sin(time * (1.1 + 1.2 * a) * (1.0 + DW_RIM_PULSE) + fi * 2.4);
		let depth = (0.2 + 2.6 * b) * (1.0 + breath);
		var ds = s - centre;
		ds = ds - P * floor(ds / P + 0.5);
		t = t + depth * exp(-dw_sq(ds / len));
	}
	return t / 1.0498;
}
fn dw_palette_at(u: f32) -> vec3<f32> {
	let x = fract(u) * 7.0;
	let i = min(i32(x), 6);
	let j = (i + 1) % 7;
	var m = fract(x);
	m = m * m * (3.0 - 2.0 * m);
	return mix(DW_PALETTE[i], DW_PALETTE[j], m);
}

struct Front {
	o: vec2<f32>, d: vec2<f32>, n: vec2<f32>,
	spine: f32, radius: f32, squash: f32, time: f32, energy: f32, swell: f32, glow: f32,
	clear: f32, hairClear: f32, rim: f32, moved: f32, flying: f32, startRadius: f32, half_: f32,
};
struct Field { d: f32, n: vec2<f32>, q: vec2<f32>, g: f32, };

fn dw_field(p: vec2<f32>, f: Front, k: f32) -> Field {
	let raw = p - f.o;
	let q = vec2<f32>(dot(raw, f.n), dot(raw, f.d));
	let mx = q.x * f.squash;
	let v = vec2<f32>(max(abs(mx) - f.spine, 0.0), q.y);
	let l = max(length(v), 1e-3);
	let grad = vec2<f32>(v.x * sign(q.x) * f.squash, v.y) / l;
	let g = max(length(grad), 1e-3);
	let s = mx * 0.0058 / k;
	let bend = 0.62 * sin(s + f.time * 1.1) + 0.38 * sin(s * 2.1 - f.time * 1.5 + 1.7);
	let nn = grad / g;
	return Field((l - f.radius) / g + f.swell * bend, nn.x * f.n + nn.y * f.d, q, g);
}

fn dw_dot(p: vec2<f32>, centre: vec2<f32>, size: f32, opacity: f32) -> f32 {
	let r = size * 0.5;
	return opacity * (1.0 - smoothstep(r - 0.3, r + 0.7, length(p - centre)));
}
// The dots thrown out with the front.
fn dw_particles(p: vec2<f32>, f: Front, k: f32, time: f32) -> f32 {
	let raw = p - f.o;
	let xw = dot(raw, f.n);
	let hw = dot(raw, f.d);
	var lit = 0.0;
	if (hw < f.startRadius * 0.5 || hw > f.radius * 1.1 + 70.0 * k * f.flying + 20.0 * k) {
		return 0.0;
	}
	let widening = 1.0 + 0.22 * f.moved;
	let span = f.half_ * widening + 20.0 * k;
	if (abs(xw) > span) {
		return 0.0;
	}
	let ci = i32(floor((xw / span * 0.5 + 0.5) * f32(DW_COLS)));
	let rise = max(f.radius - f.startRadius, 1.0);
	let pace0 = clamp((hw - f.startRadius) / rise, 0.0, 1.07);
	let u0 = clamp(dw_sq((pace0 - 0.35) / 0.72), 0.0, 0.999);
	let rj = i32(floor(u0 * f32(DW_ROWS)));
	for (var dj = -1; dj <= 1; dj++) {
		for (var di = -1; di <= 1; di++) {
			let i = ci + di;
			let j = rj + dj;
			if (i < 0 || i >= DW_COLS || j < 0 || j >= DW_ROWS) {
				continue;
			}
			let index = f32(i * DW_ROWS + j + 1);
			let column = ((f32(i) + fract(index * 0.7548776662)) / f32(DW_COLS) * 2.0 - 1.0) * 0.92;
			let pace = 0.35 + 0.72 * sqrt((f32(j) + fract(index * 0.8191725134)) / f32(DW_ROWS));
			let drift = (15.0 + 50.0 * fract(index * 0.6710436067)) * k;
			let sway = (3.0 + 11.0 * fract(index * 0.4142135624)) * k;
			let swayRate = 2.5 + 3.5 * fract(index * 0.7320508076);
			let phase = fract(index * 0.6180339887) * 6.2832;
			let swaying = sway * sin(swayRate * f.flying + phase) * min(f.flying / 0.25, 1.0);
			let x = column * f.half_ * (1.0 + 0.22 * f.moved * pace) + swaying;
			let height = (f.startRadius + rise * pace) * (1.0 - 0.3 * column * column) + drift * f.flying;
			let centre = f.o + f.n * x + f.d * height;
			let small = fract(index * 0.5497004779);
			let size = DW_PARTICLE_SIZE * k * (0.55 + 0.45 * small * small);
			if (length(p - centre) >= size * 0.5 + 0.7) {
				continue;
			}
			let twinkle = 0.5 + 0.5 * sin(time * (8.0 + 12.0 * fract(index * 0.2360679775)) + phase);
			let glint = (0.3 + 0.7 * fract(index * 0.6055512755)) * (0.7 + 0.3 * twinkle);
			let life = DW_PARTICLE_LIFE * (0.4 + 0.6 * fract(index * 0.6457513111));
			let burning = 1.0 - dw_smooth(life * 0.55, life, f.flying);
			lit = max(lit, dw_dot(p, centre, size, burning * glint));
		}
	}
	return lit;
}

fn layer(input: LayerInput) -> vec4<f32> {
	let p = input.p;
	let size = max(input.size, vec2<f32>(1.0));
	let t01 = clamp(input.params[0].x, 0.0, 1.0);
	let moved = clamp(input.params[0].y, 0.0, 1.0);
	let rimE = clamp(input.params[0].z, 0.0, 1.0);
	let hairE = clamp(input.params[0].w, 0.0, 1.0);
	var o = input.params[1].xy;
	var hs = max(input.params[1].zw, vec2<f32>(0.0));
	if (o.x < 0.0) {
		o = vec2<f32>(0.0, size.y * 0.5);
		hs = vec2<f32>(0.0);
	}
	let accentLab = input.params[2].xyz;

	let spanW = max(size.x, size.y);
	let k = clamp(spanW / 900.0, 0.8, 1.6);
	let far = vec2<f32>(select(0.0, size.x, o.x < size.x * 0.5), select(0.0, size.y, o.y < size.y * 0.5));
	var d = (far - o) * vec2<f32>(1.0, 0.4);
	if (dot(d, d) < 1.0) {
		d = vec2<f32>(1.0, 0.0);
	}
	d = normalize(d);
	let n = vec2<f32>(-d.y, d.x);

	let time = t01 * DW_DURATION;
	let sinceLaunch = time;
	let x = clamp(sinceLaunch / DW_TRAVEL, 0.0, 1.0);
	var f: Front;
	f.o = o;
	f.d = d;
	f.n = n;
	f.half_ = abs(hs.x * n.x) + abs(hs.y * n.y);
	f.startRadius = min(hs.x, hs.y);
	let startSpine = max(0.0, f.half_ - f.startRadius);
	let c0 = vec2<f32>(dot(-o, n) * DW_ARC_SQUASH, dot(-o, d));
	let c1 = vec2<f32>(dot(vec2<f32>(size.x, 0.0) - o, n) * DW_ARC_SQUASH, dot(vec2<f32>(size.x, 0.0) - o, d));
	let c2 = vec2<f32>(dot(vec2<f32>(0.0, size.y) - o, n) * DW_ARC_SQUASH, dot(vec2<f32>(0.0, size.y) - o, d));
	let c3 = vec2<f32>(dot(size - o, n) * DW_ARC_SQUASH, dot(size - o, d));
	let reach = max(max(length(c0), length(c1)), max(length(c2), length(c3)));
	let crossed = reach + (DW_SWELL + DW_COVER) * k * DW_ARC_SQUASH;
	let settling = 1.0 - dw_smooth(DW_SETTLE_START, DW_SETTLE_END, x);
	let opening = dw_smooth(0.0, 0.45, moved);
	f.spine = startSpine * (1.0 - opening);
	f.radius = f.startRadius + (crossed + DW_OVERSHOOT * k - f.startRadius) * moved;
	f.moved = moved;
	f.squash = 1.0 + (DW_ARC_SQUASH - 1.0) * dw_smooth(0.0, 0.5, moved);
	f.time = time;
	f.energy = dw_smooth(0.0, 0.05, x) * settling;
	f.swell = DW_SWELL * k * dw_smooth(0.0, 0.3, moved);
	let gatheredGlow = min(DW_GATHERED_GLOW * DW_GATHER_GLOW, 1.0);
	f.glow = (gatheredGlow + (1.0 - gatheredGlow) * dw_smooth(0.0, 0.07, x)) * settling;
	let clearStart = f.startRadius - DW_RIM_SOFT * k;
	let clearEnd = reach + (DW_RIM_SOFT + DW_SWELL) * k * DW_ARC_SQUASH;
	f.clear = mix(clearStart, clearEnd, rimE);
	f.hairClear = mix(clearStart, clearEnd, hairE);
	f.rim = DW_RIM_STRENGTH * dw_smooth(0.0, 0.1, x) * (1.0 - dw_smooth(0.9, 1.0, t01));
	f.flying = max(sinceLaunch, 0.0);

	let gone = (reach - f.radius) / f.squash + f.swell <= -DW_COVER * k;
	let c = p - size * 0.5;
	let inset = max(-dw_rect_sdf(c, size * 0.5, DW_CORNER), 0.0);
	let rimWidth = DW_RIM_WIDTH * k;
	let hairWidth = DW_HAIR_WIDTH;
	let nearEdge = f.rim > 0.0 && inset < max(rimWidth * 2.2 * (1.0 + 1.9 * DW_RIM_UNEVEN), hairWidth * 0.5 + 0.75);
	if (gone && f.glow <= 0.0 && !nearEdge) {
		var lone = 0.0;
		if (t01 > 0.0 && t01 < 1.0) {
			lone = dw_particles(p, f, k, time);
		}
		return select(vec4<f32>(0.0), vec4<f32>(1.0, 1.0, 1.0, lone), lone > 0.0);
	}

	let w = dw_field(p, f, k);
	let cover = smoothstep(-DW_COVER * k, DW_COVER * k, w.d);

	var pic = vec4<f32>(0.0);
	if (cover > 0.0) {
		let u = w.d / (DW_LENS * k * select(1.5, 0.85, w.d > 0.0));
		let lift = exp(-u * u);
		let swollen = w.n * f.energy * DW_AMPLITUDE * k * lift;
		let s = p - swollen;
		let split = swollen * DW_ABERRATION;
		let ub = w.d / select(DW_BLUR_BEHIND * k, DW_BLUR_AHEAD * k, w.d > 0.0);
		let rb = f.energy * DW_BLUR * k * exp(-ub * ub);
		if (dot(split, split) < 0.0625 && rb < 0.5) {
			pic = dw_at(s, size);
		} else {
			let turn = dw_dither(p) * 0.7854;
			var acc = vec4<f32>(0.0);
			for (var i = 0; i < 5; i++) {
				let a = f32(i) * 1.256637 + turn;
				let ring = vec2<f32>(cos(a), sin(a)) * rb * 0.45;
				let along = f32(i) * 0.5 - 1.0;
				let cc = dw_at(s + split * along + ring, size);
				acc = acc + vec4<f32>(cc.rgb * DW_SPECTRUM[i], cc.a * 0.2) * 0.5;
			}
			for (var i = 0; i < 8; i++) {
				let a = f32(i) * 0.785398 + turn * 1.7;
				acc = acc + dw_at(s + vec2<f32>(cos(a), sin(a)) * rb, size) * 0.0625;
			}
			pic = acc;
		}
		pic.a = pic.a * cover;
	}

	var paint = vec4<f32>(0.0);
	if (f.glow > 0.0 || nearEdge) {
		let lead = DW_LEAD * k;
		let tail = DW_TAIL * k;
		let along = w.q.x * 0.0068 / k;
		var bandA = 0.0;
		if (f.glow > 0.0 && w.d < lead && w.d > -tail * 1.3) {
			if (w.d >= 0.0) {
				let kq = 1.0 - w.d / lead;
				bandA = kq * kq * kq * (kq * (kq * 6.0 - 15.0) + 10.0);
			} else {
				let lobes = 0.5 + 0.5 * sin(along * 1.3 + time * 1.4) * cos(along * 0.6 - time * 0.7 + 1.2);
				bandA = pow(1.0 - clamp(-w.d / (tail * mix(0.6, 1.3, lobes)), 0.0, 1.0), 2.3);
			}
			bandA = bandA * f.glow * DW_STRENGTH * mix(0.6, 1.0, exp(-inset / (140.0 * k)));
		}
		var rimA = 0.0;
		var hairA = 0.0;
		var shimmer = 0.5;
		if (nearEdge) {
			let reached = 1.0 - smoothstep(-lead * 0.7, lead * 0.5, w.d);
			let soft = DW_RIM_SOFT * k;
			let kept = smoothstep(-soft, soft, w.d + (f.radius - f.clear) / w.g);
			let line = 1.0 - smoothstep(hairWidth * 0.5, hairWidth * 0.5 + 0.75, inset);
			let hairKept = smoothstep(-soft, soft, w.d + (f.radius - f.hairClear) / w.g);
			if (reached > 0.0 && (kept > 0.0 || line * hairKept > 0.0)) {
				let edge = dw_perimeter_at(c, size * 0.5, DW_CORNER);
				let thickness = max(1.0 + (dw_rim_thickness(edge.x, edge.y, time, k) - 1.0) * DW_RIM_UNEVEN, 0.04);
				let hug = exp(-dw_sq(inset / (rimWidth * thickness)));
				shimmer = 0.5 + 0.5 * sin(time * 3.4 - edge.x / edge.y * 4.0 * 3.14159265);
				rimA = hug * reached * kept * f.rim * mix(1.0, 0.7 + 0.3 * shimmer, DW_RIM_PULSE);
				hairA = line * reached * hairKept * f.rim * DW_HAIR_OPACITY
					* mix(0.5, 1.0, smoothstep(0.1, 1.5, thickness))
					* mix(1.0, 0.55 + 0.45 * shimmer, DW_RIM_PULSE);
			}
		}
		let a = 1.0 - (1.0 - bandA) * (1.0 - rimA);
		let total = 1.0 - (1.0 - a) * (1.0 - hairA);
		if (total > 0.0005) {
			let flow = 0.62 + along * 0.2 + time * 0.13 + w.d * 0.0015 / k + 0.05 * sin(w.q.y * 0.009 / k + time);
			var lab = dw_palette_at(flow);
			let warm = DW_PALETTE[7];
			let cool = DW_PALETTE[8];
			lab = mix(lab, warm, 0.5 * exp(-dw_sq((w.d - 30.0 * k) / (50.0 * k))));
			lab = mix(lab, cool, 0.5 * exp(-dw_sq((w.d + 84.0 * k) / (72.0 * k))));
			lab = vec3<f32>(lab.x, lab.yz * 1.22);
			lab = mix(lab, vec3<f32>(0.99, 0.0, 0.0), 0.7 * exp(-dw_sq((w.d + 8.0 * k) / (26.0 * k))));
			var rimLab = vec3<f32>(0.0);
			if (rimA > 0.0 || hairA > 0.0) {
				let around = atan2(c.y / size.y, c.x / size.x);
				rimLab = dw_palette_at(around / 6.2832 + time * (0.12 + 0.25 * DW_RIM_PULSE) + inset * 0.0012 / k);
				rimLab = vec3<f32>(rimLab.x, rimLab.yz * 1.1);
				lab = mix(lab, rimLab, rimA / (rimA + bandA + 1e-4));
			}
			lab = vec3<f32>(lab.x, mix(lab.yz, accentLab.yz, DW_BIAS));
			var rgb = dw_oklab_to_srgb(lab);
			if (hairA > 0.0) {
				let hair = mix(dw_oklab_to_srgb(rimLab), vec3<f32>(1.0), DW_HAIR_WHITE * (0.5 + 0.5 * shimmer));
				rgb = (rgb * a * (1.0 - hairA) + hair * hairA) / total;
			}
			let noise = dw_dither(p) * 2.0 / 255.0;
			paint = vec4<f32>(clamp(rgb * total + noise, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(total + noise, 0.0, 1.0));
		}
	}

	var dots = 0.0;
	if (t01 > 0.0 && t01 < 1.0) {
		dots = dw_particles(p, f, k, time);
	}

	var outA = pic.a;
	var outRGB = pic.rgb * pic.a;
	let paintA = paint.a;
	outRGB = paint.rgb * paintA + outRGB * (1.0 - paintA);
	outA = paintA + outA * (1.0 - paintA);
	outRGB = vec3<f32>(dots) + outRGB * (1.0 - dots);
	outA = dots + outA * (1.0 - dots);
	if (outA <= 0.0) {
		return vec4<f32>(0.0);
	}
	return vec4<f32>(outRGB / outA, outA);
}
]==]
local shader = ui.layer_shader(WAVE)
local DURATION = 2190

local root: any = nil
local pic = ui.state("swipe_pic", "")
local progress = ui.state("swipe_t", 0)
local fade = ui.state("swipe_fade", 1)
local origin = { -1, -1 }
local accent = { 0, 0, 0 }
-- swipe.rs's eases: a cubic Bézier through (0,0), (x1,y1), (x2,y2), (1,1), at x.
local function bezier(x1: number, y1: number, x2: number, y2: number): (number) -> number
	local function at(a: number, b: number, t: number): number return 3 * a * (1 - t) ^ 2 * t + 3 * b * (1 - t) * t * t + t ^ 3 end
	return function(x: number): number
		x = math.clamp(x, 0, 1)
		if x >= 1 then return 1 end
		local lo, hi = 0, 1
		for _ = 1, 24 do
			local mid = (lo + hi) / 2
			if at(x1, x2, mid) < x then lo = mid else hi = mid end
		end
		return at(y1, y2, (lo + hi) / 2)
	end
end
local TRAVEL_EASE = bezier(0.22, 1, 0.36, 1)
local WIPE_EASE = bezier(0.42, 0, 0.58, 1)
local running: any = nil

function SW.root(el: any) root = el end
-- Where the pointer last was over the window (the root's moves): a change starts from the control it pressed.
local pointer: { number }? = nil
function SW.track(e: any) pointer = { e.x, e.y } end

-- Pictures the window, runs `apply` (the palette at once), and sends the picture out from `at` (window points).
function SW.busy(): boolean return running ~= nil end
function SW.run(apply: () -> (), at: { number }?, still: boolean)
	-- One at a time (M.setTheme refuses a change while one goes).
	if running then return end
	-- zgx pictures the window on macOS; on Windows the host does (`window_shot`, as `host:swipe_shot`).
	local src = root and root:snapshot(3840)
	if not src and root then
		ui.invoke("window_shot")
		src = "host:swipe_shot"
	end
	if not src then apply() return end
	origin = at or pointer or { 0, root.height / 2 }
	pic:set(src)
	progress:set(0)
	fade:set(1)
	apply()
	local hex = (Tk.value("accent") or "#808080"):gsub("#", "")
	accent = { Tk.oklab(hex:sub(1, 6)) }
	if still then
		anime.animate(fade, { value = 0, duration = 150 })
		running = ui.after(160, function() running = nil pic:set("") end)
	else
		-- `--swipe-hold <progress>`: the wave held there, to look at.
		local hold = table.find(ui.args or {}, "--swipe-hold")
		if hold then progress:set(tonumber(ui.args[hold + 1]) or 0.3) running = true return end
		-- The front's way, as swipe.rs: an ease-out over 2.28 s, done at 2.19.
		anime.animate(progress, { value = 1, duration = DURATION, ease = "linear" })
		running = ui.after(DURATION + 30, function() running = nil pic:set("") end)
	end
end

function SW.view(): any
	return ui.show(function() return pic:get() ~= "" end, ui.image {
		src = pic, absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 100, pointer_events = false, fit = "fill",
		opacity = fade,
		layer_shader = shader, layer_clock = true,
		layer_params = function()
			-- As swipe.rs: the progress, the front's way over 2.28 s, the rim's wipe (0.35 s early, over 2 s) and the
			-- hairline's (0.47 s after it).
			local done = progress:get()
			local elapsed = done * DURATION / 1000
			return { { done, TRAVEL_EASE(elapsed / 2.28), WIPE_EASE((elapsed + 0.35) / 2), WIPE_EASE((elapsed + 0.35 - 0.47) / 2) },
				{ origin[1], origin[2], 0, 0 }, { accent[1], accent[2], accent[3], 0 } }
		end,
	})
end

return SW
