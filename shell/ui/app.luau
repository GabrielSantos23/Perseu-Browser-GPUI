--!nocheck
-- The zgx shell (docs/zgx-migration-plan.md), laid out as the egui one: a sidebar (navigation, address, tabs, spaces)
-- beside the page's card. The host (src/zgx_host.rs) keeps CEF's page on the card (SIDEBAR and GUTTER there) and
-- publishes the model (`model`), the page in front (`page`), the egui palette (`theme`) and Lucide's glyphs (`icons`).
local model = ui.shared("model", { tabs = {}, spaces = {}, space = 0, active = 0 })
local page = ui.shared("page", { url = "", title = "", loading = false, back = false, forward = false })
local presses = ui.shared("page_press", 0)
local theme = ui.shared("theme", {})
local icons = ui.shared("icons", {})
local permission = ui.shared("permission", { ticket = 0, origin = "", what = "" })
local toast = ui.shared("toast", { n = 0, text = "" })
local page_key = ui.shared("page_key", { n = 0, keys = "" })
local typed = ui.state("typed", "")
local toast_shown = ui.state("toast_shown", "")
-- Ctrl+S: the sidebar hides and slides in over the page while the pointer rests on the window's left edge (egui's
-- Show sidebar off). The host keeps the page's window off it while it shows (`sidebar_set`, `sidebar_peek`).
local show_sidebar = ui.shared("show_sidebar", true)
local sidebar_shown = ui.state("sidebar_shown", show_sidebar:peek())
local peeking = ui.state("peeking", false)
local over_sidebar = ui.state("over_sidebar", false)
local function set_peek(on)
	peeking:set(on)
	ui.invoke("sidebar_peek", on)
end
local function toggle_sidebar()
	sidebar_shown:set(not sidebar_shown:peek())
	ui.invoke("sidebar_set", sidebar_shown:peek())
	set_peek(false)
end
-- Not built in the zgx shell yet: says so, as egui's own placeholders do.
local function later(what)
	return function() say(what .. " isn't in this shell yet") end
end
local menu = ui.state("menu_open", false)

-- theme.rs sizes: sidebar, gutter, rows, controls, radii, text.
local SIDEBAR, GUTTER, ROW, BUTTON, FIELD = 248, 4, 28, 28, 32
local R_CONTROL, R_CARD = 7, 8
local BODY = 12.5

-- shortcut: the palette is read once; a theme change shows after the script reloads (Settings comes in phase 4).
local function c(name)
	return theme:get()[name] or "#ff00ff"
end
local CLEAR = "#00000000"

-- The address field follows the page until it is typed in.
ui.effect(function()
	typed:set(page:get().url)
end)
-- A press in the page closes the shell's menus: zgx never hears it.
ui.effect(function()
	if presses:get() > 0 then menu:set(false) end
end)

-- A short note at the foot of the sidebar for 3 s (a download starting, a tab reopened).
local function say(text)
	toast_shown:set(text)
	ui.after(3000, function()
		if toast_shown:peek() == text then toast_shown:set("") end
	end)
end
ui.effect(function()
	local t = toast:get()
	if t.n > 0 then say(t.text) end
end)

local function icon(name, size, color)
	return ui.svg {
		code = icons:get()[name] or "",
		aria_hidden = true, w = size or 16, h = size or 16, shrink = 0, tint = color or c("text_secondary"),
	}
end

-- The egui shell's menus (overlay.rs `draw_menu`): an elevated panel, 30-point rows with an 18-point glyph, the label
-- and the keys at the end.
local MENU_STYLE = { bg = c("elevated"), rounded = 10, p = 4, gap = 0, w = 248, border = 1, border_color = c("line_strong") }
local function mi(label, glyph, keys, run, opts)
	opts = opts or {}
	return ui.menu_item {
		h = 30, pl = 6, pr = 8, gap = 8, items = "center", rounded = 6, text_size = BODY,
		color = if opts.danger then c("error") else c("text_body"), disabled = opts.disabled, bold = opts.bold,
		opacity = if opts.disabled then 0.45 else 1, shortcut = keys, on_click = run,
		if glyph then icon(glyph, 16, if opts.danger then c("error") else c("text_secondary")) else ui.div { w = 16, shrink = 0 },
		ui.text { label, grow = 1, truncate = true },
	}
