--!nocheck
-- A chat on a page of its own (`perseus://agent/<its id>`, `perseus://agent` for a new one): every chat at the left, the
-- one that shows in the middle. The same chat, field and menus as beside a page (ui/chat.luau), which it goes back to.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local CH = require("./chat")
local c, R = Tk.c, Tk.radius
local A = {}

local known = ui.shared("assistant", {})
local folded = ui.state("agent_folded", false)
local side = ui.state("agent_side", 264)
local searching = ui.state("agent_searching", false)
local query = ui.state("agent_query", "")
local open = ui.state("agent_chats_open", true)
-- Which chats: "all", "new" (answered since they were looked at) or "archived".
local which = ui.state("agent_which", "all")

ui.effect(function()
	local to = if folded:get() then 0 else 264
	if M.pref("reduce_motion") == "1" then side:set(to) else anime.animate(side, { value = to, duration = 240, ease = Tk.ease.move }) end
end)

local function chats(): { any } return known:get().chats or {} end
local fresh = ui.computed(function()
	local n = 0
	for _, ch in chats() do if ch.unread and not ch.archived then n += 1 end end
	return n
end)
-- The chats as rows, a day over the first of it.
local rows = ui.computed(function()
	local out, q, w, last = {}, query:get():lower(), which:get(), ""
	for _, ch in chats() do
		local fits = if w == "archived" then ch.archived elseif w == "new" then ch.unread and not ch.archived else not ch.archived
		if fits and (q == "" or (ch.title or ""):lower():find(q, 1, true)) then
			local day = CH.parts.day(ch.at or 0)
			if day ~= last then last = day table.insert(out, { key = "d" .. day, day = day }) end
			table.insert(out, { key = ch.id, id = ch.id, title = ch.title, running = ch.running, unread = ch.unread, archived = ch.archived })
			-- shortcut: the 200 newest are listed, the search finds the rest; make it a ui.list if people keep more.
			if #out > 200 then break end
		end
	end
	return out
end)

local function nav(icon: string, label: string, run: () -> (), on: (() -> boolean)?, tail: any?): any
	return K.row { w_full = true, h = 34, px = 9, gap = 10, rounded = R.md, items = "center", shrink = 0, role = "button", label = label, focusable = true, on_click = run,
		bg = function() return if on and on() then c("selected") else "#00000000" end, hover = { bg = c("raised") },
		K.icon(icon, 16, c("text_secondary")), K.text(label, "field", c("text_body"), { grow = 1, min_w = 0, truncate = true, weight = 500 }), tail }
end
local function pick(what: string) return function() which:set(if which:peek() == what then "all" else what) open:set(true) end end

local function chatRow(r: any): any
	if r.day then return K.row { w_full = true, h = 26, px = 9, items = "end", pb = 4, shrink = 0, K.text(r.day, "small", c("text_tertiary"), { literal = true, weight = 500 }) } end
	local on = function() return CH.wanted:get() == r.id end
	return K.row { w_full = true, h = 32, pl = 9, pr = 6, gap = 10, rounded = R.md, items = "center", shrink = 0, role = "button", label = r.title, focusable = true, selected = on,
		bg = function() return if on() then c("active") else "#00000000" end, hover = { bg = c("raised") }, on_click = function() CH.show(r.id) end,
		context_menu = K.context(function() local ch = { id = r.id, title = r.title } return {
			{ label = "Rename…", icon = "pencil", run = function() CH.rename(ch) end },
			{ label = if r.archived then "Take out of the archive" else "Archive", icon = "archive", run = function() CH.archive(r.id, not r.archived) end }, "sep",
			{ label = "Delete…", icon = "trash-2", danger = true, run = function() CH.delete(ch) end } } end), context_menu_style = K.contextStyle,
		if r.running then CH.parts.spinner(14) else K.icon("message-circle", 14, c("text_tertiary")),
		K.text(r.title, "body", function() return if on() then c("text") else c("text_body") end, { literal = true, grow = 1, min_w = 0, truncate = true, weight = if r.unread then 600 else 400 }),
		r.unread and K.div { w = 7, h = 7, mr = 4, rounded = 4, bg = c("unread"), role = "img", label = "New answer" } or nil }
end

local function none(): string
	if query:get() ~= "" then return "No chat by that name" end
	return if which:get() == "archived" then "Nothing archived" elseif which:get() == "new" then "Nothing new" else "No chats yet"
end

