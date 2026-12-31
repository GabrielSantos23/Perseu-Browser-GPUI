--!nocheck
-- Every context menu and the space switcher (features/menus.luau, sidebar `sectionMenu`, `Menus.space`).
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local Menus = {}
local c, t, R = Tk.c, Tk.t, Tk.radius

-- A tab's menu (`Menus.tab`).
function Menus.tab(id: number): { any }
	local tb = M.tab(id)
	if not tb then return nil end
	local spaces = {}
	for i, sp in M.spaces:peek() do
		table.insert(spaces, { label = sp.name, icon = sp.icon, checked = i == tb.space, run = function()
			M.update(id, { space = i })
		end })
	end
	return {
		{ label = "Duplicate", icon = "copy", run = function() M.duplicate(id) end },
		{ label = "Reload", icon = "rotate-cw", keys = if id == M.active:peek() then "Ctrl+R" else nil,
			run = function() if tb.asleep then M.activate(id) elseif id == M.active:peek() then M.reload() else ui.invoke("page_reload", id) end end },
		if tb.pinned then { label = "Unpin tab", icon = "pin", run = function() M.pin(id, false) end }
			else { label = "Pin as tile", icon = "pin", run = function() M.pin(id, true) end },
		{ label = "Add to new group", icon = "folder", run = function() M.newGroup(id) end },
		{ label = "Move to space", icon = "layout-grid", sub = spaces },
		{ label = "Move to new window", icon = "app-window", disabled = M.tabCount() < 2, run = function() ui.invoke("tab_out", tostring(id)) end },
		if require("./split").has(id) then { label = "Take out of split view", icon = "columns-2", run = function() require("./split").out(id) end }
			else { label = "Open in split view", icon = "columns-2", disabled = not require("./split").can(id),
				run = function() require("./split").open(id) end },
		{ label = if tb.muted then "Unmute tab" else "Mute tab", icon = if tb.muted then "volume-2" else "volume-x", run = function() M.mute(id) end },
		{ label = "Put tab to sleep", icon = "moon", run = function() M.sleep(id) end },
		{ label = "Snooze", icon = "clock", disabled = M.private or tb.kind ~= "web", sub = M.snoozeItems(id) },
		{ label = "Sleep other tabs", icon = "moon", run = function() M.sleepOthers(id) end },
		"sep",
		{ label = "Read later", icon = "book-open", disabled = tb.url:sub(1, 4) ~= "http", run = function() require("./bookmarks").later(tb.url, tb.title or "") end },
		{ label = "Copy link", icon = "link", run = function() ui.clipboard.write(tb.url) M.toast("Link copied") end },
		{ label = "Copy as Markdown", icon = "link", run = function() ui.clipboard.write(`[{tb.title}]({tb.url})`) M.toast("Copied as Markdown") end },
		"sep",
		{ label = "Developer tools", icon = "code", keys = "Ctrl+Shift+I", run = function() M.activate(id) ui.invoke("page_devtools") end },
		"sep",
		{ label = "Close tab", icon = "x", keys = "Ctrl+W", run = function() M.close(id) end },
		{ label = "Close other tabs", run = function() M.closeWhere(id, "others") end },
		{ label = "Close tabs above", run = function() M.closeWhere(id, "above") end },
		{ label = "Close tabs below", run = function() M.closeWhere(id, "below") end },
	}
end

-- A layout's wireframe (settings/layout_wire, simplified): the window, its chrome and the page card.
function Menus.wire(id: string, on: () -> boolean, w: number, h: number): any
	local line = function() return if on() then c("text_tertiary") else c("text_faint") end
	local soft = function() return if on() then c("line_strong") else c("line") end
	local s = h / 100
	local function pill(pw: any, ph: number, col: any, extra: any?): any
		local p = { w = pw, h = ph, rounded = ph / 2, bg = col, shrink = 0 }
		if extra then for k, v in extra do p[k] = v end end
		return K.div(p)
	end
	local card = { grow = 1, w_full = true, rounded = 4, bg = c("page"), border = 1, border_color = c("line"), overflow = "hidden" }
	local body
	if id == "sidebar" then
		local rows = { w = "26%", h_full = true, gap = 4 * s, pt = 8 * s, px = 4 * s }
		table.insert(rows, pill("100%", 7 * s, soft))
		for i = 1, 6 do table.insert(rows, pill(if i % 3 == 0 then "60%" else "85%", 5 * s, if i == 2 then line else soft)) end
		body = K.row { w_full = true, h_full = true, gap = 0, K.column(rows), K.column(K.merge(card, { m = 3 * s, ml = 0 })) }
	else
		local strip = { w_full = true, h = 14 * s, px = 4 * s, gap = 3 * s, items = "center" }
		if id == "compact" then table.insert(strip, pill("28%", 7 * s, line)) end
		for i = 1, 3 do table.insert(strip, pill("13%", 7 * s, if i == 1 and id ~= "compact" then line else soft)) end
		local inner = K.merge(card, { mx = 3 * s, mb = 3 * s })
		if id == "docked" then table.insert(inner, K.row { w_full = true, h = 10 * s, bg = c("elevated"), px = 4 * s, items = "center", pill("60%", 5 * s, soft) }) end
		if id == "floating" then table.insert(inner, K.row { w_full = true, pt = 4 * s, justify = "center", pill("64%", 8 * s, line) }) end
		body = K.column { w_full = true, h_full = true, gap = 0, K.row(strip), K.column(inner) }
	end
	return K.div { w = w, h = h, rounded = 6, bg = c("window"), border = 1, border_color = c("line"), overflow = "hidden", shrink = 0,
		pointer_events = false, body }
