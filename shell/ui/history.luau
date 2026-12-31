--!strict
-- History (the egui shell's pages.rs `history`, Ask's pages/history_all.luau): a 760-wide column under its title,
-- the search and Clear browsing data at the title's end; the visits by day, newest first, from the host's
-- `history_page` (`history_query`). A row opens its page in a new tab; its X forgets it.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t = Tk.c, Tk.t

local H = {}
local page = ui.shared("history_page", { q = "", days = {} })
local search = ui.state("history_search", "")
-- The tabs open on the person's other computers, as the last sync had them (account.rs `other_tabs`).
local others = ui.shared("other_tabs", {})

local function ask() ui.invoke("history_query", (search:peek():gsub("^%s+", ""):gsub("%s+$", ""))) end
-- Each change to the search asks again.
local typed = false
ui.effect(function()
	search:get()
	if typed then ui.after(0, ask) end
	typed = true
end)

local function icon(r: any): any
	if r.icon then return ui.image { src = `host:site{r.host}`, w = 16, h = 16, shrink = 0, pointer_events = false } end
	return K.div { w = 16, h = 16, rounded = 4, shrink = 0, bg = c("set_control_hover"), items = "center", justify = "center",
		K.text((r.host:gsub("^www%.", ""):sub(1, 1)):upper(), "small", c("text_secondary"), { weight = 500 }) }
end

local function row(r: any, first: boolean): any
	local hot = ui.state(`hist_hot_{r.url}`, false)
	return K.column { w_full = true,
	K.row {
		w_full = true, h = 44, pl = 16, pr = 8, gap = 12, items = "center", rounded = 10,
		border = if first then 0 else 1, border_sides = { 1, 0, 0, 0 }, border_color = c("line"),
		hover = { bg = c("group_hover") }, cursor = "pointer", role = "link", label = r.title,
		on_hover = function(inside: boolean) hot:set(inside) end,
		on_click = function() ui.invoke("tab_open", r.url) end,
		icon(r),
		K.text(r.title, "field", c("text"), { truncate = true, shrink = 1, min_w = 0, max_w = "60%" }),
		K.text(r.host, "small", c("text_muted"), { truncate = true, grow = 1, shrink = 1, min_w = 0 }),
		K.text(r.time, "small", c("text_tertiary"), { shrink = 0 }),
		K.div { w = 24, h = 24, shrink = 0, opacity = function() return if hot:get() then 1 else 0 end,
			K.iconButton { icon = "x", size = 24, glyph = 13, tip = "Remove from history",
				run = function() ui.invoke("history_forget", r.url) end } },
	},
	-- Found by what the page said: the words around it.
	if r.said then K.row { w_full = true, cursor = "pointer", on_click = function() ui.invoke("tab_open", r.url) end, pl = 44, pr = 16, pb = 12, ui.text { (r.said:gsub("%s+", " ")), literal = true, wrap = true, text_size = t("small"), color = c("text_tertiary"), shrink = 1, min_w = 0 } } else nil }
end

-- As pictures (`history_view`): the pages of `list` up to the `cards`th of all, those on the screen asked of the host.
local cards = ui.state("history_cards", 48)
local function pictured(): boolean return M.pref("history_view") == "pictures" end
local function askPictures()
	if not pictured() then return end
	local urls, n = {}, 0
	for _, d in page:get().days do for _, r in d.rows do
		n += 1
		if n <= cards:get() then table.insert(urls, r.url) end
	end end
	ui.invoke("page_pics", table.concat(urls, "\n"))
end
local function gallery(rows: { any }, room: number): any
	local out: any = { w_full = true, flex_wrap = true, gap = 8, mb = 28, ml = -6 }
	for i, r in rows do
		if i > room then break end
		local hot = ui.state(`hist_hot_{r.url}`, false)
		table.insert(out, require("./widgets").card(r, 248, 148, { on_hover = function(inside: boolean) hot:set(inside) end,
			K.div { absolute = true, top = 12, right = 12, rounded = 8, bg = c("glass"), opacity = function() return if hot:get() then 1 else 0 end,
				K.iconButton { icon = "x", size = 26, glyph = 13, tip = "Remove from history", run = function() ui.invoke("history_forget", r.url) end } } },
			K.text(r.time, "small", c("text_tertiary"), { shrink = 0 })))
	end
	return K.row(out)
end

