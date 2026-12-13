--!nocheck
-- The first run (onboarding.rs, Ask's setup): its own 880 × 580 window over the browser. The splash (the sky's
-- eclipse alone), then the language, the theme, where the tabs and the address go, the browsers to bring history and
-- bookmarks from, a few features worth switching on, and Ready with the planet at the right. Every choice shows on a
-- small drawing of the browser that changes with it. The host (src/zgx_onboarding.rs) paints the sky, gives the
-- browsers' marks as `host:brw_<id>`, reads the imports off the UI thread and grows the window once it's done.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")

local O = {}
local data = ui.shared("onboarding", { on = false, page = "splash", sources = {}, jobs = {}, sky = 0, frames = 29 })
-- Setup keeps Ask's dark stone, whatever the browser will wear.
local PAL = Tk.build(false, "stone")
local function P(k: string): string return PAL[k] or "#FF00FFFF" end
local TILE_ON = "#302F2CFF"
local STEPS = { "language", "theme", "layout", "address", "browsers", "features", "improve", "ready" }
local function stepOf(p: string): number
	if p == "importing" then p = "browsers" end
	return table.find(STEPS, p) or 0
end

local closed = ui.state("onb_closed", false)
-- `--onboarding=still`: the splash, held (a look at it); `importing`: its rows as the host made them up.
local still = data:peek().page == "still"
local page = ui.state("onb_page", if still then "splash" else data:peek().page or "splash")
local demoImport = data:peek().page == "importing"
local dir = ui.state("onb_dir", 1)
local reached = ui.state("onb_reached", stepOf(page:peek()))
local picked = ui.state("onb_picked", {})
local started = ui.state("onb_started", demoImport)
local function sources(): { any } return data:get().sources or {} end
local function jobs(): { any } return data:get().jobs or {} end
local function importDone(): boolean
	if not started:get() then return false end
	for _, j in jobs() do if j.state ~= "done" and j.state ~= "failed" then return false end end
	return true
end

-- Most people bring one browser: the first found starts ticked (state.luau `S.first_picks`).
do
	local s = data:peek().sources or {}
	if s[1] then picked:set({ [s[1].id] = true }) end
end

---------- Settings, as setup sets them (no wave, no layout fade: nothing of the browser shows yet) ----------
local function pref(key: string): string
	local live = M.settings:peek()[key]
	local v = M.settings:get()[key]
	if type(v) == "boolean" then return if v then "1" else "0" end
	if v ~= nil then return tostring(v) end
	return M.pref(key)
end
local function setKey(key: string, v: string)
	if key == "theme" or key == "tint" then
		M.setThemeNow(key, v)
		M.setPref(key, v)
		if key == "tint" then M.setPref("seed", "") end
		return
	end
	if key == "bookmarks_bar" then require("./bookmarks").setMode(v) end
	local live = M.settings:peek()[key]
	if type(live) == "boolean" then M.set(key, v == "1") elseif live ~= nil then M.set(key, v) end
	M.setPref(key, v)
end
local function language(): string
	local l = pref("language")
	if l == "" then l = data:peek().system or "en" end
	return l
end
local function sideAddress(): boolean return pref("placement") == "sidebar" and pref("sidebar_bar") ~= "page" end

---------- Moving between steps ----------
local function go(to: string)
	local from = page:peek()
	if to == from then return end
	local forward = stepOf(to) > stepOf(from) or (stepOf(to) == stepOf(from) and to == "importing")
	ui.batch(function()
		dir:set(if forward then 1 else -1)
		page:set(to)
		reached:set(math.max(reached:peek(), stepOf(to)))
	end)
end
local function backOf(p: string): string?
	return ({ theme = "language", layout = "theme", address = "layout", browsers = "address", importing = "browsers",
		features = if started:peek() then "importing" else "browsers", improve = "features", ready = "improve" })[p]
end
local function startImport()
	local ids = {}
	for _, s in sources() do if picked:peek()[s.id] then table.insert(ids, s.id) end end
	if #ids == 0 then return false end
	started:set(true)
	ui.invoke("onb_import", table.concat(ids, ","))
	return true
end
local function finish()
	-- Setup asked about Help improve Perseus: the one-time dialog (app.luau) never does.
	setKey("telemetry_asked", "1")
	closed:set(true)
	ui.invoke("onb_finish")
end
-- The step's main action (nav.luau `N.primary`).
local function primary()
	local p = page:peek()
	if p == "ready" then return finish() end
	if p == "browsers" then
		if started:peek() then return go("importing") end
		if #sources() == 0 then return go("features") end
		if startImport() then go("importing") end
		return
	end
	local nxt = ({ splash = "language", language = "theme", theme = "layout", layout = "address", address = "browsers",
		importing = "features", features = "improve", improve = "ready" })[p]
	if nxt then go(nxt) end
end

---------- Bits ----------
local L = require("./l10n")
local function txt(s: any, size: number, color: string, extra: any?): any
	if not (extra and extra.literal) then s = L.wrap(s) end
	local props = { s, text_size = size, color = color }
	if extra then for k, v in extra do props[k] = v end end
	return ui.text(props)
