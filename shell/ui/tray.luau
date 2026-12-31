--!nocheck
-- The Appearance tray (the egui shell's tray.rs; ask's newtab/appearance.luau): the mode (Auto, Light, Dark), the
-- eight presets as little windows, the seed colours and the custom picker's rainbow, and Customize (the picker field,
-- the colour's hex, text size). It rises from the new tab's palette button.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t = Tk.c, Tk.t
local TR = {}

local W, PAD = 330, 14
local INNER = W - 2 * PAD
TR.open = ui.state("tray_open", false)
local custom = ui.state("tray_custom", table.find(ui.args or {}, "--tray-custom") ~= nil)
local trayEl: any = nil
M.swipeFrom = function() return TR.origin() end

-- Where the theme's wave starts: the tray's middle.
function TR.origin(): { number }?
	if TR.open:peek() and trayEl then return { trayEl.x + trayEl.width / 2, trayEl.y + trayEl.height / 2 } end
	return nil
end

local function mode(): any
	return K.Segmented { options = { { "system", "Auto" }, { "light", "Light" }, { "dark", "Dark" } }, option_w = (INNER - 4) / 3,
		get = function() return M.look("theme") end, set = function(v) M.setTheme("theme", v) end }
end

-- A preset as a little window in its own colours: a sidebar, the page, two lines and the accent's pill.
local function tile(id: string, name: string): any
	local p = Tk.preset(id)
	local on = function() return M.look("tint") == id and (M.look("seed") or "") == "" end
	local ink = if p.light then "#1A1A18" else "#EDEBE5"
	local tw = (INNER - 3 * 8) / 4
	return K.column { w = tw, gap = 6, items = "center", on_click = function() M.setTheme("tint", id) end, label = name, cursor = "pointer",
		K.div { w = tw, h = 44, rounded = 10, bg = "#" .. p.window, relative = true, border = 1.5,
			border_color = function() return if on() then c("text") else "#00000000" end,
			K.div { absolute = true, left = tw * 0.3, top = 4, right = 4, bottom = 4, rounded = 6, bg = "#" .. p.page,
				K.div { absolute = true, left = 6, top = 7, w = "62%", h = 3, rounded = 1, bg = ink, opacity = 0.45 },
				K.div { absolute = true, left = 6, top = 13, w = "42%", h = 3, rounded = 1, bg = ink, opacity = 0.3 },
				K.div { absolute = true, left = 6, top = 21, w = "40%", h = 7, rounded = 3, bg = "#" .. p.accent } } },
		ui.text { require("./l10n").wrap(name), literal = true, text_size = t("small"), color = function() return if on() then c("text") else c("text_secondary") end,
			weight = function() return if on() then 600 else 400 end } }
end

local function isSeed(s: string): boolean
	for _, h in Tk.SEEDS do if h:upper() == s:upper() then return true end end
	return false
