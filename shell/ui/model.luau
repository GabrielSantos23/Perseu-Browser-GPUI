--!nocheck
-- The browser's data and what can be done to it: tabs, folders (groups), spaces, settings, closed tabs, the player.
-- Rows read their record by id, so a change to one tab updates that row only.
local Tk = require("./tokens")
local M = {}

M.DEFAULTS = {
	placement = "sidebar", sidebar_bar = "sidebar", sidebar_side = "left", show_sidebar = true, expand_on_hover = true,
	theme = "dark", tint = "sage", seed = "", text_size = 2, window = "solid", omnibox_style = "floating",
	show_full_url = false, bookmarks_bar = "never", downloads_button = true,
	extensions_button = true, zoom = "100", reduce_motion = false, search_engine = "google", suggestions = true,
	links_open = "tab", confirm_quit = true, warn_quit = false, language = "en", tab_size = "normal", scroll_tabs = true,
	sticky_tab = true, sleep_after = "60", memory_saver = true, block_trackers = true, cookie_decline = true, https_only = true, safe_sites = true,
	save_passwords = true, dev_frames = false, show_chats = true, show_bookmarks = false, chats_open = false, reading_open = true,
	bookmarks_open = true, new_tab_button = "top", auto_hide_top = false, top_on_newtab = false, loading_bar = true,
}
M.settings = ui.state("settings_v1", M.DEFAULTS)
-- What the profile saved (settings.txt, the host's `prefs`), in each setting's own kind.
for key, default in M.DEFAULTS do
	local v = ui.shared("prefs", {}):peek()[key]
	if v ~= nil and v ~= "" then
		if type(default) == "boolean" then M.settings:set_key(key, v == "1")
		elseif type(default) == "number" then M.settings:set_key(key, tonumber(v) or default)
		else M.settings:set_key(key, v) end
	end
end
-- Show sidebar is the profile's (the host keeps it for both shells).
M.settings:set_key("show_sidebar", ui.shared("show_sidebar", true):peek())
-- So is the layout: "placement,sidebar_bar,sidebar_side", empty for the defaults.
do
	local saved = string.split(ui.shared("layout", ""):peek(), ",")
	for i, key in { "placement", "sidebar_bar", "sidebar_side" } do
		if saved[i] and saved[i] ~= "" then M.settings:set_key(key, saved[i]) end
	end
end
local KEPT = { placement = true, sidebar_bar = true, sidebar_side = true }
function M.get(key: string): any
	return M.settings:get()[key]
end
function M.peek(key: string): any
	return M.settings:peek()[key]
end
function M.set(key: string, value: any)
	M.settings:set_key(key, value)
	if key == "show_sidebar" then ui.invoke("sidebar_set", value) end
	-- Every setting the profile keeps (settings.txt, the host's `prefs`) is saved: the host reads the theme from it too.
	if KEPT[key] then ui.invoke("setting_set", key .. "=" .. tostring(value))
	elseif ui.shared("prefs", {}):peek()[key] ~= nil then
		ui.invoke("setting_set", key .. "=" .. (if value == true then "1" elseif value == false then "0" else tostring(value)))
	end
end
-- Every saved setting (the host's `prefs`, settings.rs's keys), with what was set since.
local prefs = ui.shared("prefs", {})
local prefSet = ui.state("prefs_set", {})
function M.pref(key: string): string
	local v = prefSet:get()[key]
	if v ~= nil then return v end
	return prefs:get()[key] or ""
end
function M.peekPref(key: string): string return prefSet:peek()[key] or prefs:peek()[key] or "" end
function M.setPref(key: string, value: string)
	if key == "language" then require("./l10n").lang:set(value) end
	prefSet:set_key({ key }, value)
	ui.invoke("setting_set", key .. "=" .. value)
end
function M.flip(key: string)
	M.set(key, not M.peek(key))
end
-- A setting changed in any window: this one follows, all but what is each one's own (Show sidebar).
do
	local now = ui.shared("prefs_now", {})
	ui.effect(function()
		local all = now:get()
		ui.after(0, function()
			local theme, t = false, table.clone(prefSet:peek())
			for key, v in all do
				if key ~= "show_sidebar" and v ~= (t[key] or prefs:peek()[key]) then
					t[key] = v
					if key == "language" then require("./l10n").lang:set(v) end
					if key == "bookmarks_bar" then require("./bookmarks").mode:set(v) end
				end
				local default = M.DEFAULTS[key]
				if default ~= nil and key ~= "show_sidebar" and (v ~= "" or default == "") then
					local to: any = v
					if type(default) == "boolean" then to = v == "1" elseif type(default) == "number" then to = tonumber(v) or default end
					if M.peek(key) ~= to then
						M.settings:set_key(key, to)
						if key == "text_size" then Tk.setTextScale(({ 0.92, 1, 1.08, 1.16 })[to] or 1) end
						theme = theme or key == "theme" or key == "tint" or key == "seed"
					end
				end
			end
			prefSet:set(t)
			if theme then M.applyTheme() end
		end)
	end)
end

---------- Theme ----------
local systemLight = false
-- A private window (`--private`, the host's): nothing it does is kept.
M.private = ui.shared("private", false):peek() == true
-- What it's painted from: the space in front's own theme (its `look`, "theme,tint,seed": ui/dialog.luau's space
-- editor), else the settings'. Changed anywhere, it changes there.
local LOOK = { theme = 1, tint = 2, seed = 3 }
function M.ownLook(): { string }?
	local sp = M.spaces:get()[M.space:get()]
	local own = string.split(sp and sp.look or "", ",")
	return if #own == 3 and not M.private then own else nil
end
function M.look(key: string): string
	local own = M.ownLook()
	return if own then own[LOOK[key]] else M.get(key) or ""
end
-- The one painted last, and the colour of the site in front (Settings › Appearance › Colour of the site), or "".
local looked, siteColor = "", ""
local function paletteOf(theme: string, tint: string, seed: any): (any, boolean)
	local light = theme == "light" or (theme == "system" and systemLight)
	return Tk.build(light, tint, if type(seed) == "string" and #seed == 6 then seed else nil), light
end
function M.applyTheme(instant: boolean?, ms: number?)
	-- Its own dark violet whatever the appearance (theme.rs `Palette::private`, as the host builds it).
	if M.private then
		Tk.apply(ui.shared("theme", {}):peek(), true)
		M.light:set(false)
		return
	end
	local theme, tint, seed: any = M.look("theme"), M.look("tint"), M.look("seed")
	looked = `{theme},{tint},{seed}`
	if siteColor ~= "" then
		-- Lightly: its hue, with less of its strength.
		local L, a, b = Tk.oklab(siteColor)
		seed = Tk.lch(L, math.min(math.sqrt(a * a + b * b), 0.045), math.atan2(b, a))
	end
	local pal, light = paletteOf(theme, tint, seed)
	Tk.apply(pal, instant, ms)
	M.light:set(light)
end
M.light = ui.state("theme_light", false)
-- Where a theme change's wave starts (the Appearance tray sets it); nil: the window's left edge.
M.swipeFrom = function(): { number }? return nil end
-- False when refused: no colour changes while a wave still crosses the window.
function M.setTheme(key: string, value: any): boolean
	local SW = require("./swipe")
	if SW.busy() then return false end
	local own = M.ownLook()
	if own and LOOK[key] then
		own[LOOK[key]] = value
		if key == "tint" then own[LOOK.seed] = "" end
		ui.invoke("space_edit", `{M.space:peek() - 1}|look:{table.concat(own, ",")}`)
		return true
	end
	-- The mode or a preset changing goes across the window as a wave (ui/swipe.luau, egui's swipe_theme).
	if (key == "theme" or key == "tint") and M.peek(key) ~= value then
		SW.run(function() M.setThemeNow(key, value) end, M.swipeFrom(), M.get("reduce_motion") == true)
		return true
	end
	M.setThemeNow(key, value)
	return true
end
function M.setThemeNow(key: string, value: any)
	ui.batch(function()
		M.set(key, value)
		if key == "tint" then
			M.set("seed", "")
		end
	end)
	if key == "text_size" then
		Tk.setTextScale(({ 0.92, 1, 1.08, 1.16 })[value] or 1)
	end
	M.applyTheme(key == "theme" or key == "tint")
end
function M.followSystem(light: boolean)
	systemLight = light
	if M.peek("theme") == "system" then
		M.applyTheme()
	end
end
-- The host's look at Windows' app mode.
ui.effect(function()
	local light = ui.shared("system_light", false):get() == true
	ui.after(0, function() M.followSystem(light) end)
end)

---------- Placement ----------
function M.placement(): string
	return M.get("placement")
end
-- navbar/model.luau `M.horizontal`: tabs along the top.
function M.horizontal(): boolean
	local p = M.get("placement")
	return p == "compact" or p == "docked"
end
-- What holds the screen (the host's): "window" (F11: the pages have all of it, the sidebar and the top bar wait at its
-- edges as hidden ones do), "page" (a video's fullscreen button) or "".
M.fullscreen = ui.shared("fullscreen", "")
function M.filling(): boolean return M.fullscreen:get() == "window" end
function M.collapsed(): boolean
	return M.filling() or M.horizontal() or not M.get("show_sidebar")
end
function M.nested(): boolean
	return M.get("placement") == "sidebar" and M.get("sidebar_bar") == "page"
end
function M.right(): boolean
	return M.get("placement") == "sidebar" and M.get("sidebar_side") == "right"
end
-- A layout change fades the window's chrome back in (features/launch relayout; estimated 320 ms).
-- perseus: as the egui shell's relayout.rs: the chrome fades out (200 ms), then the layout changes and app.luau moves
-- the page's card (420 ms) and brings the chrome back.
M.relayout = ui.state("relayout", 0)
M.chrome = ui.state("relayout_chrome", 1)
-- relayout.rs's way back in: ms since the page's card settled (-1: none under way, all shown). Each part comes in
-- by where it sits: down the sidebar row by row, along the strip tab by tab, the bars with the first.
M.reveal = ui.state("relayout_reveal", -1)
local REVEAL_OUT = Tk.bezier(0.2, 0, 0, 1)
local function stepOf(along: number, pitch: number, steps: number): number
	return math.min(math.floor(math.max(along, 0) / pitch), steps - 1)
end
-- An opacity for the part `get()` gives (an element, once mounted): "side" by its top, "strip" by its left.
function M.revealed(kind: string, get: () -> any): () -> number
	return function()
		local ms = M.reveal:get()
		if ms < 0 then return 1 end
		local el = get()
		local delay, len
		if kind == "strip" then
			delay, len = 20 + stepOf((el and el.x or 0) - 60, 110, 40) * 64, 528
		else
			delay, len = 40 + stepOf((el and el.y or 0) - 36, 32, 64) * 56, 512
		end
		return REVEAL_OUT((ms - delay) / len)
	end
end
-- `child` in a box that comes in as a sidebar row.
function M.revealRow(child: any): any
	local el: any = nil
	return ui.div { w_full = true, shrink = 0, on_mount = function(e) el = e end,
		opacity = M.revealed("side", function() return el end), child }
end
function M.setPlacement(key: string, value: any)
	if M.peek(key) == value then
		return
	end
	if M.get("reduce_motion") then
		M.set(key, value)
		return
	end
	anime.animate(M.chrome, { value = 0, duration = 200, ease = Tk.ease.exit })
	ui.after(200, function()
		M.set(key, value)
		M.relayout:set(M.relayout:peek() + 1)
	end)
end

---------- Tabs ----------
-- The tabs, spaces and the tab in front are the host's (src/bridge.rs, saved in the profile as the egui shell's):
-- `ui.shared("model")` mirrors them here in ask's shape, and every change goes to a host action. Folders (groups)
-- stay here, unsaved, until the host keeps them.
local groupOf = ui.state("tab_groups", {} :: { [string]: number }) -- a tab's id as text: a state's keys can't be numbers
type Tab = { id: number, title: string, host: string, fav: string, pinned: boolean, group: number?, asleep: boolean,
	audio: boolean, kind: string, space: number, url: string }
local host_model = ui.shared("model", { tabs = {}, spaces = {}, space = 0, active = 0 })
-- A site's stand-in colour, the same for a host every time (ask's `fav`).
local FAVS = { "E9A696", "A8BFC4", "E5CB89", "A7B0EF", "BDC9AB", "E6B887", "C9A6D3" }
local function fav_of(host: string): string
	local h = 0
	for i = 1, #host do h = (h * 31 + string.byte(host, i)) % 1000003 end
	return FAVS[h % #FAVS + 1]
end
local function host_of(url: string): string
	return (url:gsub("^%a+://", ""):gsub("/.*$", ""):gsub("^www%.", ""))
end
-- The shell's own pages (`perseus://<name>`): their tab's title and icon.
M.OWN = { settings = { "Settings", "settings" }, history = { "History", "history" }, extensions = { "Extensions", "puzzle" }, highlights = { "Highlights", "highlighter" }, agent = { "New chat", "sparkles" } }
-- Sites count what's new in their title (YouTube, WhatsApp, X: "(3) …"; Gmail: "Inbox (3) - …"); Slack and Discord mark it with a sign.
local function counts(title: string, host: string): boolean
	return title:match("^%(%d+%+?%)") ~= nil or title:match("^•") ~= nil or (host == "mail.google.com" and title:match("%(%d[%d.,]*%)") ~= nil)
end
-- A chat on a page of its own (`perseus://agent/<its id>`, ui/agent.luau) is called as the chat is.
local assistant = ui.shared("assistant", {})
local function chatTitle(url: string): string?
	local id = url:match("^perseus://agent/(%x+)")
	for _, ch in if id then assistant:get().chats or {} else {} do if ch.id == id then return ch.title end end
	return nil
end
M.tabs = ui.computed(function()
	local out = {}
	for _, t in host_model:get().tabs do
		local host = host_of(t.url or "")
		local name = (t.url or ""):match("^perseus://(%a+)")
		local own = name and M.OWN[name]
		table.insert(out, { id = t.id, title = if own then chatTitle(t.url) or own[1] elseif t.title ~= "" and t.url ~= "" then t.title else "New tab", host = host,
			fav = fav_of(host), pinned = t.pinned, asleep = t.asleep, audio = t.audio or false, muted = t.muted, loading = t.loading,
			kind = if (t.url or "") == "" then "newtab" elseif own then name else "web", icon = t.icon or 0, snap = t.snap or 0, space = t.space + 1, url = t.url, chat = t.chat == true, news = t.news == true or counts(t.title or "", host),
			group = groupOf:get()[tostring(t.id)] })
	end
	return out
end)
M.spaces = ui.computed(function()
	local out = {}
	for _, sp in host_model:get().spaces do table.insert(out, { name = sp.name, icon = sp.icon, color = sp.color or 0, own = sp.own == true, look = sp.look or "" }) end
	return out
end)
M.space = ui.computed(function() return host_model:get().space + 1 end)
-- A space's theme changed: the theme's wave takes it across the window. Into another space, the colours of one turn
-- into the other's as its tabs slide in.
local lookedIn = 0
ui.effect(function()
	local space = M.space:get()
	local now = `{M.look("theme")},{M.look("tint")},{M.look("seed")}`
	ui.after(0, function()
		local moved = lookedIn ~= 0 and lookedIn ~= space
		lookedIn = space
		if looked == "" or looked == now or M.private then return end
		if moved then M.applyTheme(M.peek("reduce_motion") == true, 480) return end
		local SW = require("./swipe")
		-- A colour picked along the picker is eased into, as it always is.
		if SW.busy() or looked:match("^.*,") == now:match("^.*,") then M.applyTheme()
		else SW.run(function() M.applyTheme(true) end, M.swipeFrom(), M.peek("reduce_motion") == true) end
	end)
end)
ui.effect(function()
	M.space:get()
	ui.window.release_frames()
end)
M.active = ui.computed(function() return host_model:get().active end)
M.groups = ui.state("groups_v1", {})
-- The tabs closed last, newest first: what Reopen closed tab and Recently closed can bring back.
M.closed = ui.computed(function() return host_model:get().closed or {} end)
M.nextId = 200
M.route = ui.state("settings_route", "appearance")
M.toastSeq = 0

function M.tab(id: number?): Tab?
	if not id then return nil end
	for _, t in M.tabs:get() do
		if t.id == id then return t end
	end
	return nil
end
function M.activeTab(): Tab?
	return M.tab(M.active:get())
end
-- Settings › Show it on a new tab: the hidden top bar held out, whole, over a new tab (ui/app.luau, ui/bar.luau).
function M.topPinned(): boolean
	local p, tb = M.get("placement"), M.activeTab()
	return M.get("auto_hide_top") == true and M.get("top_on_newtab") == true
		and (p == "docked" or p == "compact" or M.nested()) and (tb == nil or tb.kind == "newtab")
end
function M.listed(): { Tab }
	local out, sp = {}, M.space:get()
	-- A conversation with an AI lives in the Chats folder while it shows (main.rs `in_chats`).
	local chats = M.get("show_chats") == true and M.get("placement") == "sidebar"
	for _, t in M.tabs:get() do
		if not t.pinned and t.space == sp and not (chats and t.chat) then table.insert(out, t) end
	end
	return out
end
function M.pins(): { Tab }
	local out = {}
	-- Settings › Spaces › Pinned tabs in every space; off, each space shows the pins made in it.
	local everywhere, sp = M.pref("pins_everywhere") ~= "0", M.space:get()
	for _, t in M.tabs:get() do
		if t.pinned and (everywhere or t.space == sp) then table.insert(out, t) end
	end
	return out
end
function M.group(id: number): any
	for _, g in M.groups:get() do
		if g.id == id then return g end
	end
	return nil
end
-- The fields the host keeps go to it; a folder stays here.
function M.update(id: number, fields: { [string]: any })
	if fields.space then ui.invoke("tab_move", id .. "," .. (fields.space - 1)) end
	if fields.group ~= nil or fields.pinned ~= nil then
		local g = table.clone(groupOf:peek())
		g[tostring(id)] = fields.group
		groupOf:set(g)
	end
end

M.toastText = ui.state("toast_text", "")
-- A short notice, a small pill at the window's bottom middle (ui/app.luau shows it, as Ask's toasts look); `corner`
-- "top" hangs it from the top right instead, under the bar (a link copied, a link opened behind).
M.notice = ui.state("notice", { n = 0, text = "" })
-- `action` is a button at its end, `{ label, run }`: it stays longer then, for the press. `widest` is a text as wide as it
-- gets, for one that changes while it shows (the zoom's percent): its window keeps its size.
function M.toast(text: string, icon: string?, corner: string?, action: any?, widest: string?)
	local n = M.notice:peek().n + 1
	M.noticeRun = action and action.run
	M.notice:set({ n = n, text = text, icon = icon, corner = corner, action = action and action.label, widest = widest })
	ui.after(if action then 6000 else 2600, function() if M.notice:peek().n == n then M.notice:set({ n = n, text = "" }) end end)
end
-- The same pill with no icon while something is under the pointer (a bookmark's address); `nil` takes it away.
function M.hint(text: string?)
	local n = M.notice:peek().n + 1
	M.notice:set({ n = n, text = text or "", icon = "" })
end

function M.activate(id: number) ui.invoke("tab_select", id) end
function M.newTab(after: number?)
	ui.invoke("tab_new")
	return M.active:peek()
end
-- Closed with a way back: the notice's Undo (Settings › Tabs, off at first) opens them where they were (a new tab holds nothing to bring back).
-- Each tab's row, while it shows (ui/dissolve.luau).
M.rowOf = {} :: { [number]: any }
function M.closeTabs(ids: { number })
	local back, front = {}, M.active:peek()
	for _, id in ids do
		local t = M.tab(id)
		if t and t.url ~= "" then table.insert(back, id) end
		-- Many at once just go. Before the list hears of it: the row's place waits for the dots.
		if t and #ids <= 8 then require("./dissolve").close(t, M.rowOf[id]) end
		ui.invoke("tab_close", id)
		M.rowOf[id] = nil
	end
	if #back == 0 or M.pref("close_notice") ~= "1" then return end
	M.toast(if #back == 1 then "Tab closed" else require("./l10n").f("{} tabs closed", (#back)), nil, nil, { label = "Undo", run = function()
		-- Each comes in front as it opens: the one in front before them all does again, if it was one of them.
		local stay = if table.find(back, front) then front else M.active:peek()
		for i = #back, 1, -1 do ui.invoke("tab_reopen", back[i]) end
		M.activate(stay)
	end })
end
function M.close(id: number) M.closeTabs({ id }) end
function M.reopen() ui.invoke("tab_reopen") end
function M.duplicate(id: number) ui.invoke("tab_duplicate", id) end
function M.pin(id: number, on: boolean)
	local t = M.tab(id)
	if t and t.pinned ~= on then ui.invoke("tab_pin", `{id},{if on then 1 else 0}`) end
end
function M.tabCount(): number return #ui.shared("model", { tabs = {} }):peek().tabs end
-- What a drag carries, as the id of a tab of this window: a list row's (ui/tabdrag.luau, `{ tab = 12 }`) or a pin's
-- (`{ pin = 12 }`). `foreign`: of another window's.
local function dragId(p: any): number?
	return if type(p) == "table" then p.pin or p.tab else nil
end
function M.dragged(p: any): number?
	local id = dragId(p)
	return if id and M.tab(id) then id else nil
end
function M.foreign(p: any): number?
	local id = dragId(p)
	return if id and not M.tab(id) then id else nil
end
-- perseus: the egui shell's drags: a tab dropped among the pins pins it, a pin dropped in the list unpins it.
function M.pinDrop(over: any): any
	return {
		drop_when = function(p) local id = M.dragged(p) return id ~= nil and not p.pin end,
		on_drag_over = function() over:set(true) end,
		on_drag_leave = function() over:set(false) end,
		on_drop = function(p) over:set(false) local id = M.dragged(p) if id then M.pin(id, true) end end,
	}
end
function M.unpinDrop(over: any): any
	return {
		drop_when = function(p) return M.dragged(p) ~= nil and p.pin ~= nil end,
		on_drag_over = function() over:set(true) end,
		on_drag_leave = function() over:set(false) end,
		on_drop = function(p) over:set(false) M.pin(p.pin, false) end,
	}
end
-- A drag in a list: `id` takes `target`'s place.
function M.place(id: number, target: number) ui.invoke("tab_place", `{id},{target}`) end
-- A drop beside `target`: before it, or after.
function M.placeBeside(id: number, target: number, after: boolean) ui.invoke("tab_beside", `{id},{target},{if after then 1 else 0}`) end
function M.mute(id: number) ui.invoke("tab_mute", id) end
-- Tabs put away (the host's `archived`, newest first): the sidebar's Archive sends them there.
M.archived = ui.shared("archived", {})
-- The sidebar's Archive: every tab below the line (this space's, not pinned) put away, once it's asked.
function M.archiveBelow()
	local ids = {}
	for _, tb in M.listed() do table.insert(ids, tb.id) end
	if #ids == 0 then M.toast("No tabs below the line", "archive") return end
	require("./dialog").ask { icon = "archive", title = if #ids == 1 then "Archive 1 tab?" else require("./l10n").f("Archive {} tabs?", (#ids)),
		text = "Every tab below the line closes. They wait in Archived tabs, in the sidebar's menu, to open again.",
		confirm = "Archive", run = function()
			for _, id in ids do ui.invoke("tab_archive", id) end
			M.toast(if #ids == 1 then "1 tab archived" else `{#ids} tabs archived`, "archive")
		end }
end
-- Recently closed, as a menu's rows: each comes back where it was.
function M.closedItems(): { any }
	local out = {}
	for _, t in M.closed:peek() do
		table.insert(out, { label = t.title, icon = "rotate-ccw", run = function() ui.invoke("tab_reopen", t.id) end })
	end
	return if #out > 0 then out else { { header = "No closed tabs yet" } }
end
-- The page's zoom changed: what it came to, with Reset while it isn't the default.
function M.zoomed(percent: number, changed: boolean)
	M.toast(`{percent}%`, "search", "top", if changed then { label = "Reset", run = function() ui.invoke("page_zoom", 0) end } else nil, "500%")
end
-- Archived tabs, as a menu's rows: each opens again in a new tab.
function M.archivedItems(): { any }
	local out = {}
	for i, a in M.archived:peek() do
		if i > 15 then break end
		table.insert(out, { label = if a.title ~= "" then a.title else a.url, icon = "archive", run = function() ui.invoke("tab_open", a.url) end })
	end
	return if #out > 0 then out else { { header = "No archived tabs yet" } }
end
function M.sleep(id: number) ui.invoke("tab_sleep", id) end
-- A middle click on a tab: a pin unloads (it keeps its place), any other tab closes.
function M.middle(id: number)
	local tb = M.tab(id)
	if tb and tb.pinned then
		M.sleep(id)
		M.toast("Tab unloaded", "moon")
	else
		M.close(id)
	end
end
function M.sleepOthers(id: number) ui.invoke("tab_sleep_others", id) end
function M.closeWhere(id: number, which: string)
	local list, at = M.listed(), 0
	for i, t in list do
		if t.id == id then at = i end
	end
	local ids = {}
	for i, t in list do
		if (which == "others" and t.id ~= id) or (which == "below" and i > at) or (which == "above" and i < at)
			or (which == "loose" and t.group == nil) then
			table.insert(ids, t.id)
		end
	end
	M.closeTabs(ids)
	return #ids
end
-- This space's loose tabs of one site put in a folder named for it, where there's more than one.
function M.groupBySite()
	local sites, order = {}, {}
	for _, tb in M.listed() do
		if tb.kind == "web" and tb.group == nil and not require("./split").has(tb.id) then
			if not sites[tb.host] then sites[tb.host] = {} table.insert(order, tb.host) end
			table.insert(sites[tb.host], tb.id)
		end
	end
	local made = 0
	ui.batch(function()
		for _, site in order do
			local gid
			for _, g in M.groups:peek() do if g.space == M.space:peek() and g.name == site then gid = g.id end end
			if gid or #sites[site] > 1 then
				gid = gid or M.addGroup(site)
				for _, id in sites[site] do M.update(id, { group = gid }) end
				made += 1
			end
		end
	end)
	if made == 0 then M.toast("No two tabs are from the same site", "folder") end
end
-- Tabs open on the same address in this space: one stays, the one in front if it's among them, else a pin, else the first.
function M.closeDuplicates()
	local stays, ids = {}, {}
	local function rank(tb: Tab): number return if tb.id == M.active:peek() then 2 elseif tb.pinned then 1 else 0 end
	for _, tb in M.tabs:peek() do
		if tb.kind == "web" and tb.space == M.space:peek() then
			local other = stays[tb.url]
			if not other then stays[tb.url] = tb
			elseif rank(tb) > rank(other) then stays[tb.url] = tb table.insert(ids, other.id)
			else table.insert(ids, tb.id) end
		end
	end
	if #ids == 0 then M.toast("No repeated tabs") else M.closeTabs(ids) end
end
-- Tabs away until later (src/snooze.rs), the soonest first, as a menu's rows: each opens now.
M.snoozed = ui.shared("snoozed", {})
function M.snoozedItems(): { any }
	local out = {}
	for _, s in M.snoozed:peek() do
		table.insert(out, { label = if s.title ~= "" then s.title else s.url, icon = "clock", note = s.at, run = function() ui.invoke("snooze_open", s.url) end })
	end
	return if #out > 0 then out else { { header = "No snoozed tabs" } }
end
function M.snoozeItems(id: number): { any }
	local out = {}
	for _, w in { { "hour", "In 1 hour" }, { "evening", if tonumber(os.date("%H")) < 18 then "This evening" else "Tomorrow evening" }, { "tomorrow", "Tomorrow morning" }, { "monday", "Next Monday" } } do
		table.insert(out, { label = w[2], icon = "clock", run = function() ui.invoke("tab_snooze", `{id},{w[1]}`) end })
	end
	return out
end
-- Focus mode (src/focus.rs): the time it ends ("15:40"), "" while it's off.
M.focus = ui.shared("focus", { at = "" })
function M.focusItems(): { any }
	local at = M.focus:peek().at or ""
	local out = {}
	if at ~= "" then table.insert(out, { label = "End focus mode", icon = "target", keys = at, run = function() ui.invoke("focus", 0) M.toast("Focus mode is over", "target") end })
	else
		for _, w in { { 25, "For 25 minutes" }, { 60, "For 1 hour" }, { 120, "For 2 hours" } } do
			table.insert(out, { label = w[2], icon = "target", run = function() ui.invoke("focus", w[1]) M.toast("Focus mode is on", "target") end })
		end
	end
	table.insert(out, "sep")
	table.insert(out, { label = "Choose sites…", icon = "settings", run = function() M.openSettings("tidy_tabs") end })
	return out
end
function M.toggleGroup(gid: number)
	local i = M.groups:index_of("id", gid)
	if i then M.groups:set_key({ i, "open" }, not M.groups:peek()[i].open) end
end
function M.addGroup(name: string): number
	M.nextId += 1
	local gid = 1000 + M.nextId
	M.groups:push({ id = gid, name = name, color = (#M.groups:peek() + 1) % 8 + 1, open = true, space = M.space:peek() })
	return gid
end
function M.newGroup(id: number) M.update(id, { group = M.addGroup("New group") }) end
function M.newFolder()
	M.newGroup(M.newTab())
end
function M.foldAll(open: boolean)
	ui.batch(function()
		for i, g in M.groups:peek() do
			if g.space == M.space:peek() then M.groups:set_key({ i, "open" }, open) end
		end
		M.set("chats_open", open)
	end)
end
M.swipe = ui.state("space_swipe", 0)
function M.switchSpace(i: number)
	if i == M.space:peek() or i > #M.spaces:peek() then return end
	local dir = if i > M.space:peek() then 1 else -1
	-- The old space's list would slip aside for a frame before the new one's comes: what shows waits for it.
	ui.window.hold_frames(120)
	ui.invoke("space_select", i - 1)
	-- The list swipes in from the side it came from (sidebar/init.luau SWIPE 28).
	if M.peek("reduce_motion") then M.swipe:set(0) return end
	M.swipe:set(28 * dir)
	anime.animate(M.swipe, { value = 0, duration = 300, ease = Tk.ease.out })
end
-- Two fingers sideways over the tabs (or Shift and the wheel) pull the next space in: the tabs and the colours follow
-- the fingers, and past half way, or all of it, it's gone to; let go before, everything comes back.
local PULL = 180
local pulled, pulling, rest = 0, nil :: any, nil :: any
function M.slide(dx: number)
	if rest then rest() end
	local function letGo()
		rest = nil
		local p = pulling
		pulled, pulling = 0, nil
		if not p or p.gone then return end
		if p.to and math.abs(p.k) >= 0.5 then M.switchSpace(p.to) return end
		anime.animate(M.swipe, { value = 0, duration = 200, ease = Tk.ease.out })
		if p.to then M.applyTheme() end
	end
	rest = ui.after(140, letGo)
	-- Gone already: what's left of the fingers' push isn't another space.
	if pulling and pulling.gone then return end
	pulled += dx
	local dir = if pulled > 0 then 1 else -1
	if not pulling or pulling.dir ~= dir then
		if require("./swipe").busy() then return end
		local to: number? = M.space:peek() + dir
		if not M.spaces:peek()[to] then to = nil end
		local own = to and string.split(M.spaces:peek()[to].look, ",") or {}
		local theirs = if #own == 3 then own else { M.peek("theme"), M.peek("tint"), M.peek("seed") }
		pulling = { dir = dir, to = to, k = 0, from = if pulling then pulling.from else Tk.palette(), look = table.concat(theirs, ","), pal = (paletteOf(theirs[1], theirs[2], theirs[3])) }
	end
	-- With no space that way, it gives a little and no more.
	local k = math.clamp(pulled / PULL, -1, 1) * (if pulling.to then 1 else 0.25)
	pulling.k = k
	M.swipe:set(-28 * k)
	if pulling.to and not M.private and pulling.look ~= looked then Tk.blend(pulling.from, pulling.pal, math.abs(k)) end
	if pulling.to and math.abs(k) >= 1 then
		pulling.gone = true
		M.switchSpace(pulling.to)
	end
end
-- New space: named in a dialog first.
function M.addSpace()
	require("./dialog").ask { icon = "layout-grid", title = "New space", text = "Spaces keep their own tabs.", value = "", confirm = "Create",
		run = function(v: string) ui.invoke("space_new", v) end }
end
-- Settings (ui/settings.luau) on `route` ("general", "appearance"…): a card over the window, the pages stepped
-- aside behind a picture of it (as a dialog's).
M.settingsRoute = ui.state("settings_route", "general")
M.settingsOpen = ui.state("settings_open", false)
-- Chats › New chat: a new conversation on the AI site last talked to (the newest saved chat's), ChatGPT before any.
function M.newChat()
	local chats = ui.shared("chats", {}):peek()
	local last = chats[#chats]
	ui.invoke("tab_open", if last then (last.url:match("^https?://[^/]+") or "https://chatgpt.com") .. "/" else "https://chatgpt.com/")
end
-- Send feedback (feedback.rs): the words and their kind go to a new issue on the project's GitHub, in a tab.
function M.feedback(kind: string?, text: string?) require("./feedback").open(kind, text) end
function M.openOwn(name: string) ui.invoke("own_open", name) end
function M.openSettings(route: string?)
	if route then M.settingsRoute:set(route) end
	if M.settingsOpen:peek() then return end
	ui.invoke("window_focus")
	ui.invoke("window_shot", "settings_shot")
	ui.invoke("modal_cover", true)
	M.settingsOpen:set(true)
end
function M.closeSettings()
	if not M.settingsOpen:peek() then return end
	M.settingsOpen:set(false)
	ui.invoke("modal_cover", false)
	ui.invoke("page_focus")
end
function M.navigate(q: string)
	q = q:gsub("^%s+", ""):gsub("%s+$", "")
	if q ~= "" then ui.invoke("page_open", q) end
end
-- The page in front, as the host reads it from CEF (url, title, loading, back, forward).
M.page = ui.shared("page", { url = "", title = "", loading = false, back = false, forward = false, lang = "", article = false, translated = "" })
-- One still loading has no icon yet: the colour of the page before stays till it has.
ui.effect(function()
	local pg = M.page:get()
	local color = if M.pref("site_color") == "1" and not M.private then pg.color or "" else ""
	if color == siteColor or (pg.loading and color == "" and M.pref("site_color") == "1") then return end
	siteColor = color
	ui.after(0, function() M.applyTheme() end)
end)
M.spin = ui.state("reload_spin", 0)
-- Reload, or while the page loads, stop it (the reload button turns into an X).
function M.reloadOrStop()
	if M.page:peek().loading then ui.invoke("page_stop") else M.reload() end
end
function M.reload()
	M.spin:set(M.spin:peek() + 360)
	ui.invoke("page_reload")
end
-- Reader mode (src/page_scripts/reader.js): the article alone, in the shell's colours; again, the page comes back.
function M.inPage(): boolean
	local tb = M.activeTab()
	if tb == nil or tb.kind ~= "web" then M.toast("This page is part of the browser") return false end
	if require("./edge").active() then M.toast("Not available on this site") return false end
	return true
end
-- `listen`: read aloud too, or paused if it is.
function M.reader(listen: boolean?)
	if not M.inPage() then return end
	local function c(name: string): string return Tk.live(name) end
	local now, pg = require("./l10n").now, M.page:peek()
	ui.invoke("page_reader", ui.json.encode({ page = c("page"), text = c("text"), muted = c("text_tertiary"), line = c("line_strong"),
		raised = c("raised"), hover = c("selected"), close = now("Close reader"), play = now("Listen"), pause = now("Pause"), resume = now("Resume"), pace = now("Reading speed"),
		listen = listen == true, lang = if pg.translated == "done" then M.translateTo() else pg.lang }))
end
-- The whole page's picture, saved to Downloads (src/full_page.rs).
function M.captureWhole()
	if not M.inPage() then return end
	M.toast("Capturing the whole page…", "camera")
	ui.invoke("page_capture")
end
-- Translation (src/page_scripts/translate.js). Settings › Translation: the usual language to turn pages into, and each
-- language's own choice: { [code] = another code, or "never" }.
function M.translateTo(): string
	local to = M.pref("translate_to")
	return if to ~= "" then to elseif require("./l10n").lang:get() == "pt" then "pt" else "en"
end
function M.translateRules(): { [string]: string }
	local out = {}
	for from, to in M.pref("translate_langs"):gmatch("([%a-]+)>([%a-]+)") do out[from] = to end
	return out
end
function M.setTranslateRule(from: string, to: string?)
	local rules, list = M.translateRules(), {}
	rules[from] = to
	for f, into in rules do table.insert(list, f .. ">" .. into) end
	table.sort(list)
	M.setPref("translate_langs", table.concat(list, " "))
end
-- What the panel was told of one page: that it's in another language than it seems, or wanted in another.
M.translatePick = ui.state("translate_pick", { url = "", from = "", to = "" })
-- The page in front: the language it's in and the one it goes into; and whether translating it is worth offering.
function M.translation(): (string, string, boolean)
	local pg, pick = M.page:get(), M.translatePick:get()
	if pick.url ~= pg.url then pick = { from = "", to = "" } end
	local from = if pick.from ~= "" then pick.from else pg.lang or ""
	local rule = M.translateRules()[from]
	local to = if pick.to ~= "" then pick.to elseif rule and rule ~= "never" then rule else M.translateTo()
	local offered = M.pref("translate") == "1" and from ~= "" and not require("./edge").active()
		and ((pg.translated or "") ~= "" or (from ~= to and rule ~= "never" and (rule ~= nil or M.pref("translate_others") == "1")
			and require("./langs").known(from)))
	return from, to, offered
end
function M.translateAs(from: string, to: string)
	M.translatePick:set({ url = M.page:peek().url, from = from, to = to })
	ui.invoke("page_translate", `{from}>{to}`)
end
-- From a menu or its key: translates the page, or puts its own words back.
function M.translate()
	if M.pref("translate") ~= "1" then M.toast("Translation is off in Settings", "languages") return end
	if not M.inPage() then return end
	local from, to = M.translation()
	ui.invoke("page_translate", if (M.page:peek().translated or "") ~= "" then "" else `{from}>{to}`)
end
-- What those two say back.
local NOTES = {
	["no-article"] = "No article found on this page", ["listen-failed"] = "Couldn't read this page aloud", ["no-voice"] = "Windows has no voice for this language", translating = "Translating…", ["translate-download"] = "Getting this language ready…",
	["translate-undone"] = "Showing the original", ["translate-same"] = "This page is already in your language",
	["translate-unsupported"] = "Perseus can't translate this page", ["translate-unknown"] = "Couldn't tell which language this page is in",
	["translate-failed"] = "Couldn't translate this page",
	["ask-text="] = "There's no text on this page to ask about", ["ask-ready"] = "Read it over, then press Enter to send",
	["ask-failed"] = "Couldn't find the message box. Sign in to the assistant, then ask about the page again",
}
function M.noted(what: string)
	-- The translation's panel says how it goes itself.
	if require("./bar").pop:peek():find("^translate:") and (what:find("^translating") or what:find("^translated") or what == "translate-download" or what == "translate-undone") then return end
	if what == "translated" then M.toast("Page translated", nil, nil, { label = "Show original", run = M.translate })
	elseif NOTES[what] then M.toast(NOTES[what], if what:find("^translate") and what ~= "translate-undone" or what == "translating" then "languages" elseif what == "no-article" then "book-open" else nil) end
end

-- The connection of the page in front: "secure" (https with a good certificate), "open", or "local" for a page that
-- came from this computer.
function M.connection(): string
	local tb = M.activeTab()
	local url = if tb and tb.kind == "web" then tb.url else ""
	if url:find("^http:") then return "open" elseif not url:find("^https:") then return "local" end
	return if M.page:get().secure then "secure" else "open"
end

---------- Overlays the shell opens ----------
M.quitOpen = ui.state("quit_open", false)
M.spaceOpen = ui.state("space_dialog_open", false)
M.omniOpen = ui.state("omni_open", false)
-- Quitting (Settings › General › Quitting). The tabs come back at the next start (the session is saved as it goes),
-- so what would be lost is downloads still going. Confirm: a dialog says so; else Warn: a second quit within 2 s
-- does it; else at once. Downloads going ask whatever the settings say.
local warnedAt = 0
function M.askQuit()
	local going = 0
	for _, d in ui.shared("downloads", {}):peek() do if d.state == "going" then going += 1 end end
	if M.pref("confirm_quit") ~= "0" or going > 0 then
		local L = require("./l10n")
		require("./dialog").ask { icon = "power", title = "Quit Perseus?",
			text = if going == 1 then "A download is still going and would stop."
				elseif going > 1 then L.f("{} downloads are still going and would stop.", going)
				else "Your tabs come back when you open Perseus again.",
			confirm = "Quit", run = function() ui.invoke("quit") end }
		return
	end
	if M.pref("warn_quit") == "1" and os.time() - warnedAt >= 2 then
		warnedAt = os.time()
		M.toast("Quit again to close Perseus")
		return
	end
	ui.invoke("quit")
end
-- The window's close button: while others are open it closes this one alone, else it quits.
function M.closeWindow()
	if ui.shared("windows", 1):peek() > 1 then ui.invoke("window_close") else M.askQuit() end
end

---------- The player (new: not in the original) ----------
M.TRACKS = { { "Morning Light", "Focus mix", 214 }, { "Slow Tide", "Focus mix", 187 }, { "Paper Planes", "Focus mix", 243 } }
M.player = ui.state("player", { playing = true, pos = 71, track = 1 })

---------- Keyboard shortcuts ----------
-- Every command a key runs (ui/app.luau runs them): id, name, group, its keys by default. Settings › Keyboard
-- shortcuts gives one other keys, kept in `keymap` as "id=keys keys" lines ("id=" for none).
M.SHORTCUTS = {
	{ "new_tab", "New tab", "Tabs", { "ctrl+t" } }, { "close_tab", "Close tab", "Tabs", { "ctrl+w" } },
	{ "reopen_tab", "Reopen closed tab", "Tabs", { "ctrl+shift+t" } }, { "next_tab", "Next tab", "Tabs", { "ctrl+tab" } },
	{ "prev_tab", "Previous tab", "Tabs", { "ctrl+shift+tab" } }, { "reload", "Reload", "Tabs", { "ctrl+r", "f5" } },
	{ "bookmark", "Bookmark this tab", "Tabs", { "ctrl+d" } }, { "copy_link", "Copy page link", "Tabs", { "ctrl+shift+c", "ctrl+shift+s" } },
	{ "overview", "All tabs", "Tabs", { "ctrl+shift+a", "ctrl+shift+k" } }, { "bookmarks_bar", "Show bookmarks bar", "Tabs", { "ctrl+shift+b" } },
	{ "mute_tab", "Mute or unmute tab", "Tabs", { "ctrl+m" } }, { "duplicate_tab", "Duplicate tab", "Tabs", {} },
	{ "pin_tab", "Pin or unpin tab", "Tabs", {} }, { "close_others", "Close other tabs", "Tabs", {} },
	{ "find", "Find in page", "Page", { "ctrl+f" } }, { "zoom_in", "Zoom in", "Page", { "ctrl+=" } },
	{ "zoom_out", "Zoom out", "Page", { "ctrl+-" } }, { "zoom_reset", "Actual size", "Page", { "ctrl+0" } },
	{ "print", "Print", "Page", { "ctrl+p" } }, { "source", "View page source", "Page", { "ctrl+u" } },
	{ "devtools", "Developer tools", "Page", { "f12", "ctrl+shift+i", "ctrl+i" } },
	{ "reader", "Reader mode", "Page", { "f9" } }, { "listen", "Listen to this page", "Page", {} },
	{ "capture", "Capture the whole page", "Page", {} }, { "translate", "Translate page", "Page", {} },
	{ "ask_page", "Ask about this page", "Page", {} },
	{ "assistant", "Open or close the assistant", "Assistant", { "ctrl+e" } }, { "assistant_new", "New chat with the assistant", "Assistant", {} },
	{ "model_menu", "Assistant's model", "Assistant", { "ctrl+shift+e" } },
	{ "loadout_1", "Loadout 1", "Assistant", { "ctrl+shift+1" } }, { "loadout_2", "Loadout 2", "Assistant", { "ctrl+shift+2" } },
	{ "loadout_3", "Loadout 3", "Assistant", { "ctrl+shift+3" } }, { "loadout_4", "Loadout 4", "Assistant", { "ctrl+shift+4" } },
	{ "highlights", "Highlights", "Page", {} },
	{ "pick_color", "Pick a colour from the page", "Page", {} },
	{ "group_tabs", "Group tabs by site", "Tabs", {} }, { "close_duplicates", "Close repeated tabs", "Tabs", {} },
	{ "pip", "Picture in picture", "Page", { "ctrl+shift+p" } },
	{ "fullscreen", "Full screen", "Window", { "f11" } }, { "sidebar", "Toggle sidebar", "Window", { "ctrl+s" } }, { "address", "Open the address", "Window", { "ctrl+l" } },
	{ "command", "Command menu", "Window", { "ctrl+k" } }, { "settings", "Settings", "Window", { "ctrl+," } },
	{ "history", "History", "Window", { "ctrl+h", "ctrl+y" } }, { "downloads_panel", "Downloads", "Window", { "ctrl+j" } },
	{ "downloads", "Downloads folder", "Window", { "ctrl+shift+y" } },
	{ "new_window", "New window", "Window", { "ctrl+n" } },
	{ "private", "New private window", "Window", { "ctrl+shift+n" } }, { "quit", "Quit", "Window", { "ctrl+shift+q" } },
}
local function keymap(): { [string]: { string } }
	local out = {}
	for line in M.pref("keymap"):gmatch("[^\n]+") do
		local id, keys = line:match("^([%w_]+)=(.*)$")
		if id then out[id] = string.split(keys, " ") end
	end
	return out
end
-- A command's keys now (none: an empty list).
function M.keysOf(id: string): { string }
	local mine = keymap()[id]
	if mine then
		local out = {}
		for _, k in mine do if k ~= "" then table.insert(out, k) end end
		return out
	end
	for _, s in M.SHORTCUTS do if s[1] == id then return s[4] end end
	return {}
end
-- Gives `id` the keys `keys` (nil: back to its own), taking them from any other command that had them.
function M.setKeys(id: string, keys: string?)
	local map = keymap()
	if keys then
		for _, s in M.SHORTCUTS do
			if s[1] ~= id then
				local mine, kept = M.keysOf(s[1]), {}
				for _, k in mine do if k ~= keys then table.insert(kept, k) end end
				if #kept ~= #mine then map[s[1]] = kept end
			end
		end
		map[id] = { keys }
	else
		map[id] = nil
	end
	local lines = {}
	for _, s in M.SHORTCUTS do
		if map[s[1]] then table.insert(lines, s[1] .. "=" .. table.concat(map[s[1]], " ")) end
	end
	M.setPref("keymap", table.concat(lines, "\n"))
end

return M