end
-- Built again whenever what `key` reads changes.
local function dyn(key: () -> string, build: () -> any): any
	return ui.each(ui.computed(function() return { { key = key() } } end), function() return build() end, { key = function(x) return x.key end })
end
local function look(): string return `{pref("placement")}|{pref("sidebar_bar")}|{pref("tint")}|{pref("theme")}|{language()}` end
local serial = 0
local function fresh(name: string, v: any): any
	serial += 1
	return ui.state(`onb_{name}_{serial}`, v)
end

-- kit/button's text button: 32 high, 12 across, r 8; the primary in the board's ink.
local function button(label: any, tone: string, run: () -> (), enabled: any?): any
	local on = function() return enabled == nil or (if type(enabled) == "function" then enabled() else enabled) end
	local hot = fresh("btn", false)
	local bg = function()
		local h = hot:get() and on()
		if tone == "primary" then return if h then P("text_body") else P("text") end
		if tone == "secondary" then return if h then P("selected") else P("raised") end
		return if h then P("raised") else "#00000000"
	end
	local fg = if tone == "primary" then P("on_ink") elseif tone == "secondary" then P("text") else P("text_secondary")
	return ui.div { h = 32, px = 12, rounded = 8, items = "center", justify = "center", shrink = 0, bg = bg,
		opacity = function() return if on() then 1 else 0.4 end, on_hover = function(i) hot:set(i) end,
		on_click = function() if on() then run() end end, role = "button", label = if type(label) == "string" then label else nil,
		txt(label, 13, fg, { weight = if tone == "ghost" then 400 else 500 }) }
end

-- A step's heading (kit.luau `K.heading`): 24, semibold, and the line under it.
local function heading(title: string, body: string?): any
	return ui.column { gap = 8, pb = 22, shrink = 0,
		txt(title, 24, P("text"), { weight = 600 }),
		body and txt(body, 14, P("text_secondary")) or nil }
end

-- A browser's mark (kit.luau `K.logo`): its picture, Chrome's, Edge's and Arc's on a white plate; else its initial.
local function logo(s: any, size: number, plate: boolean): any
	if not s.mark then
		return ui.div { w = size, h = size, rounded = size / 2, bg = P("raised"), items = "center", justify = "center", shrink = 0,
			txt((s.name or "?"):sub(1, 1), size * 0.45, P("text_secondary"), { weight = 600, literal = true }) }
	end
	local img = ui.image { src = `host:brw_{s.id}`, w = size, h = size, pointer_events = false }
	if plate and (s.id == "chrome" or s.id == "edge" or s.id == "arc") then
		local pl = math.floor(size * 0.79)
		local inner = math.floor(pl * 0.68)
		return ui.div { w = size, h = size, items = "center", justify = "center", shrink = 0,
			ui.div { w = pl, h = pl, rounded = pl * 0.24, bg = "#F6F6F6FF", items = "center", justify = "center",
				shadow = { { x = 0, y = 1, blur = 3, color = "#0000004D" } },
				ui.image { src = `host:brw_{s.id}`, w = inner, h = inner, pointer_events = false } } }
	end
	return ui.div { w = size, h = size, shrink = 0, img }
end

