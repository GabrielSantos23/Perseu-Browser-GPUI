--!nocheck
-- A bar 40 high (the page sits below it) with a menu that must show over the CEF page.
-- The menu opens itself from its anchor's click (zgx examples/popups): the button has no on_click of its own.
local open = ui.state("menu_open", false)
local picked = ui.state("picked", "nothing yet")
-- A press in the CEF page (counted by the host: zgx never hears it) closes the menu.
local presses = ui.shared("page_press", 0)
ui.effect(function()
	if presses:get() > 0 then open:set(false) end
end)
-- spike: opens itself after 6 s when launched with --auto-menu, so the probe runs with no one at the keyboard.
if table.find(ui.args or {}, "--auto-menu") then ui.after(6000, function() open:set(true) end) end
local function item(label)
	return ui.menu_item { label, h = 26, px = 10, rounded = 5, text_size = 13, color = "#EDEBE5",
		on_click = function() picked:set(label) end }
end
return ui.column { w_full = true, h_full = true, bg = "#0A0A09",
	ui.row { h = 40, px = 8, gap = 8, items = "center", shrink = 0,
		ui.menu { open = open, anchor = ui.button { h = 28, px = 12, text_size = 13, ui.text("Menu") },
			w = 240, p = 5, gap = 0, rounded = 12, items = "stretch",
			item("First row, over the page"), item("Second"), item("Third"), item("Fourth"),
			item("Fifth"), item("Sixth"), item("Seventh") },
		ui.text { function() return "menu open: " .. tostring(open:get()) .. " · picked: " .. picked:get() end, color = "#A3A199" },
	},
	ui.div { grow = 1 },
}
