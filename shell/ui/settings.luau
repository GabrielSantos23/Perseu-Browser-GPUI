--!nocheck
-- Settings (the egui shell's settings.rs): the nav down the left (Settings, its search, the pages in four groups,
-- Privacy & security's pages under a rule), the page's title and its sections, each a card of rows: a title, a line
-- under it, and its control at the right (a switch, a segmented choice, a select, a button). Values are the profile's
-- settings (the host's `prefs`); a change is saved at once, and the ones the shell shows now (the layout, the
-- bookmarks bar, the toolbar's buttons…) take effect at once.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local Menus = require("./menus")
local c, t, R = Tk.c, Tk.t, Tk.radius
local ST = {}

---------- Values ----------
local function get(key: string): string
	local live = M.settings:get()[key]
	if type(live) == "boolean" then return if live then "1" else "0" end
	if live ~= nil then return tostring(live) end
	return M.pref(key)
end
local function set(key: string, v: string)
	if key == "placement" or key == "sidebar_bar" or key == "sidebar_side" then
		M.setPlacement(key, v)
		return
	end
	if key == "bookmarks_bar" then require("./bookmarks").setMode(v) end
	-- The colours (ask's theme engine, tokens.luau): eased into from what shows.
	if key == "theme" or key == "tint" or key == "seed" or key == "text_size" or key == "window" then
		if not M.setTheme(key, if key == "text_size" then tonumber(v) else v) then return end
		M.setPref(key, v)
		if key == "tint" then M.setPref("seed", "") end
		return
	end
	-- A manager whose extension isn't added is added from the Web Store (the host's `manager_pick`).
	if key == "password_manager" then
		M.setPref(key, v)
		ui.invoke("manager_pick", v)
		return
	end
	local live = M.settings:peek()[key]
	if type(live) == "boolean" then M.set(key, v == "1") elseif live ~= nil then M.set(key, v) end
	M.setPref(key, v)
end

---------- Passwords (the host's vault, shared as `passwords`: never a password itself) ----------
local pw = ui.shared("passwords", { logins = {}, never = {}, check = {} })
local copied = ui.shared("pw_copied", { n = 0 })
ui.effect(function()
	local c = copied:get()
	if (c.n or 0) == 0 then return end
	ui.clipboard.write(c.text or "")
	ui.after(0, function() M.toast("Password copied") end)
end)
local MANAGERS = {
	{ "builtin", "Perseus Passwords" }, { "bitwarden", "Bitwarden" }, { "1password", "1Password" }, { "proton-pass", "Proton Pass" },
	{ "dashlane", "Dashlane" }, { "icloud", "Apple Passwords" }, { "lastpass", "LastPass" }, { "nordpass", "NordPass" },
	{ "keeper", "Keeper" }, { "roboform", "RoboForm" }, { "enpass", "Enpass" }, { "none", "None" },
}
local function pwCount(): string
	local n = #(pw:peek().logins or {})
	return if n == 0 then "No logins saved on this computer yet." elseif n == 1 then "1 password" else require("./l10n").f("{} passwords", (n))
end
-- The check's line: not run, running, all clear, or how many need a look (settings.rs `check_desc`).
local function checkDesc(): string
	local p = pw:peek()
	local c = p.check or {}
	if c.running then return "Checking…" end
	local bad = 0
	for _, l in p.logins or {} do if l.weak or l.reused or l.breached then bad += 1 end end
	if (c.at or 0) == 0 then return if bad > 0 then `{bad} to look at. Breaches not checked yet.` else "Not checked yet." end
	if c.failed then return "Couldn't reach the breach check. Try again later." end
	return if bad == 0 then "No problems found." elseif bad == 1 then "1 password to look at." else `{bad} passwords to look at.`
end
local function loginRow(l: any, note: string?): any
	return { title = l.site, desc = (if l.user == "" then "No username" else l.user) .. (if note then " · " .. note else ""),
		actions = {
			{ icon = "copy", tip = "Copy password", run = function() ui.invoke("pw_copy", l.i) end },
			{ icon = "x", tip = "Delete", run = function()
				require("./dialog").ask { icon = "trash-2", title = `Delete the password for {l.site}?`, text = "It can't be brought back.",
					confirm = "Delete", run = function() ui.invoke("pw_delete", l.i) end }
			end } } }
end

---------- Pages (settings.rs ROUTES and `sections`) ----------
local ROUTES = {
	{ "account", "Your account", "circle-user", 1 },
	{ "general", "General", "sliders-horizontal", 2 }, { "appearance", "Appearance", "palette", 2 },
	{ "tidy_tabs", "Tabs", "panels-top-left", 2 }, { "spaces", "Spaces", "layout-grid", 2 },
	{ "shortcuts", "Keyboard shortcuts", "keyboard", 2 }, { "performance", "Performance", "gauge", 2 },
	{ "ask", "Ask AI", "sparkles", 2 }, { "extensions", "Extensions", "puzzle", 2 },
	{ "privacy", "Privacy & security", "shield", 4, { { "privacy", "Privacy" }, { "private_browsing", "Private browsing" }, { "passwords", "Passwords" } } },
	{ "developer", "Developer", "square-terminal", 4 }, { "about", "About", "info", 4 },
}
local TITLES = { privacy = "Privacy", private_browsing = "Private browsing", passwords = "Passwords",
	passwords_saved = "Saved passwords", passwords_check = "Password check" }
local function title(id: string): string
	if TITLES[id] then return TITLES[id] end
	for _, r in ROUTES do if r[1] == id then return if id == "account" then "Account" else r[2] end end
	return "Settings"
end

-- id, name, site, the tile's colour (a letter on it stands for the engine).
local ENGINES = {
	{ "google", "Google", "google.com", "#4285F4" }, { "duckduckgo", "DuckDuckGo", "duckduckgo.com", "#DE5833" },
	{ "brave", "Brave Search", "search.brave.com", "#FB542B" }, { "ecosia", "Ecosia", "ecosia.org", "#36A167" },
	{ "bing", "Bing", "bing.com", "#008373" }, { "kagi", "Kagi", "kagi.com", "#E8A317" },
	{ "startpage", "Startpage", "startpage.com", "#6573FF" }, { "perplexity", "Perplexity", "perplexity.ai", "#1F7A80" },
}
local SLEEP = { { "15", "15 minutes" }, { "60", "1 hour" }, { "240", "4 hours" }, { "never", "Never" } }
local TAB_SIZE = { { "long", "Long" }, { "normal", "Normal" }, { "short", "Short" } }
local update = ui.shared("update", { version = "", ready = "", checking = false })

local function mb(n: number): string return string.format(if n >= 100e6 then "%.0f MB" else "%.1f MB", n / 1e6) end
local function ago(at: number): string
	local s = math.max(0, os.time() - at)
	return if s < 60 then "just now" elseif s < 3600 then `{s // 60} min ago` elseif s < 86400 then `{s // 3600} h ago` else `{s // 86400} days ago`
end
-- About › updates: what a check is doing as it does it (looking, downloading with its bar, unpacking), what it found,
-- what went wrong in plain words, or Restart once one waits. Built once; its words follow `update`.
local function updatesRow(): any
	local u0 = update:peek()
	if (u0.ready or "") ~= "" then
		return { title = `Perseus {u0.ready} is ready to install`, desc = "It installs when you quit Perseus, or now with Restart. Your tabs come back as they were.",
			node = K.button { h = 28, px = 12, rounded = R.control, bg = c("ink"), hover = { bg = c("ink_hover") }, color = c("on_ink"),
				focus = { border = 0 }, label = "Restart", on_click = function() ui.invoke("update_restart") ui.invoke("window_close") end,
				ui.text { require("./l10n").wrap("Restart"), text_size = t("body"), weight = 600, color = "currentColor" } } }
	end
	if u0.store then
		return { title = "Updates", desc = "This copy of Perseus is updated by the Microsoft Store." }
	end
	local function busy() return (update:get().step or "") ~= "" end
	local function frac(): number local u = update:get() return if (u.total or 0) > 0 then math.clamp(u.done / u.total, 0, 1) else 0 end
	return {
		title = "Check for updates",
		desc = function(): string
			local u = update:get()
			if (u.step or "") ~= "" then
				if (u.total or 0) > 0 then return `{u.step}: {mb(u.done)} of {mb(u.total)} ({math.floor(frac() * 100)}%)` end
				return u.step
			end
			if (u.error or "") ~= "" then return `The last check didn't work. {u.error}` end
			if (u.at or 0) > 0 then return `You're on the latest version. Checked {ago(u.at)}; Perseus looks again every 6 hours.` end
			return "Perseus looks every 6 hours. An update downloads by itself and installs when you quit."
		end,
		-- The download's bar, while there is one.
		under = K.div { w_full = true, h = 4, mt = 6, rounded = 2, bg = c("raised"), overflow = "hidden",
			hidden = function() return not (busy() and (update:get().total or 0) > 0) end,
			K.div { h = 4, rounded = 2, bg = c("accent"), w = function() return string.format("%.2f%%", frac() * 100) end } },
		node = K.button { h = 28, px = 12, rounded = R.control, bg = c("set_control"), hover = { bg = c("set_control_hover") },
			color = c("text"), focus = { border = 0 }, label = "Check for updates", disabled = busy,
			opacity = function() return if busy() then 0.6 else 1 end,
			on_click = function() if not busy() then ui.invoke("update_check") end end,
			ui.text { function() local u = update:get()
				return if busy() then (if (u.total or 0) > 0 then "Downloading…" else "Checking…") elseif (u.error or "") ~= "" then "Try again" else "Check now" end,
				text_size = t("body"), weight = 500, color = "currentColor" } },
	}
end
-- The browsers found on this PC (import.rs `sources`), for Import's menu.
local importSources = ui.shared("import_sources", {})
local function importItems(): { any }
	local out = { { header = "Import history and bookmarks" } }
	for _, s in importSources:peek() do
		table.insert(out, { label = require("./l10n").f("From {}", (s.name)), icon = "download", run = function()
			M.toast(`Importing from {s.name}…`)
			ui.invoke("import_from", s.id)
		end })
	end
	return out
end
local function clearData()
	require("./dialog").ask { icon = "trash-2", title = "Clear browsing data?", text = "Your history and every site's cookies are deleted. Sites you're signed in to sign you out.",
		confirm = "Clear", run = function() ui.invoke("data_clear") end }
end

-- A row: { sw = key | seg = key | sel = key, opts } | { btn = label, run } | { info = value } | { keys = "Ctrl+T" }
-- | { layout = true } | { link = route }, with title, desc and off (shown but not changeable).
---------- General ----------
local function tile(letter: string, color: string): any
	return K.div { w = 16, h = 16, rounded = 4, shrink = 0, items = "center", justify = "center", bg = color,
		ui.text { letter, literal = true, text_size = t("note"), weight = 700, color = "#FFFFFF" } }
end
local function smallButton(label: string, run: () -> (), icon: string?): any
	return K.button { h = 28, px = 10, gap = 6, rounded = R.control, items = "center", bg = c("set_control"), hover = { bg = c("set_control_hover") },
		color = c("text"), focus = { border = 0 }, label = label, on_click = run,
		icon and K.icon(icon, 13, c("text_secondary")) or nil,
		ui.text { require("./l10n").wrap(label), literal = true, text_size = t("body"), weight = 500, color = "currentColor" } }
end
-- Settings › General › Search › Add search engine…: its address with %s where the words go.
local function addEngine()
	require("./dialog").ask { icon = "search", title = "Add a search engine", text = "Its search address, with %s where your words go.",
		value = "https://", confirm = "Add", run = function(v: string)
			if not v:match("^https?://[^/]+") or not v:find("%s", 1, true) then M.toast("That address needs %s where your words go") return end
			local site = v:match("^https?://([^/]+)"):gsub("^www%.", "")
			set("custom_engine", site .. "|" .. v)
			set("search_engine", "custom")
		end }
end
-- Settings › General › Links from other apps: "site=target" lines, the first that matches wins (links.rs).
local ruleInput = ui.state("settings_rule_input", "")
local function rules(): { { string } }
	local out = {}
	for line in M.pref("link_rules"):gmatch("[^\n]+") do
		local site, to = line:match("^([^=]+)=(.+)$")
		if site then table.insert(out, { site, to }) end
	end
	return out
end
local function saveRules(list: { { string } })
	local lines = {}
	for _, r in list do table.insert(lines, r[1] .. "=" .. r[2]) end
	set("link_rules", table.concat(lines, "\n"))
end
local function targets(): { any }
	local out = { { "tab", "New tab" }, { "peek", "Peek" } }
	for i, sp in M.spaces:peek() do table.insert(out, { "space:" .. (i - 1), sp.name }) end
	return out
end
local function addRule()
	local site = ruleInput:peek():gsub("^%s+", ""):gsub("%s+$", ""):gsub("^%a+://", ""):gsub("/.*$", ""):gsub("^www%.", ""):lower()
	if not site:find("%.") then M.toast("Type a site, like github.com") return end
	local list = rules()
	table.insert(list, { site, "peek" })
	saveRules(list)
	ruleInput:set("")
end

local function generalSections(): { any }
	local isDefault = ui.shared("is_default", true):peek()
	local engines = {}
	for _, e in ENGINES do
		table.insert(engines, { e[1], e[2], function() return tile(string.sub(e[2], 1, 1), e[4]) end, e[3] })
	end
	local customName, customUrl = M.pref("custom_engine"):match("^([^|]+)|(.+)$")
	if customName then
		table.insert(engines, { "custom", customName, function() return tile(string.upper(string.sub(customName, 1, 1)), "#6E6E6E") end,
			customUrl:match("^https?://([^/]+)") })
	end
	local engineName = "Google"
	for _, e in engines do if e[1] == get("search_engine") then engineName = e[2] end end

	local ruleRows = {}
	for i, r in rules() do
		table.insert(ruleRows, { title = r[1], desc = "Links to this site and its subdomains",
			node = K.row { gap = 4, items = "center",
				K.Select { options = targets(), w = 140, get = function() return (rules()[i] or {})[2] end,
					set = function(v) local list = rules() if list[i] then list[i][2] = v saveRules(list) end end },
				K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Remove rule",
					run = function() local list = rules() table.remove(list, i) saveRules(list) end } } })
	end
	table.insert(ruleRows, { title = "Add a rule", desc = "Send links to a site to a space, a peek or a new tab. The first rule that matches wins.",
		node = K.row { gap = 6, items = "center",
			ui.input { value = ruleInput, w = 170, h = 30, px = 10, rounded = R.control, bg = c("page"), border = 1, border_color = c("line"),
				color = c("text"), text_size = t("body"), placeholder = "github.com", placeholder_color = c("text_muted"), label = "Site",
				focus = { border = 1, border_color = c("line_strong") },
				on_press = function() ui.invoke("window_focus") end,
				on_key = function(e) if e.key == "Enter" then addRule() return true end return false end },
			smallButton("Add", addRule) } })

	local dlCustom = M.pref("download_dir") ~= ""
	return {
		{ nil, { isDefault
			and { info = "", icon = "circle-check", title = "Default browser", desc = "Perseus is your default browser." }
			or { btn = "Make default", title = "Default browser", desc = "Links you open in other apps open in another browser.",
				run = function() ui.invoke("default_make") M.toast("Choose Perseus in Windows' Default apps") end } } },
		{ "Language", { { sel = "language", title = "Language", desc = "Websites keep their own language.", w = 160,
			opts = { { "en", "English" }, { "pt", "Português (Brasil)" } } } } },
		{ "Search", {
			{ title = "Search engine", node = K.Select { options = engines, w = 170, menu_w = 300,
				get = function() return get("search_engine") end, set = function(v) set("search_engine", v) end,
				more = { { label = "Add search engine…", icon = "plus", run = addEngine } } } },
			{ sw = "suggestions", title = "Search suggestions", desc = require("./l10n").f("From {}. Addresses and bangs are never sent.", engineName) } } },
		{ "Ask", { { link = "ask", icon = "sparkles", title = "Ask with", desc = require("./ask").provider().name } } },
		{ "Downloads", {
			{ title = "Save downloads to", desc = (function()
					local dir = ui.shared("download_dir", ""):peek()
					return if dlCustom then dir else "Downloads folder"
				end)(),
				node = K.row { gap = 6, items = "center",
					dlCustom and K.iconButton { icon = "rotate-ccw", size = 28, glyph = 13, tip = "Back to the Downloads folder",
						run = function() ui.invoke("download_dir_reset") M.setPref("download_dir", "") end } or nil,
					smallButton("Change…", function() ui.invoke("download_dir_pick") end),
					smallButton("Show in folder", function() ui.invoke("downloads_open") end, "folder") } },
			{ sw = "ask_download", title = "Ask where to save each file" } },
			{ "Open downloads", function()
				if M.horizontal() then ui.invoke("downloads_open") else require("./bar").toggle("downloads:foot") end
			end } },
		{ "Links from other apps", (function()
			local list = { { seg = "links_open", title = "Open in", desc = "A peek opens over the tab you're on.", opts = { { "tab", "New tab" }, { "peek", "Peek" } } } }
			for _, r in ruleRows do table.insert(list, r) end
			return list
		end)() },
		{ "Quitting", {
			{ sw = "confirm_quit", title = "Confirm before quitting", desc = "Asks before Perseus quits and says what would be lost. Downloads still going ask when this is off." },
			{ sw = "warn_quit", title = "Warn before quitting", desc = "Off while Confirm before quitting is on: its dialog asks instead.", off = get("confirm_quit") == "1" } } },
		{ "Import", { { btn = "Import…", title = "Import from another browser", desc = "History and bookmarks from Chrome, Edge, Brave, Arc, Helium, Opera, Firefox, Zen and more.", menu = importItems, run = function() if #importSources:peek() == 0 then M.toast("No other browser found on this PC") return false end return true end } } },
	}
end

---------- Spaces ----------
local SPACE_ICONS = require("./dialog").SPACE_ICONS
local function spacesSections(): { any }
	local L = require("./l10n")
	local counts = {}
	for _, t in M.tabs:peek() do if not t.pinned then counts[t.space] = (counts[t.space] or 0) + 1 end end
	local spaces = M.spaces:peek()
	local rows = {}
	for i, sp in spaces do
		local current = i == M.space:peek()
		local n = counts[i] or 0
		local open = ui.state("settings_space_menu_" .. i, false)
		local icons = {}
		for _, ic in SPACE_ICONS do
			table.insert(icons, { label = ic:gsub("%-", " "), icon = ic, checked = ic == sp.icon, run = function() ui.invoke("space_edit", `{i - 1}|icon:{ic}`) end })
		end
		local items = {
			{ label = "Edit…", icon = "pencil", run = function() require("./dialog").editSpace(i) end },
			{ label = "Icon", icon = sp.icon, sub = icons },
		}
		if #spaces > 1 then
			table.insert(items, "sep")
			table.insert(items, { label = "Delete…", icon = "trash-2", danger = true, run = function()
				require("./dialog").ask { icon = "trash-2", title = L.f("Delete {}?", sp.name),
					text = "Its tabs move to the space before it.", confirm = "Delete", run = function() ui.invoke("space_delete", i - 1) end }
			end })
		end
		table.insert(rows, { lead = function() return K.div { w = 28, h = 28, rounded = 8, items = "center", justify = "center",
				bg = Tk.mix(ui.theme.get("ask.elevated"), require("./dialog").SPACE_COLORS[(sp.color or 0) + 1], 0.22),
				K.icon(sp.icon, 15, require("./dialog").SPACE_COLORS[(sp.color or 0) + 1]) } end, title = sp.name, desc = if n == 1 then "1 tab" else L.f("{} tabs", n),
			node = K.row { gap = 6, items = "center",
				current and K.div { h = 22, px = 8, rounded = 11, items = "center", bg = c("set_control"), K.text("Current", "small", c("text_secondary")) }
					or smallButton("Switch", function() M.switchSpace(i) end),
				K.menu(open, K.iconButton { icon = "ellipsis", size = 28, glyph = 14, tip = "Space options", run = function() open:set(true) end },
					function() return items end, { w = 200, placement = { side = "bottom", align = "end", offset = 6 } }) } })
	end
	table.insert(rows, { btn = "New space", title = "New space", desc = "Spaces keep their own tabs.", run = M.addSpace })

	local profiles = ui.shared("profiles", { current = "Default", list = { "Default" } }):peek()
	local prows = {}
	for _, name in profiles.list do
		table.insert(prows, { icon = "circle-user", title = name, desc = if name == profiles.current then "This window's profile" else "Opens in its own window",
			node = if name == profiles.current then K.div { h = 22, px = 8, rounded = 11, items = "center", bg = c("set_control"), K.text("Current", "small", c("text_secondary")) }
				else smallButton("Open", function() ui.invoke("profile_open", name) end) })
	end
	table.insert(prows, { btn = "New profile", title = "New profile", desc = "Its own history, passwords, extensions and sign-ins.",
		run = function() ui.invoke("profile_new") M.toast("Opening the new profile…") end })

	return {
		{ nil, rows },
		{ "Pinned tabs", { { sw = "pins_everywhere", title = "Pinned tabs in every space", desc = "Off, each space shows only the tabs pinned in it." } } },
		{ "Sidebar", { { seg = "spaces_style", title = "Show spaces as", desc = "At the foot of the sidebar.", opts = { { "row", "Icons" }, { "menu", "Menu" } } } } },
		{ "Profiles", prows },
	}
end

---------- Keyboard shortcuts ----------
local recording = ui.state("settings_recording", "")
local function keycaps(keys: string, dim: boolean?): any
	local out = { gap = 4, items = "center" }
	for part in keys:gmatch("[^+]+") do
		local label = if #part == 1 then part:upper() else part:sub(1, 1):upper() .. part:sub(2)
		table.insert(out, K.div { h = 22, min_w = 22, px = 6, rounded = 5, items = "center", justify = "center", bg = c("set_control"),
			K.text(label, "small", if dim then c("text_muted") else c("text_secondary")) })
	end
	return K.row(out)
end
-- A key as the commands name it (model.luau's M.SHORTCUTS: "ctrl+shift+t", "f5"); nil for a modifier alone.
local function pressed(e: any): string?
	local k = string.lower(e.key or "")
	if k == "control" or k == "shift" or k == "alt" or k == "meta" or k == "" then return nil end
	if k == "+" then k = "=" end
	local named = (if e.ctrl then "ctrl+" else "") .. (if e.shift then "shift+" else "") .. k
	return named
end
-- Click to record: the next keys pressed become the command's (Escape leaves it, Backspace takes its keys away).
local function recorder(sc: { any }): any
	local id = sc[1]
	local changed = M.pref("keymap"):find("^" .. id .. "=") ~= nil or M.pref("keymap"):find("\n" .. id .. "=") ~= nil
	local keys = M.keysOf(id)
	return K.row { gap = 4, items = "center",
		ui.show(function() return recording:get() == id end,
			K.button { h = 30, px = 10, rounded = R.control, items = "center", bg = c("page"), border = 1, border_color = c("line_focus"),
				label = "Press the new keys", focus = { border = 1, border_color = c("line_focus") },
				on_mount = function(el) ui.after(0, function() el:focus() end) end,
				on_blur = function() if recording:peek() == id then recording:set("") end end,
				on_key = function(e)
					if e.key == "Escape" then recording:set("") return true end
					if e.key == "Backspace" and not e.ctrl then M.setKeys(id, "") recording:set("") return true end
					local k = pressed(e)
					if not k then return true end
					-- A command key needs Ctrl, or is a function key.
					if not k:find("^ctrl%+") and not k:find("^f%d") then M.toast("Use Ctrl with it, or a function key") return true end
					M.setKeys(id, k)
					recording:set("")
					return true
				end,
				K.text("Press the new keys…", "label", c("text_secondary")) },
			K.button { h = 30, px = 6, gap = 6, rounded = R.control, items = "center", hover = { bg = c("set_control_hover") },
				label = require("./l10n").f("Change the keys for {}", sc[2]), on_click = function() recording:set(id) end,
				if #keys == 0 then K.text("None", "label", c("text_muted")) else keycaps(keys[1]),
				#keys > 1 and K.text("+" .. (#keys - 1), "small", c("text_muted")) or nil }),
		changed and K.iconButton { icon = "rotate-ccw", size = 28, glyph = 13, tip = "Back to its own keys", run = function() M.setKeys(id, nil) end } or nil }
end

local function shortcutSections(): { any }
	local groups, order = {}, {}
	for _, sc in M.SHORTCUTS do
		if not groups[sc[3]] then groups[sc[3]] = {} table.insert(order, sc[3]) end
		table.insert(groups[sc[3]], { title = sc[2], node = recorder(sc) })
	end
	local out = {
		{ nil, {
			{ seg = "ctrl_t", title = "Ctrl+T opens", desc = "The command menu searches, opens addresses and switches tabs; what you pick opens in a new tab.",
				opts = { { "tab", "A new tab" }, { "command", "Command menu" } } },
			{ seg = "ctrl_tab", title = "Ctrl+Tab goes", desc = "Recently used shows the tabs' pictures as you hold Ctrl.", opts = { { "recent", "Recently used" }, { "order", "Tab order" } } },
			{ seg = "ctrl_digits", title = "Ctrl+1 to Ctrl+9 open", opts = { { "tabs", "Tabs" }, { "spaces", "Spaces" } } } } },
	}
	for i, g in order do
		table.insert(out, { g, groups[g], if i == 1 and M.pref("keymap") ~= "" then { "Reset all", function() M.setPref("keymap", "") end, "rotate-ccw" } else nil })
	end
	return out
end

---------- Performance ----------
-- A list of sites kept in `key` (space-separated), with an input to add one.
local function siteList(key: string, desc: string): { any }
	local input = ui.state("settings_sites_" .. key, "")
	local sites = string.split(M.pref(key), " ")
	local function save(list: { string }) set(key, table.concat(list, " ")) end
	local function add()
		local site = input:peek():gsub("^%s+", ""):gsub("%s+$", ""):gsub("^%a+://", ""):gsub("/.*$", ""):gsub("^www%.", ""):lower()
		if not site:find("%.") then M.toast("Type a site, like github.com") return end
		local list = {}
		for _, s in sites do if s ~= "" and s ~= site then table.insert(list, s) end end
		table.insert(list, site)
		save(list)
		input:set("")
	end
	local rows = {}
	for i, site in sites do
		if site ~= "" then
			table.insert(rows, { title = site, node = K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Remove",
				run = function() local list = table.clone(sites) table.remove(list, i) save(list) end } })
		end
	end
	table.insert(rows, { title = "Add a site", desc = desc, node = K.row { gap = 6, items = "center",
		ui.input { value = input, w = 170, h = 30, px = 10, rounded = R.control, bg = c("page"), border = 1, border_color = c("line"),
			color = c("text"), text_size = t("body"), placeholder = "youtube.com", placeholder_color = c("text_muted"), label = "Site",
			focus = { border = 1, border_color = c("line_strong") }, on_press = function() ui.invoke("window_focus") end,
			on_key = function(e) if e.key == "Enter" then add() return true end return false end },
		smallButton("Add", add) } })
	return rows
end

---------- Extensions ----------
-- Each one added (the host's `extensions`): its icon, version, pin, menu and switch (on or off at the next start).
local function extensionSections(): { any }
	local L = require("./l10n")
	local list = ui.shared("extensions", {}):peek()
	local on, ids = 0, M.pref("show_ext_ids") == "1"
	local added = {}
	for _, e in list do
		if e.enabled then on += 1 end
		local function act(op: string) return function() ui.invoke("ext_set", `{op}:{e.id}`) end end
		local open = ui.state("settings_ext_menu_" .. e.id, false)
		local items = {
			{ label = "Options", icon = "sliders-horizontal", disabled = not e.options or not e.enabled, run = function() ui.invoke("ext_options", e.id) end },
			{ label = "View in Chrome Web Store", icon = "external-link", run = function() ui.invoke("tab_open", "https://chromewebstore.google.com/detail/" .. e.id) end },
			{ label = "Copy ID", icon = "copy", run = function() ui.clipboard.write(e.id) M.toast("Copied") end },
			"sep",
			{ label = "Remove…", icon = "trash-2", danger = true, run = function()
				require("./dialog").ask { icon = "trash-2", title = L.f("Remove {}?", e.name), text = "Its settings and what it kept go with it.",
					confirm = "Remove", run = act("remove") }
			end },
		}
		local desc = "Version " .. (e.version or "")
		if (e.description or "") ~= "" then desc = e.description .. " · " .. desc end
		if not e.enabled then desc = "Off · " .. desc end
		if ids then desc = desc .. " · " .. e.id end
		table.insert(added, { title = e.name, desc = desc,
			lead = function()
				return if e.image then ui.image { src = "host:ext" .. e.id, w = 24, h = 24, shrink = 0, fit = "contain" }
					else K.div { w = 24, h = 24, rounded = 6, shrink = 0, items = "center", justify = "center", bg = c("set_control"), K.icon("puzzle", 14, c("text_secondary")) }
			end,
			node = K.row { gap = 4, items = "center",
				K.iconButton { icon = "pin", size = 28, glyph = 14, tip = if e.pinned then "Unpin from the toolbar" else "Pin to the toolbar",
					color = if e.pinned then c("text") else c("text_muted"), run = act(if e.pinned then "unpin" else "pin") },
				K.menu(open, K.iconButton { icon = "ellipsis", size = 28, glyph = 14, tip = "More", run = function() open:set(true) end },
					function() return items end, { w = 230, placement = { side = "bottom", align = "end", offset = 6 } }),
				K.div { w = 6 },
				K.switch(ui.state("settings_ext_on_" .. e.id, e.enabled), function(v)
					act(if v then "on" else "off")()
					if ui.shared("ext_restart", false):peek() then M.toast("Takes effect when Perseus starts again") end
				end) } })
	end
	if #added == 0 then added = { { info = "", icon = "puzzle", title = "No extensions yet", desc = "Add one from the Chrome Web Store." } } end
	-- A change that needs a restart (no DevTools pipe to apply it now): the egui shell's Restart to apply changes.
	local restart = if ui.shared("ext_restart", false):peek() then { nil, {
		{ btn = "Restart", title = "Restart to apply changes", desc = "Extensions are loaded as the browser starts.", run = function() ui.invoke("restart") end } } } else nil
	local secs = {
		{ if #list > 0 then L.f("{} of {} on", on, #list) else "Extensions", added,
			{ "Chrome Web Store", function() ui.invoke("tab_open", "https://chromewebstore.google.com/") end } },
		{ nil, {
			{ btn = "Choose folder…", title = "Load unpacked", desc = "A folder with a manifest.json, for extensions in development.", run = function() ui.invoke("ext_folder") end },
			{ btn = "Open", title = "Manage extensions", desc = "The full page: details, site access and errors.", run = function() M.openOwn("extensions") end },
			{ sw = "show_ext_ids", title = "Show extension IDs", desc = "For developers and support." },
			{ sw = "private_extensions", title = "Allow in private windows", desc = "New private windows load your extensions. What they keep there is gone when the window closes." } } },
	}
	if restart then table.insert(secs, 2, restart) end
	return secs
end

local function sections(id: string): { any }
	local p = get("placement")
	if id == "general" then
		return generalSections()
	elseif id == "appearance" then
		local first = { { layout = true, title = "Layout" } }
		if p == "sidebar" then
			table.insert(first, { seg = "sidebar_bar", title = "Navigation bar", opts = { { "sidebar", "In sidebar" }, { "page", "In page" } } })
			table.insert(first, { seg = "sidebar_side", title = "Sidebar side", opts = { { "left", "Left" }, { "right", "Right" } } })
			table.insert(first, { seg = "new_tab_button", title = "New tab button", opts = { { "top", "Above the tabs" }, { "bottom", "Below the tabs" } } })
			table.insert(first, { sw = "show_sidebar", title = "Show sidebar", desc = "Off, it hides and slides in when you point at the window's edge." })
		end
		if p == "compact" or p == "docked" or (p == "sidebar" and get("sidebar_bar") == "page") then
			table.insert(first, { sw = "auto_hide_top", title = "Hide the top bar", desc = "It slides out of the way and comes back when you point at the window's top." })
		end
		if p == "compact" then table.insert(first, { sw = "expand_on_hover", title = "Expand on hover", desc = "Hovering the address shows the full bar over the page." }) end
		if p == "compact" or p == "docked" then table.insert(first, { seg = "tab_size", title = "Tab size", opts = TAB_SIZE }) end
		return {
			{ nil, first },
			{ "Colour", {
				{ seg = "theme", title = "Theme", opts = { { "dark", "Dark" }, { "light", "Light" }, { "system", "System" } } },
				{ tint = true, title = "Tint", desc = (function() for _, t in Tk.TINTS do if t[1] == get("tint") then return t[2] end end return "Stone" end)() },
				{ seeds = true, title = "Accent colour", desc = "Over the tint: its page and window take this colour's hue." },
				{ seg = "text_size", title = "Text size", opts = { { "1", "Small" }, { "2", "Default" }, { "3", "Large" }, { "4", "Larger" } } },
				{ seg = "window", title = "Window", desc = "Blurred lets the desktop show through the sidebar, softened.", opts = { { "solid", "Solid" }, { "blurred", "Blurred" } } } } },
			{ "Address bar", {
				{ seg = "omnibox_style", title = "Search box", desc = "Where Ctrl+L and a click on the address open it.", opts = { { "docked", "In the bar" }, { "floating", "Centred" } } },
				{ sw = "show_full_url", title = "Show full address" },
				{ seg = "bookmarks_bar", title = "Bookmarks bar", opts = { { "always", "Always" }, { "newtab", "New tab" }, { "never", "Never" } } } } },
			{ "Toolbar", {
				{ sw = "downloads_button", title = "Downloads button" },
				{ sw = "extensions_button", title = "Extensions button" } } },
			{ "Size and motion", {
				{ sel = "zoom", title = "Zoom", desc = "Websites open at this size. Ctrl+Plus and Ctrl+Minus change one site; Ctrl+0 brings it back.",
					opts = { { "75", "75%" }, { "90", "90%" }, { "100", "100%" }, { "110", "110%" }, { "125", "125%" }, { "150", "150%" } } },
				{ sw = "reduce_motion", title = "Reduce motion", desc = "Keeps dither still and shortens transitions." } } },
		}
	elseif id == "tidy_tabs" then
		local archiving = get("archive_idle") == "1"
		return {
			{ nil, {
				{ seg = "newtab_mode", title = "New tabs open in", desc = "Tab in the field switches between them.", opts = { { "search", "Search" }, { "ask", "Ask" }, { "last", "Last used" } } },
				{ sw = "links_beside", title = "Open links beside their tab", desc = "A link a page opens in a new tab goes next to that page, not at the end." },
				{ sel = "after_close", title = "After closing a tab", w = 170, opts = { { "right", "Go to the tab after" }, { "left", "Go to the tab before" }, { "recent", "Go to the last used" } } },
				{ sw = "auto_pip", title = "Picture in picture automatically", desc = "A video playing in the tab you leave keeps playing in its own window." },
				{ sel = "on_startup", title = "On startup", w = 170, opts = { { "last", "Your tabs from last time" }, { "pinned", "Only pinned tabs" } } } } },
			{ "Archive", {
				{ sw = "archive_idle", title = "Archive idle tabs", desc = "Tabs you haven't opened in a while move to the Archive, ready to open again." },
				{ sel = "archive_after", title = "Archive after", off = not archiving, opts = { { "60", "1 hour" }, { "720", "12 hours" }, { "1440", "1 day" }, { "10080", "1 week" } } },
				{ sw = "archive_audio", title = "Archive tabs playing sound", off = not archiving },
				{ sw = "archive_pinned", title = "Archive pinned tabs", off = not archiving },
				{ seg = "archive_scope", title = "Archive in", desc = "Only the space you're in, or every space.", off = not archiving, opts = { { "space", "This space" }, { "all", "All spaces" } } },
				{ sel = "archive_keep", title = "Keep archived tabs", opts = { { "7", "1 week" }, { "30", "1 month" }, { "90", "3 months" }, { "0", "Forever" } } },
				{ btn = "Open archive", title = "Archive", desc = (function() local n = #M.archived:get() return if n == 1 then "1 tab" else require("./l10n").f("{} tabs", n) end)(),
					menu = M.archivedItems, run = function() return true end } } },
			{ "Tab strip", {
				{ sw = "scroll_tabs", title = "Scrolling tabs", desc = "With tabs along the top, they keep a readable width and the strip scrolls." },
				{ sw = "sticky_tab", title = "Keep active tab in view" },
				{ seg = "tab_size", title = "Tab size", opts = TAB_SIZE } } },
			{ "Chats", { { sw = "show_chats", title = "Chats folder", desc = "Keeps every conversation you open with an AI (ChatGPT, Claude, Gemini and others) in the sidebar." } } },
			{ "Sleeping tabs", { { link = "performance", icon = "gauge", title = "Sleeping tabs", desc = "In Performance: when idle tabs let their memory go." } } },
		}
	elseif id == "spaces" then
		return spacesSections()
	elseif id == "shortcuts" then
		return shortcutSections()
	elseif id == "ask" then
		return require("./ask").sections()
	elseif id == "performance" then
		local saving = get("memory_saver") == "1"
		return {
			{ nil, {
				{ sw = "memory_saver", title = "Memory saver", desc = "Tabs you haven't used in a while go to sleep and give back their memory. A sleeping tab wakes as you open it." },
				{ sel = "sleep_after", title = "Sleep tabs after", off = not saving, opts = SLEEP },
				{ sw = "keep_pinned_awake", title = "Keep pinned tabs awake", off = not saving },
				{ btn = "Sleep now", title = "Put other tabs to sleep", desc = "Every tab but the one you're on, now.",
					run = function() ui.invoke("tab_sleep_others", M.active:peek()) M.toast("Other tabs asleep", "moon") end } } },
			{ "Never put to sleep", siteList("never_sleep", "Sites that keep running, like music or chat.") },
			{ "Put to sleep sooner", siteList("sleep_soon", "Sites that sleep after 5 minutes, whatever the time above.") },
			{ "Back and forward", { { sw = "instant_back", title = "Instant back and forward", desc = "Keeps pages you leave ready to show at once. From the next start." } } },
			{ "Developer", { { sw = "dev_frames", title = "Show frame counter", desc = "Frames a second, in the window's corner." } } },
		}
	elseif id == "extensions" then
		return extensionSections()
	elseif id == "privacy" then
		return { { nil, {
			{ sw = "block_trackers", title = "Block trackers and ads", desc = "Sites can still ask to be allowed." },
			{ sw = "https_only", title = "Always use secure connections" },
			{ btn = "Clear", title = "Clear browsing data", desc = "History and cookies.", run = clearData } } } }
	elseif id == "private_browsing" then
		return {
			{ nil, { { btn = "New private window", title = "Private windows", desc = "Nothing in them is saved: no history, no cookies, no cache.", run = function() ui.invoke("private_window") end } } },
			{ nil, {
				{ sw = "hide_location", title = "Hide My Location", desc = "Private windows never share your location, and report UTC time and US English. Your IP address stays visible." },
				{ sw = "allow_screenshots", title = "Allow screenshots", desc = "Off: private windows are hidden from screenshots, recordings and screen sharing." },
				{ sw = "private_extensions", title = "Allow extensions", desc = "New private windows load your extensions." } } },
			{ "Shortcuts", { { keys = "Ctrl+Shift+N", title = "New private window" } } },
		}
	elseif id == "passwords_saved" then
		local p = pw:peek()
		local saved = {}
		for _, l in p.logins or {} do table.insert(saved, loginRow(l)) end
		if #saved == 0 then saved = { { info = "", title = "No saved passwords", desc = "Sign in on a site and Perseus offers to save it." } } end
		local never = {}
		for i, site in p.never or {} do
			table.insert(never, { title = site, actions = { { icon = "x", tip = "Remove", run = function() ui.invoke("pw_never_remove", i - 1) end } } })
		end
		if #never == 0 then never = { { info = "", title = "No sites" } } end
		return {
			{ "Saved passwords", saved },
			{ "Never saved", never },
			{ "Offering", { { sw = "save_passwords", title = "Offer to save passwords", desc = "After you sign in on a site. Passwords are kept on this computer, sealed to your Windows account." } } },
		}
	elseif id == "passwords_check" then
		local p = pw:peek()
		local groups = { breached = {}, reused = {}, weak = {} }
		for _, l in p.logins or {} do
			if l.breached then table.insert(groups.breached, loginRow(l, "In a breach")) end
			if l.reused then table.insert(groups.reused, loginRow(l, "Used elsewhere too")) end
			if l.weak then table.insert(groups.weak, loginRow(l, "Easy to guess")) end
		end
		local out = { { nil, { { btn = if (p.check or {}).running then "Checking…" else "Check now", title = "Password check", desc = checkDesc(),
			run = function() ui.invoke("pw_check") end } } } }
		if #groups.breached > 0 then table.insert(out, { "In a breach", groups.breached }) end
		if #groups.reused > 0 then table.insert(out, { "Reused", groups.reused }) end
		if #groups.weak > 0 then table.insert(out, { "Weak", groups.weak }) end
		return out
	elseif id == "passwords" then
		local builtin = (get("password_manager") or "builtin") == "builtin" or get("password_manager") == ""
		local out = {
			{ "Password manager", { { sel = "password_manager", title = "Password manager", opts = MANAGERS, w = 168,
				desc = "Where sign-ins are filled from. A manager's own extension fills its passwords; Perseus Passwords are kept here." } } },
			{ "Perseus Passwords", {
				{ link = "passwords_saved", title = "Saved passwords", desc = pwCount() },
				{ link = "passwords_check", title = "Password check", desc = checkDesc() },
				{ sw = "confirm_fill", title = "Confirm before filling", desc = "Before filling, Perseus asks for Windows Hello. Showing or copying a password always asks." } } },
			{ "Sign-in codes", {
				{ sw = "email_codes", title = "Fill sign-in codes from email", desc = "Perseus finds the newest code in your inbox and offers it under the code field. You choose to fill it." },
				{ sel = "code_mail_action", title = "After filling a code", desc = "What happens to a code's email after Perseus fills the code.", opts = { { "leave", "Leave as it is" }, { "read", "Mark as read" }, { "archive", "Archive" }, { "trash", "Move to trash" } } } } },
		}
		-- Perseus Passwords' own rows only while it's the manager.
		if not builtin then table.remove(out, 2) end
		return out
	elseif id == "about" then
		local a = ui.shared("about", { version = "", chromium = "", os = "", build = "", commit = "", changelog = "" }):peek()
		local beta = get("update_channel") == "beta"
		local block = `Perseus {a.version}{if beta then " (Beta)" else ""}\nChromium {a.chromium}\n{a.os}\n{a.build}\nCommit {a.commit}`
		local REPO = "https://github.com/GabrielSantos23/Perseu-Browser-GPUI"
		local function line(label: string, v: string): any
			return K.row { w_full = true, gap = 12, K.text(label, "small", c("text_tertiary"), { w = 84, shrink = 0 }),
				K.text(v, "small", c("text_secondary"), { grow = 1, min_w = 0 }) }
		end
		return {
			{ nil, {
				{ node = K.row { w_full = true, gap = 14, items = "center", py = 4,
					ui.image { src = "host:logo", w = 44, h = 44, shrink = 0, pointer_events = false },
					K.column { grow = 1, min_w = 0, gap = 2,
						K.row { gap = 8, items = "center", K.text("Perseus", "heading", c("text"), { weight = 600 }),
							beta and K.div { h = 20, px = 7, rounded = 10, items = "center", bg = c("set_control"),
								K.text("Beta", "note", c("text_secondary"), { weight = 600 }) } or nil },
						K.text(`Version {a.version}`, "small", c("text_secondary")) } } },
				updatesRow(),
				{ btn = "Release notes", title = "What's new", desc = `What changed in {a.version}.`, run = function() ui.invoke("page_open", a.changelog) end },
				{ seg = "update_channel", title = "Update channel", desc = "Beta gets new versions first, previews included.",
					opts = { { "stable", "Stable" }, { "beta", "Beta" } } } } },
			{ "Version", {
				{ node = K.column { w_full = true, gap = 6,
					line("Perseus", a.version), line("Chromium", a.chromium), line("Windows", a.os), line("Build", a.build), line("Commit", a.commit) } },
				{ btn = "Copy", title = "Copy version details", desc = "For a bug report.", run = function() ui.clipboard.write(block) M.toast("Copied") end } } },
			{ "Help", {
				{ btn = "Send…", title = "Send feedback", desc = "An idea, or what you'd change.", run = function() M.feedback("idea") end },
				{ btn = "Report…", title = "Report a problem", desc = "Your version details go with it.", run = function() M.feedback("bug") end },
				{ btn = "Open", title = "Profile folder", desc = "Where Perseus keeps your settings, tabs and history.", run = function() ui.invoke("profile_folder") end } } },
			{ "Open source", {
				{ btn = "GitHub", title = "Source code", desc = "Perseus is open source.", run = function() ui.invoke("page_open", REPO) end },
				{ btn = "View", title = "Licenses", desc = "Perseus's licence, and the open-source software it's built on.", run = function() ui.invoke("page_open", REPO .. "/tree/main/licenses") end } } },
		}
	elseif id == "account" then
		-- Perseus keeps no account online: this window's profile is who you are here, kept on this PC.
		local profiles = ui.shared("profiles", { current = "Default", list = { "Default" } }):peek()
		local rows = { { lead = function() return K.div { w = 36, h = 36, rounded = 18, items = "center", justify = "center", bg = c("set_control"),
				K.text(profiles.current:sub(1, 1):upper(), "body", c("text"), { weight = 600 }) } end,
			title = profiles.current, desc = "This window's profile, kept on this PC: nothing is sent anywhere.",
			btn = "Open folder", run = function() ui.invoke("profile_folder") end } }
		for _, name in profiles.list do
			if name ~= profiles.current then
				table.insert(rows, { icon = "circle-user", title = name, desc = "Opens in its own window", btn = "Open", run = function() ui.invoke("profile_open", name) end })
			end
		end
		table.insert(rows, { btn = "New profile", title = "New profile", desc = "Its own history, passwords, extensions and sign-ins.",
			run = function() ui.invoke("profile_new") M.toast("Opening the new profile…") end })
		return { { nil, rows } }
	end
	return { { nil, { { info = "", title = title(id) } } } }
end

---------- Rows ----------
-- The tints' swatches (settings.rs `tint_swatches`: OKLab L .62, chroma .06 at each one's hue).
local SWATCH = { stone = "#A3A199", slate = "#6E88AA", sage = "#6C9173", sand = "#99835C", rose = "#A7787A", iris = "#8680A8", ember = "#A47C66", mono = "#4A4A4A" }
local function swatches(list: { any }, key: string): any
	local out = { gap = 8, items = "center" }
	for _, s in list do
		local on = function() return get(key) == s.id end
		table.insert(out, K.div { w = 26, h = 26, rounded = 13, items = "center", justify = "center", border = 1.5,
			border_color = function() return if on() then c("text") else "#00000000" end, tooltip = K.tip(s.name),
			on_click = function() set(key, s.id) end, label = s.name,
			K.div { w = 20, h = 20, rounded = 10, bg = s.color, } })
	end
	return K.row(out)
end
local function control(r: any): any
	if r.node then
		return r.node
	elseif r.tint then
		local list = {}
		for _, t in Tk.TINTS do table.insert(list, { id = t[1], name = t[2], color = SWATCH[t[1]] }) end
		return swatches(list, "tint")
	elseif r.seeds then
		local list = {}
		for _, h in Tk.SEEDS do table.insert(list, { id = h, name = "#" .. h, color = "#" .. h }) end
		return swatches(list, "seed")
	elseif r.sw then
		return K.switch(function() return get(r.sw) == "1" end, function(on) set(r.sw, if on then "1" else "0") end, r.off)
	elseif r.seg then
		return K.Segmented { options = r.opts, get = function() return get(r.seg) end, set = function(v) set(r.seg, v) end, disabled = r.off }
	elseif r.sel then
		return K.Select { options = r.opts, get = function() return get(r.sel) end, set = function(v) set(r.sel, v) end, w = r.w or 120 }
	elseif r.btn then
		local open = ui.state("settings_menu_" .. r.btn, false)
		local b = K.button { h = 28, px = 12, rounded = R.control, bg = c("set_control"), hover = { bg = c("set_control_hover") },
			color = c("text"), focus = { border = 0 }, label = r.btn,
			-- With a menu (Import…), `run` says whether it opens.
			on_click = function() if r.menu then if r.run() then open:set(true) end else r.run() end end,
			ui.text { require("./l10n").wrap(r.btn), literal = true, text_size = t("body"), weight = 500, color = "currentColor" } }
		return if r.menu then K.menu(open, b, r.menu, { w = 260, placement = { side = "bottom", align = "end", offset = 6 } }) else b
	elseif r.keys then
		local out = { gap = 4, items = "center" }
		for part in r.keys:gmatch("[^+]+") do
			table.insert(out, K.div { h = 22, min_w = 22, px = 6, rounded = 5, items = "center", justify = "center", bg = c("set_control"),
				K.text(part, "small", c("text_secondary")) })
		end
		return K.row(out)
	elseif r.link then
		return K.icon("chevron-right", 14, c("text_muted"))
	elseif r.actions then
		local out = { gap = 4, items = "center" }
		for _, a in r.actions do table.insert(out, K.iconButton { icon = a.icon, size = 28, glyph = 14, tip = a.tip, run = a.run }) end
		return K.row(out)
	elseif r.info and r.info ~= "" then
		return K.text(r.info, "body", c("text_secondary"))
	end
	return nil
end

local function layoutPicker(): any
	local tiles = { gap = 10, w_full = true }
	for _, l in { { "sidebar", "Sidebar" }, { "docked", "Tabs on top" }, { "compact", "Compact" } } do
		local id = l[1]
		local on = function() return get("placement") == id end
		table.insert(tiles, K.column { grow = 1, basis = 0, gap = 8, items = "center", on_click = function() set("placement", id) end,
			-- The drawing fills its tile (a ring round it says which is on).
			K.div { w_full = true, h = 96, rounded = 10, p = 3, border = 1.5,
				border_color = function() return if on() then c("line_focus") else "#00000000" end,
				Menus.wire(id, on, "100%", 87) },
			K.text(l[2], "body", function() return if on() then c("text") else c("text_secondary") end) })
	end
	return K.row(tiles)
end

local function row(r: any, last: boolean): any
	if r.el then return r.el() end
	if r.layout then
		return K.column { w_full = true, px = 16, py = 14, gap = 10, border_sides = if last then { 0, 0, 0, 0 } else { 0, 0, 1, 0 }, border_color = c("line"),
			K.text("Layout", "body", c("text"), { weight = 500 }), layoutPicker() }
	end
	return K.row {
		w_full = true, min_h = 48, px = 16, py = 10, gap = 16, items = "center",
		border_sides = if last then { 0, 0, 0, 0 } else { 0, 0, 1, 0 }, border_color = c("line"),
		opacity = if r.off then 0.5 else 1,
		on_click = if r.link then function() search:set("") M.settingsRoute:set(r.link) end else nil,
		r.lead and r.lead() or (r.icon and K.icon(r.icon, 15, c("text_secondary"))) or nil,
		K.column { grow = 1, min_w = 0, gap = 3,
			K.text(r.title, "body", c("text"), { weight = 500 }),
			r.desc and K.text(r.desc, "small", c("text_tertiary"), { wrap = true, w_full = true }) or nil,
			r.under },
		control(r),
	}
end

---------- The page ----------
local search = ui.state("settings_search", "")

-- Every row whose title or line holds what's searched, under its page's name.
local function results(q: string): { any }
	local out = {}
	local lq = q:lower()
	local function scan(id: string)
		for _, s in sections(id) do
			for _, r in s[2] do
				local function has(s: any) return type(s) == "string" and s:lower():find(lq, 1, true) end
				if has(r.title) or has(r.desc) then
					table.insert(out, { title(id), r })
				end
			end
		end
	end
	for _, r in ROUTES do
		if r[5] then for _, sub in r[5] do scan(sub[1]) end else scan(r[1]) end
	end
	return out
end

local function page(): any
	return K.column { w_full = true, gap = 0,
		-- One page at a time, rebuilt when the route or the search changes.
		ui.each(ui.computed(function()
			local q = search:get():gsub("^%s+", ""):gsub("%s+$", "")
			-- The layout's rows depend on it (Navigation bar only with the sidebar…).
			-- The passwords' pages follow the vault (its logins, the check).
			local route = M.settingsRoute:get()
			local vault = if route:sub(1, 9) == "passwords" then ui.json.encode(pw:get()) .. get("password_manager")
				elseif route == "general" then tostring(ui.shared("is_default", true):get()) .. ui.shared("download_dir", ""):get() .. M.pref("link_rules")
					.. M.pref("custom_engine") .. #M.spaces:get() .. get("confirm_quit")
				elseif route == "shortcuts" then M.pref("keymap")
				elseif route == "extensions" then ui.json.encode(ui.shared("extensions", {}):get()) .. M.pref("show_ext_ids")
				elseif route == "performance" then get("memory_saver") .. M.pref("never_sleep") .. "|" .. M.pref("sleep_soon")
				elseif route == "tidy_tabs" then get("archive_idle") .. #M.archived:get()
				elseif route == "spaces" then ui.json.encode(M.spaces:get()) .. M.space:get() .. #M.tabs:get() .. ui.json.encode(ui.shared("profiles", {}):get())
				-- Not every tick of a download: the row follows those itself.
				elseif route == "about" then (function() local u = update:get() return `{u.ready}|{u.store}|{u.version}` end)() else ""
			return { (if q ~= "" then "search:" .. q else route) .. "|" .. get("placement") .. get("sidebar_bar") .. "|" .. vault }
		end), function(full: string)
			local key = full:match("^(.-)|")
			local blocks = { w_full = true, gap = 0 }
			if key:sub(1, 7) == "search:" then
				local found = results(key:sub(8))
				table.insert(blocks, K.text("Results", "page_title", c("text"), { weight = 500, mb = 18 }))
				local card = { w_full = true, gap = 0, rounded = 12, bg = c("panel"), border = 1, border_color = c("line"), overflow = "hidden" }
				for i, f in found do table.insert(card, row(K.merge(table.clone(f[2]), { desc = f[1] .. (if f[2].desc then " · " .. f[2].desc else "") }), i == #found)) end
				if #found == 0 then table.insert(card, row({ info = "", title = "Nothing matches" }, true)) end
				table.insert(blocks, K.column(card))
				return K.column(blocks)
			end
			table.insert(blocks, K.text(title(key), "page_title", c("text"), { weight = 500, mb = 18 }))
			for _, s in sections(key) do
				-- `--settings-at <heading>` (_ for a space): the page scrolled to that heading, to look at.
				local at = table.find(ui.args or {}, "--settings-at")
				local mount = if at and s[1] and ui.args[at + 1] == s[1]:gsub(" ", "_") then function(el) ui.after(300, function() el:scroll_into_view() end) end else nil
				if s[1] and s[3] then
					-- A heading with its link at the end (Downloads › Open downloads).
					table.insert(blocks, K.row { w_full = true, items = "center", mt = 8, mb = 8, on_mount = mount,
						K.text(s[1], "label", c("text_secondary"), { weight = 500, grow = 1 }),
						K.row { gap = 4, items = "center", on_click = s[3][2], role = "link", label = s[3][1], hover = { opacity = 0.8 },
							K.text(s[3][1], "label", c("text_secondary"), { weight = 500 }), K.icon(s[3][3] or "arrow-up-right", 12, c("text_secondary")) } })
				elseif s[1] then table.insert(blocks, K.text(s[1], "label", c("text_secondary"), { weight = 500, mt = 8, mb = 8, on_mount = mount })) end
				local card = { w_full = true, gap = 0, rounded = 12, bg = c("panel"), border = 1, border_color = c("line"), overflow = "hidden", mb = 18 }
				for i, r in s[2] do table.insert(card, row(r, i == #s[2])) end
				table.insert(blocks, K.column(card))
			end
			return K.column(blocks)
		end, { key = function(k) return k end }) }
end

-- The nav's hover: the menus' sliding highlight (K.hoverSlide), under the rows.
local navHl, navSlide = K.hoverSlide(0, 8)
local function navItem(id: string, label: string, icon: string?, sub: boolean): any
	local on = function() return M.settingsRoute:get() == id and search:get() == "" end
	local el: any = nil
	return K.row {
		w_full = true, h = 32, pl = if sub then 27 else 10, gap = 10, rounded = 8, items = "center",
		bg = function() return if on() then c("selected") else "#00000000" end,
		on_mount = function(e) el = e end, on_hover = function(inside: boolean) navSlide(el, inside) end,
		on_click = function() search:set("") M.settingsRoute:set(id) end,
		icon and K.icon(icon, 15, function() return if on() then c("text") else c("text_secondary") end) or nil,
		K.text(label, "body", function() return if on() then c("text") else c("text_secondary") end, { weight = function() return if on() then 500 else 400 end }),
	}
end

local function nav(): any
	local items = { w = 220, shrink = 0, gap = 2, relative = true, navHl,
		K.text("Settings", "page_title", c("text"), { weight = 500, mb = 14 }),
		K.row { w_full = true, h = 32, px = 10, gap = 8, rounded = 8, items = "center", bg = c("raised"), mb = 14,
			K.icon("search", 13, c("text_muted")),
			ui.input { value = search, grow = 1, min_w = 0, placeholder = require("./l10n").wrap("Search settings"), placeholder_color = c("text_muted"),
				bg = "#00000000", border = 0, px = 0, text_size = t("body"), color = c("text"), focus = { border = 0 },
				label = "Search settings", on_press = function() ui.invoke("window_focus") end } } }
	local group = 1
	for _, r in ROUTES do
		if r[4] ~= group then
			group = r[4]
			table.insert(items, K.div { h = 14 })
		end
		table.insert(items, navItem(r[1], r[2], r[3], false))
		if r[5] then
			local subs = { w_full = true, gap = 2, relative = true,
				K.div { absolute = true, left = 17, top = 2, bottom = 2, w = 1, bg = c("line") } }
			for _, s in r[5] do table.insert(subs, navItem(s[1], s[2], nil, true)) end
			table.insert(items, K.column(subs))
		end
	end
	return K.column(items)
end

function ST.view(): any
	-- The nav stays put; only the page scrolls.
	return K.row { w_full = true, h_full = true, justify = "center", px = 24, bg = c("page"),
		K.row { w = 1040, max_w = "100%", h_full = true, gap = 56, items = "start",
			K.div { pt = 80, shrink = 0, nav() },
			ui.scroll { grow = 1, min_w = 0, max_w = 764, h_full = true,
				K.column { w_full = true, pt = 80, pb = 80, page() } } } }
end

return ST