---------- The drawing of the browser every choice shows on ----------
-- o: pal, place, side (the address in the sidebar), w, h, words (tab titles), ads (the page has ads); bar, chats,
-- blocked, sleep: off, on, or a computed that switches (its part eases in or out).
local function mock(o: any): any
	local pal = o.pal or PAL
	local function C(k: string): string return pal[k] or "#FF00FFFF" end
	local s = o.h / 190
	local g = 6 * s
	-- A part's value between off (`a`) and on (`b`), eased as its switch flips.
	local function tw(k: string, a: any, b: any): any
		local x = o[k]
		if x == nil or x == false then return a end
		if x == true then return b end
		return ui.tween(x, { from = a, to = b, duration = 420, ease = Tk.ease.out })
	end
	local function pill(w: number, h: number, col: string, extra: any?): any
		local props = { w = math.max(w, 1), h = h, rounded = math.max(h / 2, 1), bg = col, shrink = 0 }
		if extra then for k, v in extra do props[k] = v end end
		return ui.div(props)
	end
	local function field(w: number): any
		return ui.row { w = w, h = 14 * s, rounded = 7 * s, bg = C("chip"), items = "center", pl = 5 * s, gap = 4 * s, shrink = 0,
			ui.div { w = 4.4 * s, h = 4.4 * s, rounded = 2.2 * s, bg = C("text_tertiary") },
			pill(w * 0.5, 4 * s, C("text_faint")) }
	end
	local function moon(asleep: boolean): any
		if not asleep then return nil end
		return ui.div { absolute = true, right = 3 * s, top = 0, bottom = 0, items = "center", justify = "center",
			opacity = tw("sleep", 0, 1), K.icon("moon", 8 * s, C("text_tertiary")) }
	end
	local function dim(asleep: boolean): any
		if not asleep then return 1 end
		return tw("sleep", 1, 0.45)
	end
	local function label(i: number, w: number, on: boolean, size: number): any
		if o.words and o.words[i] then
			return txt(o.words[i], size * s, C(if on then "text" else "text_secondary"), { literal = true, max_w = w, truncate = true })
		end
		return pill(w * (if i % 2 == 1 then 0.8 else 0.6), 4 * s, C(if on then "text_secondary" else "text_faint"))
	end

	-- The page: the address over it when it's there, the bookmarks bar sliding it down, a headline and lines, an ad
	-- beside and a banner under.
	local function card(cw: number, ch: number): any
		local iw = cw - 18 * s
		local col = iw * 0.66
		local top = {}
		if o.place == "docked" or (o.place == "sidebar" and not o.side) then
			table.insert(top, ui.div { h = 20 * s, shrink = 0, field(iw * 0.62) })
		end
		if o.bar then
			local marks = { gap = 0, h = tw("bar", 0, 13 * s), opacity = tw("bar", 0, 1),
				overflow = "hidden", shrink = 0 }
			for i = 1, 4 do
				table.insert(marks, ui.row { w = iw * 0.2, items = "center", gap = 2 * s, h = 7 * s,
					K.icon("star", 6 * s, C("text_tertiary")), pill(iw * 0.11, 4 * s, C("text_faint")) })
			end
			table.insert(top, ui.row(marks))
		end
		local function ad(w: number, h: number, shield: boolean): any
			if not o.ads then return ui.div { w = w, h = h, rounded = 4 * s, bg = C("chip"), shrink = 0 } end
			return ui.div { w = w, h = h, rounded = 4 * s, relative = true, shrink = 0,
				border = 1, border_color = tw("blocked", "#00000000", C("line_strong")),
				ui.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, rounded = 4 * s, bg = C("waiting"), items = "center", justify = "center",
					opacity = tw("blocked", 0.85, 0),
					txt("AD", 8 * s, C("on_ink"), { weight = 600, literal = true }) },
				shield and ui.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, items = "center", justify = "center",
					opacity = tw("blocked", 0, 1), K.icon("shield-check", 12 * s, C("done")) } or nil }
		end
		local lines = { gap = 5 * s, w = col, shrink = 0, pill(col * 0.7, 7 * s, C("text_tertiary")) }
		for i = 1, 4 do table.insert(lines, pill(col * (if i == 4 then 0.6 else 0.95), 4 * s, C("text_faint"))) end
		table.insert(lines, ui.div { h = 2 * s })
		table.insert(lines, ad(col, 16 * s, false))
		for i = 1, 3 do table.insert(lines, pill(col * (if i == 3 then 0.5 else 0.95), 4 * s, C("text_faint"))) end
		table.insert(top, ui.row { gap = 8 * s, items = "start", ui.column(lines), ad(iw - col - 8 * s, 52 * s, true) })
		local props = { w = cw, h = ch, rounded = 7 * s, bg = C("page"), border = 1, border_color = C("line"), p = 9 * s, gap = 0,
			overflow = "hidden", shrink = 0 }
		for _, n in top do table.insert(props, n) end
		return ui.column(props)
	end

	local outer = { w = o.w, h = o.h, rounded = 10 * s, bg = C("window"), border = 1, border_color = C("line"), overflow = "hidden",
		relative = true, shrink = 0 }
	if o.place == "sidebar" then
		local sw = o.w * 0.28
		local cw = sw - g * 1.5
		local side = { w = sw, h = o.h, pl = g, pr = g * 0.5, pt = 10 * s, gap = 3 * s, shrink = 0 }
		if o.side then
			table.insert(side, field(cw))
			table.insert(side, ui.div { h = 5 * s })
		else
			local dots = { gap = 5 * s, h = 13 * s, items = "center", pl = 2 * s }
			for _ = 1, 3 do table.insert(dots, ui.div { w = 4.4 * s, h = 4.4 * s, rounded = 2.2 * s, bg = C("text_faint") }) end
			table.insert(side, ui.row(dots))
		end
		for i = 1, 5 do
			local asleep = i >= 4
			table.insert(side, ui.row { w = cw, h = 13 * s, rounded = 4 * s, items = "center", pl = 3 * s, gap = 4 * s, relative = true,
				bg = if i == 2 then C("selected") else "#00000000", overflow = "hidden",
				ui.row { gap = 4 * s, items = "center", opacity = dim(asleep),
					ui.div { w = 6 * s, h = 6 * s, rounded = 2 * s, bg = C("text_tertiary"), shrink = 0 },
					if i <= 4 then label(i, cw - 16 * s, i == 2, 8.5) else pill((cw - 20 * s) * 0.8, 4 * s, C("text_faint")) },
				moon(asleep) })
		end
		if o.chats then
			local ch = { gap = 6 * s, pt = 4 * s, opacity = tw("chats", 0, 1),
				ui.row { gap = 3 * s, items = "center", K.icon("message-square", 8 * s, C("text_secondary")), pill(cw * 0.4, 4 * s, C("text_tertiary")) } }
			for _ = 1, 2 do
				table.insert(ch, ui.row { gap = 3 * s, items = "center", pl = 7 * s,
					ui.div { w = 4 * s, h = 4 * s, rounded = 2 * s, bg = C("info") }, pill(cw * 0.5, 4 * s, C("text_faint")) })
			end
			table.insert(side, ui.column(ch))
		end
		table.insert(outer, ui.row { w = o.w, h = o.h, gap = 0, ui.column(side),
			ui.div { pt = g, pb = g, pr = g, card(o.w - sw - g, o.h - 2 * g) } })
	else
		-- The strip along the top: the address with the tabs in compact, the tabs alone when docked.
		local strip = { h = 24 * s, pl = g * 1.5, pt = 5 * s, gap = 4 * s, items = "start", shrink = 0 }
		if o.place == "compact" then
			table.insert(strip, field(o.w * 0.32))
			table.insert(strip, ui.div { w = g - 4 * s })
		end
		if o.chats then
			table.insert(strip, ui.div { h = 14 * s, items = "center", overflow = "hidden",
				w = tw("chats", 0, 12 * s), opacity = tw("chats", 0, 1),
				K.icon("message-square", 8 * s, C("text_secondary")) })
		end
		local tw = o.w * (if o.place == "compact" then 0.11 else 0.15)
		for i = 1, 4 do
			local asleep = i >= 3
			table.insert(strip, ui.row { w = tw, h = 14 * s, rounded = 5 * s, items = "center", pl = 5 * s, relative = true, overflow = "hidden",
				bg = if i == 1 then C("selected") else "#00000000",
				ui.div { opacity = dim(asleep), label(i, tw - 8 * s, i == 1, 8) }, moon(asleep) })
		end
		table.insert(outer, ui.column { w = o.w, h = o.h, gap = 0, ui.row(strip),
			ui.div { pl = g, pr = g, pb = g, card(o.w - 2 * g, o.h - 24 * s - g) } })
	end
	return ui.div(outer)
