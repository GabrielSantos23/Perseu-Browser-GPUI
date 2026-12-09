--!nocheck
-- The tab strip of ask's "Tabs on top" and "Compact" layouts (MECHANICS.md › Tab strip, shots/docked.png and
-- shots/compact.png): ask's Luau has no strip of its own (its egui build drew it), so this follows that spec with
-- ask's kit: tabs 148 wide, 28 high, 3 apart, the active filled raised, hover chip, new tab 30.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local Menus = require("./menus")
local c, t, S, R = Tk.c, Tk.t, Tk.size, Tk.radius
local St = {}

-- Rows as data, rebuilt when what they show changes (a state can't hold functions here).
local rows = ui.computed(function()
	local out = {}
	for _, tb in M.listed() do
		table.insert(out, { id = tb.id, title = tb.title, fav = tb.fav, kind = tb.kind, asleep = tb.asleep, icon = tb.icon })
	end
	return out
end)
local pins = ui.computed(function()
	local out = {}
	for _, tb in M.pins() do
		table.insert(out, { id = tb.id, title = tb.title, fav = tb.fav, kind = tb.kind, asleep = tb.asleep, icon = tb.icon })
	end
	return out
end)
local function key(r: any): string return `{r.id}|{r.title}|{r.fav}|{r.kind}|{r.asleep}|{r.icon}` end

local function tab(r: any): any
	local id = r.id
	local function on(): boolean return M.active:get() == id end
	local hot = ui.state(`strip_hot_{id}`, false)
	return ui.row {
		w = 148, min_w = 72, shrink = 1, h = 28, pl = 8, pr = 4, gap = 6, rounded = R.sm, items = "center",
		bg = function() return if on() then c("raised") else "#00000000" end, hover = { bg = c("chip") },
		on_hover = function(inside: boolean) hot:set(inside) end,
		on_click = function() M.activate(id) end,
		context_menu = K.context(function() return Menus.tab(id) end), context_menu_style = K.contextStyle,
		B.favicon(r, 14),
		ui.text { r.title, literal = true, text_size = t("body"), grow = 1, shrink = 1, min_w = 0, truncate = true,
			weight = function() return if on() then 500 else 400 end,
			color = function() return if on() then c("text") else c("text_tab") end },
		ui.div { w = 18, h = 18, rounded = R.xs, items = "center", justify = "center", shrink = 0,
			hover = { bg = c("selected") }, opacity = function() return if on() or hot:get() then 1 else 0 end,
			on_click = function() M.close(id) return true end,
			K.icon("x", 12, c("text_tertiary")) },
	}
end

local function pin(r: any): any
	local id = r.id
	return ui.div {
		w = 28, h = 28, rounded = R.sm, items = "center", justify = "center", shrink = 0,
		bg = function() return if M.active:get() == id then c("raised") else "#00000000" end, hover = { bg = c("chip") },
		on_click = function() M.activate(id) end,
		context_menu = K.context(function() return Menus.tab(id) end), context_menu_style = K.contextStyle,
		B.favicon(r, 14),
	}
end

-- The strip across the window's top: the space, (compact: history, reload and the address), pins, tabs, new tab,
-- the window's buttons.
function St.strip(compact: boolean): any
	return ui.row {
		w_full = true, h = 36, pl = 8, gap = 3, items = "center", shrink = 0, window_drag = true,
		-- A right click on its empty part: the window's menu, as the sidebar's.
		context_menu = K.context(function() return Menus.section() end), context_menu_style = K.contextStyle,
		Menus.spaceButton(true),
		compact and ui.row { gap = 2, items = "center", ml = 6, shrink = 0,
			B.history(false)[1], B.history(false)[2],
			K.iconButton { icon = "rotate-cw", size = S.bar_button, glyph = 14, tip = "Reload", keys = "Ctrl+R", run = M.reload,
				glyph_extra = { rotate = ui.tween(M.spin, { duration = 520, ease = Tk.ease.move }) } } } or nil,
		compact and ui.div { w = 4, shrink = 0 } or nil,
		compact and B.compactAddress() or nil,
		ui.div { w = 8, shrink = 0 },
		ui.row { gap = 3, items = "center", shrink = 0, ui.each(pins, function(r) return pin(r) end, { key = key }) },
		ui.row { shrink = 1, min_w = 0, gap = 3, items = "center", overflow = "hidden",
			ui.each(rows, function(r) return tab(r) end, { key = key, animate = { duration = Tk.motion.medium },
				reorder = function(from: number, to: number)
					local l = rows:peek()
					if l[from] and l[to] then M.place(l[from].id, l[to].id) end
				end }) },
		K.iconButton { icon = "plus", size = 30, glyph = 15, tip = "New tab", keys = "Ctrl+T", run = function() M.newTab() end },
		ui.div { grow = 1, h = 36, window_drag = true },
		B.captions(36, 0, true),
	}
end

return St
