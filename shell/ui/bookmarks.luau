--!nocheck
-- The bookmarks bar (the egui shell's shell.rs `bookmarks_bar`): folders first, each a button whose menu lists its
-- bookmarks, then the bookmarks, each its site's icon and name (a click opens it here, Ctrl or a middle click in a
-- new tab), and at the right … with whatever doesn't fit and the bar's own menu. Its bookmarks and folders are the
-- egui shell's files, which the host shares as `bookmarks` and saves from `bookmarks_set`.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t, S, R = Tk.c, Tk.t, Tk.size, Tk.radius
local BM = {}

local shared = ui.shared("bookmarks", { marks = {}, folders = {}, bar = "always" })
-- How the bar shows (Settings › Appearance › Bookmarks bar): always, only over a new tab, or never.
BM.mode = ui.state("bookmarks_bar_mode", "")
local function mode(): string
	local m = BM.mode:get()
	return if m ~= "" then m else (shared:get().bar or "always")
end
function BM.setMode(v: string)
	BM.mode:set(v)
	ui.invoke("setting_set", "bookmarks_bar=" .. v)
end

local function marks(): { any } return shared:get().marks or {} end
local function folders(): { string } return shared:get().folders or {} end
-- The reading list: a bookmarks folder of this name, so it's kept and synced as they are, there while it has pages. The
-- sidebar has a section for it; without a sidebar it's on the bar.
local READING = "Reading list"
local function barFolders(): { string }
	local out = table.clone(folders())
	local at = if M.get("placement") == "sidebar" then table.find(out, READING) else nil
	if at then table.remove(out, at) end
	return out
end
local function kept(): { any }
	local out = {}
	for _, b in marks() do if b.folder ~= READING then table.insert(out, b) end end
	return out
end
local function save(list: { any }, dirs: { string }?)
	ui.invoke("bookmarks_set", { marks = list, folders = dirs or folders() })
end
local function edit(url: string, change: (any) -> ())
	local list = table.clone(marks())
	for i, b in list do
		if b.url == url then
			list[i] = table.clone(b)
			change(list[i])
		end
	end
	save(list)
end

function BM.find(url: string): any?
	for _, b in marks() do if b.url == url then return b end end
	return nil
end
-- Ctrl+D and the star: the page in front saved to the bar, or taken off it.
function BM.toggle()
	local p = M.page:peek()
	if (p.url or "") == "" then return end
	if BM.find(p.url) then
		local list = {}
		for _, b in marks() do if b.url ~= p.url then table.insert(list, b) end end
		save(list)
		M.toast("Removed from bookmarks")
	else
		local list = table.clone(marks())
		table.insert(list, { url = p.url, title = p.title or "", folder = "", icon_only = false })
		save(list)
		M.toast("Saved to bookmarks")
	end
end

function BM.later(url: string, title: string)
	if BM.find(url) then M.toast("Already saved") return end
	local list, dirs = table.clone(marks()), table.clone(folders())
	table.insert(list, { url = url, title = title, folder = READING, icon_only = false })
	if not table.find(dirs, READING) then table.insert(dirs, READING) end
	save(list, dirs)
	M.toast("Added to the reading list", "book-open")
end
BM.reading = ui.computed(function()
	local out = {}
	for _, b in marks() do if b.folder == READING then table.insert(out, 1, b) end end
	return out
end)
local function doneReading(url: string)
	local list, dirs = {}, table.clone(folders())
	for _, b in marks() do if not (b.url == url and b.folder == READING) then table.insert(list, b) end end
	if #BM.reading:peek() <= 1 then
		local at = table.find(dirs, READING)
		if at then table.remove(dirs, at) end
	end
	save(list, dirs)
end

-- Whether it shows, and so the room it takes over the page.
function BM.shown(): boolean
	if #kept() == 0 and #barFolders() == 0 then return false end
	local m = mode()
	if m == "always" then return true end
	local tb = M.activeTab()
	return m == "newtab" and (tb == nil or tb.kind == "newtab")
end

---------- Asking a name (Rename…, Add folder…) ----------
local D = require("./dialog")
local function ask(title: string, value: string, done: (string) -> (), text: string?, confirm: string?, icon: string?)
	D.ask { icon = icon or "folder", title = title, text = text, value = value, confirm = confirm or "Save", run = done }
end