end

-- A choice on a card: the drawing, a title and a line under it; picked, it fills and ticks.
local function choice(o: any): any
	local on = ui.computed(o.on)
	local hot = fresh("hot", false)
	local pw, ph = o.w - 28, o.h - 80
	return ui.column { w = o.w, h = o.h, rounded = 14, p = 12, gap = 0, shrink = 0, role = "radio", label = o.title,
		checked = function() return on:get() end,
		bg = function() return if on:get() then TILE_ON elseif hot:get() then P("selected") else P("elevated") end,
		on_hover = function(i) hot:set(i) end, on_click = o.pick,
		ui.div { w = pw + 4, h = ph + 4, rounded = 12, p = 0.5, border = 1.5, shrink = 0, items = "center", justify = "center",
			border_color = ui.tween(on, { from = "#00000000", to = P("text"), duration = 200 }),
			o.illo(pw, ph) },
		ui.row { w_full = true, pt = 12, pl = 2, items = "center", gap = 8,
			ui.column { grow = 1, gap = 5, min_w = 0,
				txt(o.title, 13, P("text"), { weight = 500, literal = o.literal }),
				txt(o.detail, 11.5, P("text_tertiary"), { literal = o.literal, truncate = true }) },
			ui.div { w = 16, h = 16, rounded = 8, items = "center", justify = "center", shrink = 0, border = 1,
				border_color = ui.tween(on, { from = P("line_strong"), to = P("text"), duration = 200 }),
				bg = ui.tween(on, { from = "#00000000", to = P("text"), duration = 200 }),
				ui.div { opacity = ui.tween(on, { from = 0, to = 1, duration = 200 }), K.icon("check", 11, P("on_ink")) } } } }
end
-- Cards side by side across the page.
local function cardRow(n: number, h: number, each: (number, number) -> any): any
	local w = (736 - 12 * (n - 1)) / n
	local row = { gap = 12, shrink = 0 }
	for i = 1, n do table.insert(row, each(i, w)) end
	return ui.row(row)
end

---------- The steps ----------
local PAGES = {}

-- 01 Language: the interface in English or Portuguese, each card written in its own.
function PAGES.language(): any
	local langs = {
		{ "en", "English", "The interface in English", { "New tab", "Bookmarks", "History", "Settings" } },
		{ "pt", "Português", "A interface em português", { "Nova aba", "Favoritos", "Histórico", "Configurações" } },
	}
	return ui.column { gap = 0, heading("Choose your language", "Websites keep their own language."),
		cardRow(2, 270, function(i, w)
			local l = langs[i]
			return choice { w = w, h = 270, title = l[2], detail = l[3], literal = true,
				on = function() return language() == l[1] end, pick = function() setKey("language", l[1]) end,
				illo = function(pw, ph) return dyn(look, function()
					return mock { place = pref("placement"), side = true, w = pw, h = ph, words = l[4] } end) end }
		end) }
end