end
local function seeds(): any
	local out = { w_full = true, items = "center", justify = "between", px = 2 }
	for _, h in Tk.SEEDS do
		local on = function() return (M.look("seed") or ""):upper() == h end
		table.insert(out, K.div { w = 26, h = 26, rounded = 13, items = "center", justify = "center", border = 1.5, label = "#" .. h,
			border_color = function() return if on() then c("text") else "#00000000" end,
			on_click = function() M.setTheme("seed", h) end,
			K.div { w = 20, h = 20, rounded = 10, bg = "#" .. h } })
	end
	-- The custom picker's rainbow: it opens Customize.
	local rainbow = {}
	for i = 0, 12 do table.insert(rainbow, "#" .. Tk.lch(0.72, 0.15, i / 12 * 2 * math.pi)) end
	table.insert(out, K.div { w = 26, h = 26, rounded = 13, items = "center", justify = "center", border = 1.5, label = "Custom colour",
		border_color = function()
			local s = M.look("seed") or ""
			return if custom:get() or (#s == 6 and not isSeed(s)) then c("text") else "#00000000"
		end,
		on_click = function() custom:set(true) end,
		K.div { w = 20, h = 20, rounded = 10, gradient = { angle = 90, stops = rainbow } } })
	return K.row(out)
end

local function seedHex(): string
	local s = M.look("seed") or ""
	if #s == 6 then return s:upper() end
	M.light:get()
	local a = tostring(Tk.value("accent") or ""):gsub("[^%x]", ""):sub(1, 6):upper()
	return if #a == 6 then a else "E39A5B"
end

-- The picker: hue across (from red round to red), colourfulness down (grey at the top); the seed is the colour at
-- lightness 0.7 and chroma v·0.16 (tray.rs `field`).
local FIELD_H = 180
local function hueAt(u: number): number return math.rad(20 + 360 * u) end
local function field(): any
	local el: any = nil
	local stops = {}
	for i = 0, 18 do table.insert(stops, "#" .. Tk.lch(0.64, 0.16, hueAt(i / 18))) end
	local function pick(e: any)
		if not el then return end
		local u = math.clamp((e.x - el.x) / el.width, 0, 1)
		local v = math.clamp((e.y - el.y) / el.height, 0, 1)
		local s = Tk.lch(0.7, 0.16 * v, hueAt(u)):upper()
		if s ~= (M.look("seed") or ""):upper() then M.setTheme("seed", s) end
	end
	local held = false
	local knob = ui.computed(function()
		local L, a, b = Tk.oklab(seedHex())
		local deg = math.deg(math.atan2(b, a))
		return { ((deg - 20) % 360) / 360, math.clamp(math.sqrt(a * a + b * b) / 0.16, 0, 1) }
	end)
	return K.div { w_full = true, h = FIELD_H, rounded = 12, relative = true, overflow = "hidden", cursor = "crosshair",
		gradient = { angle = 90, stops = stops }, on_mount = function(e) el = e end,
		on_press = function(e) held = true pick(e) end,
		on_pointer_move = function(e) if held then pick(e) end end,
		on_release = function() held = false end,
		K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, pointer_events = false,
			gradient = { angle = 180, stops = { "#6B6B6B", "#6B6B6B00" } } },
		K.div { absolute = true, w = 18, h = 18, rounded = 9, bg = "#FFFFFF", items = "center", justify = "center", pointer_events = false,
			left = function() return knob:get()[1] * INNER - 9 end, top = function() return knob:get()[2] * FIELD_H - 9 end,
			K.div { w = 14, h = 14, rounded = 7, bg = function() return "#" .. seedHex() end } } }
end

-- Text size: four "Aa", each in its own size.
local function sizes(): any
	local out = { grow = 1, h = 30, p = 2, rounded = 9, bg = c("set_control"), gap = 0 }
	for i, size in { 10.5, 12.5, 14, 16 } do
		local on = function() return tonumber(M.get("text_size")) == i or (M.get("text_size") == nil and i == 2) end
		table.insert(out, K.div { grow = 1, h_full = true, rounded = 7, items = "center", justify = "center", label = `Text size {i}`,
			bg = function() return if on() then c("selected") else "#00000000" end,
			on_click = function() M.setTheme("text_size", i) end,
			ui.text { require("./l10n").wrap("Aa"), literal = true, text_size = size, weight = 500, color = function() return if on() then c("text") else c("text_secondary") end } })
	end
	return K.row(out)
end

local function row(icon: string, label: string, run: () -> (), extra: any?): any
	return K.row { w_full = true, h = 32, px = 10, mx = -6, gap = 8, rounded = 10, items = "center", hover = { bg = c("raised") },
		on_click = run, label = label,
		K.icon(icon, 14, c("text_secondary")), ui.text { require("./l10n").wrap(label), literal = true, text_size = t("body"), weight = 500, color = c("text") },
		K.div { grow = 1 }, extra }
end

-- The new tab's wallpaper: a picture of the person's, chosen from their files (the host copies it into the profile,
-- `nt_wallpaper`), and sliders for it: how much of it shows over the page, how
-- much of it shows as dots, the look of a page waking (ui/wake.luau), and how frosted the new tab's controls are over it.
local wall = ui.shared("nt_wall", 0)
local function pickWallpaper() ui.invoke("nt_wallpaper", "?") end
-- A slider of 0..max in percent, saved as `key` a moment after it rests (a drag writes no file a frame).
local function percent(label: string, key: string, max: number, default: number): any
	local value = ui.state("tray_" .. key, tonumber(M.pref(key)) or default)
	local saving: any = nil
	ui.effect(function()
		local v = math.floor(value:get() + 0.5)
		if tostring(v) == M.pref(key) then return end
		if saving then saving() end
		saving = ui.after(250, function() saving = nil M.setPref(key, tostring(v)) end)
	end)
	local L = require("./l10n").wrap
	return K.row { w_full = true, h = 32, gap = 12, items = "center",
		ui.text { L(label), literal = true, w = 64, text_size = t("small"), color = c("text_secondary") },
		ui.slider { label = label, value = value, min = 0, max = max, step = 1, grow = 1 },
		ui.text { function() return `{math.floor(value:get() + 0.5)}%` end, w = 40, text_size = t("small"), color = c("text_secondary"),
			align = "right", tabular = true } }