end
local function sep()
	return ui.separator { my = 4, bg = c("line") }
end
local function header(text)
	return ui.text { text, h = 24, pl = 8, pt = 6, text_size = 11.5, color = c("text_tertiary") }
end

-- A glyph that changes with `name()`: zgx takes an SVG's code once, so each name is a row of its own.
local function icon_of(name, size, color)
	return ui.each(ui.computed(function() return { name() } end), function(n) return icon(n, size, color) end,
		{ key = function(n) return n end })
end

-- A 28-point square button with one glyph; `label` names it for screen readers and the tooltip.
local function icon_button(name, label, on_click, enabled, selected)
	return ui.button {
		w = BUTTON, h = BUTTON, px = 0, rounded = R_CONTROL, justify = "center", items = "center", label = label,
		bg = function() return if selected and selected() then theme:get().selected else CLEAR end,
		hover = { bg = c("hover_fill") },
		disabled = if enabled then function() return not enabled() end else nil,
		on_click = on_click,
		icon(name, 16, function()
			local t = theme:get()
			return if enabled and not enabled() then t.text_faint else t.text_secondary
		end),
	}
end

-- A row of the tab list: the site's mark, its title, and × on the one in front.
local function tab_row(t)
	local front = function() return model:get().active == t.id end
	local move_open = ui.state("move_open_" .. t.id, false)
	return ui.button {
		h = ROW, pl = 8, pr = 2, gap = 8, items = "center", rounded = R_CONTROL, w_full = true, label = t.title,
		bg = function() return if front() then theme:get().selected else CLEAR end,
		hover = { bg = c("hover_fill") },
		on_click = function() ui.invoke("tab_select", t.id) end,
		context_menu_style = MENU_STYLE,
		context_menu = function()
			local m = model:peek()
			local act = function(name, arg) return function() ui.invoke(name, arg or t.id) end end
			local spaces = {}
			for i, sp in m.spaces do
				table.insert(spaces, mi(sp.name, sp.icon, nil, function() ui.invoke("tab_move", t.id .. "," .. (i - 1)) end,
					{ checked = m.space == i - 1 }))
			end
			local title = if t.title ~= "" then t.title else t.url
			return {
				mi("Ask about this tab", "sparkles", "ctrl+j", function() say("The assistant isn't part of this rebuild") end),
				sep(),
				mi("Duplicate", "copy", nil, act("tab_duplicate")),
				mi("Reload", "rotate-cw", if m.active == t.id then "ctrl+r" else nil, function()
					ui.invoke("tab_select", t.id)
					ui.invoke("page_reload")
				end),
				mi(if t.muted then "Unmute tab" else "Mute tab", if t.muted then "volume-2" else "volume-3", nil, act("tab_mute")),
				mi(if t.pinned then "Unpin tab" else "Pin as tile", "pin", nil, act("tab_pin")),
				mi("Add to new group", "folder", nil, later("Tab groups")),
				ui.submenu { open = move_open, label = "Move to space", w = 220, p = 4, rounded = 10, bg = c("elevated"),
					border = 1, border_color = c("line_strong"), items = "stretch", h = 30, text_size = BODY, color = c("text_body"),
					spaces },
				mi("Open in split view", "columns-2", nil, later("Split view")),
				mi("Put tab to sleep", "moon", nil, act("tab_sleep"), { disabled = m.active == t.id }),
				mi("Sleep other tabs", "moon", nil, act("tab_sleep_others")),
				sep(),
				mi("Copy link", "link", "ctrl+shift+s", function() ui.clipboard.write(t.url) say("Copied") end, { disabled = t.url == "" }),
				mi("Copy as Markdown", "link", nil, function() ui.clipboard.write("[" .. title .. "](" .. t.url .. ")") say("Copied") end,
					{ disabled = t.url == "" }),
				sep(),
				mi("Developer tools", "code", "ctrl+shift+i", function()
					ui.invoke("tab_select", t.id)
					ui.invoke("page_devtools")
				end),
				sep(),
				mi("Close tab", "x", "ctrl+w", act("tab_close")),
				mi("Close other tabs", nil, nil, act("tab_close_others")),
				mi("Close tabs above", nil, nil, act("tab_close_above")),
				mi("Close tabs below", nil, nil, act("tab_close_below")),
			}
		end,
		-- shortcut: a globe for every site; favicons come with the page events (phase 4).
		icon("globe", 16, c("text_tertiary")),
		ui.text { t.title ~= "" and t.title or "New tab", grow = 1, min_w = 0, truncate = true, text_size = BODY,
			color = function() return if front() then theme:get().text else theme:get().text_tab end },
		ui.show(front, function()
			return ui.button {
				w = 22, h = 22, px = 0, rounded = 5, justify = "center", items = "center", label = "Close tab",
				bg = CLEAR, hover = { bg = c("hover_fill") },
				on_click = function() ui.invoke("tab_close", t.id) end,
				icon("x", 13, c("text_tertiary")),
			}
		end),
	}