-- 02 Theme: dark, light or following Windows, each drawn in it; the tints under.
function PAGES.theme(): any
	local opts = { { "dark", "Dark", "Easy on the eyes at night" }, { "light", "Light", "Bright and clear by day" }, { "system", "System", "Follows Windows" } }
	local SWATCH = { stone = "#A3A199", slate = "#6E88AA", sage = "#6C9173", sand = "#99835C", rose = "#A7787A", iris = "#8680A8", ember = "#A47C66", mono = "#4A4A4A" }
	local swatches = { gap = 8, items = "center" }
	for _, tn in Tk.TINTS do
		local on = function() return (pref("tint") ~= "" and pref("tint") or "stone") == tn[1] end
		table.insert(swatches, K.div { w = 26, h = 26, rounded = 13, items = "center", justify = "center", border = 1.5, label = tn[2],
			border_color = function() return if on() then P("text") else "#00000000" end, tooltip = K.tip(tn[2]),
			on_click = function() setKey("tint", tn[1]) end, K.div { w = 20, h = 20, rounded = 10, bg = SWATCH[tn[1]] } })
	end
	return ui.column { gap = 0, heading("Pick a theme", "Change it any time in Settings › Appearance."),
		cardRow(3, 222, function(i, w)
			local op = opts[i]
			return choice { w = w, h = 222, title = op[2], detail = op[3],
				on = function() return (pref("theme") ~= "" and pref("theme") or "dark") == op[1] end,
				pick = function() setKey("theme", op[1]) end,
				illo = function(pw, ph) return dyn(look, function()
					local tint = pref("tint") ~= "" and pref("tint") or "stone"
					local dark, light = Tk.build(false, tint), Tk.build(true, tint)
					local base = { place = pref("placement"), side = sideAddress(), w = pw, h = ph }
					local function with(pal) local m = table.clone(base) m.pal = pal return mock(m) end
					if op[1] == "dark" then return with(dark) end
					if op[1] == "light" then return with(light) end
					-- Half and half.
					return ui.div { w = pw, h = ph, relative = true,
						ui.div { absolute = true, left = 0, top = 0, w = pw / 2, h = ph, overflow = "hidden", with(dark) },
						ui.div { absolute = true, left = pw / 2, top = 0, w = pw / 2, h = ph, overflow = "hidden",
							ui.div { absolute = true, left = -pw / 2, top = 0, with(light) } } }
				end) end }
		end),
		ui.row { w = 736, pt = 18, items = "center", txt("Tint", 13, P("text"), { weight = 500 }), ui.div { grow = 1 }, ui.row(swatches) } }
end

-- 03 Layout: the tabs down the side, along the top, or sharing one bar with the address.
function PAGES.layout(): any
	local opts = { { "sidebar", "Sidebar", "Tabs and the address down the left." }, { "docked", "Tabs on top", "A tab strip along the top." },
		{ "compact", "Compact", "The address and tabs in one bar." } }
	return ui.column { gap = 0, heading("Where your tabs live", "Down the side, or along the top."),
		cardRow(3, 222, function(i, w)
			local op = opts[i]
			return choice { w = w, h = 222, title = op[2], detail = op[3],
				on = function() return pref("placement") == op[1] end, pick = function() setKey("placement", op[1]) end,
				illo = function(pw, ph) return dyn(look, function()
					return mock { place = op[1], side = op[1] == "sidebar" and pref("sidebar_bar") ~= "page", w = pw, h = ph } end) end }
		end) }
end

-- 04 Address: with the tabs in the sidebar, or over the page as most browsers have it.
function PAGES.address(): any
	local opts = { { "side", "In sidebar", "Above your tabs, always in reach." }, { "top", "On top of the page", "Over the page, as most browsers have it." } }
	return ui.column { gap = 0, heading("Where the address goes", "In the sidebar with your tabs, or on top of the page."),
		cardRow(2, 270, function(i, w)
			local op = opts[i]
			return choice { w = w, h = 270, title = op[2], detail = op[3],
				on = function() return (op[1] == "side") == sideAddress() end,
				pick = function()
					if op[1] == "side" then setKey("placement", "sidebar") setKey("sidebar_bar", "sidebar") else setKey("sidebar_bar", "page") end
				end,
				illo = function(pw, ph) return dyn(look, function()
					if op[1] == "side" then return mock { place = "sidebar", side = true, w = pw, h = ph } end
					return mock { place = pref("placement"), side = false, w = pw, h = ph }
				end) end }
		end) }
end

-- 05 Import: the browsers on this PC, three to a row; a press ticks one.
function PAGES.browsers(): any
	local list = sources()
	if #list == 0 then
		return ui.column { gap = 0, heading("Bring your browsing with you"),
			txt("No other browser found on this PC. You can import later from Settings.", 14, P("text_secondary")) }
	end
	local tileW = (736 - 16) / 3
	local grid = { gap = 8, wrap = true, w = 736 }
	for _, s in list do
		local on = function() return picked:get()[s.id] == true end
		local hot = fresh("tile", false)
		table.insert(grid, ui.row { w = tileW, h = 56, rounded = 14, px = 14, gap = 12, items = "center", shrink = 0, role = "checkbox", label = s.name,
			checked = on, opacity = function() return if started:get() then 0.5 else 1 end,
			bg = function() return if on() then TILE_ON elseif hot:get() and not started:get() then P("selected") else P("elevated") end,
			on_hover = function(i) hot:set(i) end,
			on_click = function()
				if started:peek() then return end
				local t = table.clone(picked:peek())
				t[s.id] = if t[s.id] then nil else true
				picked:set(t)
			end,
			logo(s, 22, false),
			ui.column { gap = 4, grow = 1, min_w = 0,
				txt(s.name, 13, P("text"), { weight = 500, literal = true }),
				txt(function() return if started:get() and on() then "Importing now" else "History and bookmarks" end, 11.5, P("text_tertiary"), { truncate = true }) } })
	end
	return ui.column { gap = 0, ui.div { pb = 2, heading("Bring your browsing with you") }, ui.row(grid) }
