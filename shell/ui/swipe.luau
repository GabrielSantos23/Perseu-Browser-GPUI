--!nocheck
-- A theme change carried across the window by a wave (the egui shell's swipe.rs, after ask's kit/theme_swipe): the
-- window is pictured as it showed, the new palette applies at once under the picture, and the picture goes out
-- through a rainbow-rimmed front from the control that changed it. Reduce motion fades it in 150 ms instead.
-- shortcut: a lighter wave than swipe.glsl's (no particles, no edge rim); port the rest if it's missed.
local SW = {}

local WAVE = [[
fn sw_hue(u: f32) -> vec3<f32> {
	return vec3<f32>(0.5) + 0.5 * cos(6.28318 * (vec3<f32>(u) + vec3<f32>(0.0, 0.33, 0.67)));
}
// params[0]: x the front's travel (eased, 0 to 1), y the glow; params[1].xy the origin in points.
fn layer(input: LayerInput) -> vec4<f32> {
	let travel = input.params[0].x;
	let glow = input.params[0].y;
	let o = input.params[1].xy;
	let size = input.size;
	let reach = max(max(length(o), length(o - vec2<f32>(size.x, 0.0))), max(length(o - vec2<f32>(0.0, size.y)), length(o - size)));
	let raw = input.p - o;
	let len = max(length(raw), 0.001);
	let ang = atan2(raw.y, raw.x);
	let wob = (14.0 * sin(ang * 5.0 + input.time * 1.3) + 8.0 * sin(ang * 11.0 - input.time * 2.1)) * min(travel * 4.0, 1.0);
	let d = len - travel * (reach + 180.0) + wob;
	let n = raw / len;
	let lens = exp(-(d / 120.0) * (d / 120.0)) * glow;
	let shift = n * 30.0 * lens;
	let r = zgx_sample(input.p - shift * 1.35);
	let g = zgx_sample(input.p - shift);
	let b = zgx_sample(input.p - shift * 0.65);
	let cover = smoothstep(-40.0, 40.0, d);
	let pic = vec4<f32>(r.r, g.g, b.b, g.a) * cover;
	let band = exp(-(d / 70.0) * (d / 70.0)) * glow * 0.85;
	let col = sw_hue(ang / 6.28318 + input.time * 0.15 + d * 0.002);
	return vec4<f32>(pic.rgb * (1.0 - band) + col * band, pic.a * (1.0 - band) + band);
}
]]
local shader = ui.layer_shader(WAVE)
local DURATION = 2190

local root: any = nil
local pic = ui.state("swipe_pic", "")
local progress = ui.state("swipe_t", 0)
local fade = ui.state("swipe_fade", 1)
local origin = { -1, -1 }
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
	if still then
		anime.animate(fade, { value = 0, duration = 150 })
		running = ui.after(160, function() running = nil pic:set("") end)
	else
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
			local p = progress:get()
			local travel = 1 - (1 - math.min(p * 2190 / 2280, 1)) ^ 3
			local glow = math.min(p / 0.03, 1) * (1 - math.clamp((p - 0.6) / 0.4, 0, 1))
			return { { travel, glow, 0, 0 }, { origin[1], origin[2], 0, 0 } }
		end,
	})
end

return SW