end

local address_el = nil
local address = ui.input {
	id = "address", on_mount = function(el) address_el = el end, label = "Address", placeholder = "Search or type an address", value = typed,
	grow = 1, min_w = 0, h = FIELD, pl = 8, pr = 8, bg = CLEAR, color = c("text"), text_size = BODY, select_on_focus = true,
	on_key = function(e)
		if e.key == "Enter" then
			ui.invoke("page_open", typed:get())
			return true
		elseif e.key == "Escape" then
			typed:set(page:get().url)
			return true
		end
		return nil
	end,
}

-- A site's ask, under the address as a browser's bubble: zgx's popups are windows of their own, so it shows over
-- the page (CEF's window would cover anything drawn in ours).
local asking = ui.computed(function() return permission:get().ticket ~= 0 end)
local function host_of(origin)
	return (origin:gsub("^%a+://", ""):gsub("/.*$", ""))
end
local function permission_bubble(anchor)
	return ui.menu {
		open = asking, anchor = anchor, placement = { side = "bottom", align = "start", offset = 6 },
		w = 300, p = 12, gap = 10, rounded = 10, bg = c("elevated"), border = 1, border_color = c("line"),
		ui.text { function() local p = permission:get() return host_of(p.origin) .. " wants to " .. p.what end,
			text_size = BODY, color = c("text"), wrap = true },
		ui.row { gap = 8, justify = "end",
			ui.button { h = 28, px = 12, rounded = R_CONTROL, bg = c("set_control"), color = c("text"), text_size = BODY,
				hover = { bg = c("set_control_hover") }, label = "Block",
				on_click = function() ui.invoke("permission_block") end, ui.text("Block") },
			ui.button { h = 28, px = 12, rounded = R_CONTROL, bg = c("accent"), color = c("on_accent"), text_size = BODY,
				label = "Allow", on_click = function() ui.invoke("permission_allow") end, ui.text("Allow") },
		},
	}
end

local function focus_address()
	ui.invoke("window_focus")
	if address_el then
		address_el:focus()
		address_el:select_all()
	end
end

-- The shell's keys (egui's `key_act`): zgx hears them while our window has the keyboard, the host forwards them
-- from a page (`page_key`).
local KEYS = {
	["ctrl+t"] = function() ui.invoke("tab_new") focus_address() end,
	["ctrl+w"] = function() ui.invoke("tab_close", model:peek().active) end,
	["ctrl+shift+t"] = function() ui.invoke("tab_reopen") end,
	["ctrl+l"] = focus_address,
	["ctrl+k"] = focus_address,
	["ctrl+r"] = function() ui.invoke("page_reload") end,
	["f5"] = function() ui.invoke("page_reload") end,
	["ctrl+tab"] = function() ui.invoke("tab_cycle", false) end,
	["ctrl+shift+tab"] = function() ui.invoke("tab_cycle", true) end,
	["ctrl+="] = function() ui.invoke("page_zoom", 1) end,
	["ctrl+-"] = function() ui.invoke("page_zoom", -1) end,
	["ctrl+0"] = function() ui.invoke("page_zoom", 0) end,
	["ctrl+i"] = function() ui.invoke("page_devtools") end,
	["ctrl+shift+i"] = function() ui.invoke("page_devtools") end,
	["ctrl+s"] = toggle_sidebar,
	["f12"] = function() ui.invoke("page_devtools") end,
}
for n = 1, 9 do
	KEYS["ctrl+" .. n] = function() ui.invoke("tab_nth", n) end