end

-- A job's line: what it's doing, what came over, or why it couldn't.
local function jobDetail(j: any): string
	if j.state == "active" then return "Copying history and bookmarks" end
	if j.state == "done" then
		if j.pages == 0 and j.marks == 0 then return "Nothing new to bring over" end
		return require("./l10n").f("{} pages of history · {} bookmarks", (j.pages), (j.marks))
	end
	if j.state == "failed" then return require("./l10n").f("Couldn't import: {}", (j.error)) end
	return ""
end
-- How far a job is: one being read eases toward most of its share (the reader says nothing until it's done).
local function jobBar(j: any): any
	local k = fresh("job", false)
	ui.after(0, function() k:set(true) end)
	return ui.div { h = 3, rounded = 2, bg = P("active"), w_full = true, overflow = "hidden",
		ui.div { h = 3, rounded = 2, bg = P("ink"), w = ui.tween(k, { from = 0, to = 0.9 * (736 - 54), duration = 2400, ease = Tk.ease.out }) } }
end

-- The import running: a row a browser, with its progress and what came over.
function PAGES.importing(): any
	return ui.column { gap = 0, w = 736, ui.div { pb = 6, heading("Importing in the background") },
		ui.each(ui.computed(jobs), function(j)
			local corner = if j.state == "queued" then txt("Queued", 12, P("text_muted"))
				elseif j.state == "active" then txt("…", 12, P("text_secondary"), { literal = true })
				elseif j.state == "done" then ui.row { gap = 6, items = "center", K.icon("check", 14, P("done")), txt("Done", 12, P("done")) }
				else txt("Failed", 12, P("error"))
			local i = table.find(data:peek().jobs or {}, j) or 0
			return ui.row { w = 736, h = 72, gap = 14, items = "center", border = 1, border_sides = { 0, 0, 1, 0 }, border_color = P("line"),
				logo(j, 40, true),
				ui.column { grow = 1, gap = 6, min_w = 0,
					ui.row { w_full = true, items = "center", txt(j.name, 14, P("text"), { weight = 500, literal = true }), ui.div { grow = 1 }, corner },
					j.state == "active" and jobBar(j) or nil,
					jobDetail(j) ~= "" and txt(jobDetail(j), 12, P("text_tertiary"), { literal = j.state == "done" or j.state == "failed", truncate = true }) or nil } }
		end, { key = function(j) return `{j.id}{j.state}` end }) }
end

-- 06 Features: a few switches on the left, the browser on the right showing what each does.
-- Rows of switches (features, improve): each a setting's title, a line under it, and its switch.
local function switches(rows: { any }, isOn: (string) -> boolean, w: number): any
	local list = { gap = 6, w = w, shrink = 0 }
	for _, r in rows do
		local hot = fresh("feat", false)
		table.insert(list, ui.row { w = w, h = 56, rounded = 12, px = 14, items = "center", gap = 10,
			bg = function() return if hot:get() then P("selected") else P("elevated") end, on_hover = function(i) hot:set(i) end,
			on_click = function()
				local key, on = r[1], isOn(r[1])
				if key == "bookmarks_bar" then setKey(key, if on then "never" else "always") else setKey(key, if on then "0" else "1") end
			end,
			ui.column { grow = 1, gap = 5, min_w = 0, txt(r[2], 13, P("text"), { weight = 500 }), txt(r[3], 11.5, P("text_tertiary"), { truncate = true }) },
			ui.div { w = 32, h = 18, rounded = 9, relative = true, shrink = 0, pointer_events = false,
				bg = ui.tween(ui.computed(function() return isOn(r[1]) end), { from = P("active"), to = P("accent"), duration = 200 }),
				ui.div { absolute = true, left = 2, top = 2, w = 14, h = 14, rounded = 7,
					x = ui.tween(ui.computed(function() return isOn(r[1]) end), { from = 0, to = 14, duration = 200 }),
					bg = ui.tween(ui.computed(function() return isOn(r[1]) end), { from = P("text_muted"), to = P("on_accent"), duration = 200 }) } } })
	end
	return ui.column(list)
end

function PAGES.features(): any
	local rows = {
		{ "block_trackers", "Block ads and trackers", "Faster pages, less tracking." },
		{ "bookmarks_bar", "Bookmarks bar", "Saved sites under the address." },
		{ "show_chats", "Chats folder", "AI conversations in the sidebar." },
		{ "memory_saver", "Memory saver", "Idle tabs free their memory." },
	}
	local function isOn(key: string): boolean
		if key == "bookmarks_bar" then return pref(key) ~= "never" end
		return pref(key) == "1"
	end
	local eased = {}
	for _, r in rows do eased[r[1]] = ui.computed(function() return isOn(r[1]) end) end
	return ui.column { gap = 0, heading("A few things worth turning on", "Each one is in Settings later."),
		ui.row { gap = 24, items = "start", switches(rows, isOn, 330),
			dyn(function() return `{pref("placement")}|{pref("sidebar_bar")}` end, function()
				return mock { place = pref("placement"), side = sideAddress(), w = 736 - 330 - 24, h = 4 * 62 - 6, ads = true,
					blocked = eased.block_trackers, bar = eased.bookmarks_bar, chats = eased.show_chats, sleep = eased.memory_saver }
			end) } }
end

-- Help improve Perseus (telemetry.rs): both off until switched on; what each sends, and what never goes.
function PAGES.improve(): any
	local rows = {
		{ "telemetry_crashes", "Send crash reports", "Where Perseus broke, so it gets fixed." },
		{ "telemetry_usage", "Share anonymous usage", "Which features get used, and how fast it runs." },
	}
	return ui.column { gap = 0, heading("Help improve Perseus", "Both are off unless you switch them on."),
		ui.row { gap = 24, items = "start", switches(rows, function(k) return pref(k) == "1" end, 360),
			ui.column { gap = 10, w = 736 - 360 - 24, pt = 6,
				txt("Never sent", 13, P("text"), { weight = 500 }),
				txt("The sites you visit, what you search or type, your passwords, and anything from a private window.", 12, P("text_tertiary"), { wrap = true }),
				txt("Change either one any time in Settings › Privacy.", 12, P("text_tertiary"), { wrap = true }) } } }
end

-- Ready: the headline and a recap of what setup did on the left; the planet on the right.
function PAGES.ready(): any
	local function row(lead: any, title: string, detail: string, literal: boolean?): any
		return ui.row { w = 392, h = 52, gap = 12, items = "center", border = 1, border_sides = { 0, 0, 1, 0 }, border_color = P("line_subtle"),
			lead, ui.column { grow = 1, gap = 5, min_w = 0, txt(title, 13, P("text"), { weight = 500, literal = literal, truncate = true }),
				txt(detail, 12, P("text_tertiary"), { literal = literal, truncate = true }) } }
	end
	local function glyph(name: string): any
		return ui.div { w = 28, h = 28, rounded = 8, bg = P("group"), items = "center", justify = "center", shrink = 0, K.icon(name, 14, P("text_secondary")) }
	end
	return dyn(function()
		local st = look()
		for _, j in jobs() do st ..= j.state end
		return st
	end, function()
		local theme = ({ light = "Light", system = "System" })[pref("theme")] or "Dark"
		local place = ({ docked = "Tabs on top", compact = "Compact" })[pref("placement")] or "Sidebar"
		local col = { gap = 0, justify = "center", h = 580 - 50 - 68 - 22,
			ui.div { pb = 30, txt("You're all set.", 48, P("text"), { weight = 600 }) },
			row(glyph("palette"), `{theme} · {place}`, "Change it any time in Settings › Appearance."),
			row(glyph("globe"), if language() == "pt" then "Português" else "English", "Websites keep their own language.") }
		local done = {}
		for _, j in jobs() do if j.state == "done" then table.insert(done, j) end end
		if #done == 0 then
			table.insert(col, row(glyph("download"), "Nothing imported", "Settings › General imports from another browser any time"))
		end
		for _, j in done do table.insert(col, row(logo(j, 28, true), j.name, jobDetail(j), true)) end
		return ui.column(col)
	end)
end

---------- The window ----------
-- The sky: the splash's entrance at the shader's 12 fps, then settled; Ready's with the planet.
local frame = ui.state("onb_frame", -1)
local entered = ui.state("onb_entered", false)
ui.effect(function()
	local d = data:get()
	if entered:peek() or (d.sky or 0) < (d.frames or 29) + 1 then return end
	ui.after(0, function()
		entered:set(true)
		local last = (d.frames or 29) - 1
		if M.get("reduce_motion") then frame:set(last) return end
		local function step()
			if frame:peek() >= last then return end
			frame:set(frame:peek() + 1)
			ui.after(83, step)
		end
		step()
		-- The splash moves on by itself once its entrance has played and held a moment (welcome.luau `SPLASH_MS`).
		ui.after(3600, function() if page:peek() == "splash" and not still then go("language") end end)
	end)
end)
local function sky(): any
	local d = data:peek()
	local w, h = d.sky_w or 880, d.sky_h or 580
	return ui.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, items = "center", justify = "center", pointer_events = false,
		ui.div { w = w, h = h, relative = true,
			ui.show(function() return frame:get() >= 0 end, ui.image { absolute = true, left = 0, top = 0, w = w, h = h,
				src = function() return `host:sky{math.max(frame:get(), 0)}` end,
				opacity = ui.tween(ui.computed(function() return page:get() == "splash" end), { from = 0, to = 1, duration = 420 }) }),
			ui.show(function() return entered:get() end, ui.image { absolute = true, left = 0, top = 0, w = w, h = h, src = `host:sky{d.frames or 29}`,
				opacity = ui.tween(ui.computed(function() return page:get() == "ready" end), { from = 0, to = 1, duration = 900 }) }) } }
