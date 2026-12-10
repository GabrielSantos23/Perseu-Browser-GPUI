--!strict
-- Extensions (the egui shell's pages.rs `extensions`, Ask's pages/extensions.luau): the title with the search, the
-- Chrome Web Store and Load unpacked; a row per extension (its tile, name, version, what it does, the switch); a
-- right-click (or …) opens its menu: Options, the toolbar pin, Remove. From the host's `extensions`.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t = Tk.c, Tk.t

local E = {}
local list = ui.shared("extensions", {})
local search = ui.state("ext_search", "")

local function set(op: string, id: string) ui.invoke("ext_set", `{op}:{id}`) end
local function menu(e: any): { any }
	return {
		{ header = e.name },
		{ label = "Options", icon = "sliders-horizontal", disabled = not e.options or not e.enabled, run = function() ui.invoke("ext_options", e.id) end },
		{ label = if e.pinned then "Unpin from toolbar" else "Pin to toolbar", icon = "pin", run = function() set(if e.pinned then "unpin" else "pin", e.id) end },
		"sep",
		{ label = "Remove from Perseus", icon = "trash-2", danger = true, run = function()
			require("./dialog").ask { icon = "trash-2", title = `Remove {e.name}?`, text = "Its settings and what it kept go with it.",
				confirm = "Remove", run = function() set("remove", e.id) end }
		end },
	}
end

local function tile(e: any): any
	return K.div { w = 36, h = 36, rounded = 10, shrink = 0, bg = c("raised"), items = "center", justify = "center",
		if e.image then ui.image { src = `host:ext{e.id}`, w = 22, h = 22, pointer_events = false, opacity = if e.enabled then 1 else 0.5 }
		else K.icon("puzzle", 16, c("text_secondary")) }
end

local function row(e: any, first: boolean): any
	local open = ui.state(`extp_menu_{e.id}`, false)
	return K.row {
		w_full = true, min_h = 64, px = 16, py = 12, gap = 14, items = "center",
		border = if first then 0 else 1, border_sides = { 1, 0, 0, 0 }, border_color = c("line"),
		context_menu = K.context(function() return menu(e) end), context_menu_style = K.contextStyle,
		tile(e),
		K.column { grow = 1, shrink = 1, min_w = 0, gap = 3,
			K.row { gap = 8, items = "center",
				K.text(e.name, "field", if e.enabled then c("text") else c("text_tertiary"), { weight = 500, truncate = true, shrink = 1, min_w = 0 }),
				K.text(e.version or "", "small", c("text_muted"), { shrink = 0 }) },
			(e.description or "") ~= "" and K.text(e.description, "small", c("text_tertiary"), { truncate = true, w_full = true }) or nil },
		K.menu(open, K.iconButton { icon = "ellipsis", size = 28, glyph = 14, tip = "More", run = function() open:set(not open:peek()) end },
			function() return menu(e) end, { placement = { side = "bottom", align = "end", offset = 4 } }),
		K.switch(function() return e.enabled end, function(on)
			set(if on then "on" else "off", e.id)
			M.toast("Takes effect when Perseus starts again")
		end),
	}
end

function E.view(): any
	return ui.scroll { w_full = true, h_full = true, bg = c("page"),
		K.row { w_full = true, justify = "center", pt = 84, pb = 80, px = 24,
			K.column { w = 760, max_w = "100%", gap = 0,
				K.row { w_full = true, gap = 6, items = "center", mb = 30,
					K.text("Extensions", "page_title", c("text"), { weight = 500, grow = 1 }),
					K.row { w = 240, h = 32, px = 10, gap = 8, rounded = 8, items = "center", bg = c("raised"),
						K.icon("search", 13, c("text_muted")),
						ui.input { value = search, grow = 1, min_w = 0, placeholder = require("./l10n").wrap("Search extensions"), placeholder_color = c("text_muted"),
							bg = "#00000000", border = 0, px = 0, text_size = t("body"), color = c("text"), focus = { border = 0 },
							label = "Search extensions", on_press = function() ui.invoke("window_focus") end } },
					K.iconButton { icon = "folder", size = 32, glyph = 15, tip = "Load unpacked…", run = function() ui.invoke("ext_folder") end },
					K.iconButton { icon = "arrow-up-right", size = 32, glyph = 15, tip = "Chrome Web Store",
						run = function() ui.invoke("tab_open", "https://chromewebstore.google.com/") end } },
				ui.each(ui.computed(function()
					local q = search:get():lower()
					local out = {}
					for _, e in list:get() do
						if q == "" or e.name:lower():find(q, 1, true) or (e.description or ""):lower():find(q, 1, true) then table.insert(out, e) end
					end
					-- One card, rebuilt when the list or the search changes.
					return { { q = q, items = out } }
				end), function(g: any)
					if #g.items == 0 then
						return K.text(if g.q == "" then "No extensions yet. Add one from the Chrome Web Store." else "No extensions match.",
							"body", c("text_tertiary"), { ml = 2 })
					end
					local card = { w_full = true, gap = 0, rounded = 12, bg = c("group") }
					for i, e in g.items do table.insert(card, row(e, i == 1)) end
					return K.column(card)
				end, { key = function(g) return g.q .. ui.json.encode(g.items) end }),
				K.text("Extensions come from the Chrome Web Store: open one's page there and press + in the toolbar.",
					"small", c("text_muted"), { mt = 16, ml = 2, wrap = true }) } } }
end

return E
