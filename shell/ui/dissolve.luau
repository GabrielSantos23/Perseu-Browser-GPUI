--!strict
-- A closed tab goes in dots: a stand-in for its row, drawn where it was, comes apart from its left end and drifts
-- off as the others move up. Reduce motion leaves it out.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t = Tk.c, Tk.t

local DV = {}
local DURATION, KEEP = 460, 400
local SHADER = ui.layer_shader [==[
fn dv_rand(v: vec2<f32>) -> f32 { return fract(sin(dot(v, vec2<f32>(12.9898, 78.233))) * 43758.547); }

// params[0].x: how far along (0 to 1). Cells of 2.5 points, each let go in its turn, then a dot that drifts and shrinks.
fn layer(input: LayerInput) -> vec4<f32> {
	let cell = 2.5;
	let done = input.params[0].x;
	let home = floor(input.p / cell);
	for (var j = -4; j <= 4; j++) {
		for (var i = -6; i <= 1; i++) {
			let at = home + vec2<f32>(f32(i), f32(j));
			let centre = (at + 0.5) * cell;
			if (centre.x < 0.0 || centre.y < 0.0 || centre.x > input.size.x || centre.y > input.size.y) { continue; }
			let r = dv_rand(at);
			let k = clamp((done - 0.45 * centre.x / input.size.x - 0.15 * r) / 0.4, 0.0, 1.0);
			if (k <= 0.0) {
				if (i == 0 && j == 0) { return zgx_sample(input.p); }
				continue;
			}
			let moved = centre + vec2<f32>(3.0 + 11.0 * r, (dv_rand(at + 7.0) - 0.6) * 16.0) * k * k;
			let radius = cell * 0.5 * (1.0 - k);
			let hit = 1.0 - smoothstep(radius - 0.4, radius + 0.4, length(input.p - moved));
			if (hit > 0.0 && radius > 0.1) {
				let colour = zgx_sample(centre);
				return vec4<f32>(colour.rgb, colour.a * hit);
			}
		}
	}
	return vec4<f32>(0.0);
}
]==]

local ghosts = ui.state("dissolve", {} :: { any })
-- The places kept in the list for a while: after which tab (0: before them all), in which space, and how wide.
local gaps = ui.state("dissolve_gaps", {} :: { any })
local progress: { [number]: any } = {}
local n = 0

-- Tab `tb`, whose row is the element `el`, is about to close.
function DV.close(tb: any, el: any)
	if M.peek("reduce_motion") or not el or not el.mounted or el.width < 20 or el.x < 0 then return end
	n += 1
	local id = n
	-- The others move up once most of it has gone, not over it.
	if not tb.group and not tb.pinned then
		local before = 0
		for _, other in M.listed() do if other.id == tb.id then break end before = other.id end
		local kept = table.clone(gaps:peek())
		table.insert(kept, { id = tb.id, after = before, space = tb.space, w = el.width })
		gaps:set(kept)
		ui.after(KEEP, function()
			local left = {}
			for _, g in gaps:peek() do if g.id ~= tb.id then table.insert(left, g) end end
			gaps:set(left)
		end)
	end
	progress[id] = ui.state(`dissolve_{id % 8}`, 0)
	progress[id]:set(0)
	local now = table.clone(ghosts:peek())
	table.insert(now, { n = id, tab = tb, on = tb.id == M.active:peek(), x = el.x, y = el.y, w = el.width, h = el.height })
	ghosts:set(now)
	anime.animate(progress[id], { value = 1, duration = DURATION, ease = "linear" })
	ui.after(DURATION + 20, function()
		progress[id] = nil
		local left = {}
		for _, g in ghosts:peek() do if g.n ~= id then table.insert(left, g) end end
		ghosts:set(left)
	end)
end

-- Puts in a list's rows the places kept after tab `id`, and after those that went from there too.
function DV.keep(out: { any }, id: number)
	for _, g in gaps:get() do
		if g.after == id and g.id ~= id and g.space == M.space:get() and not M.tab(g.id) then
			table.insert(out, { key = "gap" .. g.id, gap = g.w })
			DV.keep(out, g.id)
		end
	end
end

function DV.view(): any
	return ui.each(ghosts, function(g: any)
		local at = progress[g.n]
		return K.row { absolute = true, left = g.x, top = g.y, w = g.w, h = g.h, px = 10, gap = 10, items = "center", z = 90, pointer_events = false, aria_hidden = true,
			rounded = 8, bg = if g.on then c("active") else c("raised"),
			layer_shader = SHADER, layer_bleed = 16, layer_params = function() return { { at and at:get() or 1, 0, 0, 0 } } end,
			require("./bar").favicon(g.tab, 14),
			ui.text { g.tab.title, literal = true, text_size = t("body"), color = c("text"), truncate = true, grow = 1, min_w = 0 } }
	end, { key = function(g) return g.n end })
end

return DV