end

local function titleBar(): any
	local strip = { gap = 4, items = "center" }
	for i = 1, #STEPS do
		local hot = fresh("seg", false)
		table.insert(strip, ui.div { w = 20, h = 13, items = "center", justify = "center", on_hover = function(v) hot:set(v) end,
			on_click = function()
				if i <= reached:peek() and i ~= stepOf(page:peek()) then
					go(if STEPS[i] == "browsers" and started:peek() then "importing" else STEPS[i])
				end
			end,
			ui.div { w = 20, h = 3, rounded = 2, pointer_events = false,
				bg = function()
					local cur = stepOf(page:get())
					return if i == cur then P("text_tertiary") elseif i <= reached:get() then P("text_faint") else P("line_strong")
				end } })
	end
	return ui.row { w_full = true, h = 50, px = 14, items = "center", window_drag = true, shrink = 0,
		K.div { w = 26, h = 26, rounded = 6, items = "center", justify = "center", hover = { bg = P("raised") }, label = "Close",
			on_click = function() ui.invoke("window_close") end, K.icon("x", 14, P("text_tertiary")) },
		ui.div { grow = 1, h = 50, window_drag = true },
		ui.row(strip),
		ui.div { grow = 1, h = 50, window_drag = true },
		ui.div { opacity = ui.tween(ui.computed(function() return page:get() ~= "ready" end), { from = 0, to = 1, duration = 200 }),
			K.div { h = 22, px = 6, rounded = 5, items = "center", hover = { bg = P("raised") },
				on_click = function() if page:peek() ~= "ready" then go("ready") end end,
				txt("Skip setup", 13, P("text_muted")) } } }
