--!nocheck
-- The address in every place it shows (the sidebar's pill, the docked and nested bar's field, compact's strip
-- address, the floating bar's), the bars themselves, and what hangs from them: the site's information (its favicon),
-- the site menu (the sliders), the address's menu (a right click), the omnibox and the downloads panel.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = {}
local c, t, S, R = Tk.c, Tk.t, Tk.size, Tk.radius

-- The one floating panel the shell has open, by key ("omni:sb", "siteinfo:bar", "dl:foot"…), or "".
B.pop = ui.state("shell_pop", "")
-- Which language the translation's panel is asking for: "from", "to".
local asking = ui.state("translate_ask", "")
function B.toggle(key: string)
	asking:set("")
	if B.pop:peek() == key then B.pop:set("") return end
	-- perseus: through "" first, so a panel that closed itself (Escape, without on_close) opens again.
	B.pop:set("")
	B.pop:set(key)
end
-- perseus: a computed state (this zgx's popover reads `open:get()`; a plain function failed as it opened).
local function isOpen(key: string): any
	return ui.computed(function() return B.pop:get() == key end)
end
local function closer(key: string): () -> ()
	return function() if B.pop:peek() == key then B.pop:set("") end end
end
local function popStyle(w: number, extra: any?): any
	local p = { w = w, p = 0, gap = 0, bg = c("elevated"), rounded = R.xl, border = 1, border_color = c("line_strong"),
		corner_curve = "continuous", shadow = K.SHADOW_OVERLAY }
	if extra then for k, v in extra do p[k] = v end end
	return p
end

---------- Favicons ----------
-- A neutral stand-in for a site's icon: a rounded tile in its colour with its initial (no web engine here).
function B.favicon(tab: any, size: number): any
	if not tab or tab.kind == "newtab" then
		return K.icon("search", size - 1, c("text_tertiary"))
	elseif M.OWN[tab.kind] then
		return K.icon(M.OWN[tab.kind][2], size, c("text_secondary"))
	end
	-- perseus: the site's own icon once CEF has it (the host's `host:fav<id>`).
	if (tab.icon or 0) > 0 then
		return ui.image { src = `host:fav{tab.id}`, w = size, h = size, shrink = 0, pointer_events = false,
			opacity = if tab.asleep then 0.55 else 1 }
	end
	return K.div {
		w = size, h = size, rounded = 4, shrink = 0, items = "center", justify = "center", pointer_events = false,
		bg = "#" .. tab.fav, opacity = if tab.asleep then 0.55 else 1,
		ui.text { (tab.title:sub(1, 1)):upper(), literal = true, text_size = size * 0.62, weight = 600, color = "#1A1A18" },
	}
end
-- A pinned site with something new for the person: a dot at its icon's corner. The other tabs have none.
function B.dot(id: number): any
	return K.div { absolute = true, top = -3, right = -3, w = 9, h = 9, rounded = 5, bg = c("text_secondary"), border = 2, border_color = c("panel"), pointer_events = false,
		role = "img", label = "Has notifications", hidden = function() local tb = M.tab(id) return tb == nil or not tb.news end }
end
-- The active tab's favicon, following it.
function B.activeFavicon(size: number): any
	return ui.presence(function()
		local tb = M.activeTab()
		return if tb then `{tb.kind}|{tb.fav}|{tb.title:sub(1, 1)}|{tb.icon}` else "none"
	end, function()
		return B.favicon(M.activeTab(), size)
	end, { w = size, h = size, shrink = 0 })
end
local function empty(): boolean
	local tb = M.activeTab()
	return tb == nil or tb.kind == "newtab"
end
local function web(): boolean
	local tb = M.activeTab()
	return tb ~= nil and tb.kind == "web"
end
local function host(): string
	local tb = M.activeTab()
	return if tb then (if M.OWN[tb.kind] then tb.kind else tb.host) else ""
end

---------- The address's menu (the person's picture 7; features/menus.luau `Menus.address`) ----------
local function addressMenu(key: string): { any }
	local tb = M.activeTab()
	local url = if tb then tb.url else ""
	local title = if tb then tb.title else ""
	local off = not web()
	local function copy(text: string)
		return function()
			ui.clipboard.write(text)
			M.toast("Copied")
		end
	end
	return {
		{ label = "Edit address", icon = "text-cursor-input", keys = "Ctrl+L", run = function() B.pop:set("omni:" .. key) end },
		{ label = "Copy link", icon = "link", keys = "Ctrl+Shift+C", disabled = off, run = copy(url) },
		{ label = "Copy clean link", icon = "link", disabled = off, run = copy(require("./bookmarks").cleanLink(url)) },
		{ label = "Copy as Markdown", icon = "link", disabled = off, run = copy(`[{title}]({url})`) },
		"sep",
		{ label = "Always show full URLs", checked = M.peek("show_full_url"), run = function() M.flip("show_full_url") end },
	}
end

---------- The site's information (navbar/site.luau; picture 6) ----------
local function infoRow(icon: string, ink: any, title: any, sub: any?, trail: string, run: () -> ()): any
	return K.row {
		w_full = true, h = if sub then 46 else 34, px = 10, gap = 12, rounded = R.lg, items = "center",
		hover = { bg = c("raised") }, on_click = run,
		K.icon(icon, 15, ink),
		K.column { grow = 1, shrink = 1, min_w = 0, gap = 2,
			K.text(if type(title) == "function" then require("./l10n").wrap(title) else title, "field", c("text"), { weight = 500, truncate = true }),
			sub and ui.text { require("./l10n").wrap(sub), text_size = t("small"), color = c("text_muted"), truncate = true } or nil },
		K.icon(trail, 13, c("text_muted")),
	}
end
-- What the connection is called (M.connection): on the site menu's pill, and in the site's information.
local CONNECTION = { secure = { "Secure", "Connection is secure" }, open = { "Not secure", "Connection is not secure" }, ["local"] = { "On this PC", "This page is on this PC" } }
local function sayConnection()
	local how = M.connection()
	M.toast(if how == "secure" then require("./l10n").f("Information you send to {} is encrypted on its way", (host()))
		elseif how == "open" then require("./l10n").f("Others on the network could read what you send to {}", (host()))
		else CONNECTION[how][2])
