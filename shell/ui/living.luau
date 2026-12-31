--!strict
-- Wallpapers that move (Settings › Appearance › New tab, and the Appearance tray): northern lights, rain, a starry
-- night, the sea, one shader each, under the sky of the hour it is. They keep to the theme, dark or light, so what's
-- over them reads. Thirty frames a second and only while the window is in front; still with Reduce motion.
local M = require("./model")
local Tk = require("./tokens")

local LV = {}
LV.OPTIONS = { { "", "Off" }, { "aurora", "Northern lights" }, { "rain", "Rain" }, { "stars", "Stars" }, { "waves", "Waves" } }
local KIND: { [string]: number } = { aurora = 1, rain = 2, stars = 3, waves = 4 }
function LV.on(): boolean return not M.private and KIND[M.pref("nt_live")] ~= nil end

local SHADER = ui.layer_shader [==[
fn lv_hash(p: vec2<f32>) -> f32 {
	var q = fract(vec3<f32>(p.xyx) * 0.1031);
	q += dot(q, q.yzx + 33.33);
	return fract((q.x + q.y) * q.z);
}
fn lv_noise(p: vec2<f32>) -> f32 {
	let i = floor(p);
	let f = fract(p);
	let u = f * f * (3.0 - 2.0 * f);
	return mix(mix(lv_hash(i), lv_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(lv_hash(i + vec2<f32>(0.0, 1.0)), lv_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}
fn lv_fbm(p: vec2<f32>) -> f32 { return 0.55 * lv_noise(p) + 0.3 * lv_noise(p * 2.1 + 7.0) + 0.15 * lv_noise(p * 4.3 + 19.0); }
// How much of the day around `at` it is, `wide` hours to each side.
fn lv_near(hour: f32, at: f32, wide: f32) -> f32 {
	let d = abs(hour - at);
	return max(0.0, 1.0 - min(d, 24.0 - d) / wide);
}

// params[0]: which one, the hour (0 to 24), light theme (0 or 1), seconds. params[1]: the accent.
fn layer(input: LayerInput) -> vec4<f32> {
	let kind = input.params[0].x;
	let hour = input.params[0].y;
	let light = input.params[0].z;
	let t = input.params[0].w;
	let accent = input.params[1].rgb;
	let uv = input.p / input.size;
	let a = vec2<f32>(uv.x * input.size.x / input.size.y, uv.y);

	let w = vec4<f32>(lv_near(hour, 0.5, 6.5), lv_near(hour, 6.5, 3.0), lv_near(hour, 12.5, 6.5), lv_near(hour, 18.5, 3.0)) + 0.0001;
	let k = w / (w.x + w.y + w.z + w.w);
	let top = k.x * vec3<f32>(0.04, 0.05, 0.14) + k.y * vec3<f32>(0.30, 0.32, 0.56) + k.z * vec3<f32>(0.22, 0.46, 0.80) + k.w * vec3<f32>(0.24, 0.19, 0.46);
	let low = k.x * vec3<f32>(0.10, 0.13, 0.30) + k.y * vec3<f32>(0.95, 0.66, 0.55) + k.z * vec3<f32>(0.62, 0.80, 0.95) + k.w * vec3<f32>(0.96, 0.50, 0.36);
	var sky = mix(top, low, smoothstep(0.0, 1.0, uv.y));
	// The theme's side of it: dimmed under light words, washed out under dark ones.
	sky = mix(sky * mix(0.95, 0.42, max(k.z, max(k.y, k.w))), mix(sky, vec3<f32>(1.0), 0.62), light);
	let ink = mix(vec3<f32>(0.92, 0.96, 1.0), accent * 0.55, light);
	var c = sky;

	if (kind < 1.5) {
		// Curtains of light, each hung from a line that wanders.
		for (var i = 0; i < 3; i++) {
			let f = f32(i);
			let x = a.x * (1.1 + 0.35 * f) + f * 4.7;
			let line = 0.18 + 0.12 * f + 0.16 * (lv_fbm(vec2<f32>(x * 0.9 + t * 0.03, t * 0.025 + f)) - 0.5) * 2.0;
			let rays = 0.55 + 0.45 * lv_noise(vec2<f32>(x * 14.0 + t * 0.25, t * 0.12 + f * 9.0));
			let d = uv.y - line;
			let glow = smoothstep(-0.03, 0.02, d) * exp(-max(d, 0.0) * (4.6 - f)) * rays;
			let hue = mix(vec3<f32>(0.20, 0.85, 0.62), mix(accent, vec3<f32>(0.55, 0.35, 0.95), 0.5), clamp(f * 0.4 + d * 1.6, 0.0, 1.0));
			c = mix(c, hue, clamp(glow * mix(0.55, 0.42, light), 0.0, 1.0));
		}
	} else if (kind < 2.5) {
		// Three depths of rain, a little aslant, and mist that drifts behind them.
		c = mix(c, ink, 0.10 * lv_fbm(a * 2.0 + vec2<f32>(t * 0.05, 0.0)));
		for (var i = 0; i < 3; i++) {
			let f = f32(i);
			let cols = 46.0 + 34.0 * f;
			let q = vec2<f32>((a.x + a.y * 0.10) * cols, 0.0);
			let id = floor(q.x);
			let r = lv_hash(vec2<f32>(id, f * 17.0));
			let y = a.y * (1.6 + 0.5 * f) - t * (1.5 - 0.3 * f) * (0.8 + 0.4 * r) + r * 11.0;
			let drop = fract(y);
			let here = step(0.45, lv_hash(vec2<f32>(id + 3.0, floor(y) + f * 5.0)));
			let across = 1.0 - smoothstep(0.02, 0.10 + 0.04 * f, abs(fract(q.x) - 0.5));
			c = mix(c, ink, here * across * smoothstep(0.72, 0.99, drop) * (1.0 - smoothstep(0.99, 1.0, drop)) * (0.38 - 0.09 * f));
		}
	} else if (kind < 3.5) {
		// Stars that turn slowly and twinkle, a band of dust, and one that falls now and then. White under a light theme
		// too, on a sky a shade deeper: dark ones look like specks of dirt.
		let ink = vec3<f32>(0.94, 0.97, 1.0);
		c = mix(c, c * vec3<f32>(0.80, 0.86, 0.94), light);
		c = mix(c, mix(ink, accent, 0.4), 0.16 * smoothstep(0.42, 0.85, lv_fbm(vec2<f32>(a.x * 1.4 - a.y * 1.8, a.y * 1.2 + a.x * 0.5) + 3.0)));
		for (var i = 0; i < 3; i++) {
			let f = f32(i);
			let grid = 9.0 + 9.0 * f;
			let q = (a + vec2<f32>(t * 0.0025 * (1.0 + f), t * 0.0008)) * grid;
			let id = floor(q);
			let r = lv_hash(id + f * 31.0);
			let at = vec2<f32>(0.2 + 0.6 * lv_hash(id + 5.0), 0.2 + 0.6 * lv_hash(id + 9.0));
			let d = length(fract(q) - at) / grid * input.size.y;
			let size = 0.5 + 1.1 * r * (1.0 - 0.25 * f);
			let twinkle = 0.62 + 0.38 * sin(t * (0.6 + 1.6 * r) + r * 40.0);
			c = mix(c, ink, (1.0 - smoothstep(size, size + 1.0, d)) * twinkle * step(0.35, r));
		}
		let turn = floor(t / 9.0);
		let go = fract(t / 9.0) * 9.0;
		let start = vec2<f32>(0.3 + 1.1 * lv_hash(vec2<f32>(turn, 1.0)), 0.05 + 0.25 * lv_hash(vec2<f32>(turn, 2.0)));
		let way = normalize(vec2<f32>(-1.0, 0.42));
		let rel = a - (start + way * go * 0.75);
		let along = dot(rel, -way);
		let off = abs(rel.x * way.y - rel.y * way.x) * input.size.y;
		c = mix(c, ink, step(0.0, along) * (1.0 - smoothstep(0.0, 0.16, along)) * (1.0 - smoothstep(0.4, 1.6, off)) * (1.0 - smoothstep(0.5, 0.9, go)));
	} else {
		// The sea in five rows, nearer ones taller and slower, over the sun or the moon.
		let sun = vec2<f32>(input.size.x / input.size.y * 0.72, 0.56);
		c = mix(c, mix(low, vec3<f32>(1.0), 0.45), 0.55 * exp(-pow(length(a - sun) * 4.2, 2.0)));
		for (var i = 0; i < 5; i++) {
			let f = f32(i);
			let h = 0.60 + 0.085 * f + (0.010 + 0.005 * f) * sin(a.x * (7.5 - f) + t * (0.55 - 0.05 * f) + f * 2.1)
				+ (0.006 + 0.003 * f) * sin(a.x * (15.0 - 1.7 * f) - t * 0.4 + f * 4.0);
			let sea = mix(mix(sky, accent, 0.30), mix(vec3<f32>(0.02, 0.05, 0.12), vec3<f32>(1.0), light), 0.18 + 0.13 * f);
			let d = (uv.y - h) * input.size.y;
			c = mix(c, sea, smoothstep(-0.7, 0.7, d));
			c = mix(c, ink, 0.22 * exp(-abs(d) * 0.7) * (1.0 - 0.12 * f));
		}
	}
	// A grain finer than the eye takes the bands out of the sky.
	return vec4<f32>(c + (lv_hash(input.p + fract(t) * 61.0) - 0.5) / 160.0, 1.0);
}
]==]

local clock = ui.state("living_clock", 40)
-- The hour it is, to the minute.
local hour = ui.state("living_hour", 0)
local function now() local d = os.date("*t") hour:set(d.hour + d.min / 60) end

function LV.view(): any
	local function rgb(): { number }
		local h = tostring(Tk.live("accent")):gsub("#", "")
		return { (tonumber(h:sub(1, 2), 16) or 0) / 255, (tonumber(h:sub(3, 4), 16) or 0) / 255, (tonumber(h:sub(5, 6), 16) or 0) / 255, 1 }
	end
	return ui.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, pointer_events = false, aria_hidden = true, bg = "#000000",
		layer_shader = SHADER,
		layer_params = function() return { { KIND[M.pref("nt_live")] or 1, hour:get(), if M.light:get() then 1 else 0, clock:get() }, rgb() } end,
		on_mount = function(el)
			now()
			local minute = 0
			local function tick()
				if not el.mounted then return end
				local still = M.peek("reduce_motion") or not ui.window.active:peek()
				if not still then clock:set(clock:peek() + 1 / 30) end
				minute += if still then 0.5 else 1 / 30
				if minute >= 60 then minute = 0 now() end
				ui.after(if still then 500 else 33, tick)
			end
			tick()
		end }
end

return LV
