--!strict
-- The new tab's widgets, each its own switch (Settings › Appearance › New tab): the time and the weather at the top
-- left; under the field, the first bookmarks and the pages left lately, each as its picture (zgx_host/looks.rs).
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local c, t = Tk.c, Tk.t

local W = {}
local WIDE = 634
local sky = ui.shared("weather", { city = "", state = "" })
local lately = ui.shared("nt_recent", {} :: { any })
local pics = ui.shared("pics", {} :: { [string]: boolean })
local books = ui.shared("bookmarks", { marks = {} })
local time = ui.state("widgets_time", os.time())

local DAYS = { en = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" },
	pt = { "domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado" } }
local MONTHS = { en = { "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December" },
	pt = { "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro" } }
function W.date(at: number, lang: string): string
	local d = os.date("*t", at)
	return if lang == "pt" then `{DAYS.pt[d.wday]}, {d.day} de {MONTHS.pt[d.month]}` else `{DAYS.en[d.wday]}, {MONTHS.en[d.month]} {d.day}`
end

-- Open-Meteo's weather codes (WMO): the glyph, and what it's called.
function W.sky(code: number, day: boolean): (string, string)
	if code == 0 then return if day then "sun" else "moon", "Clear sky" end
	if code <= 2 then return if day then "cloud-sun" else "cloud-moon", "Partly cloudy" end
	if code == 3 then return "cloud", "Cloudy" end
	if code <= 48 then return "cloud-fog", "Fog" end
	if code >= 95 then return "cloud-lightning", "Storm" end
	if (code >= 71 and code <= 77) or code == 85 or code == 86 then return "cloud-snow", "Snow" end
	return "cloud-rain", "Rain"
end

-- Asked when it shows, as words or as the wallpaper; the host keeps an answer for a quarter of an hour.
function W.weather() ui.invoke("weather", if M.peekPref("nt_weather") == "1" or M.peekPref("nt_live") == "weather" then M.peekPref("nt_city") else "") end
-- The city typed: no place is ever looked for by itself.
function W.city()
	require("./dialog").ask { icon = "map-pin", title = "Weather", text = "Your city's name goes to Open-Meteo, which has no account and no key. Perseus never looks for where you are.",
		confirm = "Save", value = M.peekPref("nt_city"), run = function(v: string)
			M.setPref("nt_city", (v:gsub("^%s+", ""):gsub("%s+$", "")))
			W.weather()
		end }
end

local function said(): string
	local s = sky:get()
	if M.pref("nt_city") == "" then return L.f("Choose a city") end
	if s.state == "ok" then local _, name = W.sky(s.code, s.day) return `{math.floor(s.temp)}° · {L.f(name)} · {s.city}` end
	if s.state == "unknown" then return L.f("No city called {}", s.city) end
	if s.state == "failed" then return L.f("Couldn't get the weather") end
	return "…"
end

-- The time, the day and the weather.
function W.corner(): any
	return ui.show(function() return M.pref("nt_clock") == "1" or M.pref("nt_weather") == "1" end, function() return K.column {
		absolute = true, left = 28, top = 40, gap = 2, items = "start",
		on_mount = function(el)
			W.weather()
			local n = 0
			local function tick()
				if not el.mounted then return end
				time:set(os.time())
				n += 1
				if n % 300 == 0 then W.weather() end
				ui.after(1000, tick)
			end
			tick()
		end,
		ui.show(function() return M.pref("nt_clock") == "1" end, K.column { gap = 0, pointer_events = false,
			ui.text { function() return os.date("%H:%M", time:get()) end, literal = true, text_size = 52, line_height = 56, weight = 500, tabular = true, color = c("text") },
			ui.text { function() return W.date(time:get(), L.lang:get()) end, literal = true, text_size = t("title"), color = c("text_body") } }),
		ui.show(function() return M.pref("nt_weather") == "1" end, K.button { h = 30, px = 8, ml = -8, mt = 4, gap = 8, rounded = 10, items = "center", bg = "#00000000",
			hover = { bg = c("raised") }, color = c("text_body"), label = "Weather", on_click = W.city,
			K.icon(function() local s = sky:get() return if s.state == "ok" then (W.sky(s.code, s.day)) else "map-pin" end, 16, c("text_body")),
			ui.text { said, literal = true, text_size = t("body"), weight = 500, color = c("text_body") } }) } end)
end

local function title(s: string): any return K.text(s, "body", c("text_body"), { weight = 500, ml = 2 }) end

