--!nocheck
-- The zgx shell, phase 1 (docs/zgx-migration-plan.md): one bar over one page. The host (src/zgx_host.rs) keeps the
-- page under the bar (BAR there), publishes it as `ui.shared("page")` and counts presses in it (`page_press`).
-- Colours and sizes are the egui shell's (theme.rs, dark), until tokens.luau comes over in phase 3.
local page = ui.shared("page", { url = "", title = "", loading = false, back = false, forward = false })
local presses = ui.shared("page_press", 0)
local typed = ui.state("typed", "")
local menu = ui.state("menu_open", false)

local C = {
	window = "#0A0A09", raised = "#1F1F1D", chip = "#1C1C1A", line = "#262521",
	text = "#EDEBE5", secondary = "#A3A199", faint = "#4A4943", close = "#C42B1C",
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

-- Windows' caption buttons, 46 wide, close turning red (ask: bar.luau B.captions).
local function caption(glyph: string, tip: string, action: string, close: boolean?)
	return ui.button {
		w = 46, h = 40, px = 0, rounded = 0, bg = "#00000000", color = C.secondary, justify = "center", label = tip,
		hover = if close then { bg = C.close, color = "#FFFFFF" } else { bg = C.raised, color = C.text },
		on_click = function() ui.invoke(action) end,
		ui.text { glyph, text_size = 12 },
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
	ui.row { h = 40, pl = 8, gap = 4, items = "center", shrink = 0, window_drag = true,
		icon_button("←", "Back", function() ui.invoke("page_back") end, function() return page:get().back end),
		icon_button("→", "Forward", function() ui.invoke("page_forward") end, function() return page:get().forward end),
		ui.switch(function() return if page:get().loading then "stop" else "reload" end, {
			reload = icon_button("↻", "Reload", function() ui.invoke("page_reload") end),
			stop = icon_button("✕", "Stop", function() ui.invoke("page_stop") end),
		}),
		ui.row { grow = 1, px = 8, items = "center", address },
		caption("—", "Minimize", "window_minimize"),
		caption("☐", "Maximize", "window_toggle_maximize"),
		caption("✕", "Close", "window_close", true),
	},
	-- The page sits here: a CEF window over this part of ours.
	ui.div { grow = 1 },
}