end
local function wallpaper(): any
	local LV = require("./living")
	local set = function() return wall:get() > 0 end
	local some = function() return set() or LV.on() end
	return K.column { w_full = true, gap = 8,
		K.row { w_full = true, h = 32, pl = 4, gap = 8, items = "center",
			K.icon("sparkles", 14, c("text_secondary")),
			ui.text { require("./l10n").wrap("Living wallpaper"), literal = true, text_size = t("body"), weight = 500, color = c("text"), grow = 1 },
			K.Select { options = LV.OPTIONS, get = function() return M.pref("nt_live") end, set = function(v) if v == "weather" then TR.open:set(false) end LV.set(v) end, w = 130 } },
		row("image", "Wallpaper", pickWallpaper, K.row { gap = 6, items = "center",
			ui.show(set, ui.image { src = "host:nt_wall", w = 34, h = 22, rounded = 5, fit = "cover" }),
			ui.show(set, K.iconButton { icon = "x", size = 24, glyph = 12, tip = "Remove wallpaper",
				run = function() ui.invoke("nt_wallpaper", "") end }),
			ui.show(function() return not set() end,
				ui.text { require("./l10n").wrap("Choose…"), literal = true, text_size = t("small"), color = c("text_tertiary") }) }),
		ui.show(some, K.column { w_full = true, gap = 4,
			percent("Opacity", "nt_wall_opacity", 100, 100),
			ui.show(function() return not LV.on() end, function() return percent("Dots", "nt_wall_dots", 100, 50) end),
			percent("Glass", "nt_wall_glass", 100, 50) }),
	}
end

local function body(): any
	local presets = { w_full = true, gap = 10 }
	for r = 0, 1 do
		local line = { w_full = true, justify = "between" }
		for i = 1, 4 do local p = Tk.PRESET_ORDER[r * 4 + i] table.insert(line, tile(p[1], p[2])) end
		table.insert(presets, K.row(line))
	end
	return K.column { w = W, p = PAD, gap = 12, on_mount = function(e) trayEl = e end,
		mode(),
		ui.show(function() return not custom:get() end, K.column(presets)),
		seeds(),
		row("sliders-horizontal", "Customize", function() custom:set(not custom:peek()) end, K.row { gap = 8, items = "center",
			ui.show(custom, K.button { h = 24, px = 8, rounded = 6, label = "Reset", hover = { bg = c("selected") },
				on_click = function() M.setTheme("tint", "stone") M.setTheme("text_size", 2) end,
				ui.text { require("./l10n").wrap("Reset"), literal = true, text_size = t("small"), color = c("text_tertiary") } }),
			K.icon(function() return if custom:get() then "chevron-up" else "chevron-down" end, 13, c("text_secondary")) }),
		ui.show(custom, K.column { w_full = true, gap = 12,
			field(),
			K.row { w_full = true, h = 34, px = 9, gap = 8, rounded = 17, bg = c("set_control"), items = "center",
				K.div { w = 16, h = 16, rounded = 8, bg = function() return "#" .. seedHex() end },
				ui.text { require("./l10n").wrap(function() return "#" .. seedHex() end), text_size = t("body"), weight = 500, color = c("text") } },
			K.row { w_full = true, gap = 12, items = "center",
				ui.text { require("./l10n").wrap("Text"), literal = true, w = 64, text_size = t("small"), color = c("text_secondary") }, sizes() } }),
		not M.private and wallpaper() or nil,
		row("settings", "Appearance settings", function() TR.open:set(false) M.openSettings("appearance") end,
			K.div { h = 18, px = 6, rounded = 4, border = 1, border_color = c("line_strong"), items = "center",
				ui.text { require("./l10n").wrap("Ctrl ,"), literal = true, text_size = 10.5, color = c("text_muted") } }),
	}
end

-- The palette button and the tray rising from it.
function TR.button(): any
	return ui.popover {
		open = TR.open, label = "Appearance",
		anchor = K.iconButton { icon = "palette", size = 26, tip = "Appearance", run = function() TR.open:set(not TR.open:peek()) end },
		placement = { side = "top", align = "end", offset = 10 },
		p = 0, w = W + 2, max_w = W + 2, rounded = 18, bg = c("elevated"), border = 1, border_color = c("line"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
		build = body,
	}
end

return TR