end
for keys, run in KEYS do
	ui.command { id = keys, menu = "Tabs", key = keys, run = run }
end
ui.effect(function()
	local k = page_key:get()
	if k.n > 0 and KEYS[k.keys] then KEYS[k.keys]() end
end)

local function space_icon(i)
	return function()
		local sp = model:get().spaces[i + 1]
		return if sp then sp.icon else "sparkle"
	end
end

-- Ctrl+S folds it to nothing; the host moves the page's card over its place (`sidebar_set`).
local function sidebar_open() return sidebar_shown:get() or peeking:get() end
local sidebar = ui.column { h_full = true, shrink = 0, pb = 8, gap = 6, overflow = "hidden",
	w = function() return if sidebar_open() then SIDEBAR else 0 end,
	px = function() return if sidebar_open() then 10 else 0 end,
	-- Hidden, it slides in over the page: out of the row, on top, edged as egui's floating sidebar.
	absolute = function() return not sidebar_shown:get() end, left = 0, top = 0, bottom = 0, z = 10,
	bg = c("window"), rounded_tr = R_CARD, rounded_br = R_CARD,
	border = function() return if sidebar_shown:get() then 0 else 1 end, border_color = c("line"),
	on_hover = function(inside)
		over_sidebar:set(inside)
		if not inside and peeking:peek() then
			ui.after(300, function()
				if not over_sidebar:peek() then set_peek(false) end
			end)
		end
	end,
	-- Navigation, under the title bar's drag area.
	ui.row { h = 40, items = "center", gap = 2, window_drag = true,
		ui.div { grow = 1 },
		ui.button {
			w = BUTTON, h = BUTTON, px = 0, rounded = R_CONTROL, justify = "center", items = "center", label = "Next space",
			bg = c("selected"), hover = { bg = c("hover_fill") },
			on_click = function()
				local m = model:get()
				if #m.spaces > 0 then ui.invoke("space_select", (m.space + 1) % #m.spaces) end
			end,
			icon_of(function() return space_icon(model:get().space)() end, 16, c("text")),
		},
		icon_button("arrow-left", "Back", function() ui.invoke("page_back") end, function() return page:get().back end),
		icon_button("arrow-right", "Forward", function() ui.invoke("page_forward") end, function() return page:get().forward end),
		ui.switch(function() return if page:get().loading then "stop" else "reload" end, {
			reload = icon_button("rotate-cw", "Reload", function() ui.invoke("page_reload") end),
			stop = icon_button("x", "Stop loading", function() ui.invoke("page_stop") end),
		}),
	},
	-- The address, and a site's ask under it.
	permission_bubble(ui.row { h = FIELD, rounded = R_CARD, bg = c("selected"), items = "center", pl = 8, pr = 4, shrink = 0,
		icon("globe", 16, c("text_tertiary")),
		address,
	}),
	-- The space's tabs.
	ui.column { grow = 1, min_h = 0, gap = 2, pt = 8, overflow_y = "scroll",
		-- The sidebar's own menu (shell.rs `section_menu`), on a right click where no tab is.
		context_menu_style = MENU_STYLE,
		context_menu = function()
			local m = model:peek()
			local loose = 0
			for _, t in m.tabs do
				if not t.pinned then loose += 1 end
			end
			return {
				mi("New tab", "plus", "ctrl+t", function() KEYS["ctrl+t"]() end),
				mi("New chat", "square-pen", nil, function() say("The assistant isn't part of this rebuild") end),
				mi("New folder", "folder-plus", nil, later("Folders")),
				sep(),
				mi("Archive tabs", "archive", nil, later("Archiving"), { disabled = loose == 0 }),
				mi("Clear tabs", "trash-2", nil, function()
					for _, t in model:peek().tabs do
						if not t.pinned then ui.invoke("tab_close", t.id) end
					end
				end, { danger = loose > 0, disabled = loose == 0 }),
				mi("Reopen closed tabs", "rotate-ccw", "ctrl+shift+t", function() ui.invoke("tab_reopen") end),
				mi("Archived tabs", "archive", "None yet", nil, { disabled = true }),
				sep(),
				header("Show in sidebar"),
				mi("Bookmarks", "star", "0", later("Bookmarks")),
				mi("Chats", "message-circle", "0", later("Chats")),
				sep(),
				mi("Sort tabs", "arrow-down-up", nil, nil, { disabled = true }),
				mi("Fold everything", "chevrons-down-up", nil, later("Folders")),
				mi("Layout", "layout-template", nil, later("Layouts")),
				mi("Bookmarks bar", "bookmark", nil, later("The bookmarks bar")),
				mi(if sidebar_shown:peek() then "Hide sidebar" else "Show sidebar", "panel-left", "ctrl+s", toggle_sidebar),
				sep(),
				mi("Settings", "settings", "ctrl+,", later("Settings")),
			}
		end,
		ui.button { h = ROW, pl = 8, gap = 8, items = "center", rounded = R_CONTROL, w_full = true, label = "New tab",
			bg = CLEAR, hover = { bg = c("hover_fill") }, on_click = function() ui.invoke("tab_new") end,
			icon("plus", 16, c("text_tertiary")),
			ui.text { "New tab", text_size = BODY, color = c("text_tab") },
		},
		ui.each(ui.computed(function() return model:get().tabs end), tab_row, { key = function(t) return t.id end }),
	},
	ui.show(function() return toast_shown:get() ~= "" end, function()
		return ui.row { h = 32, px = 10, rounded = R_CARD, bg = c("toast_card"), items = "center", shrink = 0,
			ui.text { function() return toast_shown:get() end, text_size = BODY, color = c("text"), truncate = true, grow = 1, min_w = 0 },
		}
	end),
	-- Downloads, the spaces, a new space.
	ui.row { h = BUTTON, items = "center", gap = 0, shrink = 0,
		icon_button("download", "Open downloads folder", function() ui.invoke("downloads_open") end),
		ui.div { grow = 1 },
		ui.each(ui.computed(function() return model:get().spaces end), function(sp, i)
			local here = function() return model:get().space == i - 1 end
			return ui.button {
				w = BUTTON, h = BUTTON, px = 0, rounded = R_CONTROL, justify = "center", items = "center", label = sp.name,
				bg = function() return if here() then theme:get().selected else CLEAR end,
				hover = { bg = c("hover_fill") },
				on_click = function() ui.invoke("space_select", i - 1) end,
				icon(sp.icon, 16, function() return if here() then theme:get().text else theme:get().text_tertiary end),
			}
		end, { key = function(sp, i) return i end }),
		ui.div { grow = 1 },
		icon_button("plus", "New space", function() ui.invoke("space_new") end),
	},
}

-- The window's left edge while the sidebar hides: a rest of 150 ms there slides it in (a pass doesn't).
local edge = ui.div { absolute = true, left = 0, top = 0, bottom = 0, w = GUTTER + 2, z = 5,
	invisible = function() return sidebar_shown:get() end,
	on_hover = function(inside)
		over_sidebar:set(inside)
		if inside and not sidebar_shown:peek() then
			ui.after(150, function()
				if over_sidebar:peek() and not sidebar_shown:peek() then set_peek(true) end
			end)
		end
	end,
}

return ui.row { w_full = true, h_full = true, bg = c("window"), relative = true,
	sidebar,
	edge,
	-- The page's card: CEF's window sits on it, under zgx's caption buttons.
	ui.column { grow = 1, h_full = true, pr = GUTTER, pb = GUTTER,
		pl = function() return if sidebar_shown:get() then 0 else GUTTER end,
		pt = function() local r = ui.window.controls:get() return if r then math.max(GUTTER, r.y + r.height) else GUTTER end,
		ui.div { grow = 1, w_full = true, rounded = R_CARD, bg = c("page"), border = 1, border_color = c("card_line") },
	},
}