end

-- The Layout submenu (sidebar `LAYOUTS`): each layout's wireframe, name and what it does; Focus is coming.
function Menus.layouts(): { any }
	local out = {}
	for _, l in {
		{ "sidebar", "Sidebar", "Tabs, folders and the address bar down the left, the page beside them." },
		{ "docked", "Tabs on top", "A tab strip across the top of the window, the address bar under it." },
		{ "compact", "Compact", "The address bar and tabs share one bar, leaving the page the most room." },
		{ "floating", "Focus", "Just the page. The tabs and address bar show when you point at the top." },
	} do
		local id = l[1]
		table.insert(out, { label = l[2], desc = l[3], checked = M.peek("placement") == id, disabled = id == "floating",
			thumb = function() return Menus.wire(id, function() return M.get("placement") == id end, 64, 38) end,
			run = function() M.setPlacement("placement", id) end })
	end
	if M.horizontal() then
		table.insert(out, "sep")
		table.insert(out, { label = "Scroll tabs that don't fit", checked = M.peek("scroll_tabs"), run = function() M.flip("scroll_tabs") end })
	end
	table.insert(out, "sep")
	table.insert(out, { label = "Layout settings…", icon = "settings", run = function() M.openSettings("appearance") end })
	return out
end

-- The window's background menu (`sectionMenu`; the person's pictures 2 and 3).
function Menus.section(): { any }
	local loose, anyOpen = 0, M.peek("chats_open")
	for _, tb in M.listed() do if tb.group == nil then loose += 1 end end
	for _, g in M.groups:peek() do if g.space == M.space:peek() and g.open then anyOpen = true end end
	local out = {
		{ label = "New tab", icon = "plus", keys = "Ctrl+T", run = function() M.newTab() end },
		{ label = "New chat", icon = "square-pen", run = function() M.newChat() end },
		{ label = "New folder", icon = "folder-plus", run = M.newFolder },
		"sep",
		{ label = "Archive tabs", icon = "archive", disabled = loose == 0, run = M.archiveBelow },
		{ label = "Clear tabs", icon = "trash-2", danger = loose > 0, disabled = loose == 0, note = if loose == 0 then "No loose tabs" else nil,
			run = function() M.closeWhere(0, "loose") end },
		{ label = "Reopen closed tab", icon = "rotate-ccw", keys = "Ctrl+Shift+T", disabled = #M.closed:peek() == 0, run = function() M.reopen() end },
		{ label = "Recently closed", icon = "history", sub = M.closedItems() },
		{ label = "Archived tabs", icon = "archive", sub = M.archivedItems() },
		{ label = "Snoozed tabs", icon = "clock", sub = M.snoozedItems() },
		"sep",
		{ header = "Show in sidebar" },
		{ label = "Bookmarks", icon = "star", checked = M.peek("show_bookmarks"), run = function() M.flip("show_bookmarks") end },
		{ label = "Chats", icon = "message-circle", checked = M.peek("show_chats"), run = function() M.flip("show_chats") end },
		"sep",
		{ label = "Group tabs by site", icon = "folder", run = M.groupBySite },
		{ label = "Close repeated tabs", icon = "copy", run = M.closeDuplicates },
		{ label = if anyOpen then "Fold everything" else "Unfold everything", icon = "chevrons-down-up", run = function() M.foldAll(not anyOpen) end },
		{ label = "Layout", icon = "layout-template", sub = Menus.layouts(), sub_w = 340 },
	}
	if not M.horizontal() then
		table.insert(out, { label = if M.peek("show_sidebar") then "Hide sidebar" else "Show sidebar", icon = "panel-left", keys = "Ctrl+S",
			run = function() M.flip("show_sidebar") end })
	end
	table.insert(out, "sep")
	table.insert(out, { label = "Settings", icon = "settings", keys = "Ctrl+,", run = function() M.openSettings() end })
	return out
end

-- Profiles (store.rs): this window's checked; another opens in its own window, a new one at its setup.
local function profileItems(): { any }
	local p = ui.shared("profiles", { current = "Default", list = { "Default" } }):peek()
	local out = {}
	for _, name in p.list do
		table.insert(out, { label = name, icon = "circle-user", checked = name == p.current,
			run = if name == p.current then nil else function() ui.invoke("profile_open", name) end })
	end
	table.insert(out, "sep")
	table.insert(out, { label = "New profile…", icon = "plus", run = function() ui.invoke("profile_new") M.toast("Opening the new profile…") end })
	return out
end

-- The window's one menu under the space switcher (the person's reference picture 1).
function Menus.spaces(): { any }
	local profiles = ui.shared("profiles", { current = "Default", list = { "Default" } }):peek()
	local update = ui.shared("update", { ready = "" }):peek()
	local out = { { header = "Spaces" } }
	for i, sp in M.spaces:peek() do
		table.insert(out, { label = sp.name, icon = sp.icon, keys = if i <= 9 and M.pref("ctrl_digits") == "spaces" then `Ctrl+{i}` else nil, current = i == M.space:peek(), run = function() M.switchSpace(i) end })
	end
	for _, it in {
		{ label = "Profile", icon = "circle-user", keys = profiles.current, sub = profileItems() },
		{ label = "Edit space…", icon = "pencil", run = function() require("./dialog").editSpace(M.space:peek()) end },
		{ label = "New space", icon = "plus", run = M.addSpace },
		"sep",
		{ label = "New tab", icon = "plus", keys = "Ctrl+T", run = function() M.newTab() end },
		{ label = "New window", icon = "app-window", keys = "Ctrl+N", run = function() ui.invoke("window_new") end },
		{ label = "New private window", icon = "venetian-mask", keys = "Ctrl+Shift+N", run = function() ui.invoke("private_window") end },
		"sep",
		{ label = "All tabs", icon = "layout-grid", keys = "Ctrl+Shift+A", run = function() require("./overview").toggle() end },
		{ label = "History", icon = "history", keys = "Ctrl+H", run = function() M.openOwn("history") end },
		{ label = "Recently closed", icon = "rotate-ccw", sub = M.closedItems() },
		{ label = "Archived tabs", icon = "archive", sub = M.archivedItems() },
		{ label = "Highlights", icon = "highlighter", run = function() M.openOwn("highlights") end },
		{ label = "Focus mode", icon = "target", keys = if (M.focus:peek().at or "") ~= "" then M.focus:peek().at else nil, sub = M.focusItems() },
		{ label = "Extensions", icon = "puzzle", run = function() M.openSettings("extensions") end },
		{ label = "Downloads", icon = "arrow-down-to-line", keys = "Ctrl+Shift+Y", run = function() ui.invoke("downloads_open") end },
		{ label = "Bookmarks", icon = "bookmark", sub = {
			{ label = "Bookmark this tab", icon = "star", keys = "Ctrl+D", run = function() require("./bookmarks").toggle() end },
			"sep",
			{ label = "Show bookmarks", icon = "bookmark", run = function() M.flip("show_bookmarks") end } } },
		{ label = "Settings", icon = "settings", keys = "Ctrl+,", run = function() M.openSettings("general") end },
		{ label = "Send feedback", icon = "message-square", run = function() M.feedback() end },
		-- egui's: an update waiting to be installed, with its version, else a check for one (Settings › About shows it run).
		if (update.ready or "") ~= "" then
			{ label = "Restart to update", icon = "circle-arrow-down", keys = update.ready, run = function() ui.invoke("update_restart") end }
		else { label = "Check for updates", icon = "circle-arrow-down", run = function() ui.invoke("update_check") end },
		"sep",
		{ label = "Quit", icon = "power", keys = "Ctrl+Shift+Q", danger = true, run = M.askQuit },
	} do
		table.insert(out, it)
	end
	return out
