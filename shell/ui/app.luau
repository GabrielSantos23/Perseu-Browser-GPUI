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
	return ui.button {
		h = ROW, pl = 8, pr = 2, gap = 8, items = "center", rounded = R_CONTROL, w_full = true, label = t.title,
		bg = function() return if front() then theme:get().selected else CLEAR end,
		hover = { bg = c("hover_fill") },
		on_click = function() ui.invoke("tab_select", t.id) end,
		context_menu = function()
			local function item(label, action, keys)
				return ui.menu_item { label, shortcut = keys, on_click = function() ui.invoke(action, t.id) end }
			end
			return {
				ui.menu_item { "Reload", shortcut = "ctrl+r", on_click = function()
					ui.invoke("tab_select", t.id)
					ui.invoke("page_reload")
				end },
				item("Duplicate", "tab_duplicate"),
				item(if t.pinned then "Unpin" else "Pin", "tab_pin"),
				item(if t.muted then "Unmute site" else "Mute site", "tab_mute"),
				ui.separator(),
				item("Close", "tab_close", "ctrl+w"),
				item("Close other tabs", "tab_close_others"),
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

local sidebar = ui.column { w = SIDEBAR, h_full = true, shrink = 0, px = 10, pb = 8, gap = 6,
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

return ui.row { w_full = true, h_full = true, bg = c("window"),
	sidebar,
	-- The page's card: CEF's window sits on it, under zgx's caption buttons.
	ui.column { grow = 1, h_full = true, pr = GUTTER, pb = GUTTER,
		pt = function() local r = ui.window.controls:get() return if r then math.max(GUTTER, r.y + r.height) else GUTTER end,
		ui.div { grow = 1, w_full = true, rounded = R_CARD, bg = c("page"), border = 1, border_color = c("card_line") },
	},
}