end

local function footer(): any
	local back = function() return backOf(page:get()) ~= nil end
	local label = function()
		local p = page:get()
		if p == "browsers" and not started:get() and #sources() > 0 then return "Import" end
		if p == "ready" then return "Open Perseus" end
		return "Continue"
	end
	local enabled = function()
		if page:get() ~= "browsers" or started:get() or #sources() == 0 then return true end
		for _, v in picked:get() do if v then return true end end
		return false
	end
	-- The import's quiet status in the middle, while it runs and after, until Ready.
	local status = ui.show(function() return started:get() and ({ browsers = true, importing = true, features = true })[page:get()] == true end,
		ui.row { gap = 8, items = "center",
			ui.div { w = 56, h = 3, rounded = 2, bg = P("active"), overflow = "hidden",
				ui.div { h = 3, rounded = 2, bg = function() return if importDone() then P("done") else P("ink") end,
					w = function()
						local js = jobs()
						if #js == 0 then return 56 end
						local sum = 0
						for _, j in js do sum += if j.state == "done" or j.state == "failed" then 1 elseif j.state == "active" then 0.5 else 0 end
						return 56 * sum / #js
					end } },
			txt(function() return if importDone() then "Imported" else "Importing" end, 11, P("text_tertiary")) })
	return ui.row { w_full = true, h = 68, px = 14, items = "center", shrink = 0, relative = true,
		ui.show(back, button("Back", "secondary", function() local b = backOf(page:peek()) if b then go(b) end end)),
		ui.div { grow = 1 },
		ui.div { absolute = true, left = 0, right = 0, top = 0, bottom = 0, items = "center", justify = "center", pointer_events = false, status },
		ui.row { gap = 8, items = "center",
			ui.show(function() return page:get() == "browsers" and not started:get() and #sources() > 0 end,
				button("Skip", "ghost", function() go("features") end)),
			button(label, "primary", primary, enabled) } }
end

-- Each step slides in from the side it comes from (420 ms, outQuint) as it fades in.
local function body(): any
	local views = {}
	for _, p in { "splash", "language", "theme", "layout", "address", "browsers", "importing", "features", "improve", "ready" } do
		views[p] = function()
			if p == "splash" then
				return ui.div { w_full = true, h_full = true, on_click = function() go("language") end, window_drag = true }
			end
			local k = fresh("in", false)
			ui.after(0, function() k:set(true) end)
			local d = dir:peek()
			return ui.column { w_full = true, grow = 1, min_h = 0, pl = 72, pt = 22, gap = 0,
				opacity = ui.tween(k, { from = 0, to = 1, duration = 420, ease = Tk.ease.out }),
				x = ui.tween(k, { from = 18 * d, to = 0, duration = 420, ease = Tk.ease.out }),
				PAGES[p]() }
		end
	end
	return ui.switch(function() return page:get() end, views)
end

O.on = ui.computed(function() return data:get().on == true and not closed:get() end)
function O.view(): any
	local chrome = ui.computed(function() return page:get() ~= "splash" end)
	return ui.show(O.on, ui.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, z = 100, bg = P("window"), focusable = true,
		on_mount = function(el) el:focus() end,
		on_key = function(e: any): boolean
			if e.key == "Enter" then primary() return true end
			if e.key == "Escape" and page:peek() ~= "splash" then local b = backOf(page:peek()) if b then go(b) end return true end
			return false
		end,
		sky(),
		ui.column { absolute = true, left = 0, top = 0, right = 0, bottom = 0, gap = 0,
			ui.div { opacity = ui.tween(chrome, { from = 0, to = 1, duration = 420 }), w_full = true, titleBar() },
			ui.column { grow = 1, min_h = 0, w_full = true, body() },
			ui.div { opacity = ui.tween(chrome, { from = 0, to = 1, duration = 420 }), w_full = true, footer() } } })
end

return O
