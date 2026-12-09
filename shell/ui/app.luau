--!nocheck
-- The zgx shell, phase 1 (docs/zgx-migration-plan.md): one bar over one page. The host (src/zgx_host.rs) keeps the
-- page under the bar (BAR there), publishes it as `ui.shared("page")` and counts presses in it (`page_press`).
-- Colours and sizes are the egui shell's (theme.rs, dark), until tokens.luau comes over in phase 3.
local model = ui.shared("model", { tabs = {}, spaces = {}, space = 0, active = 0 })
local page = ui.shared("page", { url = "", title = "", loading = false, back = false, forward = false })
local presses = ui.shared("page_press", 0)
local typed = ui.state("typed", "")
local menu = ui.state("menu_open", false)

local C = {
	window = "#0A0A09", raised = "#1F1F1D", chip = "#1C1C1A", line = "#262521",
	text = "#EDEBE5", secondary = "#A3A199", faint = "#4A4943",
}

-- The address field follows the page until it is typed in.
ui.effect(function()
	typed:set(page:get().url)
end)
-- A press in the page closes the shell's menus: zgx never hears it.
ui.effect(function()
	if presses:get() > 0 then menu:set(false) end
end)

local function icon_button(glyph: string, tip: string, on_click, enabled)
	return ui.button {
		w = 28, h = 28, px = 0, rounded = 7, bg = "#00000000", color = C.secondary, justify = "center", label = tip,
		hover = { bg = C.raised, color = C.text },
		disabled = if enabled then function() return not enabled() end else nil,
		on_click = on_click,
		ui.text { glyph, text_size = 14 },
	}
end

-- A tab in the strip: its title, × to close; the one in front raised.
local function tab_chip(t)
	local front = function() return model:get().active == t.id end
	return ui.row {
		h = 28, w = 180, pl = 10, pr = 4, gap = 4, items = "center", rounded = 7, shrink = 1, min_w = 60,
		bg = function() return if front() then C.raised else "#00000000" end, hover = { bg = C.raised },
		on_click = function() ui.invoke("tab_select", t.id) end,
		ui.text { t.title ~= "" and t.title or "New tab", grow = 1, truncate = true, text_size = 12.5,
			color = function() return if front() then C.text else C.secondary end },
		icon_button("✕", "Close tab", function() ui.invoke("tab_close", t.id) end),
	}
end

-- The space's name; a click moves to the next space (shortcut: a real switcher comes with the sidebar, phase 3).
local function space_button()
	return ui.button {
		h = 28, px = 10, rounded = 7, bg = C.chip, color = C.text, text_size = 12.5, label = "Space",
		hover = { bg = C.raised },
		on_click = function()
			local m = model:get()
			if #m.spaces > 0 then ui.invoke("space_select", (m.space + 1) % #m.spaces) end
		end,
		ui.text { function() local m = model:get() local sp = m.spaces[m.space + 1] return if sp then sp.name else "" end },
	}
end

local address = ui.input {
	id = "address", label = "Address", placeholder = "Search or type an address", value = typed,
	grow = 1, h = 28, px = 10, rounded = 8, bg = C.chip, color = C.text, text_size = 13, select_on_focus = true,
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

return ui.column { w_full = true, h_full = true, bg = C.window,
	-- The tab strip: the space, its tabs, new tab. zgx's caption buttons sit at its right.
	ui.row { h = 36, pl = 8, gap = 4, items = "center", shrink = 0, window_drag = true,
		pr = function() local r = ui.window.controls:get() return if r then r.width else 0 end,
		space_button(),
		ui.row { grow = 1, min_w = 0, gap = 2, items = "center",
			ui.each(ui.computed(function() return model:get().tabs end), tab_chip, { key = function(t) return t.id end }),
		},
		icon_button("+", "New tab", function() ui.invoke("tab_new") end),
	},
	ui.row { h = 40, pl = 8, pr = 8, gap = 4, items = "center", shrink = 0,
		icon_button("←", "Back", function() ui.invoke("page_back") end, function() return page:get().back end),
		icon_button("→", "Forward", function() ui.invoke("page_forward") end, function() return page:get().forward end),
		ui.switch(function() return if page:get().loading then "stop" else "reload" end, {
			reload = icon_button("↻", "Reload", function() ui.invoke("page_reload") end),
			stop = icon_button("✕", "Stop", function() ui.invoke("page_stop") end),
		}),
		ui.row { grow = 1, px = 8, items = "center", address },
	},
	-- The page sits here: a CEF window over this part of ours.
	ui.div { grow = 1 },
}