---------- Folders ----------
local function addFolder(moving: string?)
	ask("New folder", "New folder", function(name)
		local dirs = table.clone(folders())
		if not table.find(dirs, name) then table.insert(dirs, name) end
		local list = marks()
		if moving then
			list = table.clone(list)
			for i, b in list do if b.url == moving then list[i] = table.clone(b) list[i].folder = name end end
		end
		save(list, dirs)
	end, "It goes on the bookmarks bar; its bookmarks open from it.", "Create")
end
BM.addFolder = addFolder
local function renameFolder(old: string)
	ask("Rename folder", old, function(name)
		local dirs = table.clone(folders())
		for i, f in dirs do if f == old then dirs[i] = name end end
		local list = table.clone(marks())
		for i, b in list do if b.folder == old then list[i] = table.clone(b) list[i].folder = name end end
		save(list, dirs)
	end)
end
local function deleteFolder(name: string)
	local dirs = {}
	for _, f in folders() do if f ~= name then table.insert(dirs, f) end end
	local list = {}
	for _, b in marks() do if b.folder ~= name then table.insert(list, b) end end
	save(list, dirs)
end

---------- Menus (shell.rs) ----------
local function open(url: string, newTab: boolean)
	if newTab then
		ui.invoke("tab_open", url)
		M.toast(`Opened {(url:gsub("^%a+://", ""):gsub("^www%.", ""):gsub("/.*$", ""))} in a new tab`, "arrow-up-right")
	else M.navigate(url) end
end
-- The address without what follows trackers (utm_…, fbclid, gclid): web.rs `clean_link`'s common case.
local function cleanLink(url: string): string
	local base, query = url:match("^([^?#]*)%?([^#]*)")
	if not base then return url end
	local kept = {}
	for part in query:gmatch("[^&]+") do
		local k = part:match("^([^=]*)"):lower()
		if not (k:match("^utm_") or k == "fbclid" or k == "gclid" or k == "mc_eid" or k == "igshid") then table.insert(kept, part) end
	end
	return if #kept > 0 then base .. "?" .. table.concat(kept, "&") else base
end
BM.cleanLink = cleanLink
local function modesItem(): any
	local sub = {}
	for _, m in { { "always", "Always", "Ctrl+Shift+B" }, { "newtab", "Only on new tab" }, { "never", "Never" } } do
		table.insert(sub, { label = m[2], keys = m[3], checked = mode() == m[1], run = function() BM.setMode(m[1]) end })
	end
	return { label = "Bookmarks bar", icon = "bookmark", sub = sub }
end
local function barMenu(): { any }
	return { { label = "Add folder…", icon = "folder-plus", run = function() addFolder() end }, "sep", modesItem() }
end
local function markMenu(b: any): { any }
	local bare = b.icon_only or b.title == ""
	local to = { { label = "Bookmarks bar", icon = "bookmark", checked = b.folder == "", run = function() edit(b.url, function(x) x.folder = "" end) end } }
	for _, f in folders() do
		table.insert(to, { label = f, icon = "folder", checked = b.folder == f, run = function() edit(b.url, function(x) x.folder = f end) end })
	end
	table.insert(to, "sep")
	table.insert(to, { label = "New folder…", icon = "folder-plus", run = function() addFolder(b.url) end })
	local name = if b.title ~= "" then b.title else b.url
	return {
		{ label = "Rename…", icon = "pencil", run = function() ask("Rename bookmark", b.title, function(v) edit(b.url, function(x) x.title = v end) end, b.url, "Save", "pencil") end },
		if bare then { label = "Show name", icon = "type", run = function() edit(b.url, function(x) x.icon_only = false end) end }
			else { label = "Show icon only", icon = "image", run = function() edit(b.url, function(x) x.icon_only = true end) end },
		{ label = "Move to folder", icon = "folder", sub = to },
		"sep",
		{ label = "Open", icon = "arrow-up-right", run = function() open(b.url, false) end },
		{ label = "Open in new tab", icon = "external-link", keys = "Ctrl+Click", run = function() open(b.url, true) end },
		{ label = "Copy link", icon = "link", run = function() ui.clipboard.write(b.url) M.toast("Link copied") end },
		{ label = "Copy clean link", icon = "link", run = function() ui.clipboard.write(cleanLink(b.url)) M.toast("Link copied") end },
		{ label = "Copy as Markdown", icon = "link", run = function() ui.clipboard.write(`[{name}]({b.url})`) M.toast("Copied as Markdown") end },
		"sep",
		{ label = "Delete", icon = "trash-2", danger = true, run = function()
			local list = {}
			for _, x in marks() do if x.url ~= b.url then table.insert(list, x) end end
			save(list)
		end },
	}
