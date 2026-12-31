--!nocheck
-- The new tab's page (the egui shell's page.rs `new_tab`): the swoop crossing it as it arrives and Perseus's mark in
-- dots coming out of a blur, both pictures the host draws (`host:nt_swoop`, `host:nt_mark`, from swoop.rs and page.rs),
-- the search field under the mark (overlay.rs `new_tab_field`), the toolbar's tools at the top right with no bar
-- over it, Report bug at the bottom left and Appearance at the bottom right.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local SG = require("./suggest")
local c, t, R = Tk.c, Tk.t, Tk.radius
local NT = {}

local query = ui.state("nt_query", "")
local hl = ui.state("nt_hl", 1)
-- Asking (ui/ask.luau): no suggestions, and nothing typed goes to the search engine.
local asking = require("./ask").mode
local pill = SG.pill(query, "nt")
local rows = ui.computed(function() if asking:get() then return {} end return SG.rows(query:get(), pill:get() or nil) end)
ui.effect(function()
	local q = query:get()
	hl:set(1)
	if q:match("%S") and not asking:peek() and not pill:peek() then SG.ask(q) end
end)
-- Takes row `i` (the lit one; the search when there are none yet).
local function take(i: number)
	local r = rows:peek()[i]
	local q = query:peek()
	query:set("")
	pill:set(false)
	if r and r.tab then M.activate(r.tab) elseif r and r.go then M.navigate(r.go) elseif q:match("%S") then M.navigate(q) end
end
-- The tab whose pictures the host has drawn: an image made before its picture exists stays empty.
local ready = ui.shared("nt_ready", 0)

