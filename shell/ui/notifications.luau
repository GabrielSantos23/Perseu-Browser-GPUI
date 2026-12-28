--!strict
-- What sites notify (src/zgx_host/notes.rs), in a window of its own at the screen's corner: one card at a time, the
-- one waiting for an answer first, and the rest behind it until they're asked for.
local Tk = require("./tokens")
local prefs = ui.shared("prefs", {}):peek()
Tk.setTextScale(({ 0.92, 1, 1.08, 1.16 })[tonumber(prefs.text_size) or 2] or 1)
do
	local light = prefs.theme == "light" or (prefs.theme == "system" and ui.shared("system_light", false):peek() == true)
	Tk.apply(Tk.build(light, prefs.tint, if #(prefs.seed or "") == 6 then prefs.seed else nil), true)
end
local K = require("./kit")
local L = require("./l10n")
local c, R = Tk.c, Tk.radius

type Note = { id: string, site: string, title: string, body: string, actions: { string }, icon: boolean }
local notes = ui.shared("notes", {} :: { Note })
local open = ui.state("notes_open", false)
local still = prefs.reduce_motion == "1"
local WIDTH, MARGIN = 360, 16
-- What its window has room for: the cards past it scroll.
local MOST = 560
local SHADOW = { { x = 0, y = 4, blur = 12, spread = 0, color = "#00000059" }, { x = 0, y = 1, blur = 3, spread = 0, color = "#00000040" } }

local shown = ui.computed(function(): { Note }
	local list: { Note } = {}
	for _, asks in { true, false } do
		local all = notes:get()
		for i = #all, 1, -1 do if (#all[i].actions > 0) == asks then table.insert(list, all[i]) end end
	end
	return if open:get() then list else { list[1] }
end)
local more = ui.computed(function() return #notes:get() - 1 end)
ui.effect(function() if more:get() < 1 then ui.after(0, function() open:set(false) end) end end)

local function action(note: Note, i: number): any
	return K.button { h = 30, grow = 1, basis = 0, min_w = 0, px = 10, rounded = R.control, items = "center", justify = "center", bg = c("selected"), color = c("text"),
		hover = { bg = c("active") }, label = note.actions[i], on_click = function() ui.invoke("note_press", `{note.id},{i - 1},{note.site}`) end,
		ui.text { note.actions[i], literal = true, text_size = Tk.t("label"), weight = 500, color = "currentColor", truncate = true, min_w = 0 } }
end

local function card(note: Note): any
	local actions = {}
	for i in note.actions do table.insert(actions, action(note, i)) end
	return K.column { w = WIDTH, p = 6, bg = c("elevated"), rounded = R.xl, border = 1, border_color = c("line"), shadow = SHADOW,
		K.row { w_full = true, h = 24, pl = 8, gap = 8, items = "center",
			-- The mark is white: on a dark tile, it shows in light mode too.
			K.div { w = 20, h = 20, rounded = 5, bg = "#161615", items = "center", justify = "center", shrink = 0, ui.image { src = "host:logo", w = 16, h = 16 } },
			ui.text { note.site, literal = true, text_size = Tk.t("small"), color = c("text_secondary"), truncate = true, grow = 1, min_w = 0 },
			K.row { gap = 2, shrink = 0,
				K.iconButton { icon = "settings", size = 24, glyph = 14, tip = "What sites can use", run = function() ui.invoke("note_settings") end },
				K.iconButton { icon = "x", size = 24, glyph = 14, tip = "Close", run = function() ui.invoke("note_close", note.id) end } } },
		K.button { w_full = true, px = 8, py = 8, gap = 12, rounded = R.md, items = "center", justify = "start", bg = "#00000000", hover = { bg = c("hover_wash") },
			label = if note.body == "" then note.title else `{note.title}. {note.body}`, on_click = function() ui.invoke("note_open", `{note.id},{note.site}`) end,
			K.column { grow = 1, min_w = 0, gap = 2, items = "start",
				ui.text { note.title, literal = true, text_size = Tk.t("title"), weight = 600, color = c("text"), wrap = true, lines = 2, w_full = true },
				if note.body == "" then nil else ui.text { note.body, literal = true, text_size = Tk.t("body"), color = c("text_secondary"), wrap = true, lines = 3, w_full = true } },
			if note.icon then ui.image { src = `host:note{note.id}`, w = 36, h = 36, rounded = R.md, shrink = 0 } else nil },
		if #actions > 0 then K.row { w_full = true, px = 8, pt = 4, pb = 8, gap = 8, table.unpack(actions) } else nil }
end

-- The cards' height, which the list follows: left to itself it grew with them and stayed.
local tall = ui.state("notes_tall", 120)
local came = ui.state("notes_came", if still then 1 else 0)
ui.after(0, function() came:set(1) end)
return ui.div { w_full = true, h_full = true, relative = true, opacity = ui.tween(came, { duration = Tk.motion.base, ease = Tk.ease.out }),
	on_hover = function(inside: boolean) ui.invoke("note_hold", inside) end,
	K.column { absolute = true, left = 0, bottom = 0, pt = MARGIN / 2, items = "end",
		on_resize = function(r) ui.invoke("note_size", r.h) end,
		ui.show(function() return more:get() > 0 end, function()
			return K.button { h = 28, px = 12, mr = MARGIN, gap = 6, rounded = 13, items = "center", bg = c("elevated"), color = c("text_secondary"), border = 1, border_color = c("line"),
				hover = { bg = c("raised"), color = c("text") }, shadow = SHADOW, on_click = function() open:set(not open:peek()) end,
				ui.text { function() return if open:get() then L.f("Show less") else L.f("{} more", more:get()) end, literal = true, text_size = Tk.t("small"), weight = 500, color = "currentColor" },
				K.icon(function() return if open:get() then "chevron-down" else "chevron-up" end, 13) }
		end),
		ui.scroll { w_full = true, h = function() return math.min(tall:get(), MOST) end, scrollbar = true,
			K.column { on_resize = function(r) tall:set(r.h) end, gap = 8, px = MARGIN, pt = MARGIN / 2, pb = MARGIN, ui.each(shown, card, { key = function(n: Note) return `{n.id}|{n.title}|{n.body}|{n.icon}|{table.concat(n.actions, "|")}` end }) } } } }