-- Another computer's tabs, the first `n`, with Show more under them.
local function tabRows(tabs: { any }, n: number, more: (() -> ())?): any
	local rows = { w_full = true, gap = 0, rounded = 12, bg = c("group"), mb = 28 }
	for i = 1, math.min(n, #tabs) do
		local r = tabs[i]
		table.insert(rows, K.row { w_full = true, h = 44, px = 16, gap = 12, items = "center", rounded = 10,
			border = if i == 1 then 0 else 1, border_sides = { 1, 0, 0, 0 }, border_color = c("line"),
			hover = { bg = c("group_hover") }, cursor = "pointer", role = "link", label = r.title,
			on_click = function() ui.invoke("tab_open", r.url) end, icon(r),
			K.text(r.title, "field", c("text"), { truncate = true, shrink = 1, min_w = 0, max_w = "60%" }),
			K.text(r.host, "small", c("text_muted"), { truncate = true, grow = 1, shrink = 1, min_w = 0 }) })
	end
	if more then
		table.insert(rows, K.row { w_full = true, h = 40, px = 16, items = "center", rounded = 10, border = 1, border_sides = { 1, 0, 0, 0 },
			border_color = c("line"), hover = { bg = c("group_hover") }, cursor = "pointer", role = "button", label = "Show more", on_click = more,
			K.text("Show more", "body", c("text_secondary")) })
	end
	return K.column(rows)
end

local function clear()
	require("./dialog").ask { icon = "trash-2", title = "Clear browsing data?",
		text = "Your history and every site's cookies are deleted. Sites you're signed in to sign you out.",
		confirm = "Clear", run = function() ui.invoke("data_clear") ui.after(200, ask) end }
end

function H.view(): any
	ui.effect(askPictures)
	return ui.scroll { w_full = true, h_full = true, bg = c("page"), on_mount = function() ask() end,
		K.row { w_full = true, justify = "center", pt = 84, pb = 80, px = 24,
			K.column { w = 760, max_w = "100%", gap = 0,
				K.row { w_full = true, gap = 8, items = "center", mb = 30,
					K.text("History", "page_title", c("text"), { weight = 500, grow = 1 }),
					K.Segmented { options = { { "list", "List" }, { "pictures", "Pictures" } }, get = function() return M.pref("history_view") end,
						set = function(v) M.setPref("history_view", v) end },
					K.row { w = 200, h = 32, px = 10, gap = 8, rounded = 8, items = "center", bg = c("raised"),
						K.icon("search", 13, c("text_muted")),
						ui.input { value = search, grow = 1, min_w = 0, placeholder = require("./l10n").wrap("Search history"), placeholder_color = c("text_muted"),
							bg = "#00000000", border = 0, px = 0, text_size = t("body"), color = c("text"), focus = { border = 0 },
							label = "Search history",
							on_press = function() ui.invoke("window_focus") end } },
					K.button { h = 32, px = 12, rounded = 8, bg = c("set_control"), hover = { bg = c("set_control_hover") },
						color = c("text"), label = "Clear browsing data", on_click = clear,
						ui.text { require("./l10n").wrap("Clear browsing data"), literal = true, text_size = t("body"), weight = 500, color = "currentColor" } } },
				-- A search looks at names and addresses until it's let look at what pages say.
				ui.show(function() return page:get().q ~= "" and M.pref("history_text") ~= "1" and not M.private end,
					K.row { w_full = true, gap = 12, mb = 24, px = 16, py = 12, rounded = 12, items = "center", bg = c("group"),
						K.column { grow = 1, shrink = 1, min_w = 0, gap = 2,
							K.text("Search what pages say too", "field", c("text"), { weight = 500 }),
							K.text("Perseus keeps the text of pages you open from now on, private emails and bank pages included. It stays on this computer.", "small", c("text_muted"), { wrap = true }) },
						K.button { h = 32, px = 12, rounded = 8, shrink = 0, bg = c("set_control"), hover = { bg = c("set_control_hover") }, color = c("text"), label = "Turn on",
							on_click = function() M.setPref("history_text", "1") M.toast("Pages you open from now on can be found by their text") end,
							K.text("Turn on", "body", c("text"), { weight = 500 }) } }),
				-- Each other computer's tabs over the visits, five at first; a search is of the history only.
				ui.each(ui.computed(function() return if page:get().q == "" then others:get() or {} else {} end), function(d: any)
					local all = ui.state(`hist_all_{d.name}`, false)
					return K.column { w_full = true, gap = 10,
						K.text(require("./l10n").f("Open on {}", d.name), "body", c("text_secondary"), { weight = 500, ml = 2 }),
						ui.show(function() return all:get() or #d.tabs <= 5 end, function() return tabRows(d.tabs, #d.tabs) end),
						ui.show(function() return not all:get() and #d.tabs > 5 end, function() return tabRows(d.tabs, 5, function() all:set(true) end) end) }
				end, { key = function(d) return d.name .. ui.json.encode(d.tabs) end }),
				ui.show(function() return #page:get().days == 0 end,
					K.text(function() return if page:get().q == "" then "Pages you open show up here." else "No pages match." end,
						"body", c("text_tertiary"), { ml = 2 })),
				ui.each(ui.computed(function()
					if not pictured() then return page:get().days end
					-- The days there's room for, each with how many of its pages show.
					local out, n = {}, 0
					for _, d in page:get().days do
						if n >= cards:get() then break end
						table.insert(out, { label = d.label, rows = d.rows, room = cards:get() - n })
						n += #d.rows
					end
					return out
				end), function(d: any)
					if d.room then return K.column { w_full = true, gap = 10, K.text(d.label, "body", c("text_secondary"), { weight = 500, ml = 2 }), gallery(d.rows, d.room) } end
					local rows = { w_full = true, gap = 0, rounded = 12, bg = c("group"), mb = 28 }
					for i, r in d.rows do table.insert(rows, row(r, i == 1)) end
					return K.column { w_full = true, gap = 10,
						K.text(d.label, "body", c("text_secondary"), { weight = 500, ml = 2 }),
						K.column(rows) }
				end, { key = function(d) return (if d.room then `pictures {math.min(d.room, #d.rows)} ` else "") .. d.label .. #d.rows .. (d.rows[1] and d.rows[1].url .. (d.rows[1].said or "") or "") end }),
				ui.show(function()
					local n = 0
					for _, d in page:get().days do n += #d.rows end
					return pictured() and n > cards:get()
				end, K.button { h = 32, px = 14, rounded = 16, bg = c("set_control"), hover = { bg = c("set_control_hover") }, color = c("text"), label = "Show more",
					on_click = function() cards:set(cards:peek() + 48) end, K.text("Show more", "body", c("text"), { weight = 500 }) }) } } }
end

return H