local menuOpen = ui.state("agent_list_menu", false)
local function column(): any
	return K.column { w = 264, h_full = true, px = 10, pt = 8, pb = 10, gap = 2, shrink = 0, role = "group", label = "Chats",
		K.row { w_full = true, h = 36, pl = 7, gap = 2, items = "center", mb = 8,
			-- The mark is white: on its own dark tile it shows in the light theme too.
			K.div { w = 24, h = 24, rounded = 7, bg = "#161615", items = "center", justify = "center", shrink = 0, ui.image { src = "host:app_icon", w = 18, h = 18 } },
			K.text("Perseus", "title", c("text"), { literal = true, weight = 600, ml = 7, grow = 1 }),
			K.iconButton { icon = "search", size = 28, glyph = 15, tip = "Search chats", run = function() searching:set(not searching:peek()) query:set("") end },
			K.iconButton { icon = "panel-left", size = 28, glyph = 15, tip = "Hide the chats", run = function() folded:set(true) end } },
		ui.show(searching, function() return K.row { w_full = true, h = 34, px = 10, mb = 6, gap = 8, rounded = R.md, items = "center", shrink = 0, bg = c("set_control"), K.icon("search", 13, c("text_muted")),
			ui.input { value = query, grow = 1, min_w = 0, bg = "#00000000", border = 0, px = 0, color = c("text"), text_size = Tk.t("body"), focus = { border = 0 }, placeholder = L.now("Search chats"), placeholder_color = c("text_muted"),
				label = "Search chats", on_press = function() ui.invoke("window_focus") end, on_mount = function(el) ui.invoke("window_focus") ui.after(40, function() el:focus() end) end,
				on_key = function(e) if e.key == "Escape" then searching:set(false) query:set("") return true end return false end } } end),
		nav("square-pen", "New chat", CH.fresh),
		nav("clock", "Automations", function() M.openSettings("ai_automations") end),
		nav("inbox", "What's new", pick("new"), function() return which:get() == "new" end, ui.show(function() return fresh:get() > 0 end,
			K.div { h = 18, min_w = 18, px = 5, rounded = 9, items = "center", justify = "center", bg = c("selected"), K.text(function() return tostring(fresh:get()) end, "small", c("text"), { literal = true, weight = 600 }) })),
		K.row { w_full = true, h = 34, pl = 9, mt = 8, gap = 10, items = "center", shrink = 0,
			K.icon("message-circle", 16, c("text_secondary")),
			K.text(function() return if which:get() == "archived" then "Archived" elseif which:get() == "new" then "What's new" else "Chats" end, "field", c("text_body"), { grow = 1, weight = 600 }),
			K.iconButton { icon = "plus", size = 24, glyph = 14, tip = "New chat", run = CH.fresh },
			K.menu(menuOpen, K.iconButton { icon = "ellipsis", size = 24, glyph = 14, tip = "More", run = ui.toggle(menuOpen) }, function()
				return { { label = "Mark all as seen", icon = "check", disabled = fresh:peek() == 0, run = function() for _, ch in chats() do if ch.unread then ui.invoke("chat_seen", ch.id) end end end },
					{ label = "Assistant settings", icon = "settings", run = function() M.openSettings("ai") end } }
			end, { w = 210 }),
			K.iconButton { icon = "chevron-down", size = 24, glyph = 14, tip = "Show or hide the list", run = function() open:set(not open:peek()) end,
				glyph_extra = { rotate = ui.tween(ui.computed(function() return if open:get() then 0 else -90 end), { duration = 180 }) } } },
		ui.show(open, function() return ui.scroll { w_full = true, grow = 1, min_h = 0, scrollbar = true, fade = { 0, 16 }, K.column { w_full = true, gap = 1, pb = 12,
			ui.each(rows, chatRow, { key = function(r) return `{r.key}{r.title}{r.running}{r.unread}{r.archived}` end }),
			ui.show(function() return #rows:get() == 0 end, K.text(none, "body", c("text_tertiary"), { px = 9, pt = 6 })) } } end, K.div { grow = 1 }),
		nav("archive", "Archived", pick("archived"), function() return which:get() == "archived" end) }
end

function A.view(): any
	return K.row { absolute = true, left = 0, top = 0, right = 0, bottom = 0, bg = c("page"),
		K.div { w = side, h_full = true, shrink = 0, overflow = "hidden", hidden = function() return side:get() < 1 end, column() },
		K.column { grow = 1, min_w = 0, h_full = true, role = "group", label = "Assistant",
			K.row { w_full = true, h = 48, shrink = 0, pl = 6, pr = 12, gap = 4, items = "center",
				ui.show(folded, K.iconButton { icon = "panel-left", size = 28, glyph = 15, tip = "Show the chats", run = function() folded:set(false) end }),
				CH.parts.title(), K.div { grow = 1 },
				K.iconButton { icon = "minimize-2", size = 30, glyph = 15, tip = "Back beside the page", run = CH.shrink } },
			K.div { w_full = true, grow = 1, min_h = 0, pr = 8, pb = 8, pl = function() return if folded:get() then 8 else 0 end,
				K.column { ref = CH.sheet, w_full = true, h_full = true, rounded = R.lg, bg = c("group"), overflow = "hidden", items = "center",
					ui.show(CH.enabled, function() return K.column { w_full = true, h_full = true, items = "center", CH.parts.log(true), K.div { w = CH.pageWidth, shrink = 0, CH.parts.composer(true) } } end,
						K.column { w_full = true, h_full = true, items = "center", justify = "center", gap = 12, K.text("The assistant is off", "heading", c("text"), { weight = 600 }),
							K.text(if M.private then "A private window has no assistant." else "Turn it on in Settings › Assistant.", "body", c("text_secondary")) }) } } } }
end

return A
