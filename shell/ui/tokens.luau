--!nocheck
-- Design tokens (MECHANICS.md): the dark palette, the preset generator (theme_engine.luau `E.generate`'s rules),
-- sizes, type and motion. The palette is installed as theme tokens (`$ask.<name>`), so a theme change restyles in
-- place; it eases over 240 ms (smoothstep), one install a frame.
local T = {}

-- The dark palette (alpha after the six digits when it has one).
local DARK = {
	window = "0A0A09", inset = "0F0F0E", panel = "121211", page = "161615", tray = "151514", group = "1D1D1B",
	elevated = "1A1A18", raised = "1F1F1D", selected = "262624", active = "343430", chip = "1C1C1A",
	field_focus = "141413", line_subtle = "222220", line = "262521", line_strong = "33322D", line_hover = "3A3934",
	line_active = "46463F", line_focus = "5A5850", card_line = "1F1E1B",
	text = "EDEBE5", text_body = "D4D2CB", text_secondary = "A3A199", text_tab = "B7B5AC", text_asleep = "929087",
	text_tertiary = "858379", text_muted = "6E6C65", text_faint = "4A4943",
	ink = "EDEBE5", ink_hover = "FFFFFF", on_ink = "121211", error = "E8A898", info = "A9BABF", waiting = "E2C98F",
	done = "C3CEB2", audio = "C2C5A5", unread = "A9BABF", glass = "1C1C1AEB", bar_divider = "2E2D29",
	hover_wash = "FFFFFF0D", pressed_wash = "FFFFFF14", wash = "FFFFFF0A", wash_line = "FFFFFF24",
	scrim = "0A0A0980", card = "181816", hover_fill = "232321", selection = "393933",
	toast_card = "282826", dialog_wash = "FFFFFF12", dialog_wash_hover = "FFFFFF1F", dialog_field = "0000004D",
	set_control = "FFFFFF0D", set_control_hover = "FFFFFF14", set_key_line = "33322D", group_hover = "FFFFFF0F",
	accent = "EDEBE5", on_accent = "121211",
}

-- Settings › Appearance › Tint picks a preset (`fromAppearance`); each preset's seeds (`E.presets`).
T.TINTS = {
	{ "stone", "Stone", "ask" }, { "slate", "Slate", "ink" }, { "sage", "Sage", "sage" }, { "sand", "Sand", "paper" },
	{ "rose", "Rose", "rose" }, { "iris", "Iris", "dusk" }, { "ember", "Ember", "ember" }, { "mono", "Mono", "mono" },
}
T.PRESET_ORDER = {
	{ "stone", "Ask" }, { "slate", "Ink" }, { "sand", "Paper" }, { "sage", "Sage" },
	{ "iris", "Dusk" }, { "rose", "Rose" }, { "ember", "Ember" }, { "mono", "Mono" },
}
T.SEEDS = { "6E93F1", "A99FE0", "E07AA8", "E3655B", "E39A5B", "D9B44A", "7FB07A", "1A1720" }
local PRESETS = {
	ask = { light = true, window = "FBFAF8", page = "EFEDF3", accent = "1A1720" },
	ink = { light = false, window = "161615", page = "24231F", accent = "EDEBE5" },
	paper = { light = true, window = "EFEDE8", page = "E2DFD8", accent = "1D1C1A" },
	sage = { light = false, window = "141B12", page = "202A1D", accent = "A9C2A0" },
	dusk = { light = false, window = "15131F", page = "221F31", accent = "A99FE0" },
	rose = { light = true, window = "F3E8E9", page = "E6D6D8", accent = "A15F6E" },
	ember = { light = false, window = "1C1410", page = "2B1F18", accent = "E39A5B" },
	mono = { light = false, window = "0A0A0A", page = "1C1C1C", accent = "FFFFFF" },
}
function T.preset(tint: string)
	for _, t in T.TINTS do
		if t[1] == tint then
			return PRESETS[t[3]], t[3]
		end
	end
	return PRESETS.ask, "ask"
end

---------- OKLab ----------
local function toLin(c: number): number
	c /= 255
	return if c <= 0.04045 then c / 12.92 else ((c + 0.055) / 1.055) ^ 2.4
end
local function toSrgb(c: number): number
	return if c <= 0.0031308 then 12.92 * c else 1.055 * c ^ (1 / 2.4) - 0.055
end
local function rgbOf(hex: string): (number, number, number)
	return tonumber(hex:sub(1, 2), 16), tonumber(hex:sub(3, 4), 16), tonumber(hex:sub(5, 6), 16)
end
function T.oklab(hex: string): (number, number, number)
	local r, g, b = rgbOf(hex)
	r, g, b = toLin(r), toLin(g), toLin(b)
	local l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ^ (1 / 3)
	local m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ^ (1 / 3)
	local s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ^ (1 / 3)
	return 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
		1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
		0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
end
local function linRgb(L: number, a: number, b: number): (number, number, number)
	local l, m, s = (L + 0.3963377774 * a + 0.2158037573 * b) ^ 3, (L - 0.1055613458 * a - 0.0638541728 * b) ^ 3,
		(L - 0.0894841775 * a - 1.2914855480 * b) ^ 3
	return 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
		-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
end
local function byte(v: number): string
	return string.format("%02X", math.floor(math.clamp(v, 0, 1) * 255 + 0.5))
end
local function inside(r: number, g: number, b: number): boolean
	return math.min(r, g, b) >= -1e-4 and math.max(r, g, b) <= 1.0001
end
-- A colour from OKLab, kept in gamut by shrinking its chroma (`E.fromOklab`): six hex digits.
function T.fromOklab(L: number, a: number, b: number): string
	L = math.clamp(L, 0, 1)
	local r, g, bl = linRgb(L, a, b)
	if not inside(r, g, bl) then
		local lo, hi = 0, 1
		for _ = 1, 18 do
			local k = (lo + hi) / 2
			if inside(linRgb(L, a * k, b * k)) then lo = k else hi = k end
		end
		r, g, bl = linRgb(L, a * lo, b * lo)
	end
	return byte(toSrgb(r)) .. byte(toSrgb(g)) .. byte(toSrgb(bl))
end
function T.lch(L: number, c: number, h: number): string
	return T.fromOklab(L, c * math.cos(h), c * math.sin(h))
end
-- Two "#RRGGBBAA" colours mixed in OKLab (`E.mix`), alpha linearly.
-- A cubic Bézier ease through (0,0), (x1,y1), (x2,y2), (1,1), as the egui shell's anim.rs: a function of x in 0..1.
function T.bezier(x1: number, y1: number, x2: number, y2: number): (number) -> number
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

function T.mix(x: string, y: string, t: number): string
	if t <= 0 then return x elseif t >= 1 then return y end
	local L1, a1, b1 = T.oklab(x:sub(2, 7))
	local L2, a2, b2 = T.oklab(y:sub(2, 7))
	local A1, A2 = tonumber(x:sub(8, 9), 16) or 255, tonumber(y:sub(8, 9), 16) or 255
	return "#" .. T.fromOklab(L1 + (L2 - L1) * t, a1 + (a2 - a1) * t, b1 + (b2 - b1) * t) .. byte((A1 + (A2 - A1) * t) / 255)
end

---------- The generator ----------
-- `E.generate` for a preset (or a seed colour) at the default intensity: every neutral of the dark palette moves to the
-- page's hue and lightness; the accent and ink follow the seeds. Its contrast repair is left out.
function T.build(light: boolean, tint: string, seed: string?): { [string]: string }
	local pr, pid = T.preset(tint)
	local pl, pa, pb = T.oklab(pr.page)
	local sa, sb = pa, pb
	if seed then
		local _
		_, sa, sb = T.oklab(seed)
	end
	local h, c = math.atan2(sb, sa), math.sqrt(sa * sa + sb * sb)
	local al, aa, ab = T.oklab(seed or pr.accent)
	local ah, ac = math.atan2(ab, aa), math.sqrt(aa * aa + ab * ab)
	local anchor = pr.light == light and seed == nil
	local chroma = (if seed then math.min(c, 0.07) elseif pid == "mono" then 0 else math.min(c, 0.045)) * (0.35 + 1.3 * 0.5)
	local pageL = if anchor then pl elseif light then 0.965 else 0.205
	local function surface(L: number): string
		return T.lch(math.clamp(L, if light then 0.82 else 0.14, if light then 0.99 else 0.36), chroma, h)
	end
	local out = {}
	for name, d in DARK do
		local base, alpha = d:sub(1, 6), d:sub(7, 8)
		local L, a, b = T.oklab(base)
		local cc = math.sqrt(a * a + b * b)
		local v
		if cc < 0.03 then
			if L < 0.4 then
				v = surface(pageL + (L - 0.20) * (if light then -0.6 else 1))
			else
				v = T.lch(if light then math.clamp(1.03 - L, 0.16, 0.59) else L, math.min(chroma, 0.025), h)
			end
		elseif light then
			v = T.lch(if L > 0.6 then 0.47 else 0.95, math.min(cc, if L > 0.6 then 0.14 else 0.035), math.atan2(b, a))
		else
			v = base
		end
		out[name] = "#" .. v .. (if alpha ~= "" then alpha else "FF")
	end
	local function put(name: string, hex6: string, alpha: string?)
		out[name] = "#" .. hex6 .. (alpha or "FF")
	end
	put("window", if anchor then pr.window else surface(if light then 0.925 else 0.16))
	put("page", if anchor then pr.page else surface(pageL))
	put("panel", surface(pageL + 0.012))
	put("elevated", surface(pageL + 0.025))
	put("inset", surface(pageL - 0.025))
	local neutral = ac < 0.03
	local accentL = if light then (if neutral then math.clamp(math.min(al, 1 - al), 0.15, 0.3) else math.min(al, 0.62))
		elseif neutral then math.clamp(math.max(al, 1 - al), 0.85, 0.97) else math.clamp(al, 0.70, 0.88)
	local accent = if anchor then pr.accent else T.lch(accentL, math.min(ac, 0.16), ah)
	local onAccent = if light then "FFFFFF" else T.lch(0.17, math.min(ac, 0.02), ah)
	put("accent", accent)
	put("on_accent", onAccent)
	if neutral then
		put("ink", accent)
		out.ink_hover = T.mix("#" .. accent .. "FF", if light then "#000000FF" else "#FFFFFFFF", 0.07)
		put("on_ink", onAccent)
	else
		local ic = math.min(chroma, 0.02)
		put("ink", T.lch(if light then 0.24 else 0.93, ic, h))
		put("ink_hover", T.lch(if light then 0.30 else 0.98, ic, h))
		put("on_ink", T.lch(if light then 0.985 else 0.18, math.min(chroma, 0.01), h))
	end
	local wash = if light then "000000" else "FFFFFF"
	put("hover_wash", wash, "0D")
	put("pressed_wash", wash, "14")
	out.glass = out.elevated:sub(1, 7) .. "EB"
	out.selection = T.mix(out.page, "#" .. accent .. "FF", 0.2)
	put("error", T.lch(if light then 0.45 else 0.80, 0.12, math.rad(25)))
	put("done", T.lch(if light then 0.45 else 0.80, 0.12, math.rad(145)))
	if light then
		-- The light board's own toast and dialog (tokens.luau lightOverrides).
		out.toast_card = "#FFFFFFFF"
		out.dialog_wash, out.dialog_wash_hover, out.dialog_field = "#1A1A180F", "#1A1A1817", "#1A1A180A"
	end
	-- Windows' close keeps the system's red and white.
	out.window_close, out.on_window_close = "#C42B1CFF", "#FFFFFFFF"
	return out
end

---------- Sizes, type, motion ----------
T.size = {
	icon_button = 28, row = 28, menu_row = 30, menu_header = 24, menu_w = 248, submenu_w = 220, tooltip = 26,
	bar_field = 28, bar_button = 26, bar_tool = 24, sidebar = 240, strip = 36, bar = 36, float_bar = 40, gutter = 4, control_w = 46,
}
T.radius = { xs = 4, sm = 6, control = 7, md = 8, lg = 10, xl = 12 }
T.TYPE = {
	body = 12.5, field = 13, label = 12, small = 11.5, note = 11, section = 10, keys = 10.5, title = 13.5,
	chat = 14, heading = 15, lead = 16, page_title = 22, display = 20,
}
T.motion = { fast = 90, base = 140, medium = 200, exit = 100, slide = 160, hover_open = 120, tooltip = 500, theme = 240 }
T.ease = { out = "cubicBezier(.2,0,0,1)", enter = "cubicBezier(.16,1,.3,1)", exit = "cubicBezier(.4,0,1,1)", move = "cubicBezier(.65,0,.35,1)" }

-- A palette colour as a token, and a type role.
function T.c(name: string): string
	return "$ask." .. name
end
function T.t(role: string): string
	return "$ask.type." .. role
end

---------- Installing ----------
local shown: { [string]: string }? = nil
local timer: any = nil
local textScale = 1
local function typeTokens(): { [string]: number }
	local out = {}
	for role, size in T.TYPE do
		out[role] = size * textScale
	end
	return out
end
-- The palette as a theme of its own: the app's names (`$ask.*`) and zgx's standard roles (menus, popovers, scrollbars,
-- fields), as tokens.luau `standard` maps them. Registered again for each frame of a change.
-- Every window of the process shares zgx's themes: a private one's has a name of its own and is put on its root alone
-- (ui/app.luau), or opening it turned the other windows violet.
-- So has each window after the first: its space, or the site in front, may have it in other colours.
local nth = ui.shared("window", 0):peek()
T.OWN = if ui.shared("private", false):peek() == true then "ask_private" elseif nth > 0 then "ask_" .. nth else nil
local installed = ui.state("theme_installed", 0)
local current = nil
local function install(pal: { [string]: string })
	local ask: { [string]: any } = table.clone(pal)
	ask.type = typeTokens()
	local light = T.oklab(pal.window:sub(2, 7)) > 0.6
	local tokens = {
		background = pal.window, ["surface.sunken"] = pal.inset, ["surface.base"] = pal.panel,
		["surface.raised"] = pal.raised, ["surface.overlay"] = pal.elevated, ["text.primary"] = pal.text,
		["text.secondary"] = pal.text_secondary, ["text.tertiary"] = pal.text_tertiary, ["text.disabled"] = pal.text_faint,
		border = pal.line, ["border.subtle"] = pal.line_subtle, ["border.strong"] = pal.line_strong, accent = pal.accent,
		["accent.hover"] = pal.ink_hover, ["accent.text"] = pal.on_accent, danger = pal.error, success = pal.done,
		selection = pal.selection, ["selection.item"] = pal.selected, ["focus.ring"] = pal.text_secondary,
		hover = pal.hover_wash, pressed = pal.pressed_wash, ["scrollbar.thumb"] = pal.line_strong,
		["scrollbar.thumb.active"] = pal.text_faint, ["menu.bg"] = pal.elevated, ["menu.hover"] = "#00000000", -- perseus: kit's sliding highlight instead
		["popover.bg"] = pal.elevated, ["button.bg"] = pal.raised, ["button.hover"] = pal.selected,
		["font.sans"] = "Geist", ["font.mono"] = "Geist",
		ask = ask,
	}
	ui.theme.register { name = T.OWN or "ask", type = if light then "light" else "dark", extends = if light then "zgx-light" else "zgx-dark", tokens = tokens }
	if current ~= "ask" and not T.OWN then
		current = "ask"
		ui.theme.set("ask")
	end
	shown = pal
	if T.OWN then installed:set(installed:peek() + 1) end
end
-- A colour of the palette showing, as hex (nil before the first).
function T.value(name: string): string? return shown and shown[name] end
-- All of it.
function T.palette(): { [string]: string } return shown or {} end
-- The same, followed by what reads it.
function T.live(name: string): string
	if T.OWN and shown then
		installed:get()
		return shown[name]
	end
	return ui.theme.get("ask." .. name)
end
-- The palette `k` of the way from one to another (a space dragged into another's theme: ui/model.luau `M.slide`).
function T.blend(from: { [string]: string }, to: { [string]: string }, k: number)
	if timer then
		timer:cancel()
		timer = nil
	end
	local frame = {}
	for name, v in to do
		frame[name] = T.mix(from[name] or v, v, k)
	end
	install(frame)
end
-- Applies a palette: at once the first time, else eased from what shows over 240 ms, or `ms`.
function T.apply(pal: { [string]: string }, instant: boolean?, ms: number?)
	local long = ms or T.motion.theme
	if timer then
		timer:cancel()
		timer = nil
	end
	local from = shown
	if not from or instant then
		install(pal)
		return
	end
	timer = anime.createTimer {
		duration = long,
		onUpdate = function(t: any)
			local k = math.clamp(t.currentTime / long, 0, 1)
			k = k * k * (3 - 2 * k)
			local frame = {}
			for name, v in pal do
				frame[name] = T.mix(from[name] or v, v, k)
			end
			install(frame)
		end,
		onComplete = function()
			install(pal)
		end,
	}
end
-- Settings › Text size (`textScale`: 0.92, 1, 1.08, 1.16).
function T.textScaleNow(): number return textScale end
function T.setTextScale(k: number)
	textScale = k
	if shown then
		install(shown)
	end
end

return T