end
-- The blocker, on this site: Settings has the switch for every site, `block_off_sites` those it leaves alone (a site
-- takes its subdomains). WebView2's pages (ui/edge.luau) don't go through it.
local function offSite(key: string): string?
	local at = host():gsub(":%d+$", "")
	for _, site in string.split(M.pref(key), " ") do
		if site ~= "" and (at == site or at:sub(-#site - 1) == "." .. site) then return site end
	end
	return nil
end
-- Puts the site in the list, or takes it out.
local function flipSite(key: string)
	local gone, list = offSite(key), {}
	for _, site in string.split(M.pref(key), " ") do if site ~= "" and site ~= gone then table.insert(list, site) end end
	if not gone then table.insert(list, (host():gsub(":%d+$", ""):gsub("^www%.", ""))) end
	M.setPref(key, table.concat(list, " "))
end
local function blocking(): string
	if require("./edge").active() or not web() then return "Not available on this site" end
	if not M.get("block_trackers") then return "Off for every site" end
	return if offSite("block_off_sites") then "Off for this site" else "On for this site"
end
local function blocksHere(): boolean return blocking() == "On for this site" end
-- The host loads the page again, as what's blocked is settled while it loads.
local function flipBlocking()
	local how = blocking()
	if how == "Not available on this site" then M.toast(how) return end
	if how == "Off for every site" then B.pop:set("") M.openSettings("privacy") return end
	-- It would leave the site's name in the blocker's own settings.
	if M.private then M.toast("A private window can't change this for one site") return end
	flipSite("block_off_sites")
end
-- Cookie notices (src/cookies.rs), refused here or left to the person.
local function declining(): string
	if require("./edge").active() or not web() then return "Not available on this site" end
	if not M.get("cookie_decline") then return "Off for every site" end
	return if offSite("cookie_off_sites") then "Left for you to answer" else "Declined on this site"
end
local function flipDeclining()
	local how = declining()
	if how == "Not available on this site" then M.toast(how) return end
	if how == "Off for every site" then B.pop:set("") M.openSettings("privacy") return end
	if M.private then M.toast("A private window can't change this for one site") return end
	flipSite("cookie_off_sites")
	M.reload()
end

---------- What this site may use (src/permits.rs) ----------
local permitted = ui.shared("site_permissions", {})
local PERMITS = { { "camera", "Camera", "camera" }, { "microphone", "Microphone", "mic" }, { "location", "Location", "map-pin" },
	{ "notifications", "Notifications", "bell" } }
local function origin(): string?
	local tb = M.activeTab()
	return if tb and tb.kind == "web" then tb.url:match("^https?://[^/?#]+") else nil
end
local function permitRow(kind: { string }): any
	return K.row { w_full = true, h = 34, pl = 10, pr = 4, gap = 12, items = "center",
		K.icon(kind[3], 15, c("text_secondary")),
		K.text(kind[2], "field", c("text"), { weight = 500, grow = 1 }),
		K.Select { w = 96, menu_w = 120, options = { { "ask", "Ask" }, { "allow", "Allow" }, { "block", "Block" } },
			get = function()
				local has = ((permitted:get() or {})[origin() or ""] or {})[kind[1]]
				return if has == nil then "ask" elseif has then "allow" else "block"
			end,
			set = function(to) local at = origin() if at then ui.invoke("permission_set", `{at}\n{kind[1]}\n{to}`) end end } }
end
local function forgetSite()
	local site, id = host(), M.active:peek()
	local L = require("./l10n")
	require("./dialog").ask { icon = "trash-2", title = L.f("Delete data for {}?", site),
		text = "Its cookies and everything else it keeps on this PC are deleted. It signs you out.",
		confirm = "Delete", run = function() ui.invoke("site_data_clear", id) M.toast(L.f("Data for {} deleted", site)) end }
end
local function siteInfo(key: string): any
	local function done(f: () -> ()): () -> ()
		return function() f() B.pop:set("") end
	end
	if origin() then ui.invoke("permissions_look", origin()) end
	local permits = { w_full = true, gap = 0 }
	for _, kind in PERMITS do table.insert(permits, permitRow(kind)) end
	return K.column {
		w_full = true, p = 6, pt = 12, gap = 0,
		K.row { w_full = true, px = 6, pb = 10, gap = 12, items = "center",
			K.div { w = 32, h = 32, rounded = R.md, bg = c("raised"), border = 1, border_color = c("line"), items = "center",
				justify = "center", B.activeFavicon(16) },
			ui.text { require("./l10n").wrap(function() return host():gsub("^www%.", "") end), text_size = t("heading"), weight = 600, color = c("text"), grow = 1, truncate = true },
			K.iconButton { icon = "x", size = 26, glyph = 14, tip = "Close", run = function() B.pop:set("") end },
		},
		infoRow("lock", function() return ({ secure = c("done"), open = c("error") })[M.connection()] or c("text_secondary") end,
			function() return CONNECTION[M.connection()][2] end, nil, "chevron-right", sayConnection),
		infoRow("shield-check", c("text_secondary"), "Tracking protection",
			blocking,
			"chevron-right", flipBlocking),
		-- WebView2's pages (ui/edge.luau) keep their own, which the host can't clear a site at a time.
		ui.show(function() return M.connection() ~= "local" and not require("./edge").active() end,
			K.column { w_full = true, gap = 0, K.column(permits),
				infoRow("cookie", c("text_secondary"), "Cookies and site data", "Delete what this site keeps on this PC", "chevron-right", done(forgetSite)) }),
		infoRow("zap", c("text_secondary"), "Boost", "Your own CSS and JavaScript for this site", "chevron-right",
			done(function() require("./boost").open(host()) end)),
		infoRow("sliders-horizontal", c("text_secondary"), "Site settings", nil, "external-link",
			done(function() M.openSettings("privacy") end)),
	}
end

---------- The site menu (sidebar/site_menu.luau; picture 8) ----------
local function head(name: any, link: string, run: () -> ()): any
	return K.row { w_full = true, h = 26, px = 2, items = "center",
		K.text(name, "small", c("text_tertiary"), { weight = 500, grow = 1, truncate = true }),
		K.text(link, "small", c("text_secondary"), { hover = { color = c("text") }, on_click = run }) }
end
-- An extension's popup hangs under the button it was opened from: "id\nright\nbottom" (window points).
local extAnchors = {}
local function openExt(id: string, where: string?)
	local el = where and extAnchors[where]
	if not where then -- the test hook: any button that shows
		for _, a in extAnchors do if a.mounted and (a.width or 0) > 0 then el = a end end
	end
	if el and el.mounted and (el.width or 0) > 0 then
		ui.invoke("ext_open", `{id}\n{el.x + el.width}\n{el.y + el.height}`)
	else
		ui.invoke("ext_open", id)
	end
end
B.openExt = openExt
local function siteMenu(key: string): any
	local function quick(icon: string, tip: string, run: () -> ()): any
		-- perseus: a quarter of the row each (site.rs `tw`), worked out: grow doesn't share in a panel here.
		return K.button(K.tipProps({ w = (300 - 20 - 3 * 6) / 4, shrink = 0, h = 40, px = 0, py = 0, rounded = R.lg, bg = c("raised"),
			hover = { bg = c("selected"), color = c("text") }, color = c("text_secondary"), justify = "center",
			label = tip, on_click = run, K.icon(icon, 16) }, tip))
	end
	-- Every extension that is on, each its icon (a letter without one), wrapping onto more rows; a click opens it.
	local function ext(e: any): any
		return K.div(K.tipProps({ w = 44, h = 34, rounded = R.md, bg = c("raised"), hover = { bg = c("selected") }, shrink = 0,
			items = "center", justify = "center", on_click = function() B.pop:set("") openExt(e.id, "site:" .. key) end,
			if e.image then ui.image { src = `host:ext{e.id}`, w = 18, h = 18, pointer_events = false }
			else K.div { w = 18, h = 18, rounded = 4, bg = c("text_secondary"), items = "center", justify = "center",
				ui.text { (e.name:sub(1, 1)):upper(), literal = true, text_size = t("small"), weight = 500, color = "#1A1A18" } } }, e.name))
	end
	local exts = {}
	for _, e in ui.shared("extensions", {}):peek() do
		if e.enabled then table.insert(exts, ext(e)) end
	end
	local more = ui.state("site_more_" .. key, false)
	local function row(icon: string, title: string, sub: any, run: () -> (), lit: (() -> boolean)?): any
		return K.row { w_full = true, h = 44, px = 4, gap = 12, rounded = R.lg, items = "center", hover = { bg = c("raised") },
			on_click = run,
			K.div { w = 28, h = 28, rounded = 14, bg = c("raised"), items = "center", justify = "center",
				K.icon(icon, 15, function() return if lit and lit() then c("text") else c("text_secondary") end) },
			K.column { grow = 1, min_w = 0, gap = 2,
				K.text(title, "field", c("text"), { weight = 500 }),
				K.text(sub, "small", c("text_muted"), { truncate = true }) } }
	end
	return K.column {
		w_full = true, p = 10, gap = 6,
		K.row { w_full = true, gap = 6,
			quick("link", "Copy link", function() ui.clipboard.write((M.activeTab() or {}).url or "") M.toast("Copied") end),
			quick("share", "Share", function()
				local pg = M.page:peek()
				if not web() then M.toast("This page is part of the browser") return end
				B.pop:set("")
				ui.invoke("share", `{pg.url}\n{(M.activeTab() or {}).title or ""}`)
			end),
			-- The page clear of this panel first.
			quick("camera", "Screenshot", function() B.pop:set("") ui.after(60, function() require("./grab").start() end) end),
			quick("pipette", "Pick a colour", function() B.pop:set("") ui.after(60, function() require("./grab").pick() end) end) },
		K.div { h = 4 },
		head("Extensions", "Manage", function() B.pop:set("") M.openOwn("extensions") end),
		K.row { w_full = true, gap = 6, flex_wrap = true, table.unpack(exts),
			-- On an extension's Store page, it adds that one; elsewhere, the Store.
			K.iconButton { icon = "plus", size = 34, tip = "Add extensions", run = function()
				B.pop:set("")
				if (M.page:peek().url or ""):find("chromewebstore%.google%.com/detail/") then ui.invoke("ext_install")
				else ui.invoke("tab_open", "https://chromewebstore.google.com/") end
			end } },
		K.div { h = 4 },
		head(function() return if web() then host() else "This page" end, "Show all", function() B.pop:set("") M.openSettings("privacy") end),
		row("shield-check", "Ad blocking", blocking,
			flipBlocking, blocksHere),
		row("cookie", "Cookie notices", declining, flipDeclining, function() return declining() == "Declined on this site" end),
		row("sparkles", "Ask about this page", function() return require("./ask").provider().name end, function() B.pop:set("") require("./ask").page() end),
		row("book-open", "Reader mode", "Just the article, in plain type", function() B.pop:set("") M.reader() end),
		if M.pref("translate") == "1" then row("languages", "Translate page", "On this PC, nothing is sent", function() B.pop:set("") M.translate() end) else nil,
		row("zap", "Boost", "Your own CSS and JavaScript", function()
			if not web() then M.toast("This page is part of the browser") return end
			B.pop:set("") require("./boost").open(host())
		end, function() local b = (ui.shared("boosts", {}):get() or {})[host()] return b ~= nil and b.on ~= false end),
		-- perseus: Passwords, as site.rs (the vault's count isn't the scripts' yet: Settings › Passwords has it).
		row("key-round", "Passwords", "Saved in Settings", function() B.pop:set("") M.openSettings("passwords") end),
		K.row { w_full = true, pt = 4, items = "center",
			K.row { h = 28, pl = 10, pr = 12, gap = 6, rounded = 14, bg = c("raised"), items = "center", hover = { bg = c("selected") },
				on_click = sayConnection,
				K.icon("lock", 13, c("text_secondary")),
				ui.text { require("./l10n").wrap(function() return CONNECTION[M.connection()][1] end), text_size = t("body"), weight = 500, color = c("text") } },
			K.div { grow = 1 },
			-- perseus: More is site.rs's menu.
			K.menu(more, K.iconButton { icon = "ellipsis", tip = "More", run = function() more:set(not more:peek()) end }, function()
				return {
					{ label = "Copy address", icon = "link", run = function() ui.clipboard.write(M.activeTab() and M.activeTab().url or "") M.toast("Address copied") end },
					"sep",
					{ label = "All site settings…", icon = "settings", run = function() B.pop:set("") M.openSettings("privacy") end },
				}
			end, { placement = { side = "bottom", align = "end", offset = 6 } }) },
	}
end

---------- Omnibox (navbar/omnibox: the field, then searches, sites and open tabs) ----------
local query = ui.state("omni_query", "")
local hl = ui.state("omni_hl", 1)
ui.effect(function()
	query:get()
	hl:set(1)
end)
local function omniRows(): { any }
	local q = query:get():gsub("^%s+", ""):gsub("%s+$", "")
	local rows = {}
	if q ~= "" then
		table.insert(rows, { icon = "search", label = q, meta = "Search" })
		if q:find("%.") and not q:find(" ") then
			table.insert(rows, { icon = "globe", label = q, meta = "Open" })
		end
	end
	local lq = q:lower()
	for _, tb in M.tabs:get() do
		if #rows >= 6 then break end
		if tb.kind == "web" and (lq == "" or tb.title:lower():find(lq, 1, true) or tb.host:find(lq, 1, true)) then
			table.insert(rows, { icon = "panels-top-left", label = `{tb.title}  ·  {tb.host}`, meta = "Switch to tab",
				tab = tb.id })
		end
	end
	return rows
end
local function omnibox(key: string): any
	local function take(i: number)
		local rows = omniRows()
		local r = rows[i]
		B.pop:set("")
		-- perseus: rows are data (a state can't hold functions here): a tab's switches to it, the rest go.
		if r and r.tab then M.activate(r.tab) elseif r then M.navigate(r.label) elseif query:peek() ~= "" then M.navigate(query:peek()) end
		query:set("")
	end
	return K.column {
		w_full = true, gap = 0,
		K.row { w_full = true, h = 44, pl = 14, pr = 14, gap = 10, items = "center",
			K.icon("search", 15, c("text_tertiary")),
			ui.input { value = query, grow = 1, placeholder = require("./l10n").wrap("Search or enter address"), placeholder_color = c("text_muted"),
				bg = "#00000000", border = 0, px = 0, text_size = t("lead"), color = c("text"), focus = { border = 0 },
				select_on_focus = true, label = "Address", on_press = function() ui.invoke("window_focus") end,
				on_key = function(e)
					local n = #omniRows()
					if e.key == "ArrowDown" then hl:set(hl:peek() % math.max(n, 1) + 1) return true
					elseif e.key == "ArrowUp" then hl:set((hl:peek() - 2) % math.max(n, 1) + 1) return true
					elseif e.key == "Enter" then take(hl:peek()) return true end
					return false
				end } },
		ui.show(function() return #omniRows() > 0 end, K.div { h = 1, w_full = true, bg = c("line") }),
		K.column { w_full = true, p = 6, gap = 0,
			ui.each(ui.computed(omniRows), function(r: any, i: number)
				return K.row {
					w_full = true, h = 34, px = 10, gap = 10, rounded = R.md, items = "center",
					bg = function() return if hl:get() == i then c("selected") else "#00000000" end,
					on_hover = function(inside: boolean) if inside then hl:set(i) end end,
					on_click = function() take(i) end,
					K.icon(r.icon, 14, c("text_secondary")),
					K.text(r.label, "field", c("text"), { grow = 1, truncate = true }),
					K.text(r.meta, "small", c("text_muted")),
				}
			end) },
	}
end
-- The address last drawn (sb, bar, nested, float, compact), for Ctrl+L.
B.fieldKey = "sb"
function B.openOmni(key: string)
	-- Settings › Appearance › Search box › Centred: the command menu in the window's middle instead.
	if M.get("omnibox_style") == "floating" then require("./command").open() return end
	-- The keyboard back from the page (a click on the field leaves it there): what's typed goes to the omnibox.
	ui.invoke("window_focus")
	query:set("")
	hl:set(1)
	-- perseus: through "" first, so a click opens it even when it closed on its own (the omnibox's "sometimes nothing").
	B.pop:set("")
	B.pop:set("omni:" .. key)
end

---------- Downloads (navbar/downloads.luau: 380 wide, r 18; the host's list, downloads.rs's rows) ----------
local dls = ui.shared("downloads", {})
local function size(b: number): string
	if b >= 1e9 then return string.format("%.1f GB", b / 1e9) elseif b >= 1e6 then return string.format("%.1f MB", b / 1e6)
	elseif b >= 1e3 then return string.format("%d KB", b // 1e3) else return `{b} B` end
end
-- Its line under the name: how far, how fast, or how it ended.
local function status(d: any): string
	if d.state == "done" then return if d.missing then "Deleted" else size(d.total > 0 and d.total or d.received)
	elseif d.state == "failed" then return "Failed"
	elseif d.state == "cancelled" then return "Cancelled"
	elseif d.paused then return `Paused · {size(d.received)}{if d.total > 0 then " of " .. size(d.total) else ""}` end
	local of = if d.total > 0 then require("./l10n").f("{} of {}", (size(d.received)), (size(d.total))) else size(d.received)
	return if d.speed > 0 then `{of} · {size(d.speed)}/s` else of
end
local function dlRow(d: any): any
	local going = d.state == "going"
	local done = d.state == "done" and not d.missing
	local function op(o: string) return function() ui.invoke("dl", `{o}:{d.id}`) end end
	local acts: any = { gap = 2, items = "center" }
	if going then
		table.insert(acts, K.iconButton { icon = if d.paused then "play" else "pause", size = 26, round = true, glyph = 13,
			tip = if d.paused then "Resume" else "Pause", run = op(if d.paused then "resume" else "pause") })
		table.insert(acts, K.iconButton { icon = "x", size = 26, round = true, glyph = 13, tip = "Cancel", run = op("cancel") })
	else
		if done then table.insert(acts, K.iconButton { icon = "folder", size = 26, round = true, glyph = 13, tip = "Show in folder", run = op("show") }) end
		table.insert(acts, K.iconButton { icon = "x", size = 26, round = true, glyph = 13, tip = "Remove from list", run = op("remove") })
	end
	local frac = if d.total > 0 then math.clamp(d.received / d.total, 0, 1) else 0
	local glyph = require("./flight").glyph(d.name)
	return K.row { w_full = true, h = 52, pl = 8, pr = 4, gap = 10, rounded = 12, items = "center", hover = { bg = c("raised") },
		on_click = if done then function() B.pop:set("") ui.invoke("dl", `open:{d.id}`) end else nil,
		-- The file itself, dragged to a folder, another app or a page.
		on_drag = if done then function() return { file = d.path } end else nil,
		drag_export = function(p) return { files = { p.file } } end,
		drag_preview = function() return K.row { h = 36, max_w = 260, px = 10, gap = 8, rounded = 12, items = "center", bg = c("raised"),
			K.icon(glyph, 15, c("text_secondary")), K.text(d.name, "body", c("text"), { truncate = true, shrink = 1, min_w = 0 }) } end,
		drag_preview_offset = { 12, 12 },
		K.div { w = 32, h = 32, rounded = 10, shrink = 0, bg = c("raised"), items = "center", justify = "center",
			K.icon(glyph, 15, if done or going then c("text_secondary") else c("text_muted")) },
		K.column { grow = 1, shrink = 1, min_w = 0, gap = 3,
			K.text(d.name, "body", if done or going then c("text") else c("text_tertiary"), { truncate = true, w_full = true }),
			going and K.div { w_full = true, h = 3, rounded = 2, bg = c("line"),
				K.div { w = `{math.floor(frac * 100)}%`, h = 3, rounded = 2, bg = c("accent") } } or nil,
			K.text(status(d), "label", if d.state == "failed" then c("danger") else c("text_tertiary"), { truncate = true }) },
		K.row(acts) }
end
local function downloads(): any
	return K.column {
		w_full = true, h = 460, p = 6, gap = 0,
		K.row { w_full = true, h = 36, pl = 10, pr = 2, gap = 2, items = "center",
			K.text("Downloads", "body", c("text"), { weight = 500, grow = 1 }),
			ui.show(function() for _, d in dls:get() do if d.state ~= "going" then return true end end return false end,
				K.row { h = 26, px = 10, rounded = 13, items = "center", hover = { bg = c("raised") }, role = "button", label = "Clear finished",
					on_click = function() ui.invoke("dl", "clear:0") end, K.text("Clear", "label", c("text_secondary")) }),
			K.iconButton { icon = "folder", size = 26, round = true, glyph = 14, tip = "Open the downloads folder", run = function() B.pop:set("") ui.invoke("downloads_open") end } },
		ui.show(function() return #dls:get() == 0 end, K.column { w_full = true, grow = 1, items = "center", pt = 40, gap = 14,
			K.div { w = 36, h = 36, rounded = 18, bg = c("raised"), items = "center", justify = "center", K.icon("arrow-down-to-line", 14, c("text_tertiary")) },
			K.text("No downloads", "body", c("text_tertiary")) }),
		ui.show(function() return #dls:get() > 0 end, ui.scroll { w_full = true, grow = 1, min_h = 0,
			K.column { w_full = true, gap = 2,
				ui.each(dls, function(d) return dlRow(d) end, { key = function(d) return `{d.id}{d.state}{d.paused}{d.received}{d.missing}` end }) } }),
		K.row { w_full = true, h = 36, pl = 10, pr = 8, rounded = 12, items = "center", hover = { bg = c("raised") },
			on_click = function() B.pop:set("") ui.invoke("downloads_open") end,
			K.text("Open the downloads folder", "body", c("text_secondary"), { grow = 1 }),
			K.div { h = 18, px = 6, rounded = 4, border = 1, border_color = c("line_strong"), items = "center",
				K.text("Ctrl+Shift+Y", "keys", c("text_muted")) } },
	}
end

-- A button that opens one of the panels above, hung from it.
-- The downloads buttons that show, by where (a new download flies to one, ui/flight.luau).
B.dlButtons = {}
-- How far the downloads under way are, all together: 0 to 1, -1 while a size isn't known, nil with none; and whether
-- they all wait.
local dlProgress = ui.computed(function()
	local got, total, unknown, going, paused = 0, 0, false, 0, 0
	for _, d in dls:get() do
		if d.state == "going" then
			going += 1
			if d.paused then paused += 1 end
			if (d.total or 0) > 0 then got += d.received total += d.total else unknown = true end
		end
	end
	if going == 0 then return "" end
	return `{if unknown then -1 else math.floor(math.min(got / total, 1) * 100) / 100}{if paused == going then "p" else ""}`
end)
-- The ring around the downloads' glyph: a faint track and the part that's in, dashes while that isn't known.
local function dlRing(size: number): any
	local r = size / 2 - 1.5
	local around = 2 * math.pi * r
	return ui.show(function() return dlProgress:get() ~= "" end, ui.svg { absolute = true, left = 0, top = 0, w = size, h = size, pointer_events = false,
		tint = function() return if dlProgress:get():find("p") then c("text_muted") else c("text") end,
		src = function()
			local at = tonumber((dlProgress:get():gsub("p", ""))) or 0
			local dash = if at < 0 then `{around / 16} {around / 16}` else `{at * around} {around}`
			return `code:<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" fill="none" stroke="#fff" stroke-width="2">`
				.. `<circle cx="{size / 2}" cy="{size / 2}" r="{r}" stroke-opacity="0.2"/>`
				.. (if at == 0 then "" else `<circle cx="{size / 2}" cy="{size / 2}" r="{r}" stroke-dasharray="{dash}" transform="rotate(-90 {size / 2} {size / 2})"/>`)
				.. "</svg>"
		end })
end
---------- Translation's panel ----------
local LG = require("./langs")
local function translatePanel(key: string): any
	local more = ui.state("translate_more_" .. key, false)
	local function state(): string return M.page:get().translated or "" end
	local function pick(which: string): any
		return ui.show(function() return asking:get() == which end, K.row { w_full = true, pt = 10, gap = 10, items = "center",
			K.text(if which == "from" then "Page language" else "Translate to", "body", c("text_secondary"), { grow = 1 }),
			K.Select { w = 150, menu_w = 200, options = LG.options(),
				get = function() local from, to = M.translation() return if which == "from" then from else to end,
				set = function(v)
					local from, to = M.translation()
					if which == "from" then from = v else to = v end
					asking:set("")
					M.translateAs(from, to)
				end } })
	end
	return K.column { w_full = true, p = 12, pt = 10, gap = 0,
		K.row { w_full = true, pb = 10, gap = 4, items = "center",
			K.text("Translate this page", "field", c("text"), { weight = 600, grow = 1 }),
			K.menu(more, K.iconButton { icon = "ellipsis", size = 26, tip = "More", run = function() more:set(not more:peek()) end }, function()
				local name = LG.inText((M.translation()))
				local L = require("./l10n")
				return {
					{ label = "Translate to another language", icon = "languages", run = function() asking:set("to") end },
					{ label = L.f("This page isn't in {}", name), icon = "globe", run = function() asking:set("from") end },
					{ label = L.f("Never translate {}", name), icon = "x", run = function()
						local from = M.translation()
						B.pop:set("")
						if state() ~= "" then ui.invoke("page_translate", "") end
						M.setTranslateRule(from, "never")
					end },
					"sep",
					{ label = "Translation settings", icon = "settings", run = function() B.pop:set("") M.openSettings("translate") end },
				}
			end, { w = 290, placement = { side = "bottom", align = "end", offset = 6 } }),
			K.iconButton { icon = "x", size = 26, glyph = 14, tip = "Close", run = function() B.pop:set("") end } },
		-- The page's language and the one it goes into, as Chrome's two tabs; built again as either changes.
		ui.each(ui.computed(function() local from, to = M.translation() return { from .. ">" .. to } end), function(pair: string)
			local from, to = pair:match("^(.-)>(.*)$")
			return K.Segmented { option_w = 136, options = { { "", LG.name(from) }, { "done", LG.name(to) } },
				get = function() return if state() == "" then "" else "done" end,
				set = function(v) ui.invoke("page_translate", if v == "" then "" else pair) end }
		end, { key = function(k) return k end }),
		pick("to"), pick("from"),
		K.text(function() return if state() == "working" then "Translating…" else "On this PC, nothing is sent" end, "small", c("text_muted"), { mt = 10 }) }
end
-- Beside the site's controls where the address is at the top: translate (Settings › Translation), and reader mode on
-- an article (Settings › Appearance › Toolbar).
function B.pageButtons(size: number, glyph: number, key: string, rounded: number): (any, any)
	return K.div { shrink = 0, hidden = function() return not (M.pref("reader_button") == "1" and M.page:get().article == true and web()) end,
			K.iconButton { icon = "book-open", size = size, glyph = glyph, rounded = rounded, tip = "Reader mode", keys = "F9", run = function() M.reader() end } },
		K.div { shrink = 0, hidden = function() local _, _, offered = M.translation() return not (offered and web()) end,
			B.panelButton { kind = "translate", key = key, icon = "languages", size = size, glyph = glyph, rounded = rounded, tip = "Translate this page", align = "end" } }
end
function B.panelButton(o: any): any
	local key = o.key
	local button = o.anchor or K.iconButton { icon = o.icon, size = o.size or 26, glyph = o.glyph or 15, round = o.round,
		rounded = o.rounded, tip = o.tip, keys = o.keys, run = function() B.toggle(o.kind .. ":" .. key) end }
	if o.kind == "downloads" then
		button = K.div { relative = true, on_mount = function(el) B.dlButtons[key] = el end, button, dlRing(o.size or 26) }
	elseif o.kind == "sitemenu" then
		button = K.div { on_mount = function(el) extAnchors["site:" .. key] = el end, button }
	end
	local content = if o.kind == "siteinfo" then function() return siteInfo(key) end
		elseif o.kind == "sitemenu" then function() return siteMenu(key) end
		elseif o.kind == "translate" then function() return translatePanel(key) end
		else downloads
	local w = if o.kind == "siteinfo" then 320 elseif o.kind == "sitemenu" or o.kind == "translate" then 300 else 380
	local id = o.kind .. ":" .. key
	return ui.popover(popStyle(w, {
		open = isOpen(id), on_close = closer(id), autofocus = false, label = o.tip,
		placement = o.placement or { side = if o.up then "top" else "bottom", align = o.align or "start", offset = 8 },
		anchor = button,
		build = content,
	}))
end

---------- The address fields ----------
-- The title, cross-fading to the address under the pointer (URL_MS 220), or the full address when that's asked for.
local function titleOrUrl(hot: any): any
	local showUrl = ui.computed(function() return M.get("show_full_url") or hot:get() end)
	return ui.overlay { grow = 1, shrink = 1, min_w = 0, h = 18,
		ui.text { require("./l10n").wrap(function() local tb = M.activeTab() return if empty() then "Search or enter address" else (tb and tb.title or "") end),
			text_size = t("label"), truncate = true, color = function() return if empty() then c("text_muted") else c("text") end,
			opacity = ui.tween(showUrl, { from = 1, to = 0, duration = 220 }), y = ui.tween(showUrl, { from = 0, to = -3, duration = 220 }) },
		ui.text { require("./l10n").wrap(function() return if empty() then "" elseif M.OWN[host()] then host() else (M.activeTab() or {}).url or "" end),
			text_size = t("label"), truncate = true, color = c("text_secondary"),
			opacity = ui.tween(showUrl, { from = 0, to = 1, duration = 220 }), y = ui.tween(showUrl, { from = 3, to = 0, duration = 220 }) },
	}
end
local function favButton(key: string, size: number): any
	return B.panelButton { kind = "siteinfo", key = key, tip = "View site information",
		anchor = K.div(K.tipProps({ w = 22, h = 22, rounded = R.sm, shrink = 0, items = "center", justify = "center",
			hover = { bg = c("selected") }, on_click = function() if web() then B.toggle("siteinfo:" .. key) end end,
			role = "button", label = "View site information",
			B.activeFavicon(size) }, "View site information")) }
end
local function omniPopover(key: string, anchor: any, w: number?): any
	return ui.popover(popStyle(w or 560, {
		open = isOpen("omni:" .. key), on_close = closer("omni:" .. key), label = "Search or enter address",
		placement = { side = "bottom", align = "start", offset = 6 }, anchor = anchor,
		build = function() return omnibox(key) end,
	}))
end

-- The docked / nested / floating bar's field (navbar/address.luau): a pill, the title, the star and the site menu,
-- reload in the docked bar.
-- The load wash (shell.rs `load_wash`, `wash_at`): dots fill the address from its start as the page loads, thicker
-- behind, thinner toward the moving edge. A load connects 150 ms in, along the "connecting" curve to 90 % over 8 s;
-- once the page is in it glides the rest (at most 1.5 fields a second, at least 140 ms), then the dots fade 500 ms.
local WASH = [==[
fn b2(v: vec2<f32>) -> f32 {
	let f = floor(v);
	let m = f - 2.0 * floor(f / 2.0);
	return fract(m.x * 0.5 + m.y * m.y * 0.75);
}
fn b8(v: vec2<f32>) -> f32 { return (b2(0.25 * v) * 0.25 + b2(0.5 * v)) * 0.25 + b2(v); }

// params[0]: x how far it has filled (0 to 1), y how much shows; params[1]: the ink, straight alpha.
fn layer(input: LayerInput) -> vec4<f32> {
	let size = max(input.size, vec2<f32>(1.0));
	let p = input.p;
	if (p.x > size.x * input.params[0].x) { return vec4<f32>(0.0); }
	// 1.5-point cells, each dot 0.75 of its cell.
	let cell = p / 1.5;
	let ij = floor(cell);
	let f = cell - ij;
	if (f.x > 0.75 || f.y > 0.75) { return vec4<f32>(0.0); }
	// A ramp along the field, 0.4 to 0.16, with a little noise, through a Bayer 8x8 threshold.
	let u = (ij.x + 0.5) * 1.5 / size.x;
	let s = sin(ij.x * 12.9898 + ij.y * 78.233) * 43758.547;
	let n = (abs(s - trunc(s)) - 0.5) * 0.25;
	let v = clamp(0.4 + (0.16 - 0.4) * u + n * 0.4, 0.0, 1.0);
	if (b8(ij) + 0.5 / 64.0 > v) { return vec4<f32>(0.0); }
	return vec4<f32>(input.params[1].rgb, input.params[1].a * input.params[0].y);
}
]==]
local washShader = ui.layer_shader(WASH)
local function connecting(t: number): number
	local eased = 1 - (1 - math.clamp(t, 0, 1)) ^ 5
	return 0.995 * (1 - math.exp(-3 * eased)) / (1 - math.exp(-3))
end
local function along(at: number): number return 0.9 * connecting((at - 0.15) / 8) end
local function glideOf(from: number): number return math.max(3 * (1 - from) / 1.5, 0.14) end
-- Seconds since the load began, eased by nothing; `washDone` when it ended (-1 while it loads).
local washClock = ui.state("wash_clock", 0)
local washOn = ui.state("wash_on", false)
local washDone = -1
local washEnd: any = nil
local wasLoading = false
ui.effect(function()
	local loading = M.page:get().loading == true
	if loading and not wasLoading then
		if washEnd then washEnd() washEnd = nil end
		washDone = -1
		washClock:set(0)
		washOn:set(true)
		anime.animate(washClock, { value = 8.15, duration = 8150, ease = "linear" })
	elseif not loading and wasLoading and washOn:peek() then
		local done = washClock:peek()
		local from = along(done)
		if from <= 0.001 then
			washOn:set(false)
		else
			washDone = done
			local total = glideOf(from) + 0.5
			washClock:set(done)
			anime.animate(washClock, { value = done + total, duration = total * 1000, ease = "linear" })
			washEnd = ui.after(total * 1000 + 30, function() washEnd = nil washOn:set(false) end)
		end
	end
	wasLoading = loading
end)
-- `--wash-hold <seconds>`: the wash held that far into a load, to look at.
do
	local at = table.find(ui.args or {}, "--wash-hold")
	local hold = at and tonumber((ui.args or {})[at + 1])
	if hold then ui.after(5000, function() washDone = -1 washOn:set(true) washClock:set(hold) end) end
end
local function washAt(now: number): (number, number)
	if washDone < 0 then return along(now), 1 end
	local from = along(washDone)
	local glide, after = glideOf(from), now - washDone
	if after < glide then return from + (1 - from) * (1 - (1 - after / glide) ^ 3), 1 end
	return 1, math.max(0, 1 - (after - glide) / 0.5)
end
local function rgba(hex: string): { number }
	local function at(i: number, d: number): number return (tonumber(hex:sub(i, i + 1), 16) or d) / 255 end
	return { at(2, 0), at(4, 0), at(6, 0), at(8, 255) }
end
function B.wash(radius: number): any
	return ui.show(washOn, K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, rounded = radius, overflow = "hidden",
		pointer_events = false, bg = "#00000000",
		layer_shader = washShader,
		layer_params = function()
			local progress, shown = washAt(washClock:get())
			-- shell.rs: the tertiary text at 0.55 in light, the text at 0.14 in dark.
			local light = M.light:get()
			local ink = rgba(Tk.live(if light then "text_tertiary" else "text"))
			return { { progress, shown, 0, 0 }, { ink[1], ink[2], ink[3], ink[4] * (if light then 0.55 else 0.14) } }
		end })
end

-- Settings › Appearance › Loading bar: the wash's progress as a line in the gutter over the page (the page's window
-- covers anything lower), for when the address is hidden. `shown` fades it in and out.
function B.loadingBar(shown: () -> boolean): any
	local W = 120
	local fade = ui.state("loading_bar_a", 0)
	ui.effect(function()
		anime.animate(fade, { value = if washOn:get() and shown() then 1 else 0, duration = Tk.motion.medium, ease = Tk.ease.out })
	end)
	return K.row { absolute = true, left = 0, right = 0, top = (S.gutter - 2) / 2, h = 2, z = 5, justify = "center", pointer_events = false,
		opacity = function() local _, left = washAt(washClock:get()) return fade:get() * left end,
		K.div { w = W, h = 2, rounded = 1, overflow = "hidden", bg = c("line_strong"),
			K.div { w = function() return W * washAt(washClock:get()) end, h = 2, rounded = 1, bg = c("text") } } }
end

B.Field = ui.component(function(p: any)
	local hot = ui.use_state(false)
	local pressAt: { number }? = nil
	local moved = false
	local key = p.key
	local reader, translate = B.pageButtons(24, 14, key, 12)
	local field = K.row {
		w_full = true, grow = 1, min_w = 0, h = S.bar_field, pl = 6, pr = 2, gap = 6, rounded = S.bar_field / 2, items = "center",
		relative = true, B.wash(S.bar_field / 2),
		bg = p.rest or c("panel"), hover = { bg = p.hover or c("page") },
		on_hover = function(inside: boolean) hot:set(inside) end,
		-- Pressed and moved, it moves the window (as egui's did); a click opens the address.
		on_press = function(e) pressAt = { e.x, e.y } end,
		on_release = function() pressAt = nil end,
		on_pointer_move = function(e)
			if pressAt and math.abs(e.x - pressAt[1]) + math.abs(e.y - pressAt[2]) > 4 then
				pressAt = nil
				moved = true
				ui.invoke("window_move")
			end
		end,
		on_click = function() if moved then moved = false return end B.openOmni(key) end,
		context_menu = K.context(function() return addressMenu(key) end), context_menu_style = K.contextStyle,
		ui.show(function() return not empty() end, favButton(key, 14),
			K.div { w = 22, h = 22, items = "center", justify = "center", K.icon("search", 13, c("text_muted")) }),
		titleOrUrl(hot),
		K.div { grow = 1 }, -- perseus: the field's buttons at its end (the overlay above doesn't grow here)
		ui.show(function() return not empty() end, K.row { gap = 2, items = "center",
			reader, translate,
			B.panelButton { kind = "sitemenu", key = key, icon = "sliders-horizontal", size = 24, glyph = 14, round = true, tip = "Site controls", align = "end" },
			require("./logins").key(24, 14, nil, true),
			require("./autofill").key(24, 14, nil, true),
			K.iconButton { icon = "star", size = 24, glyph = 14, round = true, tip = "Bookmark this page", keys = "Ctrl+D", run = function() require("./bookmarks").toggle() end } }),
		p.reload and K.iconButton { icon = "rotate-cw", size = 24, glyph = 14, round = true, tip = "Reload", keys = "Ctrl+R", run = M.reload,
			glyph_extra = { rotate = ui.tween(M.spin, { duration = 520, ease = Tk.ease.move }) } } or nil,
	}
	-- perseus: the omnibox hangs from a point at the field's foot, so the field can take the bar's width (a popover
	-- around it keeps it to its content's).
	return K.row { grow = 1, min_w = 0, relative = true, items = "center", field, on_mount = function() B.fieldKey = key end,
		omniPopover(key, K.div { absolute = true, left = 0, bottom = 0, w = 1, h = 1 }, p.omni_w) }
end)

-- The sidebar's address (pen "Sidebar · Site chip"): a 32-point pill, chip at rest, raised under the pointer.
function B.sidebarAddress(): any
	local key = "sb"
	local pill = K.row { on_mount = function() B.fieldKey = key end,
		w_full = true, h = 32, pl = 5, pr = 4, gap = 6, rounded = 16, items = "center", shrink = 0, relative = true, B.wash(16),
		bg = function() return if B.pop:get() == "omni:sb" then c("selected") else c("chip") end, hover = { bg = c("raised") },
		on_click = function() B.openOmni(key) end,
		context_menu = K.context(function() return addressMenu(key) end), context_menu_style = K.contextStyle,
		ui.show(function() return not empty() end, favButton(key, 14),
			K.div { w = 22, h = 22, items = "center", justify = "center", K.icon("search", 13, c("text_muted")) }),
		ui.text { require("./l10n").wrap(function() return if empty() then "Search or type a URL" elseif M.OWN[host()] then M.OWN[host()][1] else host() end),
			text_size = t("body"), grow = 1, shrink = 1, min_w = 0, truncate = true,
			color = function() return if empty() then c("text_muted") else c("text_body") end },
		ui.show(function() return not empty() end, K.row { gap = 0, items = "center",
			B.panelButton { kind = "sitemenu", key = key, icon = "sliders-horizontal", size = 24, glyph = 14, rounded = 6, tip = "Site controls", align = "start" },
			require("./logins").key(24, 14, 12),
			require("./autofill").key(24, 14, 12),
			K.iconButton { icon = "star", size = 24, glyph = 14, rounded = 12, tip = "Bookmark this page", keys = "Ctrl+D", run = function() require("./bookmarks").toggle() end } }),
	}
	return omniPopover(key, pill, 560)
end

-- Close's hover, lit too by the window's corner beside it (ui/app.luau `closeCorner`).
B.closeHot = ui.state("close_hot", false)
-- Compact's address in the strip (navbar/init.luau `compactAddress`): 320 wide, chip at rest, raised on hover.
B.revealWant = ui.state("reveal_want", false)
B.reveal = ui.state("reveal_open", false)
local revealTimer: any = nil
-- Hover settles after 120 ms; leaving the address and the bar lets it go after 400 ms (navbar/model.luau INTENT).
function B.revealHover(inside: boolean)
	B.revealWant:set(inside)
	if revealTimer then revealTimer() revealTimer = nil end
	revealTimer = ui.after(if inside then 120 else 400, function()
		revealTimer = nil
		local want = B.revealWant:peek() and M.peek("expand_on_hover") and B.pop:peek() == ""
		B.reveal:set(want)
	end)
end
function B.compactAddress(): any
	local key = "compact"
	local reader, translate = B.pageButtons(26, 15, key, R.sm)
	local field = K.row { on_mount = function() B.fieldKey = key end,
		w = 320, h = S.bar_field, pl = 4, pr = 2, gap = 6, rounded = R.md, items = "center", shrink = 0, relative = true, B.wash(R.md),
		bg = function() return if B.reveal:get() or B.pop:get() == "omni:compact" then c("raised") else c("chip") end,
		hover = { bg = c("raised") }, on_hover = B.revealHover,
		on_click = function() B.openOmni(key) end,
		context_menu = K.context(function() return addressMenu(key) end), context_menu_style = K.contextStyle,
		ui.show(function() return not empty() end, favButton(key, 14),
			K.div { w = 22, h = 22, items = "center", justify = "center", K.icon("search", 13, c("text_muted")) }),
		K.row { grow = 1, shrink = 1, min_w = 0, gap = 0, items = "center", overflow = "hidden",
			ui.text { require("./l10n").wrap(function() return if empty() then "Search or enter address" else host() end), text_size = t("label"), weight = 500,
				shrink = 0, color = function() return if empty() then c("text_muted") else c("text") end },
			ui.text { function()
				local tb = M.activeTab()
				return if empty() or not tb then "" else "  /  " .. tb.title:lower():gsub(" ", "-")
			end, text_size = t("label"), color = c("text_muted"), truncate = true, shrink = 1, min_w = 0 } },
		ui.show(function() return not empty() end, K.row { gap = 0, items = "center",
			require("./logins").key(26, 15, R.sm),
			require("./autofill").key(26, 15, R.sm),
			K.iconButton { icon = "star", size = 26, rounded = R.sm, tip = "Bookmark this page", keys = "Ctrl+D", run = function() require("./bookmarks").toggle() end },
			reader, translate,
			ui.show(function() return M.pref("assistant_button") == "1" and require("./chat").available() end, function()
				return K.iconButton { icon = "sparkles", size = 26, rounded = R.sm, tip = "Assistant", keys = "Ctrl+E", run = require("./chat").toggle } end),
			B.panelButton { kind = "sitemenu", key = key, icon = "sliders-horizontal", size = 26, rounded = R.sm, tip = "Site controls", align = "end" } }),
	}
	return omniPopover(key, field, 560)
end

---------- The bars ----------
local function history(round: boolean, size: number?): { any }
	local s = size or S.bar_button
	return {
		-- perseus: the page's history.
		K.iconButton { icon = "arrow-left", size = s, round = round, tip = "Back", run = function() ui.invoke("page_back") end,
			disabled = function() return not M.page:get().back end },
		K.iconButton { icon = "arrow-right", size = s, round = round, tip = "Forward", run = function() ui.invoke("page_forward") end,
			disabled = function() return not M.page:get().forward end },
	}
end
B.history = history
-- Reload beside Back and Forward; an X that stops the load while the page loads.
function B.reloadButton(size: number?, round: boolean?, glyph: number?): any
	local loading = function() return M.page:get().loading == true end
	return K.iconButton { icon = function() return if loading() then "x" else "rotate-cw" end, size = size or S.bar_button, glyph = glyph or 14,
		round = round, tip = "Reload", keys = "Ctrl+R", run = M.reloadOrStop,
		glyph_extra = { rotate = ui.tween(M.spin, { duration = 520, ease = Tk.ease.move }) } }
end
-- perseus: the extensions menu (egui's `extensions_menu`): the enabled ones, pinned first, then Manage and the store.
local extensions = ui.shared("extensions", {})
local extOpen = {}
function B.extensionsButton(where: string): any
	extOpen[where] = extOpen[where] or ui.state("ext_menu_" .. where, false)
	local open = extOpen[where]
	local anchor = K.div { on_mount = function(el) extAnchors[where] = el end,
		K.iconButton { icon = "puzzle", size = S.bar_tool, round = true, tip = "Extensions", run = function() open:set(not open:peek()) end } }
	return K.menu(open, anchor, function()
		local items = { { header = "Extensions" } }
		-- A DRM site's page (ui/edge.luau) is WebView2's: extensions can't reach it.
		local edge = require("./edge").active()
		if edge then table.insert(items, { label = "Extensions don't work on this site (Windows WebView)", icon = "info", disabled = true }) end
		local list = {}
		for _, e in extensions:peek() do if e.enabled then table.insert(list, e) end end
		if #list == 0 then table.insert(items, { label = "No extensions yet", icon = "puzzle", disabled = true }) end
		local function row(e: any): any
			return { label = e.name, icon = if e.image then nil else "puzzle", image = if e.image then `host:ext{e.id}` else nil,
				disabled = edge, run = function() openExt(e.id, where) end }
		end
		-- Pinned first under their own header, a line, then the rest (egui's `extensions_menu`).
		local pinned, rest = {}, {}
		for _, e in list do table.insert(if e.pinned then pinned else rest, e) end
		if #pinned > 0 then
			table.insert(items, { header = "Pinned" })
			for _, e in pinned do table.insert(items, row(e)) end
			if #rest > 0 then table.insert(items, "sep") end
		end
		for _, e in rest do table.insert(items, row(e)) end
		table.insert(items, "sep")
		if ui.shared("ext_restart", false):peek() then
			table.insert(items, { label = "Restart to apply changes", icon = "rotate-cw", run = function() ui.invoke("restart") end })
		end
		table.insert(items, { label = "Manage extensions", icon = "sliders-horizontal", run = function() M.openOwn("extensions") end })
		if (M.page:peek().url or ""):find("chromewebstore%.google%.com/detail/") then
			table.insert(items, { label = "Add this extension", icon = "plus", run = function() ui.invoke("ext_install") end })
		end
		table.insert(items, { label = "Chrome Web Store", icon = "arrow-up-right", run = function() ui.invoke("tab_open", "https://chromewebstore.google.com/") end })
		return items
	end, { w = Tk.size.menu_w, placement = { side = "bottom", align = "end", offset = 6 } })
end

-- The toolbar's tools (navbar/tools.luau), as Settings › Appearance › Toolbar has them.
-- Extensions pinned to the bar (egui's `toolbar` bar_pin), each opening its popup under it.
local pinnedExts = ui.computed(function()
	local out = {}
	for _, e in extensions:get() do
		if e.enabled and e.pinned then table.insert(out, { id = e.id, name = e.name, image = e.image }) end
	end
	return out
end)
local function pinnedExt(e: any, where: string): any
	local key = `{where}:{e.id}`
	return K.div { on_mount = function(el) extAnchors[key] = el end, shrink = 0,
		K.button(K.tipProps({ w = S.bar_tool, h = S.bar_tool, px = 0, py = 0, rounded = S.bar_tool / 2, bg = "#00000000",
			hover = { bg = c("raised") }, items = "center", justify = "center", label = e.name,
			-- Greyed on a DRM site's page (ui/edge.luau), which extensions can't reach.
			opacity = function() return if require("./edge").active() then 0.4 else 1 end,
			on_click = function() if not require("./edge").active() then openExt(e.id, key) end end,
			if e.image then ui.image { src = `host:ext{e.id}`, w = 16, h = 16, pointer_events = false }
			else K.div { w = 16, h = 16, rounded = 4, bg = c("text_secondary"), items = "center", justify = "center", pointer_events = false,
				ui.text { (e.name:sub(1, 1)):upper(), literal = true, text_size = t("note"), weight = 600, color = "#1A1A18" } } }, e.name)) }
end

-- The new tab's controls on the person's wallpaper (ui/tray.luau): glass, as the sidebar's player is (a wash, a white
-- hairline), the wash in the theme's own colour so their text reads on any picture, as strong as `nt_wall_glass` says
-- (zgx's backdrop blur draws white here, so there's none); `plain` and `plainHover` without a wallpaper.
local ntWall = ui.shared("nt_wall", 0)
function B.ntGlassOn(): boolean return not M.private and (ntWall:get() > 0 or require("./living").on()) end
local function alpha(color: string, a: number): string
	local hex = color:gsub("^#", "")
	return "#" .. hex:sub(1, 6) .. string.format("%02X", math.floor(math.clamp(a, 0, 1) * 255 + 0.5))
end
local function glassLevel(): number return math.clamp((tonumber(M.pref("nt_wall_glass")) or 50) / 100, 0, 1) end
function B.ntGlass(plain: string, plainHover: string?, line: any?): { [string]: any }
	return {
		bg = function() return if B.ntGlassOn() then alpha(Tk.live("panel"), 0.25 + 0.6 * glassLevel()) else plain end,
		hover = { bg = function() return if B.ntGlassOn() then alpha(Tk.live("raised"), 0.4 + 0.55 * glassLevel()) else plainHover or plain end },
		border = 1,
		border_color = function()
			if B.ntGlassOn() then return alpha("#FFFFFF", 0.10 + 0.18 * glassLevel()) end
			return if type(line) == "function" then line() else line or "#00000000"
		end,
	}
end

-- The bar's tools: pinned extensions, Extensions and Downloads together on a pill a step off the bar's colour.
-- The fill of what sits on the bar (the field, the tools' pill), lighter than its ground.
function B.onBar(nested: boolean?): () -> string
	return function() return if nested or M.light:get() then c("panel") else c("selected") end
end
function B.tools(where: string, nested: boolean?): any
	-- The assistant's panel, on a page it can sit beside (ui/chat.luau).
	local function assistant(): boolean return M.pref("assistant_button") == "1" and require("./chat").available() end
	local function any(): boolean
		return #pinnedExts:get() > 0 or M.get("extensions_button") or (M.get("downloads_button") and not nested) or assistant()
	end
	return K.row { gap = 4, items = "center", shrink = 0,
		-- A private window says so (shell.rs `toolbar`'s bar_private).
		M.private and K.div(K.tipProps({ w = 26, h = 26, items = "center", justify = "center", shrink = 0,
			label = "Private window: nothing you do here is kept after it closes",
			K.icon("venetian-mask", 15, function() return Tk.live("accent") end) },
			"Private window: nothing you do here is kept after it closes")) or nil,
		K.row(K.merge(where == "nt" and B.ntGlass(c("panel"), c("panel"), c("line")) or { bg = if where == "bar" then B.onBar(nested) else c("panel"), border = 1, border_color = c("line") },
			{ gap = 1, h = S.bar_field, px = 1, items = "center", shrink = 0, rounded = S.bar_field / 2, hidden = function() return not any() end,
			ui.each(pinnedExts, function(e) return pinnedExt(e, where) end, { key = function(e) return `{e.id}|{e.name}|{e.image}` end }),
			ui.show(function() return M.get("extensions_button") end, B.extensionsButton(where)),
			ui.show(function() return M.get("downloads_button") and not nested end,
				B.panelButton { kind = "downloads", key = where, icon = "arrow-down-to-line", size = S.bar_tool, round = true, tip = "Downloads", keys = "Ctrl+J", align = "end" }),
			ui.show(assistant, function() return K.iconButton { icon = "sparkles", size = S.bar_tool, round = true, tip = "Assistant", keys = "Ctrl+E", run = require("./chat").toggle,
				extra = { bg = function() return if require("./chat").shown() then c("active") else "#00000000" end } } end) })),
	}
end
-- Windows' caption buttons (46 wide), close turning red.
function B.captions(h: number, rounded: number?, corner: boolean?): any
	local function cap(kind: string, tip: string, action: string): any
		local close = kind == "close"
		return K.button(K.tipProps({
			w = S.control_w, h = h, px = 0, py = 0, rounded = rounded or 0, bg = "#00000000",
			color = if close then function() return if B.closeHot:get() then c("on_window_close") else c("text_secondary") end else c("text_secondary"),
			hot = if close then B.closeHot else nil,
			corners = if close and corner then function() return if ui.window.maximized:get() then { 0, 0, 0, 0 } else { 0, 8, 0, 0 } end else nil,
			hover = if close then { bg = c("window_close"), color = c("on_window_close") } else { bg = c("raised"), color = c("text") },
			justify = "center", label = tip, on_click = function()
				K.clearHover()
				if close then M.closeWindow() else ui.invoke(action) end
			end,
			K.windowGlyph(kind),
		}, tip))
	end
	return K.row { gap = 0, items = "center", shrink = 0,
		cap("minimize", "Minimize", "window_minimize"),
		ui.switch(function() return if ui.window.maximized:get() then "restore" else "maximize" end, {
			maximize = cap("maximize", "Maximize", "window_toggle_maximize"),
			restore = cap("restore", "Restore", "window_toggle_maximize"),
		}),
		cap("close", "Close", "window_close"),
	}
end

-- The docked bar heading the page card (Navbar.docked), or the sidebar placement's nested one (Navbar.nested).
local function newTab(): boolean
	local tb = M.activeTab()
	return tb == nil or tb.kind == "newtab"
end
function B.attached(nested: boolean): any
	local function ground(): string
		local tb = M.activeTab()
		if tb and tb.kind ~= "web" then return c("page") end
		-- Dark over the sidebar's page, as Ask's, so the field stands out; under the tabs it's the active tab's.
		return if nested or M.light:get() then c("window") else c("elevated")
	end
	return K.row {
		w_full = true, h = S.bar, pl = 6, pr = if nested then 4 else 8, gap = 8, items = "center", shrink = 0,
		bg = ground, border = 1, border_sides = { 0, 0, 1, 0 }, border_color = c("line"),
		window_drag = nested,
		-- Back and Forward side by side, the page's title close after them (the person's reference, picture 2).
		-- A new tab has its own field and tools (ui/newtab.luau): the bar over it keeps only the window's buttons.
		-- Held out by Show it on a new tab, it's the whole bar: the new tab's own tools step aside for it.
		ui.show(function() return newTab() and not M.topPinned() end, K.div { grow = 1, h_full = true, window_drag = true }, K.row { grow = 1, min_w = 0, gap = 8, items = "center",
			K.row { gap = 0, items = "center", shrink = 0, history(true)[1], history(true)[2], B.reloadButton(nil, true) },
			-- perseus: the field takes the bar's width, the tools at its end (egui's docked bar).
			K.row { grow = 1, min_w = 0, items = "center", B.Field { key = if nested then "nested" else "bar", rest = B.onBar(nested),
				-- perseus: a plain hover (this zgx refuses a function there), the theme's at build.
				hover = if nested or M.light:peek() then c("raised") else c("active"), omni_w = 620 } },
			B.tools("bar", nested) }),
		nested and B.captions(28, R.sm) or nil,
	}
end

-- The floating full bar (pen HOmy8): 40 high, glass, r 12, history | address | tools.
function B.floating(): any
	local function divider(): any return K.div { w = 1, h = 16, bg = c("bar_divider"), shrink = 0 } end
	return K.row {
		w_full = true, h = S.float_bar, px = 6, gap = 6, items = "center", rounded = 12, bg = c("glass"),
		shadow = { x = 0, y = 10, blur = 28, spread = 0, color = "#00000073" },
		on_hover = B.revealHover,
		history(true)[1], history(true)[2], B.reloadButton(nil, true),
		divider(),
		B.Field { key = "float", rest = c("chip"), hover = c("raised"), omni_w = 620 },
		divider(),
		B.tools("float"),
	}
end

return B
