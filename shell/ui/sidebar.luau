--!nocheck
-- The sidebar (features/sidebar): the header (Windows' buttons, the toggle, the space capsule, history), the address,
-- the pins four to a row, Chats and Tidy, New tab, the folders and tabs, the player, the foot (downloads, spaces).
-- Hidden, it slides out (240 ms, in(2)) and the page takes its room; resting 70 ms at the window's edge peeks it back
-- as a card (460 ms spring, bounce 0.12), which goes 280 ms after the pointer leaves it.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local Menus = require("./menus")
local Drag = require("./tabdrag")
local Player = require("./player")
local SB = {}
local c, t, S, R = Tk.c, Tk.t, Tk.size, Tk.radius

SB.width = ui.state("sidebar_list_w", S.sidebar)
SB.peeking = ui.state("sidebar_peeking", false)
local resizing = ui.state("sidebar_resizing", false)
local ROW_GAP, PIN_H, PIN_GAP, SECTION_GAP = 2, 36, 6, 6
local PEEK = { EDGE = 8, INSET = 8, LINGER = 280, INTENT = 70 }

---------- Motion ----------
-- The room it takes in the window's row (list + 12 docked, none hidden), eased 260 ms outCubic (kit/resize).
SB.room = ui.state("sidebar_room", S.sidebar + 12)
SB.x = ui.state("sidebar_x", 0)
SB.y = ui.state("sidebar_y", 0)
-- F11 changes the window at once, and the sidebar with it: easing, the page was sized anew over and over.
local wasFilling = { room = false, x = false }
local function filled(what: string): boolean
	local now = M.filling()
	local changed = now ~= wasFilling[what]
	wasFilling[what] = now
	return changed
end
ui.effect(function()
	local collapsed, at_once = M.collapsed(), filled("room")
	local w = if collapsed then 0 else SB.width:get() + 12
	if resizing:peek() then
		SB.room:set(w)
	else
		anime.animate(SB.room, { value = w, duration = if at_once then 0 else 260, ease = "outCubic" })
	end
end)
ui.effect(function()
	local collapsed, peek, at_once = M.collapsed(), SB.peeking:get(), filled("x")
	local gone = -(SB.width:peek() + 20) - 24
	local target = if not collapsed then 0 elseif peek then PEEK.INSET else gone
	if at_once then
		anime.animate(SB.x, { value = target, duration = 0 })
	elseif target > SB.x:peek() then
		anime.animate(SB.x, { value = target, ease = anime.spring { bounce = 0.12, duration = 460 } })
	else
		anime.animate(SB.x, { value = target, duration = 240, ease = "in(2)" })
	end
	anime.animate(SB.y, { value = if collapsed and peek then PEEK.INSET else 0, duration = 300, ease = Tk.ease.out })
end)
-- The pointer is over the peeked card, by where it is (the host's). zgx hears it leave as a tab opens: its page is over
-- the card until it's cut, and a pointer that then rests never says it's back.
local cardHover = ui.shared("card_hover", false)
local peekTimer: any = nil
local function peekSoon(on: boolean, ms: number)
	if peekTimer then peekTimer() peekTimer = nil end
	peekTimer = ui.after(ms, function()
		peekTimer = nil
		if not M.collapsed() then return end
		if not on and SB.peeking:peek() and cardHover:peek() then peekSoon(false, PEEK.LINGER) return end
		SB.peeking:set(on)
	end)
end
-- The window's edge strip: resting on it peeks the hidden sidebar.
ui.effect(function()
	local on = M.collapsed() and not M.horizontal()
	pcall(ui.invoke, "edge_cover", if not on then 0 elseif M.right() then 2 else 1)
end)
-- The same, over a page (the host sees the pointer there: the page isn't cut for the strip).
local edgeHover = ui.shared("edge_hover", false)
ui.effect(function()
	local inside = edgeHover:get()
	if inside then peekSoon(true, PEEK.INTENT) elseif not SB.peeking:peek() then peekSoon(false, 0) end
end)
function SB.edge(): any
	return K.div {
		absolute = true, top = 40, bottom = 0, w = PEEK.EDGE, z = 5,
		left = function() return if M.right() then nil else 0 end, right = function() return if M.right() then 0 else nil end,
		hidden = function() return not M.collapsed() or M.horizontal() end,
		on_hover = function(inside: boolean) if inside then peekSoon(true, PEEK.INTENT) elseif not SB.peeking:peek() then peekSoon(false, 0) end end,
	}
end

---------- Rows ----------
local function tabPreview(id: number): any
	local tb = M.tab(id)
	if not tb or tb.kind ~= "web" then return nil end
	local fav = "#" .. tb.fav
	-- A page's picture stands in as blocks (no web engine here).
	local lines = {}
	for i, wf in { 0.6, 0.85, 0.75, 0.5 } do
		lines[i] = K.div { h = 10, w = `{math.floor(wf * 100)}%`, rounded = 3, bg = fav, opacity = 0.35 }
	end
	return K.column { w = 288, p = 4, gap = 0, rounded = R.xl, bg = c("elevated"), border = 1, border_color = c("line"),
		corner_curve = "continuous", shadow = K.SHADOW_RAISED,
		-- The page's picture once the host has one (`host:snap<id>`, zgx_host.rs); blocks until then.
		ui.show(function() local now = M.tab(id) return now ~= nil and (now.snap or 0) > 0 end,
			K.div { w_full = true, h = 160, rounded = R.md, bg = c("page"), overflow = "hidden",
				ui.image { src = `host:snap{id}`, w_full = true, h = 160, fit = "cover", object_position = { 0.5, 0 } } },
			K.column { w_full = true, h = 160, rounded = R.md, bg = c("page"), p = 14, gap = 12, overflow = "hidden",
				K.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, bg = fav, opacity = 0.12 },
				table.unpack(lines) }),
		K.column { w_full = true, px = 8, pt = 10, pb = 8, gap = 4,
			K.text(tb.title, "body", c("text"), { weight = 500, truncate = true }),
			K.text(tb.host, "small", c("text_tertiary"), { truncate = true }) } }
end
SB.preview = tabPreview

-- A tab's row (rows.luau): 28 high, px 7, gap 8; hover raised r 6; active a filled r 8 with its own edge.
SB.TabRow = ui.component(function(p: any)
	local id = p.id
	local hot = ui.use_state(false)
	-- Under the pointer: a press on the mute or close button doesn't bring the tab to the front first.
	local onButton = ui.use_state(false)
	local function tb(): any return M.tab(id) or { title = "", host = "", kind = "web", fav = "858379" } end
	local function on(): boolean return M.active:get() == id end
	local function waits(): boolean return tb().loading == true and not (hot:get() or onButton:get()) end
	local preview = tabPreview(id)
	return K.row(K.merge({
		w_full = true, h = S.row, px = 7, gap = 8, items = "center", shrink = 0, relative = true,
		rounded = function() return if on() then R.md else R.sm end,
		bg = function() return if on() then c("active") elseif hot:get() or onButton:get() then c("raised") else "#00000000" end,
		border = 1, border_color = function() return if on() then c("line_active") else "#00000000" end,
		on_mount = function(el) M.rowOf[id] = el end,
		on_hover = function(inside: boolean) hot:set(inside) end,
		on_press = function() if not onButton:peek() then M.activate(id) end end,
		-- The keyboard's way in (Tab, then Enter): a press alone takes no focus.
		on_click = function() if not onButton:peek() then M.activate(id) end end,
		on_aux_click = function(e) if e.button == "middle" then M.middle(id) end end,
		context_menu = K.context(function() return Menus.tab(id) end), context_menu_style = K.contextStyle,
		layout = "height", layout_enter = true, layout_duration = Tk.motion.medium, layout_clip = true,
		K.div { w = 18, h = 18, items = "center", justify = "center", shrink = 0,
			ui.presence(function() local x = tb() return `{x.kind}{x.fav}{x.asleep}{x.title:sub(1, 1)}{x.icon}` end,
				function() return B.favicon(tb(), 14) end, { w = 14, h = 14 }) },
		ui.text { require("./l10n").wrap(function() return tb().title end), text_size = t("body"), grow = 1, shrink = 1, min_w = 0, truncate = true,
			weight = function() return if on() then 500 else 400 end,
			color = function() return if on() then c("text") elseif tb().asleep then c("text_asleep") else c("text_tab") end },
		K.icon("moon", 12, c("text_asleep"), { hidden = function() return not tb().asleep or hot:get() or onButton:get() or on() end }),
		-- Its sound, when it plays or is muted: a click mutes it or gives it back.
		K.button(K.tipProps({ w = 18, h = 18, px = 0, py = 0, rounded = 5, bg = "#00000000", shrink = 0,
			color = function() return if tb().muted then c("text_muted") else c("audio") end,
			hover = { bg = c("selected") }, justify = "center", label = function() return if tb().muted then "Unmute tab" else "Mute tab" end,
			hidden = function() return not (tb().audio or tb().muted) end, on_click = function() M.mute(id) end,
			on_hover = function(inside: boolean) onButton:set(inside) end,
			K.icon(function() return if tb().muted then "volume-x" else "volume-2" end, 12) }, "Mute tab")),
		-- Loading, in the close button's place until the pointer comes.
		ui.show(waits, function() return K.row { w = 18, h = 18, mr = -3, shrink = 0, items = "center", justify = "center", pointer_events = false, K.spinner(12) } end,
		-- Inline actions pull in 3 points each side (18-point boxes, 12-point glyphs).
		function() return K.button(K.tipProps({ w = 18, h = 18, px = 0, py = 0, mr = -3, rounded = 5, bg = "#00000000", color = c("text_muted"),
			hover = { bg = c("selected"), color = c("text") }, justify = "center", label = "Close tab",
			-- Kept while it's under the pointer itself: the row's hover ends as the pointer goes onto it.
			hidden = function() return not (hot:get() or onButton:get() or on()) end, on_click = function() onButton:set(false) M.close(id) end,
			on_hover = function(inside: boolean) onButton:set(inside) end,
			K.icon("x", 12) }, "Close tab", "Ctrl+W")) end),
	}, if preview then { tooltip = preview, tooltip_delay = 800, tooltip_placement = { side = "right", align = "start", offset = 10 } } else {}))
end)

-- Split view's tabs in a frame of their own, two to a row.
SB.SplitRow = ui.component(function(p: any)
	local frame = { w_full = true, p = 2, gap = 2, rounded = R.md, shrink = 0, border = 1, border_color = c("line"), label = "Split view" }
	-- Each half in a box that takes half the row (a component's own box is as wide as what it holds).
	local function half(id: number?): any return if id then K.div { w = 0, grow = 1, min_w = 0, SB.TabRow { id = id } } else nil end
	for i = 1, #p.ids, 2 do
		table.insert(frame, K.row { w_full = true, gap = 2, items = "center", half(p.ids[i]), half(p.ids[i + 1]) })
	end
	return K.column(frame)
end)

-- A folder (Rows.group): p 4, r 8, a tint of its colour; its header folds it (300 ms).
local SWATCHES = { "A3A199", "E9A696", "E6B887", "E5CB89", "BDC9AB", "A8BFC4", "A7B0EF", "C9A6D3" }
SB.GroupBlock = ui.component(function(p: any)
	local gid = p.id
	local function g(): any return M.group(gid) or { name = "", open = true, color = 1 } end
	local function col(): string return "#" .. SWATCHES[g().color] or SWATCHES[1] end
	local members = ui.computed(function()
		local out = {}
		for _, tb in M.listed() do
			if tb.group == gid and (g().open or tb.id == M.active:get()) then table.insert(out, tb.id) end
		end
		return out
	end)
	local count = ui.computed(function()
		local n = 0
		for _, tb in M.listed() do if tb.group == gid then n += 1 end end
		return n
	end)
	return K.column {
		w_full = true, p = 4, gap = 2, rounded = R.md, shrink = 0,
		bg = function() return Tk.mix(Tk.live("group"), col() .. "FF", 0.10) end,
		K.row {
			w_full = true, h = 24, px = 4, gap = 7, rounded = R.sm, items = "center",
			hover = { bg = c("hover_wash") }, on_click = function() M.toggleGroup(gid) end,
			context_menu = K.context(function()
				return { { header = g().name }, { label = if g().open then "Collapse" else "Expand", icon = "chevron-down", run = function() M.toggleGroup(gid) end },
					{ label = "New tab", icon = "plus", run = function() M.newTab() end } }
			end), context_menu_style = K.contextStyle,
			K.icon("folder", 13, col),
			ui.text { require("./l10n").wrap(function() return g().name end), text_size = t("body"), weight = 500, grow = 1, truncate = true,
				color = function() return Tk.mix(Tk.live("text"), col() .. "FF", 0.35) end },
			ui.text { require("./l10n").wrap(function() return tostring(count:get()) end), text_size = t("section"), color = c("text_muted") },
			K.icon("chevron-down", 12, c("text_muted"), { rotate = ui.tween(ui.computed(function() return if g().open then 0 else -90 end), { duration = 180 }) }),
		},
		K.column { w_full = true, pl = 8, gap = ROW_GAP, layout = "height", layout_duration = 300, layout_clip = true,
			ui.each(members, function(id: number) return SB.TabRow { id = id } end, { key = function(id) return id end }) },
	}
end)

-- The Chats folder (shell.rs's): the conversations the host keeps (`chats`), newest first, and the open ones.
local savedChats = ui.shared("chats", {})
-- How many of the saved ones show: the 12 newest, 12 more for each "Show more".
local chatLimit = ui.state("sidebar_chat_limit", 12)
local function chatTab(url: string): any
	for _, tb in M.tabs:get() do if tb.url == url then return tb end end
	return nil
end
local chatRows = ui.computed(function()
	local out, seen = {}, {}
	-- The assistant's own (ui/chat.luau), then those with an AI's site.
	if require("./chat").enabled() then
		for _, ch in ui.shared("assistant", {}):get().chats or {} do
			if #out < chatLimit:get() and not ch.archived then table.insert(out, { url = "assistant:" .. ch.id, title = ch.title, own = ch.id }) end
		end
	end
	local list = savedChats:get()
	for i = #list, math.max(#list - chatLimit:get() + 1, 1), -1 do
		local b = list[i]
		if b and not seen[b.url] then seen[b.url] = true table.insert(out, { url = b.url, title = b.title }) end
	end
	for _, tb in M.tabs:get() do
		if tb.chat and not seen[tb.url] then seen[tb.url] = true table.insert(out, { url = tb.url, title = tb.title }) end
	end
	if not M.get("chats_open") then
		local now = M.activeTab()
		local kept = {}
		for _, r in out do if now and not r.own and now.url == r.url then table.insert(kept, r) end end
		return kept
	end
	return out
end)
-- One of the assistant's chats: a press shows it in its panel.
local function ownChat(r: any): any
	local CH = require("./chat")
	local on = function() return CH.showing(r.own) end
	return K.row { w_full = true, h = S.row, pl = 9, pr = 6, gap = 9, rounded = R.sm, items = "center", shrink = 0,
		bg = function() return if on() then c("active") else "#00000000" end, hover = { bg = c("raised") }, on_click = function() CH.show(r.own) end,
		context_menu = K.context(function() local ch = { id = r.own, title = r.title } return {
			{ label = "Rename…", icon = "pencil", run = function() CH.rename(ch) end },
			{ label = "Archive", icon = "archive", run = function() CH.archive(ch.id, true) end }, "sep",
			{ label = "Delete…", icon = "trash-2", danger = true, run = function() CH.delete(ch) end } } end), context_menu_style = K.contextStyle,
		K.icon("sparkles", 13, c("text_tertiary")),
		K.text(r.title, "body", function() return if on() then c("text") else c("text_tab") end, { literal = true, grow = 1, min_w = 0, truncate = true }) }
end
local function chatRow(r: any): any
	if r.own then return ownChat(r) end
	local tab = function() return chatTab(r.url) end
	local on = function() local tb, now = tab(), M.activeTab() return tb ~= nil and now ~= nil and tb.id == now.id end
	local label = if (r.title or "") == "" then (r.url:match("^https?://([^/]+)") or r.url) else r.title
	return K.row {
		w_full = true, h = S.row, pl = 9, pr = 6, gap = 9, rounded = R.sm, items = "center", shrink = 0,
		bg = function() return if on() then c("active") else "#00000000" end, hover = { bg = c("raised") },
		on_click = function() local tb = tab() if tb then M.activate(tb.id) else ui.invoke("tab_open", r.url) end end,
		context_menu = K.context(function() return {
			{ label = "Open in new tab", icon = "plus", run = function() ui.invoke("tab_open", r.url) end },
			"sep",
			{ label = "Remove from Chats", icon = "x", danger = true, run = function() ui.invoke("chat_forget", r.url) end },
		} end), context_menu_style = K.contextStyle,
		K.div { w = 14, h = 14, shrink = 0, items = "center", justify = "center",
			ui.each(ui.computed(function() local tb = tab() return { if tb then tb.id else 0 } end), function(id: number)
				local tb = M.tab(id)
				return if tb then B.favicon(tb, 14) else K.icon("message-circle", 13, c("text_tertiary"))
			end, { key = function(id) return id end }) },
		ui.text { require("./l10n").wrap(label), literal = true, text_size = t("body"), grow = 1, shrink = 1, min_w = 0, truncate = true, align = "start",
			weight = function() return if tab() then 500 else 400 end,
			color = function() return if on() or tab() then c("text") else c("text_tab") end },
		-- An open conversation closes from its row, as a tab does.
		ui.show(tab, K.iconButton { icon = "x", size = 18, glyph = 12, tip = "Close",
			run = function() local tb = tab() if tb then M.close(tb.id) end end }),
	}
end

-- The list's blocks: loose tabs and folders, in order.
local blocks = ui.computed(function()
	local out, seen = {}, {}
	local list = M.listed()
	-- Split view's tabs share a frame where the first is.
	local split = require("./split").together(list)
	local keep = require("./dissolve").keep
	keep(out, 0)
	for _, tb in list do
		if tb.id == split[1] then
			table.insert(out, { key = "s" .. table.concat(split, "_"), split = split })
		elseif table.find(split, tb.id) then
			-- in the frame above
		elseif tb.group then
			if not seen[tb.group] and M.group(tb.group) then
				seen[tb.group] = true
				table.insert(out, { key = "g" .. tb.group, group = tb.group })
			end
		else
			table.insert(out, { key = "t" .. tb.id, tab = tb.id })
		end
		keep(out, tb.id)
	end
	return out
end)

local function newTabRow(): any
	return K.row(K.tipProps({
		w_full = true, h = 30, pl = 9, pr = 8, gap = 9, rounded = R.md, items = "center", shrink = 0,
		hover = { bg = c("raised") }, on_click = function() M.newTab() end,
		K.icon("plus", 14, c("text_tertiary")),
		K.text("New tab", "body", c("text_tertiary")),
	}, "New tab", "Ctrl+T"))
end

local function sectionHead(name: string, key: string, action: any?): any
	return K.row { w_full = true, h = 24, pl = 7, gap = 6, items = "center", shrink = 0,
		K.row { gap = 4, items = "center", on_click = function() M.flip(key) end, hover = { color = c("text_secondary") },
			color = c("text_tertiary"),
			ui.text { require("./l10n").wrap(name), text_size = t("small"), weight = 500, color = "currentColor" },
			K.icon("chevron-down", 10, c("text_muted"), { rotate = ui.tween(ui.computed(function() return if M.get(key) then 0 else -90 end), { duration = 180 }) }) },
		K.div { grow = 1, h = 24, window_drag = true },
		action }
end

---------- The header ----------
local function header(): any
	local function cap(kind: string, tip: string, action: string): any
		local close = kind == "close"
		return K.button(K.tipProps({ w = 24, h = 28, px = 0, py = 0, rounded = R.control, bg = "#00000000", color = c("text_secondary"),
			hover = if close then { bg = c("window_close"), color = c("on_window_close") } else { bg = c("raised"), color = c("text") },
			justify = "center", label = tip,
			on_click = function() K.clearHover() if close then M.closeWindow() else ui.invoke(action) end end,
			K.windowGlyph(kind) }, tip))
	end
	return K.row {
		w_full = true, h = 40, gap = 2, items = "center", shrink = 0, pl = 2,
		direction = function() return if M.right() then "row_reverse" else "row" end,
		-- Windows' controls lead the header (close, maximize, minimize) when the page card's bar doesn't have them.
		-- perseus: 24 wide and closer than ask's (28, mr 8), so the header fits 240 with the page's window beside it.
		-- On the left, the window's buttons wait at the window's top right instead (ui/app.luau `corner`).
		K.row { gap = 2, items = "center", mr = 4, hidden = function() return M.nested() or not M.right() end,
			direction = function() return if M.right() then "row_reverse" else "row" end,
			cap("close", "Close", "window_close"),
			ui.switch(function() return if ui.window.maximized:get() then "restore" else "maximize" end, {
				maximize = cap("maximize", "Maximize", "window_toggle_maximize"),
				restore = cap("restore", "Restore", "window_toggle_maximize") }),
			cap("minimize", "Minimize", "window_minimize") },
		K.iconButton { size = 26, icon = function() return if M.right() then "panel-right" else "panel-left" end, tip = "Hide sidebar", keys = "Ctrl+S",
			run = function() SB.peeking:set(false) M.flip("show_sidebar") end },
		K.div { grow = 1, h = 40, window_drag = true },
		-- The space capsule, then history at the header's end.
		Menus.spaceButton(false),
		K.row { gap = 0, items = "center", ml = 2, hidden = function() return M.nested() end,
			direction = function() return if M.right() then "row_reverse" else "row" end,
			-- perseus: the page's history (ask's were still).
			K.iconButton { size = 26, icon = "arrow-left", tip = "Back", run = function() ui.invoke("page_back") end,
				disabled = function() return not M.page:get().back end },
			K.iconButton { size = 26, icon = "arrow-right", tip = "Forward", run = function() ui.invoke("page_forward") end,
				disabled = function() return not M.page:get().forward end },
			B.reloadButton(26) },
	}
end

---------- Pins (pinRowCounts: rows of at most four, shared evenly, each filling the width) ----------
local pinRows = ui.computed(function()
	local pins = M.pins()
	local n = #pins
	if n == 0 then return {} end
	local rows = math.ceil(n / 4)
	local out, i = {}, 1
	for r = 1, rows do
		local inRow = math.floor(n / rows) + (if r <= n % rows then 1 else 0)
		local ids = {}
		for _ = 1, inRow do
			table.insert(ids, pins[i].id)
			i += 1
		end
		table.insert(out, { key = "r" .. r, ids = ids })
	end
	return out
end)
local function pinTile(id: number, n: number): any
	local function tb(): any return M.tab(id) or { kind = "web", fav = "858379", title = "" } end
	local preview = tabPreview(id)
	local drop, line = Drag.onPin(id)
	-- perseus: dropped in the list, it unpins.
	return K.div(K.merge(drop, Drag.source(function() return { pin = id } end), {
		-- perseus: an even share of the row, worked out (grow doesn't share this row here): the panel's inner width
		-- is the list's less its padding's 4 past the room's 12.
		w = function() return (SB.width:get() - 4 - PIN_GAP * (n - 1)) / n end, shrink = 0, h = PIN_H, rounded = 9, items = "center", justify = "center",
		on_drag_outside = Drag.out(id).on_drag_outside,
		bg = c("panel"), hover = { bg = c("raised") }, border = 1, border_over = true,
		border_color = function() return if M.active:get() == id then c("line_focus") else "#00000000" end,
		on_press = function() M.activate(id) end,
		on_click = function() M.activate(id) end,
		-- A middle click unloads it (it stays pinned and wakes when opened).
		on_aux_click = function(e) if e.button == "middle" then M.middle(id) end end,
		context_menu = K.context(function() return Menus.tab(id) end), context_menu_style = K.contextStyle,
		K.div { w = 17, h = 17, shrink = 0, relative = true, ui.presence(function() return `{tb().fav}{tb().icon}` end, function() return B.favicon(tb(), 17) end, { w = 17, h = 17 }), B.dot(id) },
		-- Its sound, when it plays or is muted: a click mutes it or gives it back. At the left corner, as the dot is at the icon's right.
		K.div { absolute = true, top = 3, left = 3, w = 16, h = 16, rounded = 8, items = "center", justify = "center",
			bg = c("elevated"), hover = { bg = c("raised") }, role = "button", label = function() return if tb().muted then "Unmute tab" else "Mute tab" end,
			hidden = function() return not (tb().audio or tb().muted) end,
			on_click = function() M.mute(id) end,
			K.icon(function() return if tb().muted then "volume-x" else "volume-2" end, 10,
				function() return if tb().muted then c("text_muted") else c("audio") end) },
		line,
	}, if preview then { tooltip = preview, tooltip_delay = 800, tooltip_placement = { side = "bottom", align = "start", offset = 8 } } else {}))
end

---------- The foot ----------
-- An update waiting to be installed: a pill over the foot (the bottom right toast says it while the sidebar is away).
local update = ui.shared("update", { ready = "" })
local function updatePill(): any
	return ui.show(function() return (update:get().ready or "") ~= "" end, function()
		local L = require("./l10n")
		return K.row(K.tipProps({ w_full = true, h = 34, pl = 12, pr = 4, gap = 8, rounded = 17, items = "center", shrink = 0, bg = c("raised"),
			K.icon("arrow-down-to-line", 14, c("text_secondary")),
			K.text("New version", "label", c("text"), { weight = 500, grow = 1, min_w = 0, truncate = true }),
			K.button { h = 26, px = 12, rounded = 13, items = "center", shrink = 0, label = "Restart", bg = c("text"), color = c("panel"), hover = { opacity = 0.9 },
				on_click = function() ui.invoke("update_restart") end,
				ui.text { L.wrap("Restart"), text_size = t("label"), weight = 600, color = "currentColor" } } },
			L.f("Perseus {} is ready. It installs when you quit", update:peek().ready)))
	end)
end
local function foot(): any
	local tile = 26
	local pill = ui.computed(function() return (M.space:get() - 1) * (tile + 2) end)
	return K.row { w_full = true, h = 32, items = "center", shrink = 0,
		B.panelButton { kind = "downloads", key = "foot", icon = "arrow-down-to-line", size = 28, tip = "Downloads", keys = "Ctrl+J", up = true, align = "start" },
		-- The assistant's panel, where no bar over the page has its button (B.tools).
		ui.show(function() return M.pref("assistant_button") == "1" and not M.nested() and require("./chat").available() end, function()
			return K.iconButton { icon = "sparkles", tip = "Assistant", keys = "Ctrl+E", run = require("./chat").toggle } end),
		K.div { grow = 1, h = 32, window_drag = true },
		-- Settings › Spaces › Show spaces as › Menu: the space you're in, its name; a click lists them all.
		ui.show(function() return M.pref("spaces_style") == "menu" end, (function()
			local open = ui.state("spaces_foot_menu", false)
			return K.menu(open, K.row { h = 26, px = 8, gap = 6, rounded = R.control, items = "center", hover = { bg = c("hover_wash") },
				on_click = function() open:set(true) end, role = "button", label = "Spaces",
				K.icon(function() local sp = M.spaces:get()[M.space:get()] return if sp then sp.icon else "layout-grid" end, 14, c("text")),
				ui.text { function() local sp = M.spaces:get()[M.space:get()] return if sp then sp.name else "" end, literal = true,
					text_size = t("label"), weight = 500, color = c("text"), truncate = true, max_w = 120 },
				K.icon("chevrons-up-down", 12, c("text_tertiary")) }, Menus.spaces, { whole = true, placement = { side = "top", align = "center", offset = 6 } })
		end)(),
		-- Show spaces as › Row: each space's tile, the current one filled; the fill slides between them.
		K.row { gap = 2, items = "center", relative = true,
			K.div { absolute = true, top = 0, left = 0, w = tile, h = tile, rounded = R.control, bg = c("active"),
				x = ui.tween(pill, { duration = Tk.motion.slide, ease = Tk.ease.out }) },
			ui.each(M.spaces, function(sp: any, i: number)
				return K.div(K.tipProps({ w = tile, h = tile, rounded = R.control, items = "center", justify = "center", z = 1,
					hover = { bg = c("hover_wash") }, on_click = function() M.switchSpace(i) end, role = "button", label = sp.name,
					color = function() return if M.space:get() == i then c("text") else c("text_tertiary") end,
					context_menu = K.context(function() return Menus.spaces() end), context_menu_style = K.contextStyle,
					K.icon(sp.icon, 14) }, sp.name))
			end) }),
		K.div { grow = 1, h = 32, window_drag = true },
		K.iconButton { icon = "plus", tip = "New space", run = M.addSpace },
	}
end

---------- The panel ----------
local pinOver = ui.state("pin_drop_over", false)
local unpinOver = ui.state("unpin_drop_over", false)
function SB.panel(): any
	return K.column {
		w_full = true, h_full = true, pb = 10, gap = SECTION_GAP,
		pl = function() return if not M.collapsed() and M.right() then 6 else 10 end,
		pr = function() return if not M.collapsed() and not M.right() then 6 else 10 end,
		window_drag = true,
		context_menu = K.context(function() return Menus.section() end), context_menu_style = K.contextStyle,
		-- A tab let go anywhere above the list is pinned: with no pin yet there is no tile to aim at.
		K.column(K.merge({ w_full = true, gap = SECTION_GAP, shrink = 0, rounded = R.md,
			bg = function() return if pinOver:get() then c("raised") else "#00000000" end,
			K.column { w_full = true, gap = 2, shrink = 0,
				M.revealRow(header()),
				ui.show(function() return not M.nested() end, M.revealRow(B.sidebarAddress())) },
			ui.show(function() return #pinRows:get() > 0 end, K.column { w_full = true, gap = PIN_GAP, shrink = 0,
				ui.each(pinRows, function(row: any)
					local tiles = { w_full = true, gap = PIN_GAP }
					for _, id in row.ids do table.insert(tiles, pinTile(id, #row.ids)) end
					return M.revealRow(K.row(tiles))
				-- perseus: a row's key names its tabs, so a row whose pins change is built again (tiles stayed narrow).
				end, { key = function(r) return r.key .. ":" .. table.concat(r.ids, ",") end }) }),
			ui.show(function() return M.get("show_bookmarks") end, M.revealRow(K.column { w_full = true, shrink = 0,
				sectionHead("Bookmarks", "bookmarks_open"),
				ui.show(function() return M.get("bookmarks_open") end, function() return K.column { w_full = true, gap = ROW_GAP, require("./bookmarks").rows() } end) })),
			ui.show(function() return #require("./bookmarks").reading:get() > 0 end, M.revealRow(K.column { w_full = true, shrink = 0,
				sectionHead("Reading list", "reading_open"),
				ui.show(function() return M.get("reading_open") end, function() return K.column { w_full = true, gap = ROW_GAP, require("./bookmarks").readingRows() } end) })),
			ui.show(function() return M.get("show_chats") end, M.revealRow(K.column { w_full = true, shrink = 0,
				sectionHead("Chats", "chats_open", K.iconButton { icon = "square-pen", size = 22, glyph = 13, tip = "New chat",
					run = function() M.newChat() end }),
				-- The newest conversations first, and any whose tab is open (its tab lives here, not in the list below);
				-- folded, only the one you're on. A right click forgets one. The 12 newest, and Show more for the rest.
				ui.show(function() return M.get("chats_open") and #chatRows:get() == 0 end, K.row { h = 24, pl = 7, items = "center",
					K.text("Chats you open with an AI show here", "small", c("text_muted"), { truncate = true }) }),
				K.column { w_full = true, gap = ROW_GAP, layout = "height", layout_duration = 200, layout_clip = true,
					ui.each(chatRows, function(r: any) return chatRow(r) end, { key = function(r) return r.url .. (if r.own then r.title else "") end }) },
				ui.show(function() return M.get("chats_open") and math.max(#savedChats:get(), #(ui.shared("assistant", {}):get().chats or {})) > chatLimit:get() end,
					K.row { w_full = true, h = S.row, pl = 9, gap = 9, rounded = R.sm, items = "center", shrink = 0, hover = { bg = c("raised") },
						role = "button", label = "Show more chats", on_click = function() chatLimit:set(chatLimit:peek() + 12) end,
						K.icon("chevron-down", 13, c("text_tertiary")),
						K.text("Show more", "body", c("text_secondary"), { grow = 1 }) }) })),
			-- The divider and Archive (a 20-point row, a faint hairline): every tab below it put away.
			M.revealRow(K.row { w_full = true, h = 20, pl = 8, gap = 6, items = "center", shrink = 0,
				K.div { grow = 1, h = 1, bg = c("text"), opacity = 0.1 },
				K.row(K.tipProps({ h = 20, px = 6, gap = 4, rounded = R.sm, items = "center", hover = { bg = c("raised"), color = c("text") },
					color = c("text_tertiary"), on_click = M.archiveBelow,
					K.icon("archive", 11), ui.text { require("./l10n").wrap("Archive"), text_size = t("small"), color = "currentColor" } }, "Archive every tab below the line")) }) }, M.pinDrop(pinOver))),
		-- The list scrolls; a space switch swipes it.
		ui.scroll(K.merge({ w_full = true, grow = 1, min_h = 0, gap = ROW_GAP, fade = { 0, 20 }, rounded = R.md,
			bg = function() return if unpinOver:get() then c("raised") else "#00000000" end,
			x = M.swipe, opacity = function() return 1 - math.min(math.abs(M.swipe:get()) / 28, 1) * 0.8 end,
			on_wheel = function(e)
				local dx = if e.dx == 0 and e.shift then e.dy else e.dx
				if math.abs(dx) <= math.abs(if e.shift then 0 else e.dy) then return false end
				M.slide(dx)
				return true
			end,
			-- Settings › Appearance › New tab button: above the tabs, or under the last.
			ui.show(function() return M.get("new_tab_button") ~= "bottom" end, M.revealRow(newTabRow())),
			-- perseus: tabs drag into a new order (the host keeps it); a folder stays where it is.
			Drag.rows(blocks, function(b: any)
				if b.gap then return K.div { h = S.row, shrink = 0 } end
				if b.group then return M.revealRow(SB.GroupBlock { id = b.group }) end
				if b.split then return M.revealRow(SB.SplitRow { ids = b.split }) end
				return M.revealRow(SB.TabRow { id = b.tab })
			end, { key = function(b) return b.key end, tab = function(b) return b.tab end,
				name = function(b) return (M.tab(b.tab) or {}).title or "" end }),
			ui.show(function() return M.get("new_tab_button") == "bottom" end, M.revealRow(newTabRow())),
			K.div { h = 20, w_full = true, shrink = 0, window_drag = true } }, M.unpinDrop(unpinOver))),
		Player.view(),
		M.revealRow(updatePill()),
		M.revealRow(foot()),
	}
end

-- The sidebar over the window: docked over its room, or a floating card while it peeks.
function SB.layer(): any
	local function floating(): boolean return M.collapsed() end
	local press = { x = 0, w = 0 }
	local hovered = false
	-- The drag over, outside the card: it goes as the pointer leaving it would have.
	local dragging = false
	ui.effect(function()
		local now = Drag.active:get()
		if dragging and not now and not hovered and floating() then peekSoon(false, PEEK.LINGER) end
		dragging = now
	end)
	local gutterHot = ui.state("sidebar_gutter_hot", false)
	return K.div {
		absolute = true, z = 20,
		hidden = function() return M.horizontal() end,
		left = function() return if M.right() then nil else SB.x:get() end,
		right = function() return if M.right() then SB.x:get() else nil end,
		top = SB.y, bottom = SB.y,
		w = function() return SB.width:get() + 12 end,
		invisible = function() return floating() and not SB.peeking:get() and SB.x:get() < -SB.width:get() end,
		on_hover = function(inside: boolean)
			hovered = inside
			-- Not while a tab is dragged: the card would go from under it, and the drop with it.
			if floating() and (inside or not Drag.active:peek()) then
				if inside then peekSoon(true, 0) else peekSoon(false, PEEK.LINGER) end
			end
		end,
		-- The peek card: its outer corners 8 inside Windows' own (min 4), its inner ones 14.
		rounded = 0,
		corners = function()
			if not floating() then return { 0, 0, 0, 0 } end
			return if M.right() then { 14, 4, 4, 14 } else { 4, 14, 14, 4 }
		end,
		bg = function() return if floating() then c("window") else "#00000000" end,
		border = function() return if floating() then 1 else 0 end, border_color = c("card_line"),
		shadow = function() return if floating() then K.SHADOW_OVERLAY else false end,
		SB.panel(),
		-- The resize gutter on the page side (200 to 400).
		K.div {
			absolute = true, top = 40, bottom = 40, w = 6,
			left = function() return if M.right() then 0 else nil end, right = function() return if M.right() then nil else 0 end,
			hidden = floating, cursor = "ew_resize",
			on_hover = function(inside: boolean) gutterHot:set(inside) end,
			-- By the moves' `dx`: the gutter rides the edge it drags, so the pointer's place says nothing of the width.
			on_press = function() press.x, press.w = 0, SB.width:peek() resizing:set(true) end,
			on_pointer_move = function(e)
				if resizing:peek() then
					press.x += (e.dx or 0) * (if M.right() then -1 else 1)
					SB.width:set(math.clamp(press.w + press.x, 200, 400))
				end
			end,
			on_release = function() resizing:set(false) end,
			K.div { absolute = true, top = "50%", left = 1, w = 4, h = 32, rounded = 2, bg = c("line_strong"), y = -16, pointer_events = false,
				opacity = ui.tween(ui.computed(function() return resizing:get() or gutterHot:get() end), { duration = 140, ease = Tk.ease.out }) },
		},
	}
end

return SB