end
local function folderItems(f: string): { any }
	local out = {}
	for _, b in marks() do
		if b.folder == f then
			table.insert(out, { label = if b.title ~= "" then b.title else b.url, icon = "star", run = function() open(b.url, false) end })
		end
	end
	return if #out > 0 then out else { { header = "This folder is empty" } }
end
local function folderMenu(f: string): { any }
	return {
		{ label = "Rename…", icon = "pencil", run = function() renameFolder(f) end },
		"sep",
		{ label = "Delete folder", icon = "trash-2", danger = true, run = function() deleteFolder(f) end },
	}
end

---------- The bar ----------
local function hostOf(url: string): string return (url:gsub("^%a+://", ""):gsub("/.*$", ""):gsub("^www%.", "")) end
-- Its site's icon: an open tab's, else the one the site last sent (the host's `host:site_<n>`), else a globe.
local function siteIcon(b: any): any
	local h = hostOf(b.url)
	for _, tb in M.tabs:get() do
		if tb.kind == "web" and (tb.icon or 0) > 0 and hostOf(tb.url or "") == h then
			return ui.image { src = `host:fav{tb.id}`, w = 14, h = 14, shrink = 0, pointer_events = false }
		end
	end
	if (b.icon or 0) > 0 then return ui.image { src = `host:site_{b.icon}`, w = 14, h = 14, shrink = 0, pointer_events = false } end
	return K.icon("globe", 13, c("text_tertiary"))
end
-- The sidebar's Bookmarks (Show in sidebar): every one, as the bar's: a click opens it here, Ctrl or a middle click in a new tab.
function BM.rows(): any
	return ui.each(ui.computed(kept), function(b: any)
		return K.row { w_full = true, h = S.row, px = 7, gap = 8, rounded = R.sm, items = "center", hover = { bg = c("raised") },
			on_click = function(e) open(b.url, e and e.ctrl or false) end,
			on_aux_click = function(e) if e.button == "middle" then open(b.url, true) end end,
			context_menu = K.context(function() return markMenu(b) end), context_menu_style = K.contextStyle,
			siteIcon(b), K.text(if b.title ~= "" then b.title else hostOf(b.url), "body", c("text_tab"), { truncate = true, grow = 1, min_w = 0 }) }
	end, { key = function(b) return b.url .. "|" .. b.title end })
end
-- The sidebar's reading list, newest first: a click opens the page, its check takes it off the list.
function BM.readingRows(): any
	return ui.each(BM.reading, function(b: any)
		return K.row { w_full = true, h = S.row, pl = 7, pr = 3, gap = 8, rounded = R.sm, items = "center", hover = { bg = c("raised") },
			on_click = function() open(b.url, true) end,
			context_menu = K.context(function() return markMenu(b) end), context_menu_style = K.contextStyle,
			siteIcon(b), K.text(if b.title ~= "" then b.title else hostOf(b.url), "body", c("text_tab"), { truncate = true, grow = 1, min_w = 0 }),
			K.iconButton { icon = "check", size = 22, glyph = 13, tip = "Mark as read", run = function() doneReading(b.url) end } }
	end, { key = function(b) return b.url .. "|" .. b.title end })
end
-- shortcut: widths are estimated from the name's length (no text measure here), so the overflow point is close, not exact.
local function nameW(s: string): number return math.min(#s * 6.6, 180) end
local function button(w: number, menu: any, click: (any) -> (), aux: any?, icon: any, label: any?, extra: any?): any
	local props = { w = w, h = S.bar_button, shrink = 0, gap = 6, pl = 7, items = "center", rounded = R.sm,
		hover = { bg = c("selected") }, on_click = click, on_aux_click = aux,
		context_menu = menu, context_menu_style = K.contextStyle, icon, label }
	if extra then for k, v in extra do props[k] = v end end
	return K.row(props)
end
local moreOpen = ui.state("bm_more_open", false)
local folderOpen = {}

-- What fits before the …, and what goes in its menu.
local function layout(width: number): (any, any, any, any)
	local room = width - 6 - 6 - S.bar_button - 8
	local x = 0
	local shownF, overF, shownM, overM = {}, {}, {}, {}
	for _, f in barFolders() do
		local w = 7 + 14 + 6 + nameW(f) + 8
		if #overF == 0 and x + w <= room then table.insert(shownF, f) x += w + 2 else table.insert(overF, f) end
	end
	for _, b in marks() do
		if b.folder == "" then
			local bare = b.icon_only or b.title == ""
			local w = if bare then 26 else 7 + 14 + 6 + nameW(b.title) + 8
			if #overM == 0 and #overF == 0 and x + w <= room then table.insert(shownM, b) x += w + 2 else table.insert(overM, b) end
		end
	end
	return shownF, overF, shownM, overM
end

-- `in_card`: under the docked or nested bar, on the bar's ground with a rule under it; else in the window's chrome.
function BM.bar(in_card: boolean): any
	local width = ui.state("bm_bar_w_" .. tostring(in_card), 800)
	local placed = ui.computed(function()
		local sf, of, sm, om = layout(width:get())
		return { sf = sf, of = of, sm = sm, om = om }
	end)
	return ui.show(BM.shown, K.row {
		w_full = true, h = S.bar, shrink = 0, px = 6, gap = 2, items = "center",
		bg = if in_card then c("raised") else "#00000000",
		border_sides = if in_card then { 0, 0, 1, 0 } else { 0, 0, 0, 0 }, border_color = c("line"),
		on_resize = function(r) width:set(r.w) end,
		context_menu = K.context(barMenu), context_menu_style = K.contextStyle,
		K.row { shrink = 0, gap = 2, items = "center",
		ui.each(ui.computed(function() return placed:get().sf end), function(f: string)
			folderOpen[f] = folderOpen[f] or ui.state("bm_folder_" .. f, false)
			return K.menu(folderOpen[f], button(7 + 14 + 6 + nameW(f) + 8, K.context(function() return folderMenu(f) end),
				function() folderOpen[f]:set(not folderOpen[f]:peek()) end, nil,
				K.icon("folder", 13, c("text_tertiary")),
				K.text(f, "body", c("text_secondary"), { truncate = true, max_w = 180 })),
				function() return folderItems(f) end, { w = 260 })
		end),
		ui.each(ui.computed(function() return placed:get().sm end), function(b: any)
			local bare = b.icon_only or b.title == ""
			return button(if bare then 26 else 7 + 14 + 6 + nameW(b.title) + 8, K.context(function() return markMenu(b) end),
				function(e) open(b.url, e and e.ctrl or false) end,
				function(e) if e.button == "middle" then open(b.url, true) end end,
				siteIcon(b),
				if bare then nil else K.text(b.title, "body", c("text_secondary"), { truncate = true, max_w = 180 }),
				-- Its address under it while the pointer is on it (a tooltip: a popup, so it shows over the page).
				{ tooltip = K.div { h = 28, px = 10, rounded = 8, items = "center", bg = c("ink"),
					ui.text { b.url, literal = true, text_size = t("label"), color = c("on_ink"), truncate = true, max_w = 420 } },
					tooltip_delay = 350, tooltip_placement = { side = "bottom", align = "start", offset = 4 } })
		end, { key = function(b) return b.url end, animate = { duration = Tk.motion.medium },
			-- Dragged among the others, it takes the place it lands on (the bar's order is the saved one).
			reorder = function(from: number, to: number)
				local shown = placed:peek().sm
				local a, z = shown[from], shown[to]
				if not a or not z then return end
				local list = {}
				for _, x in marks() do if x.url ~= a.url then table.insert(list, x) end end
				local at = #list + 1
				for i, x in list do if x.url == z.url then at = if from < to then i + 1 else i end end
				table.insert(list, at, a)
				save(list)
			end }), },
		K.div { grow = 1 },
		K.menu(moreOpen, K.iconButton { icon = "ellipsis", size = S.bar_button, glyph = 13, rounded = R.sm,
			tip = "Bookmarks bar", run = function() moreOpen:set(not moreOpen:peek()) end }, function()
			local p = placed:peek()
			local items = {}
			for _, f in p.of do table.insert(items, { label = f, icon = "folder", sub = folderItems(f) }) end
			for _, b in p.om do
				table.insert(items, { label = if b.title ~= "" then b.title else b.url, icon = "star", run = function() open(b.url, false) end })
			end
			if #items > 0 then table.insert(items, "sep") end
			for _, it in barMenu() do table.insert(items, it) end
			return items
		end, { w = 240, placement = { side = "bottom", align = "end", offset = 6 } }),
	})
end

return BM
