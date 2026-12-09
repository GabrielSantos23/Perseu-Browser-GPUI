--!nocheck
-- The zgx shell (docs/zgx-migration-plan.md), laid out as the egui one: a sidebar (navigation, address, tabs, spaces)
-- beside the page's card. The host (src/zgx_host.rs) keeps CEF's page on the card (SIDEBAR and GUTTER there) and
-- publishes the model (`model`), the page in front (`page`), the egui palette (`theme`) and Lucide's glyphs (`icons`).
local model = ui.shared("model", { tabs = {}, spaces = {}, space = 0, active = 0 })
local page = ui.shared("page", { url = "", title = "", loading = false, back = false, forward = false })
local presses = ui.shared("page_press", 0)
local theme = ui.shared("theme", {})
local icons = ui.shared("icons", {})
local typed = ui.state("typed", "")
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

local address = ui.input {
	id = "address", label = "Address", placeholder = "Search or type an address", value = typed,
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
	-- The address.
	ui.row { h = FIELD, rounded = R_CARD, bg = c("selected"), items = "center", pl = 8, pr = 4, shrink = 0,
		icon("globe", 16, c("text_tertiary")),
		address,
	},
	-- The space's tabs.
	ui.column { grow = 1, min_h = 0, gap = 2, pt = 8, overflow_y = "scroll",
		ui.button { h = ROW, pl = 8, gap = 8, items = "center", rounded = R_CONTROL, w_full = true, label = "New tab",
			bg = CLEAR, hover = { bg = c("hover_fill") }, on_click = function() ui.invoke("tab_new") end,
			icon("plus", 16, c("text_tertiary")),
			ui.text { "New tab", text_size = BODY, color = c("text_tab") },
		},
		ui.each(ui.computed(function() return model:get().tabs end), tab_row, { key = function(t) return t.id end }),
	},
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