local function favourites(): any
	return K.row { w_full = true, gap = 8, ml = -6,
		ui.each(ui.computed(function()
			local out = {}
			for _, b in books:get().marks or {} do if #out < 8 and b.folder ~= "Reading list" then table.insert(out, b) end end
			return out
		end), function(b: any)
			local host = (b.url:gsub("^%a+://", ""):gsub("[/?#].*$", ""):gsub("^www%.", ""))
			local name = if (b.title or "") ~= "" then b.title else host
			return K.column { w = 72, gap = 6, items = "center", py = 6, rounded = 12, cursor = "pointer", role = "link", focusable = true, label = name, hover = { bg = c("raised") },
				on_click = function(e) if e and e.ctrl then ui.invoke("tab_open", b.url) else M.navigate(b.url) end end,
				on_aux_click = function(e) if e.button == "middle" then ui.invoke("tab_open", b.url) end end,
				on_key = function(e) if e.key == "Enter" then M.navigate(b.url) return true end return false end,
				K.div(K.merge(require("./bar").ntGlass(c("panel"), nil, c("line")), { w = 40, h = 40, rounded = 12, items = "center", justify = "center", pointer_events = false,
					if (b.icon or 0) > 0 then ui.image { src = `host:site_{b.icon}`, w = 20, h = 20 } else K.text(host:sub(1, 1):upper(), "field", c("text_secondary"), { weight = 600 }) })),
				ui.text { name, literal = true, w = 68, align = "center", truncate = true, text_size = t("small"), color = c("text_body"), pointer_events = false } }
		end, { key = function(b) return `{b.url}\n{b.title}\n{b.icon}` end }) }
end

-- A page as its picture, its name under it (the History page's too).
function W.card(r: any, w: number, h: number, extra: any?, foot: any?): any
	return K.column(K.merge({ w = w, gap = 8, p = 6, rounded = 14, shrink = 0, relative = true, cursor = "pointer", role = "link", focusable = true, label = r.title,
		hover = { bg = c("raised") }, on_click = function() ui.invoke("tab_open", r.url) end,
		on_key = function(e: any) if e.key == "Enter" then ui.invoke("tab_open", r.url) return true end return false end,
		K.div { w_full = true, h = h, rounded = 10, overflow = "hidden", bg = c("panel"), border = 1, border_color = c("line"), items = "center", justify = "center", pointer_events = false,
			ui.show(function() return r.pic ~= nil and pics:get()[r.pic] == true end,
				function() return ui.image { src = "host:" .. r.pic, w_full = true, h = h, fit = "cover", object_position = { 0.5, 0 } } end,
				function() return K.text((r.host:gsub("^www%.", ""):sub(1, 1)):upper(), "page_title", c("text_muted"), { weight = 500 }) end) },
		K.row { w_full = true, gap = 8, px = 2, items = "center", pointer_events = false,
			ui.text { r.title, literal = true, text_size = t("label"), weight = 500, color = c("text"), truncate = true, grow = 1, shrink = 1, min_w = 0 }, foot } }, extra or {}))
end

local function recent(): any
	-- The host has said which: their pictures are asked for.
	ui.effect(function()
		local urls = {}
		for _, r in lately:get() do table.insert(urls, r.url) end
		if #urls > 0 then ui.invoke("page_pics", table.concat(urls, "\n")) end
	end)
	return K.column { w_full = true, gap = 6,
		on_mount = function() ui.invoke("nt_recent") end,
		title("Continue where you left off"),
		ui.show(function() return #lately:get() == 0 end, K.text("Pages you close show up here.", "body", c("text_secondary"), { ml = 2 })),
		K.row { w_full = true, gap = 5, ml = -6, ui.each(lately, function(r: any) return W.card(r, 212, 96) end, { key = function(r) return r.url end }) } }
end

-- Under the field, out of the way while something's typed. `top`: where they start, from 36% down.
function W.under(typing: () -> boolean, top: () -> number): any
	local favs = function() return M.pref("nt_sites") == "1" and #(books:get().marks or {}) > 0 end
	local room = function() return ui.window.size:get().height * 0.64 - top() - 56 end
	return ui.show(function() return not typing() end, function() return K.column { absolute = true, top = "36%", left = "50%", x = -WIDE / 2, y = top, w = WIDE, gap = 18,
		ui.show(function() return favs() and room() > 76 end, favourites),
		-- A low window has no room for them.
		ui.show(function() return M.pref("nt_recent") == "1" and room() > (if favs() then 250 else 156) end, recent) } end)
end

return W