local function field(placeholder: string?): any
	local focused = ui.state("nt_focused", false)
	local function typing(): boolean return query:get():match("%S") ~= nil end
	local function go() take(hl:peek()) end
	return K.row(K.merge(B.ntGlass(c("panel"), c("raised"), function() return if focused:get() then c("line_strong") else c("line") end), {
		absolute = true, top = "36%", left = "50%", y = 70 + 86 - 23, x = -317, w = 634, h = 46, pl = 16, pr = 8, gap = 8,
		rounded = 23, items = "center",
		shadow = { x = 0, y = 10, blur = 30, spread = 0, color = "#00000059" },
		SG.pillView(pill),
		ui.input { id = "nt_field", value = query, grow = 1, min_w = 0, placeholder = require("./l10n").wrap(SG.pillPlaceholder(pill, require("./ask").placeholder(placeholder or "Search or type a URL"))), placeholder_color = c("text_muted"),
			bg = "#00000000", border = 0, px = 0, text_size = t("field"), color = c("text"), focus = { border = 0 },
			label = "Search or type a URL",
			-- Opening a new tab puts the keyboard here (it comes back from a page's window first).
			on_mount = function(el) M.ntField = el require("./ask").fieldOpened() ui.invoke("window_focus") el:focus() end,
			-- The keyboard comes back from the page (a page's window keeps it, so typing went there).
			on_press = function() ui.invoke("window_focus") end,
			on_focus = function(on: boolean) if on then ui.invoke("window_focus") end focused:set(on) end,
			on_key = function(e)
				local AK = require("./ask")
				if SG.pillKey(e, query, pill) then return true end
				if AK.key(e) then return true end
				if AK.mode:peek() then
					if e.key == "Enter" then local q = query:peek() query:set("") AK.send(q, true) return true end
					if e.key == "Escape" then query:set("") return true end
					return false
				end
				local n = #rows:peek()
				if e.key == "ArrowDown" and n > 0 then hl:set(hl:peek() % n + 1) return true end
				if e.key == "ArrowUp" and n > 0 then hl:set((hl:peek() - 2) % n + 1) return true end
				if e.key == "Enter" then go() return true end
				if e.key == "Escape" then query:set("") pill:set(false) return true end
				return false
			end },
		K.icon("mic", 14, c("text_tertiary")),
		-- Search | Ask (ui/ask.luau); typing, a round button that goes.
		require("./ask").switch({}),
		ui.show(typing,
			K.div { w = 30, h = 30, rounded = 15, bg = c("ink"), hover = { bg = c("ink_hover") }, items = "center", justify = "center",
				label = function() return if require("./ask").mode:get() then "Ask AI" else "Search" end,
				on_click = function() if require("./ask").mode:peek() then local q = query:peek() query:set("") require("./ask").send(q, true) else go() end end,
				K.icon(function() return if require("./ask").mode:get() then "arrow-up" else "search" end, 14, c("on_ink")) }),
	}))
end

-- Under the field while Perseus isn't Windows' default browser (the host's `is_default`) and nothing's typed: a press
-- opens Default apps at it, × puts it away for good.
local isDefault = ui.shared("is_default", true)
local function hinted(): boolean return not isDefault:get() and M.pref("default_hint") ~= "0" end
local function defaultHint(): any
	return ui.show(function() return hinted() and query:get() == "" end,
		K.row { absolute = true, left = 0, w_full = true, top = "36%", y = 70 + 86 - 23 + 46 + 16, justify = "center",
			K.row(K.merge(B.ntGlass(c("panel"), c("raised")), { h = 30, pl = 10, pr = 4, gap = 8, rounded = 15, items = "center",
				role = "button", label = "Make Perseus your default browser",
				on_click = function() ui.invoke("default_make") M.toast("Choose Perseus in Windows' Default apps") end,
				K.icon("compass", 14, c("text_secondary")),
				K.text("Make Perseus your default browser", "label", c("text_secondary"), { weight = 500 }),
				K.iconButton { icon = "x", size = 22, glyph = 12, round = true, tip = "Don't show again",
					run = function() M.setPref("default_hint", "0") end } })) })
end

-- The rows under the field while something is typed (the command menu's, overlay.rs `new_tab_field`).
local function list(): any
	return ui.show(function() return #rows:get() > 0 end, K.column {
		absolute = true, top = "36%", left = "50%", y = 70 + 86 + 23 + 8, x = -317, w = 634, p = 5, gap = 0,
		rounded = 18, bg = c("elevated"), border = 1, border_color = c("line"), corner_curve = "continuous", shadow = K.SHADOW_RAISED,
		ui.each(rows, function(r: any, i: number)
			local lit = function() return hl:get() == i end
			local tb = r.tab and M.tab(r.tab)
			return K.column { w_full = true, gap = 0,
				r.sep and K.div { h = 1, w_full = true, bg = c("line"), my = 4 } or nil,
				K.row { w_full = true, h = 34, pl = 10, pr = 6, gap = 10, rounded = 10, items = "center",
					bg = function() return if lit() then c("selected") else "#00000000" end,
					on_hover = function(inside: boolean) if inside then hl:set(i) end end,
					on_click = function() take(i) end,
					if tb then B.favicon(tb, 16) else K.icon(r.icon, 15, c("text_secondary")),
					K.text(r.label, "field", c("text"), { truncate = true, shrink = 1, min_w = 0 }),
					r.second and r.second ~= "" and K.text(r.second, "small", c("text_muted"), { shrink = 0 }) or nil,
					K.div { grow = 1 },
					r.meta and K.text(r.meta, "small", c("text_muted"), { shrink = 0 }) or nil,
					K.div { w = 22, h = 22, rounded = R.sm, shrink = 0, items = "center", justify = "center", bg = c("raised"),
						opacity = function() return if lit() then 1 else 0 end, K.icon("corner-down-left", 12, c("text_secondary")) } } }
		end) })
end

-- A private window's new tab (page.rs `private_new_tab`): the mask in its violet circle, "Private window" and what it
-- promises where the mark would be, the field, then Hide My Location and what this window does. It arrives out of
-- nothing over 900 ms, 120 ms in, rising 10 points; the panel follows from a fifth of the way.
local arrive = ui.state("nt_private_in", 0)
local function privateFeatures(): { { string } }
	local v = {
		{ "history", "Forgets everything", "No history, cookies, logins or cache" },
		if M.pref("private_extensions") == "1" then { "puzzle", "Extensions run", "As Settings › Extensions allows" }
			else { "puzzle", "No extensions", "None of them run in this window" },
		{ "video", "Camera and microphone ask", "Every time, site by site" },
	}
	if M.pref("allow_screenshots") ~= "1" then
		table.insert(v, { "eye-off", "No screen capture", "Hidden from screenshots and screen sharing" })
	end
	return v
end
local function privateView(): any
	local L = require("./l10n").wrap
	local W = 634
	local function k(): number return arrive:get() end
	local function panelK(): number return math.clamp((arrive:get() - 0.2) / 0.8, 0, 1) end
	local function accentA(a: number): string
		return string.sub(Tk.live("accent"), 1, 7) .. string.format("%02x", math.floor(a * 255))
	end
	local colW = (W - 8 - 24) / 2
	-- Two columns, a row a pair.
	local grid = { w = W - 8, ml = 4, gap = 14 }
	local pair
	for i, f in privateFeatures() do
		if i % 2 == 1 then pair = { gap = 24, items = "start" } table.insert(grid, pair) end
		table.insert(pair, K.row { w = colW, gap = 10, items = "start",
			K.div { w = 26, h = 26, rounded = R.md, bg = c("raised"), items = "center", justify = "center", shrink = 0, K.icon(f[1], 13, c("text_secondary")) },
			K.column { gap = 2, min_w = 0, grow = 1,
				ui.text { L(f[2]), text_size = t("body"), weight = 500, color = c("text_body") },
				ui.text { L(f[3]), text_size = t("label"), color = c("text_tertiary") } } })
	end
	for i, r in grid do if type(i) == "number" then grid[i] = K.row(r) end end
	return K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, pointer_events = false,
		-- The mark and its words, over the field.
		K.column { absolute = true, top = "36%", left = "50%", x = -W / 2, w = W, items = "center", gap = 0,
			y = function() return -17 + 10 * (1 - k()) end, opacity = k,
			K.div { w = 44, h = 44, rounded = 22, items = "center", justify = "center", bg = function() return accentA(0.16) end,
				scale = function() return 0.92 + 0.08 * k() end,
				K.icon("venetian-mask", 20, function() return Tk.live("accent") end) },
			ui.text { L("Private window"), mt = 12, text_size = t("display"), weight = 500, color = c("text") },
			ui.text { L("Nothing here is saved. Close the window and it's all gone."), mt = 6, text_size = t("body"), color = c("text_tertiary") } },
		-- Under the field: Hide My Location in its card, then what this window does.
		K.column { absolute = true, top = "36%", left = "50%", x = -W / 2, w = W, gap = 0, pointer_events = true,
			y = function() return 133 + 46 + 32 + 8 * (1 - panelK()) end, opacity = panelK,
			K.row { w_full = true, h = 56, px = 14, gap = 12, items = "center", rounded = R.lg, bg = c("elevated"),
				border = 1, border_color = c("line_subtle"), hover = { bg = c("raised") },
				on_click = function() M.setPref("hide_location", if M.pref("hide_location") == "1" then "0" else "1") end,
				K.div { w = 30, h = 30, rounded = R.md, bg = c("raised"), items = "center", justify = "center", shrink = 0,
					K.icon("map-pin-off", 15, c("text_secondary")) },
				K.column { grow = 1, min_w = 0, gap = 2,
					ui.text { L("Hide My Location"), text_size = t("body"), weight = 500, color = c("text") },
					ui.text { L("No location, and every tab reports UTC time and US English. Your IP address stays visible."),
						text_size = t("label"), color = c("text_tertiary") } },
				K.switch(function() return M.pref("hide_location") == "1" end,
					function(on) M.setPref("hide_location", if on then "1" else "0") end) },
			ui.text { L("THIS WINDOW"), mt = 18, ml = 4, mb = 12, text_size = t("section"), weight = 500, color = c("text_muted") },
			K.column(grid) },
	}
end

-- The person's wallpaper (ui/tray.luau), under the swoop and the mark: the picture as opaque as
-- `nt_wall_opacity` says, its dots over it as `nt_wall_dots` says, and the page's colour over a little of it so the mark
-- and the field read on any picture.
local wall = ui.shared("nt_wall", 0)
local function wallpaper(): any
	local LV = require("./living")
	local function pct(key: string, default: number): number return (tonumber(M.pref(key)) or default) / 100 end
	return ui.show(function() return wall:get() > 0 or LV.on() end, K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true,
		pointer_events = false, opacity = function() return pct("nt_wall_opacity", 100) end,
		-- One that moves is in the picture's place while it's chosen; the picture stays kept.
		ui.show(LV.on, LV.view, function() return K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true,
		ui.image { src = "host:nt_wall", absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "cover" },
		ui.image { src = "host:nt_wall_dots", absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "cover",
			opacity = function() return pct("nt_wall_dots", 50) end } } end),
		K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, bg = c("page"), opacity = function() return if LV.on() then 0.12 else 0.28 end } })
