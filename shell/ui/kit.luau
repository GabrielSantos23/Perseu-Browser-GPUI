--!nocheck
-- The pieces every surface uses (kit/*): glyphs, tooltips, icon buttons, menu rows and panels, switches, segmented
-- controls and selects. Colours are palette tokens; sizes are the tokens' numbers.
local Tk = require("./tokens")
local T = Tk
local ICONS = require("./icon_data")
local K = {}
local c, t, S, R = Tk.c, Tk.t, Tk.size, Tk.radius

---------- Glyphs ----------
-- An icon (ui/icon_data.luau says how one is written) is drawn as SVG markup for a moment `t` ms into its hover
-- motion, eased back by `b` (1 while hovered, to 0 once the pointer has left): zgx moves a whole SVG, not the parts
-- inside one, so a moving icon is markup made again each frame. At rest (`b` 0) it is one string, made once.
local EASES: { [string]: (number) -> number } = {
	linear = function(x) return x end,
	["in"] = T.bezier(0.42, 0, 1, 1), out = T.bezier(0, 0, 0.58, 1), inOut = T.bezier(0.42, 0, 0.58, 1),
	soft = T.bezier(0.25, 0.1, 0.35, 1), -- motion's own ease for opacity and path drawing
}
local REST = { x = 0, y = 0, rotate = 0, scale = 1, sx = 1, sy = 1, opacity = 1, draw = 1, shift = 0, fill = 0 }
local KEYS = { "x", "y", "rotate", "scale", "sx", "sy", "opacity", "draw", "shift", "fill", "d" }
-- A spring { k, c, m } from 0 to 1, as motion's: how long it takes to settle (ms), and where it is at a share of that.
local function springOf(s: any): (number, (number) -> number)
	local k, c, m = s.k or 100, s.c or 10, s.m or 1
	local w, z = math.sqrt(k / m), c / (2 * math.sqrt(k * m))
	local dur = math.min(3000, math.log(500) / (z * w) * 1000)
	if z < 1 then
		local wd = w * math.sqrt(1 - z * z)
		return dur, function(u)
			local t = u * dur / 1000
			return 1 - math.exp(-z * w * t) * (math.cos(wd * t) + z * w / wd * math.sin(wd * t))
		end
	end
	return dur, function(u) local t = u * dur / 1000 return 1 - math.exp(-w * t) * (1 + w * t) end
end
-- Path data's numbers, and the text between them, so frames with the same shape can be morphed.
local NUM = "[%-%+]?%d*%.?%d+"
local function splitPath(d: string): ({ string }, { number })
	local gaps, nums, at = {}, {}, 1
	while true do
		local s, e = string.find(d, NUM, at)
		if not s then break end
		local gap = string.sub(d, at, s - 1)
		table.insert(gaps, if gap == "" then " " else gap)
		table.insert(nums, tonumber(string.sub(d, s, e)) :: number)
		at = e + 1
	end
	table.insert(gaps, string.sub(d, at))
	return gaps, nums
end
local function num(v: number): string return tostring(math.round(v * 1000) / 1000) end
local function joinPath(gaps: { string }, nums: { number }): string
	local out = {}
	for i, n in nums do out[#out + 1] = gaps[i]; out[#out + 1] = num(n) end
	out[#out + 1] = gaps[#gaps]
	return table.concat(out)
end
local function lerp(a: any, b: any, s: number): any
	if type(a) == "number" then return a + (b - a) * s end
	local out = table.create(#a)
	for i, v in a do out[i] = v + (b[i] - v) * s end
	return out
end
-- A key's sampler: its value `t` ms into the motion, and when it is done (inf while it repeats for good).
local function sampler(part: any, key: string): ((number) -> any, number)
	local v = part[key]
	local tm = (part.per and part.per[key]) or part
	local frames = if type(v) == "table" then table.clone(v) else { REST[key], v }
	if key == "d" then
		for i, f in frames do local _, n = splitPath(f) frames[i] = n end
	end
	local n, delay, rep, times = #frames, tm.delay or 0, tm.rep or 0, tm.times
	local ease, dur = tm.ease, tm.dur
	local spring: ((number) -> number)?
	if type(ease) == "table" and ease.k then
		dur, spring = springOf(ease)
	else
		dur = dur or 300
		ease = if type(ease) == "table" then T.bezier(ease[1], ease[2], ease[3], ease[4]) else EASES[ease or (if tm.dur then "inOut" else "soft")]
	end
	local rest = if key == "d" then frames[1] else REST[key]
	local function at(t: number): any
		local lt = t - delay
		if lt < 0 then return rest end
		if spring then return lerp(frames[1], frames[n], spring(math.min(lt / dur, 1))) end
		local cycle, u
		if lt >= dur * (rep + 1) then cycle, u = rep, 1 else cycle = math.floor(lt / dur); u = (lt - cycle * dur) / dur end
		if part.yoyo and cycle % 2 == 1 then u = 1 - u end
		local function place(i: number): number return if times then times[i] else (i - 1) / (n - 1) end
		local i = 1
		while i < n - 1 and u > place(i + 1) do i += 1 end
		local a, b = place(i), place(i + 1)
		local s = if b > a then math.clamp((u - a) / (b - a), 0, 1) else 1
		return lerp(frames[i], frames[i + 1], ease(s))
	end
	return at, delay + dur * (rep + 1)
end
-- An icon's parts, read once: its samplers, its markup and how long its motion runs.
local function compile(part: any): any
	if type(part) == "string" then return { markup = part, total = 0 } end
	local c = { s = {}, kids = {}, total = 0, o = part.o or { 12, 12 }, d = part.d }
	for _, key in KEYS do
		if part[key] ~= nil and (key ~= "d" or type(part.d) == "table") then
			local at, ends = sampler(part, key)
			c.s[key] = at
			c.total = math.max(c.total, ends)
		end
	end
	if type(part.d) == "table" then c.gaps = splitPath(part.d[1]) end
	for _, kid in ipairs(part) do
		local k = compile(kid)
		table.insert(c.kids, k)
		c.total = math.max(c.total, k.total)
	end
	return c
end
-- A glyph with no motion of its own (the Hugeicons) takes this one: a small pop.
local function withDefault(icon: any): any
	if type(icon) == "string" then return { scale = { 1, 1.12, 0.96, 1 }, dur = 450, icon } end
	return icon
end
local compiled: { [string]: any } = {}
local function compiledOf(name: string): any
	local hit = compiled[name]
	if not hit then
		hit = compile(withDefault(ICONS[name] or ICONS["x"]))
		compiled[name] = hit
	end
	return hit
end
local lengths: { [string]: number } = {}
local function draw(c: any, t: number, b: number): string
	if c.markup then return c.markup end
	local function val(key: string): any
		local at = c.s[key]
		if not at then return REST[key] end
		local rest = at(-math.huge)
		if b == 0 then return rest end
		return lerp(rest, at(t), b)
	end
	local inner
	if c.d then
		local d = if c.gaps then joinPath(c.gaps, val("d")) else c.d
		local L, O, F = val("draw"), val("shift"), val("fill")
		local attrs = ""
		if L ~= 1 or O ~= 0 then
			-- resvg has no pathLength, so motion's normalized dashes are scaled by the path's own length.
			local len = lengths[d] or anime.svg.getTotalLength(d)
			lengths[d] = len
			attrs = ` stroke-dasharray="{num(math.max(L, 0) * len)} {num(len)}" stroke-dashoffset="{num(-O * len)}"`
		end
		if F > 0 then attrs ..= ` fill="currentColor" fill-opacity="{num(F)}"` end
		inner = `<path d="{d}"{attrs}/>`
	else
		local out = {}
		for i, k in c.kids do out[i] = draw(k, t, b) end
		inner = table.concat(out)
	end
	local x, y, r = val("x"), val("y"), val("rotate")
	local s = val("scale")
	local sx, sy, op = s * val("sx"), s * val("sy"), val("opacity")
	local tf = {}
	if x ~= 0 or y ~= 0 then table.insert(tf, `translate({num(x)} {num(y)})`) end
	if r ~= 0 or sx ~= 1 or sy ~= 1 then
		local ox, oy = c.o[1], c.o[2]
		table.insert(tf, `translate({ox} {oy})`)
		if r ~= 0 then table.insert(tf, `rotate({num(r)})`) end
		if sx ~= 1 or sy ~= 1 then table.insert(tf, `scale({num(sx)} {num(sy)})`) end
		table.insert(tf, `translate({-ox} {-oy})`)
	end
	if #tf == 0 and op == 1 then return inner end
	local g = "<g"
	if #tf > 0 then g ..= ` transform="{table.concat(tf, " ")}"` end
	if op ~= 1 then g ..= ` opacity="{num(math.clamp(op, 0, 1))}"` end
	return `{g}>{inner}</g>`
end
local function wrap(body: string): string
	return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>`
end
local svgs: { [string]: string } = {}
function K.svg(name: string): string
	local hit = svgs[name]
	if hit then
		return hit
	end
	hit = wrap(draw(compiledOf(name), 0, 0))
	svgs[name] = hit
	return hit
end
-- The glyph `t` ms into its hover motion, eased back to rest by `b` (0 at rest).
function K.svgAt(name: string, t: number, b: number): string
	if b == 0 then return K.svg(name) end
	return wrap(draw(compiledOf(name), t, b))
end
-- How long a glyph's hover motion runs, in ms (math.huge for one that loops while hovered).
function K.motionLength(name: string): number return compiledOf(name).total end

-- A glyph's hover motion, for its control's `on_hover`: `play(inside)` starts it as the pointer comes in (unless
-- the system asks for reduced motion) and eases it back as the pointer leaves. `name` may be a function, as K.icon's.
local motionCount = 0
local LOOP_MS = 600000 -- a motion that loops while hovered runs this long at most
function K.motion(name: string | (() -> string)): any
	motionCount += 1
	local clock = ui.state("icon_clock_" .. motionCount, 0)
	local back = ui.state("icon_back_" .. motionCount, 0)
	local m = { clock = clock, back = back, name = name }
	function m.play(inside: boolean)
		anime.utils.remove(clock)
		anime.utils.remove(back)
		if inside then
			if ui.prefers.reduced_motion:peek() then back:set(0) return end
			local n = if type(name) == "function" then name() else name
			local total = math.min(K.motionLength(n), LOOP_MS)
			-- Back before it had eased home: it goes on from where it shows, not from its first frame.
			local from = if back:peek() > 0 then math.min(clock:peek(), total) else 0
			if from > 0 then
				anime.animate(back, { value = 1, duration = Tk.motion.fast, ease = Tk.ease.out })
			else
				back:set(1)
			end
			clock:set(from)
			anime.animate(clock, { value = total, duration = total - from, ease = "linear" })
		elseif back:peek() > 0 then
			anime.animate(back, { value = 0, duration = Tk.motion.medium, ease = Tk.ease.out })
		end
	end
	return m
end

-- A glyph `size` points square, in `color` (a token, a colour, or "currentColor": its parent's text colour).
-- `motion` (K.motion) moves it while its control is hovered; without one it stays still.
function K.icon(name: string | (() -> string), size: number?, color: any?, extra: any?, motion: any?): any
	local s = size or 15
	local props: any = {
		w = s, h = s, shrink = 0, pointer_events = false, tint = color or "currentColor",
	}
	if motion then
		props.src = function()
			local n = if type(name) == "function" then name() else name
			local b = motion.back:get()
			if b == 0 then return "code:" .. K.svg(n) end
			return "code:" .. K.svgAt(n, motion.clock:get(), b)
		end
	elseif type(name) == "function" then
		props.src = function() return "code:" .. K.svg(name()) end
	else
		props.code = K.svg(name)
	end
	if extra then
		for k, v in extra do props[k] = v end
	end
	return ui.svg(props)
end

---------- Text ----------
local L = require("./l10n")
function K.text(content: any, role: string?, color: any?, extra: any?): any
	-- In the language picked (ui/l10n.luau), unless it's data (`literal`).
	if not (extra and extra.literal) then content = L.wrap(content) end
	local props: any = { content, text_size = t(role or "body"), color = color or c("text"), literal = type(content) == "string" }
	if extra then
		for k, v in extra do props[k] = v end
	end
	return ui.text(props)
end

-- A command's keys (model.luau's M.SHORTCUTS: "ctrl+shift+t"), a cap each.
function K.keycaps(keys: string, color: any?): any
	local out = { gap = 4, items = "center" }
	for part in keys:gmatch("[^+]+") do
		local label = if #part == 1 then part:upper() else part:sub(1, 1):upper() .. part:sub(2)
		table.insert(out, K.div { h = 22, min_w = 22, px = 6, rounded = 5, items = "center", justify = "center", bg = c("set_control"),
			K.text(label, "small", color or c("text_secondary")) })
	end
	return K.row(out)
end

---------- Tooltips (kit/tooltip: the ink pill, 26 high, 500 ms) ----------
function K.tip(label: string, keys: string?): any
	return ui.row {
		h = S.tooltip, px = 8, gap = 8, rounded = R.sm, bg = c("ink"), items = "center",
		K.text(label, "small", c("on_ink")),
		keys and K.text(keys, "keys", c("on_ink"), { opacity = 0.6 }) or nil,
	}
end
function K.tipProps(props: any, label: string?, keys: string?)
	if label then
		props.tooltip = K.tip(label, keys)
		props.tooltip_delay = Tk.motion.tooltip
		props.tooltip_placement = { side = "bottom", align = "center", offset = 6 }
	end
	return props
end

---------- Icon buttons (kit/button icon_button: 28, glyph 15, raised on hover, 0.94 press) ----------
-- o: { id?, icon, size?, glyph?, tip?, keys?, run, disabled?, round?, color?, rounded?, extra? }
-- perseus: the egui shell's hover fill, 90 ms in and out (MECHANICS.md › Motion: "Hover fills 90 ms"). zgx's
-- `hover.bg` is instant, so `props.hover.bg` becomes a layer under the content whose opacity tweens.
local fadeCount = 0
local fadeHots = {}
-- Every hover fill out: the pointer can leave with no word of it (the window minimized, maximized or restored from
-- one of its buttons), and the fill stayed lit until the pointer came back.
function K.clearHover()
	for _, h in fadeHots do if h:peek() then h:set(false) end end
end
ui.effect(function()
	ui.window.size:get()
	ui.window.maximized:get()
	ui.after(0, K.clearHover)
end)
function K.fade(props: any): any
	local lit = props.hover and props.hover.bg
	if not lit then return props end
	fadeCount += 1
	-- `props.hot`: a state the caller also lights (the window's corner lights Close, ui/app.luau).
	local hot = props.hot or ui.state("hover_fade_" .. fadeCount, false)
	props.hot = nil
	table.insert(fadeHots, hot)
	local hover = table.clone(props.hover)
	hover.bg = nil
	props.hover = if next(hover) then hover else nil
	-- An absolute box holds the layer already; with both set, which one won was the order zgx read them in.
	if not props.absolute then props.relative = true end
	local inner = props.on_hover
	props.on_hover = function(inside: boolean)
		hot:set(inside)
		if inner then inner(inside) end
	end
	table.insert(props, 1, ui.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, bg = lit, pointer_events = false,
		rounded = props.rounded, corners = props.corners, opacity = ui.tween(hot, { duration = Tk.motion.fast, ease = Tk.ease.out }) })
	return props
end

-- Keyboard focus on what a press runs: zgx rings its buttons alone. Inside the edge, where a list's clip can't cut it.
-- A thin second ring within keeps it seen on a fill of the same shade.
local RING = { outline = 2, outline_color = c("text_secondary"), outline_offset = -2, outline_inner = 1, outline_inner_color = c("page") }

-- Every hover fill in the shell eases: the screens build through these, which take their props through K.fade.
for _, name in { "row", "div", "column", "button" } do
	local build = ui[name]
	K[name] = function(props: any, ...)
		if type(props) == "table" and type(props.hover) == "table" and props.hover.bg ~= nil then K.fade(props) end
		if name ~= "button" and type(props) == "table" and props.on_click and props.focus == nil then props.focus = RING end
		-- Corners ease out of their sides; a pill's or a circle's stay round (zgx).
		if type(props) == "table" and props.rounded and props.corner_curve == nil then props.corner_curve = "continuous" end
		return build(props, ...)
	end
end

function K.iconButton(o: any): any
	local size = o.size or S.icon_button
	local props: any = {
		id = o.id, w = size, h = size, px = 0, py = 0, shrink = 0, justify = "center", items = "center",
		rounded = if o.round then size / 2 else (o.rounded or R.control), bg = "#00000000",
		color = o.color or c("text_secondary"), hover = { bg = c("raised"), color = c("text") },
		disabled = o.disabled, on_click = o.run,
		label = o.tip or o.icon,
	}
	-- Its glyph moves while it's hovered (and not disabled), on top of the hover fill.
	local motion = K.motion(o.icon)
	table.insert(props, K.icon(o.icon, o.glyph or 15, "currentColor", o.glyph_extra, motion))
	if o.extra then
		for k, v in o.extra do props[k] = v end
	end
	local inner = props.on_hover
	props.on_hover = function(inside: boolean)
		local off = o.disabled
		if type(off) == "function" then off = off() elseif type(off) == "table" then off = off:peek() end
		motion.play(inside and not off)
		if inner then inner(inside) end
	end
	return ui.button(K.tipProps(K.fade(props), o.tip, o.keys))
end

---------- Menus (kit/menu: r 10, elevated, strong edge, raised shadow, rows 30, a bar marks the chosen) ----------
K.SHADOW_RAISED = { { x = 0, y = 12, blur = 28, spread = 0, color = "#00000066" }, { x = 0, y = 2, blur = 6, spread = 0, color = "#00000040" } }
K.SHADOW_OVERLAY = { { x = 0, y = 16, blur = 40, spread = 0, color = "#00000080" }, { x = 0, y = 2, blur = 6, spread = 0, color = "#0000004D" } }
function K.panelStyle(w: number?): any
	return { w = w or S.menu_w, p = 4, gap = 0, bg = c("elevated"), rounded = R.lg, border = 1,
		border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_RAISED }
end
K.contextStyle = { p = 4, gap = 0, bg = c("elevated"), rounded = R.lg, border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_RAISED }

local subCount = 0
local menuCount = 0
-- A menu's rows from a spec list: "sep", { header = text }, or { label, icon?, keys?, run?, danger?, checked?, current?,
-- disabled?, note?, desc?, thumb? (a function giving a leading node), sub? (a spec list) }.
function K.items(list: { any }): { any }
	-- perseus: the egui shell's one highlight (overlay.rs): it slides between rows in 70 ms and fades in and out in
	-- 90, under the rows; row places come from their known heights (the panel's pad 4 first).
	menuCount += 1
	local hy = ui.state("menu_hy_" .. menuCount, 0)
	local hh = ui.state("menu_hh_" .. menuCount, S.menu_row)
	local ha = ui.state("menu_ha_" .. menuCount, 0)
	-- Places are read from the rows themselves as the pointer comes (a zgx menu item is taller than its row).
	local hlEl: any = nil
	local function slide(rowEl: any, inside: boolean)
		if not inside then
			anime.animate(ha, { value = 0, duration = Tk.motion.fast, ease = Tk.ease.out })
			return
		end
		if not (hlEl and rowEl) then return end
		local top = rowEl.y - (hlEl.y - hy:peek())
		if ha:peek() < 0.01 then
			hy:set(top)
			hh:set(rowEl.height)
		else
			anime.animate(hy, { value = top, duration = 70, ease = Tk.ease.out })
			anime.animate(hh, { value = rowEl.height, duration = 70, ease = Tk.ease.out })
		end
		anime.animate(ha, { value = 1, duration = Tk.motion.fast, ease = Tk.ease.out })
	end
	local out = { ui.div { absolute = true, left = 4, right = 4, top = hy, h = hh, rounded = R.sm, bg = c("selected"),
		opacity = ha, pointer_events = false, on_mount = function(el) hlEl = el end } }
	for _, it in list do
		if it == "sep" then
			table.insert(out, ui.div { h = 9, py = 4, px = 4, shrink = 0, ui.div { h = 1, w_full = true, bg = c("line") } })
		elseif it.header then
			table.insert(out, ui.row { h = S.menu_header, px = 8, pb = 5, items = "end", shrink = 0,
				K.text(it.header, "small", c("text_tertiary"), { truncate = true }) })
		else
			local ink = if it.disabled then c("text_faint") elseif it.danger then c("error") else c("text")
			local glyph = if it.disabled then c("text_faint") elseif it.danger then c("error") else c("text_secondary")
			local tall = if it.thumb then 54 elseif it.desc then 46 else S.menu_row
			local label = if it.desc then ui.column { grow = 1, shrink = 1, min_w = 0, gap = 2,
					K.text(it.label, "body", ink, { weight = if it.checked then 500 else 400, truncate = true }),
					K.text(it.desc, "small", if it.disabled then c("text_faint") else c("text_muted"), { wrap = true, lines = 2 }) }
				else K.text(it.label, "body", ink, { weight = if it.checked then 500 else 400, truncate = true, shrink = 1, min_w = 0 })
			local rowEl: any = nil
			local motion = it.icon and K.motion(it.icon) or nil
			local row = ui.row {
				w_full = true, h = tall, px = 8, gap = if it.thumb then 10 else 9, items = "center", rounded = R.sm,
				relative = true, bg = if it.current then c("active") else nil,
				on_mount = function(el) rowEl = el end,
				on_hover = function(inside: boolean)
					if it.disabled then return end
					slide(rowEl, inside)
					if motion then motion.play(inside) end
				end,
				it.checked and ui.div { absolute = true, left = -3, top = (tall - 14) / 2, w = 2, h = 14, rounded = 1, bg = c("ink") } or nil,
				it.thumb and it.thumb() or nil,
				-- perseus: a small glyph of its own (a search engine's tile), the row's height kept.
				it.lead and it.lead() or nil,
				it.icon and K.icon(it.icon, 14, glyph, nil, motion) or nil,
				-- perseus: an image of its own (an extension's icon, `host:…`).
				it.image and ui.image { src = it.image, w = 14, h = 14, shrink = 0, pointer_events = false } or nil,
				label,
				it.note and K.text(it.note, "section", c("text_tertiary"), { shrink = 0 }) or nil,
				ui.div { grow = 1 },
				it.keys and K.text(it.keys, "keys", c("text_muted"), { shrink = 0 }) or nil,
				it.sub and K.icon("chevron-right", 12, c("text_muted")) or nil,
			}
			if it.sub then
				subCount += 1
				table.insert(out, ui.submenu(K.merge(K.panelStyle(it.sub_w or S.submenu_w), {
					open = ui.state("submenu_" .. it.label .. subCount, false), label = it.label, disabled = it.disabled,
					trigger = ui.menu_item { label = it.label, p = 0, row },
					table.unpack(K.items(it.sub)),
				})))
			else
				table.insert(out, ui.menu_item { label = it.label, p = 0, disabled = it.disabled, on_click = it.run, row })
			end
		end
	end
	return out
end
-- The menus' one sliding highlight for any list (Settings' nav): `node` goes first in a `relative` list; each row
-- calls `slide(el, inside)` from its on_hover with the element its on_mount gave.
local slideCount = 0
function K.hoverSlide(inset: number?, radius: number?): (any, (any, boolean) -> ())
	slideCount += 1
	local hy = ui.state("slide_hy_" .. slideCount, 0)
	local hh = ui.state("slide_hh_" .. slideCount, 30)
	local ha = ui.state("slide_ha_" .. slideCount, 0)
	local hlEl: any = nil
	local function slide(rowEl: any, inside: boolean)
		if not inside then
			anime.animate(ha, { value = 0, duration = Tk.motion.fast, ease = Tk.ease.out })
			return
		end
		if not (hlEl and rowEl) then return end
		local top = rowEl.y - (hlEl.y - hy:peek())
		if ha:peek() < 0.01 then
			hy:set(top)
			hh:set(rowEl.height)
		else
			anime.animate(hy, { value = top, duration = 70, ease = Tk.ease.out })
			anime.animate(hh, { value = rowEl.height, duration = 70, ease = Tk.ease.out })
		end
		anime.animate(ha, { value = 1, duration = Tk.motion.fast, ease = Tk.ease.out })
	end
	local node = ui.div { absolute = true, left = inset or 0, right = inset or 0, top = hy, h = hh, rounded = radius or R.sm,
		bg = c("raised"), opacity = ha, pointer_events = false, on_mount = function(el) hlEl = el end }
	return node, slide
end
function K.merge(a: any, ...: any): any
	local out = table.clone(a)
	for _, more in { ... } do
		for k, v in more do
			if type(k) == "number" then table.insert(out, v) else out[k] = v end
		end
	end
	return out
end
-- A context menu for a node: `build()` gives the spec list at the click.
function K.context(build: () -> { any }?): any
	return function()
		local spec = build()
		return if spec then K.items(spec) else nil
	end
end
-- A menu hung from `anchor`, open while `open` (a state) says so.
-- Every menu's open state, so a press in the page (which zgx never hears) closes them all (K.closeMenus).
local menuStates = {}
function K.closeMenus()
	for _, st in menuStates do pcall(function() st:set(false) end) end
end
function K.menu(open: any, anchor: any, build: () -> { any }, opts: any?): any
	opts = opts or {}
	if type(open) ~= "function" and not table.find(menuStates, open) then table.insert(menuStates, open) end
	local props = K.panelStyle(opts.w)
	props.open = open
	props.anchor = anchor
	props.placement = opts.placement or { side = "bottom", align = "start", offset = 6 }
	props.build = function()
		local list = build()
		local rows = ui.column(K.merge({ w_full = true, gap = 0 }, K.items(list)))
		-- Longer than a window may be tall (the languages): it scrolls. `whole` shows every row the screen has room
		-- for: a menu is a window of its own, and moves up to fit.
		local full, room = 0, if opts.whole then ui.shared("screen_h", 720):peek() - 24 else 12 * S.menu_row
		for _, it in list do full += if it == "sep" then 9 elseif it.header then S.menu_header else S.menu_row + 4 end
		return if #list > 16 and full > room then ui.scroll { w_full = true, h = room, rows } else rows
	end
	return ui.menu(props)
end

---------- Switch (kit/toggle: 32×18, the knob on springs) ----------
function K.switch(value: any, on_change: (boolean) -> (), disabled: any?): any
	local on = if type(value) == "function" then ui.computed(value) else value
	return ui.div {
		w = 32, h = 18, rounded = 9, shrink = 0, relative = true, role = "switch",
		checked = function() return on:get() end, focusable = true, disabled = disabled, focus = RING,
		bg = ui.tween(on, { from = c("active"), to = c("accent"), duration = Tk.motion.fast }),
		on_click = function() on_change(not on:peek()) end,
		ui.div {
			absolute = true, left = 2, top = 2, w = 14, h = 14, rounded = 7, pointer_events = false,
			x = ui.spring(on, { from = 0, to = 14, stiffness = 900, damping = 42 }),
			bg = ui.tween(on, { from = c("text_muted"), to = c("on_accent"), duration = Tk.motion.fast }),
		},
	}
end

---------- Segmented (settings C.Segmented: 28, p 2, r 9; one pill r 7 slides) ----------
K.Segmented = ui.component(function(p: any)
	local options: { { string } } = p.options
	local widths, xs, total = {}, {}, 4
	for i, o in options do
		-- Room for its longer wording (ui/l10n.luau): the language can change under it.
		widths[i] = p.option_w or math.max(48, L.longest(o[2]) * 7.2 + 24 + (if o[3] then 20 else 0))
		xs[i] = total - 2
		total += widths[i]
	end
	local function index(): number
		local v = p.get()
		for i, o in options do
			if o[1] == v then return i end
		end
		return 1
	end
	local at = ui.use_state(xs[index()])
	local w = ui.use_state(widths[index()])
	ui.effect(function()
		local i = index()
		anime.animate(at, { value = xs[i], duration = Tk.motion.medium, ease = Tk.ease.out })
		anime.animate(w, { value = widths[i], duration = Tk.motion.medium, ease = Tk.ease.out })
	end)
	local H = p.h or 28
	local row: any = { h = H, p = 2, rounded = p.rounded or 9, bg = c("set_control"), relative = true, shrink = 0, items = "center",
		disabled = p.disabled, w = total,
		ui.div { absolute = true, top = 2, left = function() return 2 + at:get() end, w = w, h = H - 4, rounded = (p.rounded or 9) - 2,
			bg = function() return if p.light and p.light() then c("elevated") else c("active") end,
			shadow = { x = 0, y = 1, blur = 2, spread = 0, color = "#0000002E" }, pointer_events = false } }
	for i, o in options do
		table.insert(row, ui.div {
			w = widths[i], h = H - 4, items = "center", justify = "center", rounded = 7, z = 1, direction = "row", gap = 6, focus = RING,
			on_click = function() if p.get() ~= o[1] then p.set(o[1]) end end,
			o[3] and K.icon(o[3], 13, function() return if index() == i then c("text") else c("text_secondary") end) or nil,
			ui.text { weight = function() return if index() == i then 600 else 500 end, L.wrap(o[2]), literal = true, text_size = t("body"), pointer_events = false,
				color = function() return if index() == i then c("text") else c("text_secondary") end },
		})
	end
	return ui.row(row)
end)

---------- Select (settings C.Select: 28, pl 10, pr 8, r 7, the control wash; a menu under it) ----------
K.Select = ui.component(function(p: any)
	local open = ui.use_state(false)
	-- An option: { id, label, lead? (a function making its glyph), note? (shown at its end in the menu) }.
	local function current(): any
		for _, o in p.options do
			if o[1] == p.get() then return o end
		end
		return nil
	end
	local function label(): string
		local o = current()
		return if o then o[2] else tostring(p.get())
	end
	local hasLead = false
	for _, o in p.options do if o[3] then hasLead = true end end
	local trigger = ui.row {
		h = 28, pl = if hasLead then 7 else 10, pr = 8, gap = 6, rounded = R.control, items = "center", shrink = 0, min_w = p.w or 120,
		bg = function() return if open:get() then c("set_control_hover") else c("set_control") end,
		hover = { bg = c("set_control_hover") }, on_click = ui.toggle(open), focus = RING,
		hasLead and ui.switch(function() return tostring(p.get()) end, (function()
			local cases = {}
			for _, o in p.options do if o[3] then cases[tostring(o[1])] = function() return o[3]() end end end
			return cases
		end)()) or nil,
		ui.text { L.wrap(label), text_size = t("body"), color = c("text"), grow = 1, truncate = true },
		K.icon("chevrons-up-down", 12, c("text_muted")),
	}
	return K.menu(open, trigger, function()
		local items = {}
		for _, o in p.options do
			table.insert(items, { label = o[2], checked = o[1] == p.get(), lead = o[3], keys = o[4], run = function() p.set(o[1]) end })
		end
		-- After a line, what else it offers (Add search engine…).
		if p.more then
			table.insert(items, "sep")
			for _, it in p.more do table.insert(items, it) end
		end
		return items
	end, { w = math.max(p.w or 120, p.menu_w or 180) })
end)

---------- Spinner: a ring that turns while it's on screen (still with motion reduced) ----------
function K.spinner(size: number): any
	return K.div { w = size, h = size, shrink = 0, label = "Loading", role = "img", pointer_events = false,
		on_mount = function(el)
			if require("./model").peek("reduce_motion") then return end
			anime.animate(el, { rotate = 360, duration = 900, ease = "linear", loop = true })
		end,
		K.icon("loader-circle", size, c("text_secondary")) }
end

---------- Window glyphs (B.windowGlyph, 10 points) ----------
local WINDOW = {
	minimize = [[<path d="M0.5 5h9"/>]],
	maximize = [[<rect x="0.5" y="0.5" width="9" height="9" rx="1"/>]],
	restore = [[<rect x="0.5" y="2.5" width="7" height="7" rx="1"/><path d="M2.5 0.5h7v7"/>]],
	close = [[<path d="M0.5 0.5l9 9M9.5 0.5l-9 9"/>]],
}
function K.windowGlyph(kind: string): any
	return ui.svg { w = 10, h = 10, pointer_events = false, tint = "currentColor",
		code = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" fill="none" stroke="#fff" stroke-width="1">{WINDOW[kind]}</svg>` }
end

return K