end

-- The space switcher (Sidebar.SpaceButton): the name and a chevron in the strip, a capsule heading the sidebar.
local spacesOpen = ui.state("spaces_menu_open", false)
local spacesOpen2 = ui.state("spaces_menu_open_sb", false)
function Menus.spaceButton(named: boolean): any
	local function sp(): any return M.spaces:get()[M.space:get()] or { name = "", icon = "house" } end
	local open = if named then spacesOpen else spacesOpen2
	local anchor
	if named then
		anchor = K.row(K.tipProps({ h = 26, pl = 6, pr = 4, gap = 4, rounded = R.sm, items = "center", shrink = 0,
			bg = function() return if open:get() then c("raised") else "#00000000" end, hover = { bg = c("raised") },
			on_click = ui.toggle(open),
			ui.text { require("./l10n").wrap(function() return sp().name end), text_size = t("body"), weight = 600, color = c("text") },
			K.icon("chevron-down", 12, c("text_secondary")) }, "Spaces and menu"))
	else
		-- Who's signed in; the space shows at the sidebar's foot.
		anchor = K.div(K.tipProps({ label = "Spaces and menu", role = "button", w = 28, h = 28, rounded = 14, shrink = 0,
			opacity = function() return if open:get() then 0.8 else 1 end, hover = { opacity = 0.9 },
			on_click = ui.toggle(open),
			require("./cards").avatar(28) }, "Spaces and menu"))
	end
	return K.menu(open, anchor, Menus.spaces, { w = Tk.size.menu_w, whole = true })
end

return Menus