end

function NT.view(): any
	if M.private then
		arrive:set(0)
		if M.get("reduce_motion") then arrive:set(1) else
			anime.animate(arrive, { value = 1, duration = 900, delay = 120, ease = Tk.ease.out })
		end
	end
	return K.div { w_full = true, h_full = true, relative = true, overflow = "hidden",
		not M.private and wallpaper() or nil,
		ui.show(function() return ready:get() == M.active:get() end, K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, pointer_events = false,
			ui.image { src = "host:nt_swoop", absolute = true, left = 0, top = 0, w_full = true, h_full = true, pointer_events = false },
			not M.private and ui.image { src = "host:nt_mark", absolute = true, top = "36%", left = "50%", y = -75, x = -75, w = 150, h = 150,
				pointer_events = false } or nil }),
		M.private and privateView() or nil,
		-- No bar over a new tab: its top edge moves the window.
		K.div { absolute = true, left = 0, top = 0, w_full = true, h = 36, window_drag = true },
		field(if M.private then "Search privately or type a URL" else nil),
		not M.private and defaultHint() or nil,
		not M.private and require("./widgets").corner() or nil,
		not M.private and require("./widgets").under(function() return query:get() ~= "" end, function() return if hinted() then 243 else 207 end) or nil,
		list(),
		-- With no bar over it, the toolbar's tools sit at the page's top right.
		ui.show(function() return not M.topPinned() end, K.row { absolute = true, top = 10, right = 14, gap = 4, items = "center", B.tools("nt") }),
		K.row(K.merge(B.ntGlass(c("raised"), c("selected")), { absolute = true, left = 14, bottom = 14, h = 28, pl = 10, pr = 12, gap = 6, rounded = 8,
			items = "center", on_click = function() M.feedback() end,
			K.icon("bug", 13, c("text_secondary")), ui.text { require("./l10n").wrap("Report bug"), text_size = t("label"), weight = 500, color = c("text_secondary") } })),
		-- The Appearance tray (ui/tray.luau), rising from the palette button.
		-- On a wallpaper, glass of its own, as Report bug has.
		K.div(K.merge(B.ntGlass("#00000000"), { absolute = true, right = 14, bottom = 14, rounded = 9,
			require("./tray").button() })),
	}
end

-- `--nt-type <text>` (_ for a space; ~ for a step that lets the field react): typed into the new tab's field 3 s in;
-- `--nt-go` then takes the lit row, as Enter does.
do
	local at = table.find(ui.args or {}, "--nt-type")
	if at and ui.args[at + 1] then
		local steps = string.split(ui.args[at + 1]:gsub("_", " "), "~")
		local function step(i: number)
			if i > #steps then
				if table.find(ui.args, "--nt-go") then ui.after(500, function() take(hl:peek()) end) end
				return
			end
			query:append(steps[i])
			ui.after(400, function() step(i + 1) end)
		end
		ui.after(3000, function() step(1) end)
	end
end

-- `--nt-wall <file>`: that picture as the wallpaper 2 s in, as choosing it does.
do
	local at = table.find(ui.args or {}, "--nt-wall")
	if at and ui.args[at + 1] then ui.after(2000, function() ui.invoke("nt_wallpaper", ui.args[at + 1]) end) end
end

return NT
