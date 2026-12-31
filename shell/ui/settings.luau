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
local search = ui.state("settings_search", "")
-- Your account (src/account.rs): signed in or not, the card, sync.
local Cards = require("./cards")
local acct = Cards.account

---------- Values ----------
local function get(key: string): string
	if key == "theme" or key == "tint" or key == "seed" then return M.look(key) end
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
	if key == "nt_live" then return require("./living").set(v) end
	if key == "bookmarks_bar" then require("./bookmarks").setMode(v) end
	-- The colours (ask's theme engine, tokens.luau): eased into from what shows.
	if key == "theme" or key == "tint" or key == "seed" or key == "text_size" then
		if not M.setTheme(key, if key == "text_size" then tonumber(v) else v) then return end
		-- A space with a theme of its own keeps the change to itself.
		if key ~= "text_size" and M.ownLook() then return end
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

---------- Memory by tab (the host's `tab_memory`, asked for every 3 s while Performance is open) ----------
local tabMemory = ui.shared("tab_memory", {})
local asking = 0
local function askMemory(turn: number)
	if turn ~= asking then return end
	ui.invoke("tab_memory")
	ui.after(3000, function() askMemory(turn) end)
end
ui.effect(function()
	local on = M.settingsOpen:get() and M.settingsRoute:get() == "performance"
	asking += 1
	local turn = asking
	if on then ui.after(0, function() askMemory(turn) end) end
end)
-- One row that follows the list itself: the page isn't built again at every reading.
local function memoryRows(): any
	return K.column { w_full = true,
		ui.show(function() return #tabMemory:get() == 0 end, K.row { w_full = true, min_h = 48, px = 16, items = "center",
			K.text("No tabs awake", "body", c("text_secondary")) }),
		ui.each(tabMemory, function(r: any)
			local now = ui.computed(function()
				for _, x in tabMemory:get() do if x.id == r.id then return `{x.mb} MB` end end
				return ""
			end)
			return K.row { w_full = true, h = 40, pl = 16, pr = 10, gap = 12, items = "center",
				K.text(r.title, "body", c("text"), { truncate = true, grow = 1, min_w = 0 }),
				K.text(function() return now:get() end, "body", c("text_secondary")),
				K.iconButton { icon = "moon", size = 28, glyph = 14, tip = "Put tab to sleep",
					run = function() M.sleep(r.id) ui.after(500, function() ui.invoke("tab_memory") end) end } }
		end, { key = function(r) return r.id .. "|" .. r.title end }) }
end

---------- Pages (settings.rs ROUTES and `sections`) ----------
local ROUTES = {
	{ "account", "Your account", "circle-user", 1 },
	{ "general", "General", "sliders-horizontal", 2 }, { "appearance", "Appearance", "palette", 2 },
	{ "tidy_tabs", "Tabs", "panels-top-left", 2 }, { "spaces", "Spaces", "layout-grid", 2 },
	{ "shortcuts", "Keyboard shortcuts", "keyboard", 2 }, { "performance", "Performance", "gauge", 2 },
	{ "translate", "Translation", "languages", 2 }, { "ask", "Ask AI", "sparkles", 2 }, { "extensions", "Extensions", "puzzle", 2 },
	{ "ai", "Assistant", "message-circle", 3, require("./aisettings").PAGES },
	{ "privacy", "Privacy & security", "shield", 4, { { "privacy", "Privacy" }, { "private_browsing", "Private browsing" }, { "passwords", "Passwords" }, { "autofill", "Addresses & cards" } } },
	{ "developer", "Developer", "square-terminal", 4 }, { "about", "About", "info", 4 },
}
local TITLES = { privacy = "Privacy", private_browsing = "Private browsing", passwords = "Passwords", autofill = "Addresses & cards",
	passwords_saved = "Saved passwords", passwords_check = "Password check" }
local function title(id: string): string
	if TITLES[id] then return TITLES[id] end
	for _, r in ROUTES do if r[1] == id then return if id == "account" then "Account" else r[2] end end
	for _, p in require("./aisettings").PAGES do if p[1] == id then return p[2] end end
	return "Settings"
end

-- id, name, site, the tile's colour (a letter on it stands for the engine).
local ENGINES = {
	{ "google", "Google", "google.com", "#4285F4" }, { "duckduckgo", "DuckDuckGo", "duckduckgo.com", "#DE5833" },
	{ "brave", "Brave Search", "search.brave.com", "#FB542B" }, { "ecosia", "Ecosia", "ecosia.org", "#36A167" },
	{ "bing", "Bing", "bing.com", "#008373" }, { "kagi", "Kagi", "kagi.com", "#E8A317" },
	{ "startpage", "Startpage", "startpage.com", "#6573FF" }, { "perplexity", "Perplexity", "perplexity.ai", "#1F7A80" },
}
-- Each engine's mark (Simple Icons, CC0), white on its tile.
local ENGINE_LOGO = {
	google = [[<path d="M12.48 10.92v3.28h7.84c-.24 1.84-.853 3.187-1.787 4.133-1.147 1.147-2.933 2.4-6.053 2.4-4.827 0-8.6-3.893-8.6-8.72s3.773-8.72 8.6-8.72c2.6 0 4.507 1.027 5.907 2.347l2.307-2.307C18.747 1.44 16.133 0 12.48 0 5.867 0 .307 5.387.307 12s5.56 12 12.173 12c3.573 0 6.267-1.173 8.373-3.36 2.16-2.16 2.84-5.213 2.84-7.667 0-.76-.053-1.467-.173-2.053H12.48z"/>]],
	duckduckgo = [[<path d="M12 0C5.37 0 0 5.37 0 12s5.37 12 12 12 12-5.37 12-12S18.63 0 12 0zm0 .984C18.083.984 23.016 5.916 23.016 12S18.084 23.016 12 23.016.984 18.084.984 12C.984 5.917 5.916.984 12 .984zm0 .938C6.434 1.922 1.922 6.434 1.922 12c0 4.437 2.867 8.205 6.85 9.55-.237-.82-.776-2.753-1.6-6.052-1.184-4.741-2.064-8.606 2.379-9.813.047-.011.064-.064.03-.093-.514-.467-1.382-.548-2.233-.38a.06.06 0 0 1-.07-.058c0-.011 0-.023.011-.035.205-.286.572-.507.822-.64a1.843 1.843 0 0 0-.607-.335c-.059-.022-.059-.12-.006-.144.006-.006.012-.012.024-.012 1.749-.233 3.586.292 4.49 1.448.011.011.023.017.035.023 2.968.635 3.509 4.837 3.328 5.998a9.607 9.607 0 0 0 2.346-.576c.746-.286 1.008-.222 1.101-.053.1.193-.018.513-.28.81-.496.567-1.393 1.01-2.974 1.137-.546.044-1.029.024-1.445.006-.789-.035-1.339-.059-1.633.39-.192.298-.041.998 1.487 1.22 1.09.157 2.078.047 2.798-.034.643-.07 1.073-.118 1.172.069.21.402-.996 1.207-3.066 1.224-.158 0-.315-.006-.467-.011-1.283-.065-2.227-.414-2.816-.735a.094.094 0 0 1-.035-.017c-.105-.059-.31.045-.188.267.07.134.444.478 1.004.776-.058.466.087 1.184.338 2l.088-.016c.041-.009.087-.019.134-.025.507-.082.775.012.926.175.717-.536 1.913-1.294 2.03-1.154.583.694.66 2.332.53 2.99-.004.012-.017.024-.04.035-.274.117-1.783-.296-1.783-.511-.059-1.075-.26-1.173-.493-1.225h-.156c.006.006.012.018.018.03l.052.12c.093.257.24 1.063.13 1.26-.112.199-.835.297-1.284.303-.443.006-.543-.158-.637-.408-.07-.204-.103-.675-.103-.95a.857.857 0 0 1 .012-.216c-.134.058-.333.193-.397.281-.017.262-.017.682.123 1.149.07.221-1.518 1.164-1.74.99-.227-.181-.634-1.952-.459-2.67-.187.017-.338.075-.42.191-.367.508.093 2.933.582 3.248.257.169 1.54-.553 2.176-1.095.105.145.305.158.553.158.326-.012.782-.06 1.103-.158.192.45.423.972.613 1.388 4.47-1.032 7.803-5.037 7.803-9.82 0-5.566-4.512-10.078-10.078-10.078zm1.791 5.646c-.42 0-.678.146-.795.332-.023.047.047.094.094.07.14-.075.357-.161.701-.156.328.006.516.09.67.159l.023.01c.041.017.088-.03.059-.065-.134-.18-.332-.35-.752-.35zm-5.078.198a1.24 1.24 0 0 0-.522.082c-.454.169-.67.526-.67.76 0 .051.112.057.141.011.081-.123.21-.31.617-.478.408-.17.73-.146.951-.094.047.012.083-.041.041-.07a.989.989 0 0 0-.558-.211zm5.434 1.423a.651.651 0 0 0-.655.647.652.652 0 0 0 1.307 0 .646.646 0 0 0-.652-.647zm.283.262h.008a.17.17 0 0 1 .17.17c0 .093-.077.17-.17.17a.17.17 0 0 1-.17-.17c0-.09.072-.165.162-.17zm-5.358.076a.752.752 0 0 0-.758.758c0 .42.338.758.758.758s.758-.337.758-.758a.756.756 0 0 0-.758-.758zm.328.303h.01c.112 0 .2.089.2.2 0 .11-.088.197-.2.197a.195.195 0 0 1-.197-.198c0-.107.082-.194.187-.199z"/>]],
	brave = [[<path d="M15.68 0l2.096 2.38s1.84-.512 2.709.358c.868.87 1.584 1.638 1.584 1.638l-.562 1.381.715 2.047s-2.104 7.98-2.35 8.955c-.486 1.919-.818 2.66-2.198 3.633-1.38.972-3.884 2.66-4.293 2.916-.409.256-.92.692-1.38.692-.46 0-.97-.436-1.38-.692a185.796 185.796 0 01-4.293-2.916c-1.38-.973-1.712-1.714-2.197-3.633-.247-.975-2.351-8.955-2.351-8.955l.715-2.047-.562-1.381s.716-.768 1.585-1.638c.868-.87 2.708-.358 2.708-.358L8.321 0h7.36zm-3.679 14.936c-.14 0-1.038.317-1.758.69-.72.373-1.242.637-1.409.742-.167.104-.065.301.087.409.152.107 2.194 1.69 2.393 1.866.198.175.489.464.687.464.198 0 .49-.29.688-.464.198-.175 2.24-1.759 2.392-1.866.152-.108.254-.305.087-.41-.167-.104-.689-.368-1.41-.741-.72-.373-1.617-.69-1.757-.69zm0-11.278s-.409.001-1.022.206-1.278.46-1.584.46c-.307 0-2.581-.434-2.581-.434S4.119 7.152 4.119 7.849c0 .697.339.881.68 1.243l2.02 2.149c.192.203.59.511.356 1.066-.235.555-.58 1.26-.196 1.977.384.716 1.042 1.194 1.464 1.115.421-.08 1.412-.598 1.776-.834.364-.237 1.518-1.19 1.518-1.554 0-.365-1.193-1.02-1.413-1.168-.22-.15-1.226-.725-1.247-.95-.02-.227-.012-.293.284-.851.297-.559.831-1.304.742-1.8-.089-.495-.95-.753-1.565-.986-.615-.232-1.799-.671-1.947-.74-.148-.068-.11-.133.339-.175.448-.043 1.719-.212 2.292-.052.573.16 1.552.403 1.632.532.079.13.149.134.067.579-.081.445-.5 2.581-.541 2.96-.04.38-.12.63.288.724.409.094 1.097.256 1.333.256s.924-.162 1.333-.256c.408-.093.329-.344.288-.723-.04-.38-.46-2.516-.541-2.961-.082-.445-.012-.45.067-.579.08-.129 1.059-.372 1.632-.532.573-.16 1.845.009 2.292.052.449.042.487.107.339.175-.148.069-1.332.508-1.947.74-.615.233-1.476.49-1.565.986-.09.496.445 1.241.742 1.8.297.558.304.624.284.85-.02.226-1.026.802-1.247.95-.22.15-1.413.804-1.413 1.169 0 .364 1.154 1.317 1.518 1.554.364.236 1.355.755 1.776.834.422.079 1.08-.4 1.464-1.115.384-.716.039-1.422-.195-1.977-.235-.555.163-.863.355-1.066l2.02-2.149c.341-.362.68-.546.68-1.243 0-.697-2.695-3.96-2.695-3.96s-2.274.436-2.58.436c-.307 0-.972-.256-1.585-.461-.613-.205-1.022-.206-1.022-.206z"/>]],
	ecosia = [[<path d="M15.198 6.818H8.786v10.48h6.412v-3.342h-3.98v-1.262H13.8V11.42h-2.584v-1.261h3.981zM11.972.06A12.003 12.003 0 0 0 0 12.064a12.003 12.003 0 0 0 10.083 11.848c.068-1.277.196-2.723.434-3.652v-.014c0-.005 0-.007-.01-.012 0-.005-.01-.007-.012-.009 0-.002-.01-.002-.014-.002h-.356c-2.307 0-5.943-.333-6.916-3.45-1.458-4.642 2.025-6.314 3.484-4.97 0 .004.012.008.019.008.01 0 .014 0 .02-.005.01-.005.013-.009.015-.016v-.021c-.322-.945-2.148-6.867 2.64-8.496 4.08-1.369 8.07 1.491 7.461 5.265v.017c0 .007.01.012.012.014 0 .002.012.005.016.005 0 0 .012-.002.016-.005.298-.246 1.603-1.186 2.919-.148 1.247.982.844 3.73-1.627 5.003-.01.002-.014.007-.02.014v.023c0 .01.01.014.015.02.01.004.016.004.023.001 1.596-.239 4.316 1.193 2.11 4.375-1.447 2.1-4.71 2.365-6.168 2.365h-1.071s-.01 0-.012.002c0 .002-.01.005-.012.007 0 .002 0 .005-.01.009v.012c-.021.751.331 2.304.693 3.688A12.003 12.003 0 0 0 24 12.063 12.003 12.003 0 0 0 11.997.06a12.003 12.003 0 0 0-.03 0z"/>]],
	bing = [[<path d="M20.176 15.406a6.48 6.48 0 01-1.736 4.414c1.338-1.47.803-3.869-1.003-4.635-.862-.305-2.488-.85-3.367-1.158a1.834 1.834 0 01-.932-.818c-.381-.975-1.163-2.968-1.548-3.948-.095-.285-.31-.625-.265-.938.046-.598.724-1.003 1.276-.754l3.682 1.888c.621.292 1.305.692 1.796 1.172a6.486 6.486 0 012.097 4.777zm-1.44 1.888c-.264-1.194-1.135-1.744-2.216-2.028-1.527.902-4.853 2.878-6.952 4.13-1.103.68-2.13 1.35-2.919 1.242a2.866 2.866 0 01-2.77-2.325c-.012-.048-.008-.03-.001.01a6.4 6.4 0 00.947 2.653 6.498 6.498 0 005.486 3.022c1.908.062 3.536-1.153 5.099-2.096.292-.188.804-.496 1.332-.831l1.423-1.51c.553-.577.764-1.426.571-2.267zm-12.04 2.97c.422 0 .822-.1 1.173-.29.355-.215.964-.579 1.7-1.018L9.57 4.502c0-.99-.497-1.864-1.257-2.382-.08-.059-2.91-1.901-2.99-1.956-.605-.432-1.523.045-1.5.797v14.887l.417 2.36a2.488 2.488 0 002.455 2.056z"/>]],
	kagi = [[<path d="M14.4829 18.392h-5.109c-1.3827 0-1.6231-1.5076-1.3827-2.1106.1203-.3015.4208-.7236.6612-1.0251.9618.5427 2.1039.8442 3.306.8442 3.847 0 6.9126-3.1357 6.9126-6.9347 0-2.0502-.9016-3.8593-2.2843-5.186l.1805-.1808c.3605-.3618.9016-.603 1.4426-.5427l.8414.0603V0h-1.4425c-1.683 0-3.0656 1.0251-3.6667 2.4724-.6011-.181-1.2622-.3016-1.9234-.3016-3.847 0-6.9126 3.1357-6.9126 6.9347 0 1.5076.481 2.9548 1.3225 4.1005-.1203.1206-.3005.2412-.4208.3015l-.1803.181c-1.3826 1.3266-2.0436 3.015-1.6832 4.9448.1805 1.025 1.0821 2.1105 1.9838 2.7134.601.4222 1.3824.6031 2.1637.6031l5.7706-.2413c.6612 0 1.2623.3015 1.6228.9046L16.4065 24l3.5464-1.206-.6011-1.3268c-.9016-1.8692-2.765-3.0752-4.869-3.0752M12.0186 5.8493c1.8033 0 3.306 1.5075 3.306 3.3165s-1.5027 3.3166-3.306 3.3166-3.306-1.5075-3.306-3.3166c0-1.8693 1.4426-3.3166 3.306-3.3166"/>]],
	startpage = [[<path d="m16.885 14.254.04-.06a8.723 8.723 0 0 0 1.851-4.309c-1.334 0-2.648 0-3.982.04a4.901 4.901 0 0 1-4.758 3.696 4.948 4.948 0 0 1-4.56-3.044 89.632 89.632 0 0 0-3.941.514c1.035 3.697 4.46 6.405 8.501 6.405a8.76 8.76 0 0 0 3.743-.83l.06-.02.04.04 5.455 6.603c.378.454.916.711 1.513.711.458 0 .896-.158 1.234-.435.399-.336.657-.79.697-1.304.04-.514-.1-1.009-.438-1.424zM5.118 8.56c.1-2.59 2.27-4.685 4.918-4.685a4.911 4.911 0 0 1 4.898 4.389c1.314.02 2.608.04 3.922.099C18.616 3.717 14.754 0 10.036 0c-4.858 0-8.82 3.934-8.82 8.758v.178a86.7 86.7 0 0 1 3.902-.376z"/>]],
	perplexity = [[<path d="M22.3977 7.0896h-2.3106V.0676l-7.5094 6.3542V.1577h-1.1554v6.1966L4.4904 0v7.0896H1.6023v10.3976h2.8882V24l6.932-6.3591v6.2005h1.1554v-6.0469l6.9318 6.1807v-6.4879h2.8882V7.0896zm-3.4657-4.531v4.531h-5.355l5.355-4.531zm-13.2862.0676 4.8691 4.4634H5.6458V2.6262zM2.7576 16.332V8.245h7.8476l-6.1149 6.1147v1.9723H2.7576zm2.8882 5.0404v-3.8852h.0001v-2.6488l5.7763-5.7764v7.0111l-5.7764 5.2993zm12.7086.0248-5.7766-5.1509V9.0618l5.7766 5.7766v6.5588zm2.8882-5.0652h-1.733v-1.9723L13.3948 8.245h7.8478v8.087z"/>]],
}
local SLEEP = { { "5", "5 minutes" }, { "15", "15 minutes" }, { "60", "1 hour" }, { "240", "4 hours" }, { "never", "Never" } }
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
				label = "Restart", on_click = function() ui.invoke("update_restart") end,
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
			color = c("text"), label = "Check for updates", disabled = busy,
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
local function tile(letter: string, color: string, logo: string?): any
	return K.div { w = 16, h = 16, rounded = 4, shrink = 0, items = "center", justify = "center", bg = color,
		if logo then ui.svg { w = 11, h = 11, pointer_events = false,
			code = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff">{logo}</svg>` }
		else ui.text { letter, literal = true, text_size = t("note"), weight = 700, color = "#FFFFFF" } }
end
local function smallButton(label: string, run: () -> (), icon: string?): any
	return K.button { h = 28, px = 10, gap = 6, rounded = R.control, items = "center", bg = c("set_control"), hover = { bg = c("set_control_hover") },
		color = c("text"), label = label, on_click = run,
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
		table.insert(engines, { e[1], e[2], function() return tile(string.sub(e[2], 1, 1), e[4], ENGINE_LOGO[e[1]]) end, e[3] })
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
		{ "Notifications", { { seg = "notifications", title = "Show notifications", desc = "Windows also keeps them in its notification centre.", opts = { { "perseus", "In Perseus" }, { "windows", "In Windows" } } } } },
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
			{ label = "Separate sign-ins", icon = "users", checked = sp.own, run = function()
				local own = function() ui.invoke("space_own", i - 1) end
				require("./dialog").ask(if sp.own then { icon = "users", title = L.f("Share sign-ins in {}?", sp.name),
						text = "You're signed out of the sites in this space, and it uses the other spaces' sign-ins.", confirm = "Share", run = own }
					else { icon = "users", title = L.f("Separate sign-ins in {}?", sp.name),
						text = "This space gets its own accounts, such as a second Gmail. Its open pages load again, signed out. Sites with protected video keep the shared sign-ins.", confirm = "Separate", run = own })
			end },
		}
		if #spaces > 1 then
			table.insert(items, "sep")
			table.insert(items, { label = "Delete…", icon = "trash-2", danger = true, run = function()
				require("./dialog").ask { icon = "trash-2", title = L.f("Delete {}?", sp.name),
					text = "Its tabs move to the space before it.", confirm = "Delete", run = function() ui.invoke("space_delete", i - 1) end }
			end })
		end
		table.insert(rows, { lead = function() return K.div { w = 28, h = 28, rounded = 8, items = "center", justify = "center",
				bg = Tk.mix(Tk.live("elevated"), require("./dialog").SPACE_COLORS[(sp.color or 0) + 1], 0.22),
				K.icon(sp.icon, 15, require("./dialog").SPACE_COLORS[(sp.color or 0) + 1]) } end, title = sp.name,
			desc = (if n == 1 then L.f("1 tab") else L.f("{} tabs", n)) .. (if sp.own then " · " .. L.f("Separate sign-ins") else ""),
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
				if #keys == 0 then K.text("None", "label", c("text_muted")) else K.keycaps(keys[1]),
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

-- A small pill beside a title, as About's Beta.
local function badge(text: string): any
	return K.div { h = 20, px = 7, rounded = 10, items = "center", shrink = 0, bg = c("set_control"), K.text(text, "note", c("text_secondary"), { weight = 600 }) }
end

-- Protected video (src/drm.rs): sites whose video needs DRM open in Windows' WebView2 instead of CEF.
local function drmSection(): any?
	local drm = ui.shared("drm", { available = false, sites = {} }):peek()
	if not drm.available then return nil end
	local rows = { { sw = "drm_webview", title = "Play protected video with Windows WebView", badge = "Beta",
		desc = "Netflix, Spotify, Disney+ and other sites that need DRM open in Microsoft's WebView2, which can play them. You may have to sign in to them again." } }
	if get("drm_webview") == "1" then
		table.insert(rows, { icon = "puzzle", title = "Extensions don't work on these sites yet", desc = "Ad blockers and password managers can't reach a page WebView2 shows." })
		table.insert(rows, { sw = "drm_hardware", title = "Hardware DRM",
			desc = "Higher quality on Netflix and other sites, but screenshots and screen sharing of the window come out black while a protected video plays. From the next start." })
		table.insert(rows, { title = "Included sites", desc = table.concat(drm.sites, ", ") })
		for _, r in siteList("drm_sites_extra", "A site that needs DRM and isn't included above.") do table.insert(rows, r) end
	end
	return { "Protected video", rows }
end

-- The devices sites were let reach (src/devices.rs: `api|origin|vid:pid|name`, space-separated), to take back.
local function deviceSection(): any?
	local rows, all = {}, string.split(M.pref("device_sites"), " ")
	for i, entry in all do
		local parts = string.split(entry, "|")
		if #parts == 4 then
			table.insert(rows, { title = (parts[4]:gsub("_", " ")), desc = (parts[2]:gsub("^%a+://", "")), node = K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Remove",
				run = function() local list = table.clone(all) table.remove(list, i) set("device_sites", table.concat(list, " ")) end } })
		end
	end
	return if #rows > 0 then { "Devices sites can use", rows } else nil
end

-- What each site may use (src/permits.rs), to take back: it's asked for again.
local permitted = ui.shared("site_permissions", {})
-- Asked of Chromium as the page opens: what each site was told is kept there.
ui.effect(function()
	if M.settingsRoute:get() ~= "privacy" then return end
	local all = M.pref("permission_sites")
	if all ~= "" then ui.after(0, function() ui.invoke("permissions_look", all) end) end
end)
local function permissionSection(): any?
	local L, rows, all = require("./l10n"), {}, string.split(M.pref("permission_sites"), " ")
	local has = permitted:get() or {}
	for _, origin in all do
		local words = {}
		for _, kind in { { "camera", "Camera" }, { "microphone", "Microphone" }, { "location", "Location" }, { "notifications", "Notifications" } } do
			local yes = (has[origin] or {})[kind[1]]
			if yes ~= nil then table.insert(words, L.f(if yes then "{}: allowed" else "{}: blocked", L.now(kind[2]))) end
		end
		if #words > 0 then
			table.insert(rows, { title = (origin:gsub("^https?://", "")), desc = table.concat(words, ", "), node = K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Forget",
				run = function()
					local list = {}
					for _, o in all do if o ~= origin then table.insert(list, o) end end
					for _, kind in { "camera", "microphone", "location", "notifications" } do ui.invoke("permission_set", `{origin}\n{kind}\nask`) end
					set("permission_sites", table.concat(list, " "))
					ui.invoke("permissions_look", table.concat(list, " "))
				end } })
		end
	end
	return if #rows > 0 then { "What sites can use", rows } else nil
end

---------- Translation ----------
local function translateSections(): { any }
	local G = require("./langs")
	local first = { { sw = "translate", title = "Translate pages", desc = "On pages in another language, a button beside the address at the top." } }
	if M.pref("translate") ~= "1" then return { { nil, first } } end
	table.insert(first, { title = "Translate to", node = K.Select { options = G.options(), w = 190, get = M.translateTo, set = function(v) set("translate_to", v) end } })
	table.insert(first, { sw = "translate_others", title = "Offer for every language", desc = "Off: only the languages below." })
	local rows, listed = {}, {}
	for from in M.translateRules() do listed[from] = true end
	-- A rule as it reads: From [a language] To [another], and what its end does.
	local function rule(last: boolean, from: any, to: any, done: any): any
		return { el = function() return K.row { w_full = true, min_h = 48, px = 16, py = 10, gap = 10, items = "center",
			border_sides = if last then { 0, 0, 0, 0 } else { 0, 0, 1, 0 }, border_color = c("line"),
			K.text("From", "body", c("text_secondary"), { shrink = 0 }), K.Select(from), K.div { w = 8, shrink = 0 },
			K.text("To", "body", c("text_secondary"), { shrink = 0 }), K.Select(to), K.div { grow = 1 }, done } end }
	end
	local function into(but: { [string]: boolean }?): { any }
		local out = G.options(but)
		table.insert(out, 1, { "never", "Don't translate" })
		return out
	end
	for _, lang in G.options() do
		local from = lang[1]
		if listed[from] then
			local others = table.clone(listed)
			others[from] = nil
			table.insert(rows, rule(false,
				{ options = G.options(others), w = 210, get = function() return from end, set = function(v)
					local to = M.translateRules()[from]
					M.setTranslateRule(from, nil)
					M.setTranslateRule(v, if to == v then "never" else to)
				end },
				{ options = into({ [from] = true }), w = 210, get = function() return M.translateRules()[from] or "never" end, set = function(v) M.setTranslateRule(from, v) end },
				K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Remove", run = function() M.setTranslateRule(from, nil) end }))
		end
	end
	-- The one being made: nothing is kept until Add.
	local newFrom, newTo = ui.state("settings_translate_from", ""), ui.state("settings_translate_to", "")
	local function target(): string return if newTo:get() ~= "" then newTo:get() else M.translateTo() end
	local rest = G.options(listed)
	table.insert(rest, 1, { "", "Choose a language" })
	table.insert(rows, rule(true,
		{ options = rest, w = 210, get = function() return newFrom:get() end, set = function(v) newFrom:set(v) end },
		{ options = into(), w = 210, get = target, set = function(v) newTo:set(v) end },
		smallButton("Add", function()
			local from, to = newFrom:peek(), target()
			if from == "" then M.toast("Choose the language to translate from", "languages") return end
			if from == to then M.toast("Choose two different languages", "languages") return end
			newFrom:set("")
			newTo:set("")
			M.setTranslateRule(from, to)
		end)))
	return { { nil, first }, { "Rules by language", rows, desc = if M.pref("translate_others") == "1"
		then "Choose which language to translate from and into which. Languages without a rule go into the one in “Translate to”, above."
		else "Choose which language to translate from and into which. Languages without a rule aren't translated." } }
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
			if get("auto_hide_top") == "1" then
				table.insert(first, { sw = "top_on_newtab", title = "Show it on a new tab", desc = "The address and bookmarks bars stay out while a new tab is open." })
			end
		end
		if (p == "sidebar" and get("show_sidebar") ~= "1") or (get("auto_hide_top") == "1" and (p ~= "sidebar" or get("sidebar_bar") == "page")) then
			table.insert(first, { sw = "loading_bar", title = "Loading bar", desc = "A thin line at the window's top while a page loads and the bars are hidden." })
		end
		if p == "compact" then table.insert(first, { sw = "expand_on_hover", title = "Expand on hover", desc = "Hovering the address shows the full bar over the page." }) end
		if p == "compact" or p == "docked" then table.insert(first, { seg = "tab_size", title = "Tab size", opts = TAB_SIZE }) end
		local newTab: { any } = {
			{ sel = "nt_live", title = "Living wallpaper", desc = "It moves, and its sky follows the time of day.", opts = require("./living").OPTIONS, w = 150 },
			{ sw = "nt_clock", title = "Clock and date" },
			{ sw = "nt_weather", title = "Weather", desc = "From Open-Meteo, for the city you choose. Perseus never looks for where you are." },
			{ sw = "nt_sites", title = "Favourites", desc = "Your first bookmarks, under the search field." },
			{ sw = "nt_recent", title = "Continue where you left off", desc = "The last pages you closed, as pictures, when the window has room for them." }
		}
		if get("nt_weather") == "1" or get("nt_live") == "weather" then
			table.insert(newTab, 4, { btn = if get("nt_city") ~= "" then get("nt_city") else "Choose…", title = "City", run = function() require("./widgets").city() end })
		end
		return {
			{ nil, first },
			{ "Colour", {
				{ seg = "theme", title = "Theme", opts = { { "dark", "Dark" }, { "light", "Light" }, { "system", "System" } } },
				{ tint = true, title = "Tint", desc = (function() for _, t in Tk.TINTS do if t[1] == get("tint") then return t[2] end end return "Stone" end)() },
				{ seeds = true, title = "Accent colour", desc = "Over the tint: its page and window take this colour's hue." },
				{ sw = "site_color", title = "Colour of the site", desc = "The window takes the colour of the site you're on, from its icon. Black, white and grey ones leave it as it is." },
				{ seg = "text_size", title = "Text size", opts = { { "1", "Small" }, { "2", "Default" }, { "3", "Large" }, { "4", "Larger" } } } } },
			{ "New tab", newTab },
			{ "Address bar", {
				{ seg = "omnibox_style", title = "Search box", desc = "Where Ctrl+L and a click on the address open it.", opts = { { "docked", "In the bar" }, { "floating", "Centred" } } },
				{ sw = "show_full_url", title = "Show full address" },
				{ seg = "bookmarks_bar", title = "Bookmarks bar", opts = { { "always", "Always" }, { "newtab", "New tab" }, { "never", "Never" } } } } },
			{ "Toolbar", {
				{ sw = "assistant_button", title = "Assistant button", desc = "On web pages. It opens the chat beside the page." },
				{ sw = "downloads_button", title = "Downloads button" },
				{ sw = "extensions_button", title = "Extensions button" },
				{ sw = "reader_button", title = "Reader mode button", desc = "Beside the address at the top, on pages with an article to read." } } },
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
				{ sw = "close_notice", title = "Show a notice when a tab closes", desc = "At the window's bottom, with Undo. Ctrl+Shift+T reopens a tab either way." },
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
			{ "Sites focus mode holds back", siteList("focus_sites", "They don't open until focus mode ends. Start it from the spaces menu.") },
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
	elseif id == "translate" then
		return translateSections()
	elseif id == "ask" then
		return require("./ask").sections()
	elseif id == "ai" or id:sub(1, 3) == "ai_" then
		return require("./aisettings").sections(id, recorder)
	elseif id == "performance" then
		local saving = get("memory_saver") == "1"
		local out = {
			{ nil, {
				{ sw = "memory_saver", title = "Memory saver", desc = "Tabs you haven't used in a while go to sleep and give back their memory. A sleeping tab wakes as you open it." },
				{ sel = "sleep_after", title = "Sleep tabs after", off = not saving, opts = SLEEP },
				{ sw = "keep_pinned_awake", title = "Keep pinned tabs awake", off = not saving },
				{ sw = "wake_picture", title = "Show a picture while a tab wakes", desc = "The page's last picture, in dots, until it has loaded." },
				{ btn = "Sleep now", title = "Put other tabs to sleep", desc = "Every tab but the one you're on, now.",
					run = function() ui.invoke("tab_sleep_others", M.active:peek()) M.toast("Other tabs asleep", "moon") end } } },
			{ "Memory by tab", { { el = memoryRows } } },
			{ "Never put to sleep", siteList("never_sleep", "Sites that keep running, like music or chat.") },
			{ "Put to sleep sooner", siteList("sleep_soon", "Sites that sleep after 5 minutes, whatever the time above.") },
			{ "Back and forward", { { sw = "instant_back", title = "Instant back and forward", desc = "Keeps pages you leave ready to show at once. From the next start." } } },
			{ "Developer", { { sw = "dev_frames", title = "Show frame counter", desc = "Frames a second, in the window's corner." } } },
		}
		local drm = drmSection()
		if drm then table.insert(out, #out, drm) end
		return out
	elseif id == "extensions" then
		return extensionSections()
	elseif id == "privacy" then
		local sections = { { nil, {
			{ sw = "block_trackers", title = "Block trackers and ads", desc = "The address bar's site menu turns it off for one site." },
			{ sw = "cookie_decline", title = "Decline cookie notices", desc = "Presses the button that refuses, when a notice has one. The address bar's site menu turns it off for one site." },
			{ sw = "https_only", title = "Always use secure connections", desc = "Asks before opening a site that doesn't have one." },
			{ sw = "safe_sites", title = "Warn about dangerous sites", desc = "Checked on this computer against public lists from malware-filter. The sites you visit are never sent." },
			{ sw = "history_text", title = "Search what pages say", desc = "Keeps the text of pages you open, private emails and bank pages included, so History can find it. It stays on this computer." },
			{ btn = "Clear", title = "Clear browsing data", desc = "History and cookies.", run = clearData } } } }
		table.insert(sections, { "Sites where nothing is blocked", siteList("block_off_sites", "Ads and trackers show there.") })
		if M.pref("cookie_decline") == "1" then table.insert(sections, { "Sites where you answer cookie notices", siteList("cookie_off_sites", "Perseus leaves the notice for you.") }) end
		local permits = permissionSection()
		if permits then table.insert(sections, permits) end
		local devices = deviceSection()
		if devices then table.insert(sections, devices) end
		-- Help improve Perseus (telemetry.rs): only in a build that can send, and never in a private window.
		if ui.shared("telemetry", { ready = false }):get().ready then
			table.insert(sections, { "Help improve Perseus", {
				{ sw = "telemetry_crashes", title = "Send crash reports", desc = "Where Perseus broke, so it gets fixed. From the next start." },
				{ sw = "telemetry_usage", title = "Share anonymous usage", desc = "Which features get used and how fast Perseus runs, with a random ID. Never the sites you visit or what you type." },
				{ btn = "Open", title = "What's sent", desc = "Every detail, on Perseus's privacy page.",
					run = function() ui.invoke("tab_open", "https://perseus-browser.vercel.app/privacy") end } } })
		end
		return sections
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
			{ "Move passwords", {
				{ btn = "Import", title = "Import passwords", desc = "A CSV file from another browser or password manager.", run = function() ui.invoke("pw_import") end },
				if #(p.logins or {}) > 0 then { btn = "Export", title = "Export passwords", desc = "A CSV file that other apps can read.", run = function()
					require("./dialog").ask { icon = "lock", title = "Export your passwords?", text = "Anyone who opens the file can read every password. Delete it once you've used it.",
						confirm = "Export", run = function() ui.invoke("pw_export") end }
				end } else nil } },
			{ "Never saved", never },
			{ "Offering", { { sw = "save_passwords", title = "Offer to save passwords", desc = "After you sign in on a site. Passwords are kept on this computer, sealed to your Windows account." } } },
		}
	elseif id == "autofill" then
		local A, D = require("./autofill"), require("./dialog")
		local function send(kind: string, i: number?) return function(v: any) v.kind, v.i = kind, i ui.invoke("autofill_save", ui.json.encode(v)) end end
		local function editAddress(i: number?)
			local e = i and A.kept:peek().addresses[i] or {}
			local fields = {}
			for _, f in { { "name", "Full name", true }, { "street-address", "Street and number", true }, { "address-line2", "Apartment, suite", true }, { "address-level2", "City" },
				{ "address-level1", "State" }, { "postal-code", "Postal code" }, { "country-name", "Country" }, { "email", "Email" }, { "tel", "Phone" } } do
				table.insert(fields, { key = f[1], label = f[2], wide = f[3], value = e[f[1]] })
			end
			D.ask { icon = "map-pin", title = if i then "Edit address" else "Add an address", confirm = "Save", fields = fields, run = send("address", i and i - 1) }
		end
		local function rows(kind: string, list: { any }, none: string): { any }
			local out = {}
			for i, e in list do
				local a, b = A.lines(kind, e)
				local actions = { { icon = "trash-2", tip = "Delete", run = function()
					D.ask { icon = "trash-2", title = if kind == "card" then "Delete this card?" else "Delete this address?", text = a, confirm = "Delete",
						run = function() ui.invoke("autofill_delete", `{kind} {i - 1}`) end }
				end } }
				if kind == "address" then table.insert(actions, 1, { icon = "pencil", tip = "Edit", run = function() editAddress(i) end }) end
				table.insert(out, { title = a, desc = b, actions = actions })
			end
			if #out == 0 then out = { { info = "", title = none } } end
			return out
		end
		local addresses = rows("address", A.kept:peek().addresses or {}, "No addresses")
		table.insert(addresses, { btn = "Add", title = "Add an address", run = function() editAddress() end })
		local cards = rows("card", A.kept:peek().cards or {}, "No cards")
		table.insert(cards, { btn = "Add", title = "Add a card", desc = "Without its security code: you type that when you pay.", run = function()
			D.ask { icon = "credit-card", title = "Add a card", confirm = "Save", run = send("card"), fields = {
				{ key = "cc-number", label = "Card number", wide = true }, { key = "cc-name", label = "Name on card", wide = true },
				{ key = "cc-exp-month", label = "Month (MM)" }, { key = "cc-exp-year", label = "Year (YYYY)" } } }
		end })
		return {
			{ nil, { { sw = "autofill", title = "Offer on forms", desc = "You choose what to fill. A card asks for Windows Hello first." } } },
			{ "Addresses", addresses },
			{ "Cards", cards },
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
		return { { nil, { { el = function() return ST.account() end, bare = true, title = "Your account" } } } }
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
			color = c("text"), label = r.btn,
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
			if r.badge then K.row { gap = 8, items = "center", K.text(r.title, "body", c("text"), { weight = 500 }), badge(r.badge) }
				else K.text(r.title, "body", c("text"), { weight = 500 }),
			r.desc and K.text(r.desc, "small", c("text_tertiary"), { wrap = true, w_full = true }) or nil,
			r.under },
		control(r),
	}
end

---------- The page ----------

-- Every row whose title or line holds what's searched, under its page's name.
local function results(q: string): { any }
	local out = {}
	local lq = q:lower()
	local function scan(id: string)
		for _, s in sections(id) do
			for _, r in s[2] do
				local function has(s: any) return type(s) == "string" and s:lower():find(lq, 1, true) end
				if not r.el and (has(r.title) or has(r.desc)) then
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
				elseif route == "autofill" then ui.json.encode(require("./autofill").kept:get())
				elseif route == "privacy" then M.pref("device_sites") .. "|" .. M.pref("block_off_sites") .. "|" .. M.pref("cookie_off_sites") .. M.pref("cookie_decline") .. "|" .. ui.json.encode(permitted:get() or {})
				elseif route == "shortcuts" then M.pref("keymap")
				elseif route == "ai" or route:sub(1, 3) == "ai_" then require("./aisettings").key(route)
				elseif route == "translate" then M.pref("translate") .. M.pref("translate_others") .. M.pref("translate_langs") .. M.translateTo() .. require("./l10n").lang:get()
				elseif route == "extensions" then ui.json.encode(ui.shared("extensions", {}):get()) .. M.pref("show_ext_ids")
				elseif route == "performance" then get("memory_saver") .. M.pref("never_sleep") .. "|" .. M.pref("sleep_soon")
				elseif route == "tidy_tabs" then get("archive_idle") .. #M.archived:get() .. M.pref("focus_sites")
				elseif route == "spaces" then ui.json.encode(M.spaces:get()) .. M.space:get() .. #M.tabs:get() .. ui.json.encode(ui.shared("profiles", {}):get())
				-- Not every tick of a download: the row follows those itself.
				elseif route == "account" then ui.json.encode(acct:get()) .. M.pref("card_style")
				elseif route == "about" then (function() local u = update:get() return `{u.ready}|{u.store}|{u.version}` end)() else ""
			return { (if q ~= "" then "search:" .. q else route) .. "|" .. get("placement") .. get("sidebar_bar") .. "|" .. vault }
		end), function(full: string)
			local key = full:match("^(.-)|")
			local blocks = { w_full = true, gap = 0 }
			if key:sub(1, 7) == "search:" then
				local found = results(key:sub(8))
				local card = { w_full = true, gap = 0, rounded = 12, bg = c("panel"), border = 1, border_color = c("line"), overflow = "hidden" }
				for i, f in found do table.insert(card, row(K.merge(table.clone(f[2]), { desc = f[1] .. (if type(f[2].desc) == "string" then " · " .. f[2].desc else "") }), i == #found)) end
				if #found == 0 then table.insert(card, row({ info = "", title = "Nothing matches" }, true)) end
				table.insert(blocks, K.column(card))
				return K.column(blocks)
			end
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
				elseif s[1] then table.insert(blocks, K.text(s[1], "label", c("text_secondary"), { weight = 500, mt = 8, mb = if s.desc then 4 else 8, on_mount = mount })) end
				if s.desc then table.insert(blocks, K.text(s.desc, "small", c("text_tertiary"), { wrap = true, w_full = true, mb = 10 })) end
				-- A page of its own making (Your account) stands without the card round it.
				if s[2][1] and s[2][1].bare then
					table.insert(blocks, s[2][1].el())
				else
					local card = { w_full = true, gap = 0, rounded = 12, bg = c("panel"), border = 1, border_color = c("line"), overflow = "hidden", mb = 18 }
					for i, r in s[2] do table.insert(card, row(r, i == #s[2])) end
					table.insert(blocks, K.column(card))
				end
			end
			return K.column(blocks)
		end, { key = function(k) return k end }) }
end

---------- Your account (src/account.rs) ----------
local L = require("./l10n")
local function isPt(): boolean return L.lang:get() == "pt" end
-- A string in the language picked (what builds with it is built again as the language changes).
local function tr(s: string): string return if isPt() then L.now(s) else s end
local function whoLabel(): string return if acct:get().signed_in then Cards.who(acct:get()) else tr("Sign in") end

local MONTHS = {
	en = { "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec" },
	pt = { "jan.", "fev.", "mar.", "abr.", "maio", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez." },
}
local function dateParts(iso: string?): (number, number, number)
	local y, m, d = (iso or os.date("%Y-%m-%d")):match("^(%d+)-(%d+)-(%d+)")
	return tonumber(y) or 2026, tonumber(m) or 1, tonumber(d) or 1
end
-- "26 Nov 2026" / "26 de nov. de 2026".
local function longDate(iso: string?): string
	local y, m, d = dateParts(iso)
	return if isPt() then `{d} de {MONTHS.pt[m]} de {y}` else `{d} {MONTHS.en[m]} {y}`
end
-- "MEMBER SINCE NOV 2026" / "MEMBRO DESDE NOV. DE 2026".
local function since(iso: string?): string
	local y, m = dateParts(iso)
	return if isPt() then `MEMBRO DESDE {MONTHS.pt[m]:upper()} DE {y}` else `MEMBER SINCE {MONTHS.en[m]:upper()} {y}`
end

-- The account's card: a printed ticket whatever the theme, in the style picked (ui/cards.luau).
local cardEl: any = nil
local function stamp(text: string, paper: string, color: string, rot: number, right: number, top: number): any
	return K.div { absolute = true, right = right, top = top, rotate = rot, px = 8, py = 4, rounded = 6, border = 1.5, border_color = color,
		bg = paper, pointer_events = false, K.text(text, "section", color, { weight = 700, literal = true }) }
end
local function memberCard(a: any, preview: boolean): any
	local cd = if preview then {} else (a.card or {})
	local s = if preview then Cards.LIST[1] else Cards.worn(a)
	local num = if cd.number then string.format("Nº %04d", cd.number) else "Nº ····"
	local name = if preview then tr("You") else whoLabel()
	local cohort = string.format(if isPt() then "TURMA %02d BETA" else "COHORT %02d BETA", cd.cohort or 3)
	return K.column { w = 280, h = 400, shrink = 0, rounded = 20, p = 20, gap = 0, bg = s.bg, border = 1, border_color = s.edge,
		relative = true, overflow = "hidden", opacity = if preview then 0.55 else 1, label = "Your Perseus card",
		on_mount = function(el) if not preview then cardEl = el end end,
		K.row { w_full = true, items = "center",
			K.text("perseus.", "lead", s.ink, { weight = 700, grow = 1, literal = true }),
			K.text(num, "label", s.ink2, { font = "mono", literal = true }) },
		K.div { w_full = true, grow = 1, items = "center", justify = "center", Cards.picture(s, 6) },
		K.text(name, "display", s.ink, { weight = 600, literal = true, truncate = true, w_full = true }),
		K.text(tr(cd.title or "Beta tester"):upper(), "section", s.ink3, { weight = 600, mt = 4, literal = true }),
		K.div { w_full = true, h = 1, bg = s.edge, mt = 16, mb = 12 },
		K.row { w_full = true, items = "center", gap = 8,
			K.text("PERSEUS", "section", s.ink2, { weight = 700, literal = true }),
			K.div { w = 1, h = 10, bg = s.edge },
			K.text(longDate(cd.joined_at), "section", s.ink2, { literal = true }) },
		stamp(cohort, s.bg, s.stamps[1], -9, 14, 188),
		stamp(since(cd.joined_at), s.bg, s.stamps[2], 6, 40, 228) }
end
-- The card's styles, three to a row: a press puts one on; one that's still closed says in how many days it opens.
local function stylePicker(a: any): any
	local iso = (a.card or {}).joined_at
	local grid: any = { w = 280, gap = 8 }
	local line: any = nil
	for i, s in Cards.LIST do
		if i % 3 == 1 then line = { w_full = true, gap = 8 } end
		local left, on = Cards.left(s, iso), Cards.worn(a).id == s.id
		local note = if left == 0 then tr(s.name) elseif left == 1 then L.f("{}: opens tomorrow", tr(s.name)) else L.f("{}: opens in {} days", tr(s.name), left)
		table.insert(line, K.column { w = 88, gap = 4, items = "center", role = "radio", checked = on, label = note, disabled = left > 0, focusable = left == 0,
			on_click = function() if left == 0 then M.setPref("card_style", s.id) end end,
			on_key = function(e) if left == 0 and (e.key == "Enter" or e.key == " ") then M.setPref("card_style", s.id) return true end return false end,
			K.div { w = 88, h = 64, rounded = 10, bg = s.bg, border = if on then 2 else 1, border_color = if on then c("text") else c("line"),
				items = "center", justify = "center", overflow = "hidden", relative = true,
				K.div { opacity = if left > 0 then 0.25 else 1, Cards.picture(s, 2) },
				left > 0 and K.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, items = "center", justify = "center",
					K.icon("lock", 14, s.ink) } or nil },
			K.text(tr(s.name), "small", if on then c("text") else c("text_secondary"), { literal = true, weight = if on then 600 else 400 }),
			left > 0 and K.text(if left == 1 then tr("tomorrow") else L.f("in {} days", left), "note", c("text_tertiary"), { literal = true }) or nil })
		if i % 3 == 0 or i == #Cards.LIST then table.insert(grid, K.row(line)) end
	end
	return K.column { gap = 8, mt = 8, role = "radiogroup", label = "Card style",
		K.text("Card style", "label", c("text_secondary"), { weight = 500 }), K.column(grid) }
end
-- The card as a picture: copied, or saved to Downloads.
local function cardShot(save: boolean)
	if not cardEl then return end
	ui.invoke("account_card", `{cardEl.x},{cardEl.y},{cardEl.width},{cardEl.height}` .. (if save then ",save" else ""))
	if not save then M.toast("Card copied", "check") end
end
local function pill(label: string, icon: string, run: () -> ()): any
	return K.button { h = 32, px = 14, gap = 6, rounded = 16, items = "center", label = label, bg = c("raised"), hover = { bg = c("selected") },
		color = c("text"), on_click = run, K.icon(icon, 14, c("text_secondary")),
		ui.text { tr(label), literal = true, text_size = t("label"), weight = 600, color = "currentColor" } }
end

local function block(heading: string?, rows: { any }): any
	local card: any = { w_full = true, gap = 0, rounded = 12, bg = c("panel"), border = 1, border_color = c("line"), overflow = "hidden", mb = 18 }
	for i, r in rows do table.insert(card, row(r, i == #rows)) end
	return K.column { w_full = true, gap = 0, heading and K.text(heading, "label", c("text_secondary"), { weight = 500, mb = 8 }) or nil, K.column(card) }
end

local function syncDesc(a: any): string
	local s = a.sync or {}
	if not s.on then return tr("Off. Nothing leaves this computer.") end
	if s.busy then return tr("Syncing…") end
	if (s.error or "") ~= "" then return tr(s.error) end
	if (s.at or 0) == 0 then return tr("Not synced yet") end
	local d = math.max(0, os.time() - s.at)
	return if d < 60 then tr("Just now") elseif d < 3600 then L.f("{} min ago", d // 60) elseif d < 86400 then L.f("{} h ago", d // 3600) else L.f("{} days ago", d // 86400)
end

-- Signing in: the email, then the code it was sent (Esc goes back to the email).
local emailIn = ui.state("acct_email", "")
local codeIn = ui.state("acct_code", "")
local function signIn(a: any): any
	local codeStep = a.stage == "code" or a.stage == "verifying"
	local busy = a.stage == "sending" or a.stage == "verifying"
	local action = if a.stage == "sending" then "Sending…" elseif a.stage == "verifying" then "Signing in…" elseif codeStep then "Sign in" else "Email me a code"
	local function go()
		if busy then return end
		if codeStep then ui.invoke("account_verify", codeIn:peek()) else codeIn:set("") ui.invoke("account_send", emailIn:peek()) end
	end
	local function keys(e: any): boolean
		if e.key == "Enter" then go() return true end
		if e.key == "Escape" then if codeStep then ui.invoke("account_back") else M.closeSettings() end return true end
		return false
	end
	return K.column { grow = 1, min_w = 0, gap = 0, pt = 8,
		K.text(if codeStep then "Check your email" else "Sign in to sync", "heading", c("text"), { weight = 600 }),
		K.text(if codeStep then L.f("We sent a code to {}. Not there? Check your spam folder.", a.email) else tr("Your history, bookmarks and extensions on every computer. No password: we email you a code."),
			"body", c("text_secondary"), { wrap = true, w_full = true, mt = 6, mb = 18, literal = true }),
		ui.input { value = if codeStep then codeIn else emailIn, w_full = true, h = 38, px = 12, rounded = 10, bg = c("panel"), border = 1,
			border_color = c("line"), color = c("text"), text_size = t("field"), placeholder_color = c("text_muted"),
			placeholder = if codeStep then tr("Code from the email") else "you@example.com",
			label = if codeStep then "Code from the email" else "Email", focus = { border = 1, border_color = c("line_focus") },
			on_mount = function(el) ui.after(60, function() el:focus() end) end, on_key = keys },
		(a.error or "") ~= "" and K.text(a.error, "small", c("error"), { wrap = true, w_full = true, mt = 8 }) or nil,
		K.row { w_full = true, gap = 14, items = "center", mt = 14,
			K.button { h = 34, px = 16, rounded = 17, items = "center", bg = c("ink"), hover = { bg = c("ink_hover") }, color = c("on_ink"),
				label = action, on_click = go, opacity = if busy then 0.6 else 1,
				ui.text { tr(action), literal = true, text_size = t("label"), weight = 600, color = "currentColor" } },
			codeStep and K.row { role = "link", label = "Use another email", hover = { opacity = 0.75 }, on_click = function() ui.invoke("account_back") end,
				K.text("Use another email", "label", c("text_secondary"), { weight = 500 }) } or nil } }
end

function ST.account(): any
	local a = acct:peek()
	if not a.configured then
		return block(nil, { { icon = "circle-user", title = "Accounts aren't available here",
			desc = if a.private then "Private windows don't sign in." else "This copy of Perseus was built without them." } })
	end
	if not a.signed_in then
		return K.row { w_full = true, gap = 32, items = "start", memberCard(a, true), signIn(a) }
	end
	local name = whoLabel()
	local syncRows = {
		{ title = "Sync this computer", desc = "History, bookmarks, extensions, settings and open tabs. Only your computers can read them.",
			node = K.switch(function() return acct:get().sync.on end, function(on) ui.invoke("sync_toggle", on) end) },
		{ title = "Last sync", desc = syncDesc(a), btn = "Sync now", off = not a.sync.on, run = function() ui.invoke("sync_now") end },
	}
	if a.sync.on then
		table.insert(syncRows, 2, { title = "Sync saved passwords", desc = "Windows asks for your PIN before turning it on.",
			node = K.switch(function() return acct:get().sync.passwords end, function(on) ui.invoke("sync_passwords", on) end) })
	end
	-- The recovery code (src/vault.rs): what's synced opens only with it.
	if a.sync.on and a.sync.locked then
		table.insert(syncRows, 2, { title = "Recovery code needed", desc = "It's in Settings › Account on a computer that already syncs.",
			btn = "Enter code", run = function()
				require("./dialog").ask { icon = "lock", title = "Enter your recovery code", text = "It has 26 letters and numbers.", value = "", confirm = "Start syncing",
					run = function(v: string) ui.invoke("sync_code", v) end }
			end })
		table.insert(syncRows, 3, { title = "Lost the code?", desc = "Delete what's in the cloud and make a new code.",
			btn = "Start over", run = function()
				require("./dialog").ask { icon = "trash-2", title = "Delete what's synced and start over?", confirm = "Delete and start over",
					text = "Only what's in the cloud is deleted, and it can't be brought back. Your other computers will ask for the new code.",
					run = function() ui.invoke("sync_over") end }
			end })
	elseif (a.sync.code or "") ~= "" then
		table.insert(syncRows, { title = "Recovery code",
			desc = if a.sync.code_saved then "You'll need it to sync a new computer." else "Save it somewhere safe. A new computer can't sync without it.",
			btn = "Show code", run = function()
				require("./dialog").ask { icon = "lock", title = "Your recovery code", confirm = "Copy code", cancel = "Close",
					text = a.sync.code, run = function() ui.clipboard.write(a.sync.code) ui.invoke("sync_code_saved") M.toast("Recovery code copied") end }
			end })
	end
	for _, o in a.offers or {} do
		table.insert(syncRows, { icon = "puzzle", title = o.name, desc = "On your other computers",
			node = K.row { gap = 4, items = "center",
				smallButton("Add", function() ui.invoke("sync_ext_add", o.id) end),
				K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Don't offer it again", run = function() ui.invoke("sync_ext_dismiss", o.id) end } } })
	end
	return K.row { w_full = true, gap = 32, items = "start",
		K.column { shrink = 0, gap = 12, items = "center",
			memberCard(a, false),
			K.row { gap = 8, pill("Save picture", "share", function() cardShot(true) end), pill("Copy", "copy", function() cardShot(false) end) },
			stylePicker(a) },
		K.column { grow = 1, min_w = 0, gap = 0,
			block("Profile", { {
				lead = function() return K.div { w = 36, h = 36, rounded = 18, items = "center", justify = "center", bg = c("set_control"),
					K.text(Cards.initial(a), "body", c("text"), { weight = 600, literal = true }) } end,
				title = name, desc = a.email, btn = "Edit",
				run = function()
					require("./dialog").ask { icon = "pencil", title = "Your name", text = "It's the name on your card.", value = name, confirm = "Save",
						run = function(v: string) ui.invoke("account_rename", v) end }
				end } }),
			block("Sync", syncRows),
			block("Signed in on", { { icon = "monitor", title = a.device, desc = "This PC", btn = "Sign out",
				run = function()
					require("./dialog").ask { icon = "circle-user", title = "Sign out of Perseus?", confirm = "Sign out",
						text = "Your history and bookmarks stay on this computer. They stop syncing.",
						run = function() ui.invoke("account_sign_out") end }
				end } }) } }
end

---------- Settings: a card over the window (M.openSettings) ----------
local small = ui.state("settings_nav_small", M.pref("settings_nav_small") == "1")
local searchEl: any = nil

-- The nav's hover: the menus' sliding highlight (K.hoverSlide), under the rows.
local navHl, navSlide = K.hoverSlide(0, 8)
-- o: id, label, icon, sub (indented, no icon), on (when it's lit), lead (in place of the icon), trail, literal.
local function navRow(o: any): any
	local el: any = nil
	local narrow = small:peek()
	local on = o.on or function() return M.settingsRoute:get() == o.id and search:get() == "" end
	local function go() search:set("") M.settingsRoute:set(o.id) end
	local props: any = {
		w_full = true, h = 32, pl = if o.sub then 36 elseif narrow then 0 else 10, pr = if narrow then 0 else 8, gap = 10, rounded = 8,
		items = "center", justify = if narrow then "center" else "start", role = "button", label = o.label, focusable = true,
		bg = function() return if on() then c("selected") else "#00000000" end,
		on_mount = function(e)
			el = e
			-- The page open is one the list has to scroll to.
			if o.sub and M.settingsRoute:peek() == o.id then ui.after(60, function() if e.mounted then e:scroll_into_view() end end) end
		end, on_hover = function(inside: boolean) navSlide(el, inside) end,
		on_click = go, on_key = function(e) if e.key == "Enter" or e.key == " " then go() return true end return false end,
		o.lead or (o.icon and K.icon(o.icon, 15, function() return if on() then c("text") else c("text_secondary") end)) or nil,
		(not narrow) and K.text(o.label, "body", function() return if on() then c("text") else c("text_secondary") end,
			{ weight = function() return if on() then 500 else 400 end, grow = 1, min_w = 0, truncate = true, literal = o.literal }) or nil,
		(not narrow) and o.trail or nil,
	}
	-- Collapsed, each icon says its name beside it.
	if narrow then
		K.tipProps(props, o.label)
		props.tooltip_placement = { side = "right", align = "center", offset = 8 }
	end
	return K.row(props)
end

local function toggleSmall()
	local v = not small:peek()
	small:set(v)
	M.setPref("settings_nav_small", if v then "1" else "0")
end

local function modalNav(narrow: boolean): any
	local items: any = { w = if narrow then 56 else 248, h_full = true, shrink = 0, gap = 2, relative = true, px = if narrow then 8 else 10,
		pt = 14, pb = 10, bg = c("panel"), border_sides = { 0, 1, 0, 0 }, border_color = c("line"), label = "Settings pages" }
	if narrow then
		table.insert(items, K.row { w_full = true, justify = "center", mb = 8,
			K.iconButton { icon = "search", size = 32, glyph = 15, tip = "Search settings", keys = "/",
				run = function() toggleSmall() ui.after(80, function() if searchEl then searchEl:focus() end end) end } })
	else
		table.insert(items, K.row { w_full = true, h = 32, px = 10, gap = 8, rounded = 8, items = "center", bg = c("raised"), mb = 8,
			K.icon("search", 13, c("text_muted")),
			ui.input { value = search, grow = 1, min_w = 0, placeholder = tr("Search"), placeholder_color = c("text_muted"),
				bg = "#00000000", border = 0, px = 0, text_size = t("body"), color = c("text"), focus = { border = 0 },
				label = "Search settings", on_mount = function(el) searchEl = el end,
				on_key = function(e)
					if e.key == "Escape" then if search:peek() ~= "" then search:set("") else M.closeSettings() end return true end
					return false
				end },
			K.div { h = 18, min_w = 18, px = 4, rounded = 4, items = "center", justify = "center", border = 1, border_color = c("line_strong"),
				K.text("/", "small", c("text_muted"), { literal = true }) } })
	end
	-- The pages scroll when they don't fit (Assistant and Privacy open many).
	local outer = items
	items = { w_full = true, gap = 2, relative = true, navHl }
	-- Who's signed in, at the top: the account's page.
	table.insert(items, navRow { id = "account", label = whoLabel(), literal = true,
		lead = ui.switch(function() return if acct:get().signed_in then "in" else "out" end, {
			["in"] = function() return K.div { w = 20, h = 20, rounded = 10, shrink = 0, items = "center", justify = "center", bg = c("set_control"),
				K.text(Cards.initial(acct:get()), "small", c("text"), { weight = 600, literal = true }) } end,
			out = function() return K.icon("circle-user", 15, c("text_secondary")) end }) })
	table.insert(items, K.div { h = 6 })
	local group = 2
	for _, r in ROUTES do
		if r[1] ~= "account" then
			if r[4] ~= group then
				group = r[4]
				table.insert(items, K.div { h = 10 })
			end
			if r[5] then
				-- A page with pages under it (Privacy & security): they show while one of them is open.
				local ids = {}
				for _, sub in r[5] do ids[sub[1]] = true end
				local inside = function() local rt = M.settingsRoute:get() return ids[rt] == true or rt:sub(1, 9) == "passwords" end
				table.insert(items, navRow { id = r[1], label = r[2], icon = r[3],
					on = function() return M.settingsRoute:get() == r[1] and search:get() == "" end,
					trail = K.icon(function() return if inside() then "chevron-down" else "chevron-right" end, 13, c("text_muted")) })
				if not narrow then
					local subs: any = { w_full = true, gap = 2 }
					for _, sub in r[5] do
						if sub[1] ~= r[1] then table.insert(subs, navRow { id = sub[1], label = sub[2], sub = true }) end
					end
					table.insert(items, ui.show(inside, K.column(subs)))
				end
			else
				table.insert(items, navRow { id = r[1], label = r[2], icon = r[3] })
			end
		end
	end
	table.insert(outer, ui.scroll { w_full = true, grow = 1, min_h = 0, fade = { 0, 24 }, K.column(items) })
	items = outer
	table.insert(items, K.row { w_full = true, justify = if narrow then "center" else "start",
		K.iconButton { icon = "panel-left", size = 32, glyph = 15, tip = if narrow then "Show labels" else "Hide labels", run = toggleSmall } })
	return K.column(items)
end

local function pane(): any
	return K.column { grow = 1, min_w = 0, h_full = true,
		K.row { w_full = true, h = 64, shrink = 0, pl = 32, pr = 14, items = "center", gap = 12,
			K.text(function()
				local q = search:get():gsub("%s", "")
				return if q ~= "" then tr("Results") else tr(title(M.settingsRoute:get()))
			end, "page_title", c("text"), { weight = 500, grow = 1, literal = true }),
			K.iconButton { icon = "x", size = 30, glyph = 15, tip = "Close", keys = "Esc", run = M.closeSettings } },
		ui.scroll { grow = 1, w_full = true, min_h = 0,
			K.column { w_full = true, px = 32, pt = 4, pb = 32, page() } } }
end

local veil = ui.state("settings_veil", 0)
ui.effect(function()
	if not M.settingsOpen:get() then return end
	veil:set(0)
	anime.animate(veil, { value = 1, duration = Tk.motion.medium, ease = Tk.ease.out })
end)
local function cardKeys(e: any): boolean
	if e.key == "Escape" then
		if M.settingsRoute:peek() == "account" and acct:peek().stage == "code" then ui.invoke("account_back") else M.closeSettings() end
		return true
	end
	if e.key == "/" then
		if small:peek() then toggleSmall() end
		ui.after(60, function() if searchEl then searchEl:focus() end end)
		return true
	end
	return false
end

-- Over the window: its picture blurred and dimmed behind (a press there closes), the card in the middle, opaque
-- as it scales in.
function ST.modal(): any
	return ui.show(function() return M.settingsOpen:get() end, ui.div {
		absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 98, items = "center", justify = "center",
		ui.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, opacity = veil, bg = c("window"), on_click = M.closeSettings, label = "Close Settings",
			ui.image { src = "host:settings_shot", absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "fill", pointer_events = false, blur = 18 },
			ui.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, bg = "#00000059", pointer_events = false } },
		K.row { w = 1000, max_w = "94%", h = 680, max_h = "92%", rounded = 16, bg = c("page"), border = 1, border_color = c("line_strong"),
			corner_curve = "continuous", shadow = K.SHADOW_OVERLAY, overflow = "hidden", focusable = true, role = "dialog", label = "Settings", on_key = cardKeys,
			scale = function() return 0.97 + 0.03 * veil:get() end,
			on_mount = function(el) ui.after(0, function() el:focus() end) end,
			-- The nav built again when it's collapsed or who's signed in changes.
			-- In a row of its own: an `each` straight in the card's row grows to share its room.
			K.row { h_full = true, shrink = 0, items = "stretch",
				ui.each(ui.computed(function() return { (if small:get() then "s" else "w") .. "|" .. whoLabel() } end),
					function(k: string) return modalNav(k:sub(1, 1) == "s") end, { key = function(k) return k end }) },
			pane() } })
end

-- A Settings tab from before Settings was a card (a session saved then): the card opens and the tab goes.
function ST.view(): any
	return ui.div { w_full = true, h_full = true, bg = c("page"), on_mount = function()
		ui.after(0, function()
			local tb = M.activeTab()
			M.openSettings()
			if tb and tb.kind == "settings" then ui.invoke("tab_close", tb.id) end
		end)
	end }
end

return ST
