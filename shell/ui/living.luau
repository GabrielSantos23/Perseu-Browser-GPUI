--!strict
-- Wallpapers that move (Settings › Appearance › New tab, and the Appearance tray): northern lights, rain, a starry
-- night, the sea, or the weather outside, one shader, under the sky of the hour it is. They keep to the theme, dark or light, so what's
-- over them reads. Thirty frames a second and only while the window is in front; still with Reduce motion.
local M = require("./model")
local Tk = require("./tokens")

local LV = {}
LV.OPTIONS = { { "", "Off" }, { "aurora", "Northern lights" }, { "rain", "Rain" }, { "stars", "Stars" }, { "waves", "Waves" }, { "weather", "The weather outside" } }
local KIND: { [string]: number } = { aurora = 1, rain = 2, stars = 3, waves = 4, weather = 5 }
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

fn lv_rain(under: vec3<f32>, a: vec2<f32>, t: f32, ink: vec3<f32>, much: f32) -> vec3<f32> {
	var c = under;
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
		c = mix(c, ink, here * across * smoothstep(0.72, 0.99, drop) * (1.0 - smoothstep(0.99, 1.0, drop)) * (0.38 - 0.09 * f) * much);
	}
	return c;
}
fn lv_stars(under: vec3<f32>, a: vec2<f32>, t: f32, accent: vec3<f32>, tall: f32) -> vec3<f32> {
	var c = under;
	// Stars that turn slowly and twinkle, a band of dust, and one that falls now and then.
	let ink = vec3<f32>(0.94, 0.97, 1.0);
	c = mix(c, mix(ink, accent, 0.4), 0.16 * smoothstep(0.42, 0.85, lv_fbm(vec2<f32>(a.x * 1.4 - a.y * 1.8, a.y * 1.2 + a.x * 0.5) + 3.0)));
	for (var i = 0; i < 3; i++) {
		let f = f32(i);
		let grid = 9.0 + 9.0 * f;
		let q = (a + vec2<f32>(t * 0.0025 * (1.0 + f), t * 0.0008)) * grid;
		let id = floor(q);
		let r = lv_hash(id + f * 31.0);
		let at = vec2<f32>(0.2 + 0.6 * lv_hash(id + 5.0), 0.2 + 0.6 * lv_hash(id + 9.0));
		let d = length(fract(q) - at) / grid * tall;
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
	let off = abs(rel.x * way.y - rel.y * way.x) * tall;
	c = mix(c, ink, step(0.0, along) * (1.0 - smoothstep(0.0, 0.16, along)) * (1.0 - smoothstep(0.4, 1.6, off)) * (1.0 - smoothstep(0.5, 0.9, go)));
	return c;
}
// Flakes at three depths, swaying as they fall.
fn lv_snow(under: vec3<f32>, a: vec2<f32>, t: f32, tall: f32) -> vec3<f32> {
	var c = under;
	for (var i = 0; i < 3; i++) {
		let f = f32(i);
		let grid = 7.0 + 5.0 * f;
		let q = vec2<f32>(a.x + 0.03 * sin(t * 0.5 + a.y * 5.0 + f * 2.0), a.y - t * (0.075 - 0.016 * f)) * grid;
		let id = floor(q);
		let r = lv_hash(id + f * 23.0);
		let at = vec2<f32>(0.2 + 0.6 * lv_hash(id + 5.0), 0.2 + 0.6 * lv_hash(id + 9.0));
		let d = length(fract(q) - at) / grid * tall;
		let size = (1.2 + 2.0 * r) * (1.0 - 0.22 * f);
		c = mix(c, vec3<f32>(1.0), (1.0 - smoothstep(size * 0.5, size + 1.0, d)) * (0.85 - 0.2 * f) * step(0.25, r));
	}
	return c;
}

// params[0]: which one, the hour (0 to 24), light theme (0 or 1), seconds. params[1]: the accent.
// params[2], the weather outside: how much cloud, rain, snow and lightning (0 to 1). params[3].x: day (1) or night.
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
		c = lv_rain(c, a, t, ink, 1.0);
	} else if (kind < 3.5) {
		// White under a light theme too, on a sky a shade deeper: dark ones look like specks of dirt.
		c = lv_stars(mix(c, c * vec3<f32>(0.80, 0.86, 0.94), light), a, t, accent, input.size.y);
	} else if (kind > 4.5) {
		let cloud = input.params[2].x;
		if (input.params[3].x > 0.5) {
			// The sun, up on the right, gone behind the clouds as they fill the sky.
			let far = length(a - vec2<f32>(input.size.x / input.size.y * 0.78, 0.20));
			c = mix(c, vec3<f32>(1.0, 0.93, 0.76), (0.55 * exp(-far * far * 14.0) + 0.85 * (1.0 - smoothstep(0.050, 0.054, far))) * (1.0 - 0.95 * cloud));
		} else {
			c = mix(lv_stars(mix(c, c * vec3<f32>(0.80, 0.86, 0.94), light), a, t, accent, input.size.y), c, cloud);
		}
		// Clouds drift by, whole when the sky is, greyer with rain in them.
		let grey = mix(vec3<f32>(0.62, 0.66, 0.72), vec3<f32>(0.34, 0.37, 0.43), max(input.params[2].y, input.params[2].w));
		let puff = mix(mix(grey * 0.62, sky, 0.35), mix(grey, vec3<f32>(1.0), 0.55), light);
		let body = lv_fbm(vec2<f32>(a.x * 1.5 - t * 0.018, a.y * 3.2)) * 0.65 + lv_fbm(vec2<f32>(a.x * 3.1 - t * 0.03, a.y * 5.5 + 4.0)) * 0.35;
		let edge = 0.78 - 0.62 * cloud;
		c = mix(c, puff * (0.86 + 0.28 * body), smoothstep(edge, edge + 0.22, body + 0.10 * (0.5 - uv.y)) * min(cloud * 2.5, 1.0) * 0.92);
		if (input.params[2].y > 0.0) { c = lv_rain(c, a, t, ink, input.params[2].y); }
		if (input.params[2].z > 0.0) { c = lv_snow(c, a, t, input.size.y); }
		// Lightning far off, a soft double glow every dozen seconds or so: never a hard flash.
		if (input.params[2].w > 0.0) {
			let turn = floor(t / 11.0);
			let since = fract(t / 11.0) * 11.0 - 4.0 * lv_hash(vec2<f32>(turn, 3.0));
			let glow = step(0.0, since) * (smoothstep(0.0, 0.18, since) * exp(-since * 2.6));
			let from_x = input.size.x / input.size.y * lv_hash(vec2<f32>(turn, 4.0));
			c = mix(c, vec3<f32>(0.86, 0.88, 1.0), 0.34 * glow * exp(-pow(length(vec2<f32>(a.x - from_x, a.y * 0.8)) * 1.5, 2.0)));
		}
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

-- What the sky does (ui/widgets.luau `W.sky`, WMO's codes): cloud, rain, snow, lightning. Clear until it's known.
function LV.weather(code: number): { number }
	if code <= 0 then return { 0, 0, 0, 0 } end
	if code <= 2 then return { if code == 1 then 0.3 else 0.5, 0, 0, 0 } end
	if code == 3 then return { 0.9, 0, 0, 0 } end
	if code <= 48 then return { 1, 0, 0, 0 } end
	if code >= 95 then return { 1, 1, 0, 1 } end
	if (code >= 71 and code <= 77) or code == 85 or code == 86 then return { 0.8, 0, 1, 0 } end
	-- Drizzle and light showers fall thinner than the rest.
	return { 0.85, if code <= 57 or code == 61 or code == 80 then 0.55 else 1, 0, 0 }
end
local sky = ui.shared("weather", { city = "", state = "" })

local clock = ui.state("living_clock", 40)
-- The hour it is, to the minute.
local hour = ui.state("living_hour", 0)
local function now() local d = os.date("*t") hour:set(d.hour + d.min / 60) end

function LV.view(): any
	local function rgb(): { number }
		local h = tostring(Tk.live("accent")):gsub("#", "")
		return { (tonumber(h:sub(1, 2), 16) or 0) / 255, (tonumber(h:sub(3, 4), 16) or 0) / 255, (tonumber(h:sub(5, 6), 16) or 0) / 255, 1 }
	end
	local function day(): boolean
		local s = sky:get()
		if s.state == "ok" then return s.day end
		return hour:get() >= 6 and hour:get() < 18.5
	end
	return ui.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, pointer_events = false, aria_hidden = true, bg = "#000000",
		layer_shader = SHADER,
		layer_params = function() return { { KIND[M.pref("nt_live")] or 1, hour:get(), if M.light:get() then 1 else 0, clock:get() }, rgb(),
			LV.weather(if sky:get().state == "ok" then sky:get().code else 0), { if day() then 1 else 0, 0, 0, 0 } } end,
		on_mount = function(el)
			now()
			require("./widgets").weather()
			local minute = 0
			local function tick()
				if not el.mounted then return end
				local still = M.peek("reduce_motion") or not ui.window.active:peek()
				if not still then clock:set(clock:peek() + 1 / 30) end
				minute += if still then 0.5 else 1 / 30
				if minute >= 60 then minute = 0 now() require("./widgets").weather() end
				ui.after(if still then 500 else 33, tick)
			end
			tick()
		end }
end

-- Chosen in the tray or in Settings: the weather needs a city.
function LV.set(v: string)
	M.setPref("nt_live", v)
	if v ~= "weather" then return end
	if M.peekPref("nt_city") == "" then require("./widgets").city() else require("./widgets").weather() end
end

return LV
