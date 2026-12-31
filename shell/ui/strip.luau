--!nocheck
-- The tab strip of ask's "Tabs on top" and "Compact" layouts (MECHANICS.md › Tab strip, shots/docked.png and
-- shots/compact.png): ask's Luau has no strip of its own (its egui build drew it), so this follows that spec with
-- ask's kit: tabs 148 wide, 28 high, 3 apart, the active filled raised, hover chip, new tab 30.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local Menus = require("./menus")
local Drag = require("./tabdrag")
local c, t, S, R = Tk.c, Tk.t, Tk.size, Tk.radius
local St = {}
local pinOver = ui.state("strip_pin_over", false)
local unpinOver = ui.state("strip_unpin_over", false)

-- Rows as data, rebuilt when what they show changes (a state can't hold functions here).
local function rec(tb: any): any
	return { id = tb.id, title = tb.title, fav = tb.fav, kind = tb.kind, asleep = tb.asleep, icon = tb.icon }
end
local rows = ui.computed(function()
	local out = {}
	local list = M.listed()
	-- Split view's tabs stand together where the first is, in a frame (ui/split.luau `together`).
	local split = require("./split").together(list)
	local rest = {}
	local keep = require("./dissolve").keep
	keep(out, 0)
	for _, tb in list do if table.find(split, tb.id) and tb.id ~= split[1] then table.insert(rest, rec(tb)) end end
	for _, tb in list do
		if tb.id == split[1] then
			local r = rec(tb)
			r.rest = rest
			table.insert(out, r)
		elseif not table.find(split, tb.id) then
			table.insert(out, rec(tb))
		end
		keep(out, tb.id)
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
local function key(r: any): string
	if r.gap then return r.key end
	local k = `{r.id}|{r.title}|{r.fav}|{r.kind}|{r.asleep}|{r.icon}`
	for _, o in r.rest or {} do k = "p" .. k .. "+" .. `{o.id}|{o.title}|{o.fav}|{o.kind}|{o.asleep}|{o.icon}` end
	return k
end

-- Tabs on top's card top (the docked bar heading a page, the page itself for a new tab): the active tab is that
-- colour, running up into the strip (tabstrip `flatH` 34, top corners and feet of 12).
local function cardTop(): string
	local tb = M.activeTab()
	if tb and tb.kind == "web" then return if M.light:get() then c("window") else c("elevated") end
	return c("page")
end
local FOOT = 12
-- A foot: the concave curve where the active tab meets the card, the card's colour outside a quarter circle, drawn
-- as a shape so whatever is under it (a neighbour's hover) shows through.
local function foot(left: boolean): any
	return ui.canvas { absolute = true, bottom = 0, w = FOOT, h = FOOT, pointer_events = false,
		left = if left then -FOOT else nil, right = if left then nil else -FOOT,
		draw = function(cv, w, h)
			local p = if left then ui.path():move(w, 0):line(w, h):line(0, h):arc(0, 0, w, 90, -90):close()
				else ui.path():move(0, 0):line(0, h):line(w, h):arc(w, 0, w, 90, 90):close()
			cv:fill(p, cardTop())
		end }
end

local tab
-- Split view's tabs, narrower, in one frame.
local function splitOf(r: any, docked: boolean): any
	local first = table.clone(r)
	first.rest = nil
	local frame = { gap = 2, items = "end", shrink = 1, min_w = 0, rounded = R.sm, label = "Split view",
		border = 1, border_color = c("line"), px = 1,
		tab(first, docked, true) }
	for _, o in r.rest do table.insert(frame, tab(o, docked, true)) end
	return K.row(frame)
end

function tab(r: any, docked: boolean, half: boolean?): any
	if r.rest then return splitOf(r, docked) end
	local id = r.id
	local function on(): boolean return M.active:get() == id end
	local hot = ui.state(`strip_hot_{id}`, false)
	local function waits(): boolean return (M.tab(id) or {} :: any).loading == true and not hot:get() end
	local el: any = nil
	-- The tab in front is scrolled to, should the row have gone past it.
	local function reveal(animate: boolean)
		local e = el
		ui.after(if animate then 0 else 50, function()
			if e then e:scroll_into_view({ inline = "nearest", animate = animate }) end
		end)
	end
	-- Settings › Tabs › Keep active tab in view.
	ui.effect(function() if on() and el and M.get("sticky_tab") ~= false then reveal(true) end end)
	return K.row {
		on_mount = function(e) el = e M.rowOf[id] = e if on() then reveal(false) end end,
		-- The page's picture on a pause, as the sidebar's rows show it.
		tooltip = require("./sidebar").preview(id), tooltip_delay = 800, tooltip_placement = { side = "bottom", align = "start", offset = 6 },
		-- Settings › Appearance › Tab size; Scrolling tabs off, they narrow until they all fit instead.
		w = function() local w = ({ long = 200, short = 108 })[M.get("tab_size")] or 148 return if half then w * 0.8 else w end,
		min_w = function() return if M.get("scroll_tabs") == false then 32 else 72 end, shrink = 1, h = if docked then 34 else 28, pl = 8, pr = 4, gap = 6, items = "center",
		opacity = M.revealed("strip", function() return el end),
		relative = true, rounded = if docked then 0 else R.sm,
		corners = if docked then { FOOT, FOOT, 0, 0 } else nil,
		mt = if docked then 2 else 0,
		bg = function() return if not on() then "#00000000" elseif docked then cardTop() else c("raised") end,
		hover = { bg = c("chip") },
		docked and ui.show(on, foot(true)) or nil,
		docked and ui.show(on, foot(false)) or nil,
		on_hover = function(inside: boolean) hot:set(inside) end,
		on_click = function() M.activate(id) end,
		on_aux_click = function(e) if e.button == "middle" then M.middle(id) end end,
		context_menu = K.context(function() return Menus.tab(id) end), context_menu_style = K.contextStyle,
		B.favicon(r, 14),
		ui.text { require("./l10n").wrap(r.title), literal = true, text_size = t("body"), grow = 1, shrink = 1, min_w = 0, truncate = true,
			weight = function() return if on() then 500 else 400 end,
			color = function() return if on() then c("text") else c("text_tab") end },
		K.div { w = 18, h = 18, rounded = R.xs, items = "center", justify = "center", shrink = 0,
			hover = { bg = c("selected") }, opacity = function() return if on() or hot:get() or waits() then 1 else 0 end,
			on_click = function() M.close(id) return true end,
			-- Loading, in the close button's place until the pointer comes.
			ui.show(waits, function() return K.spinner(12) end, K.icon("x", 12, c("text_tertiary"))) },
	}
end

local function pin(r: any): any
	local id = r.id
	local drop, line = Drag.onPin(id)
	return K.div(K.merge(drop, Drag.source(function() return { pin = id } end), {
		w = 28, h = 28, rounded = R.sm, items = "center", justify = "center", shrink = 0,
		on_drag_outside = Drag.out(id).on_drag_outside,
		tooltip = require("./sidebar").preview(id), tooltip_delay = 800, tooltip_placement = { side = "bottom", align = "start", offset = 6 },
		bg = function() return if M.active:get() == id then c("raised") else "#00000000" end, hover = { bg = c("chip") },
		on_click = function() M.activate(id) end,
		on_aux_click = function(e) if e.button == "middle" then M.middle(id) end end,
		context_menu = K.context(function() return Menus.tab(id) end), context_menu_style = K.contextStyle,
		K.div { w = 14, h = 14, shrink = 0, relative = true, B.favicon(r, 14), B.dot(id) },
		line,
	}))
end

-- The strip across the window's top: the space, (compact: history, reload and the address), pins, tabs, new tab,
-- the window's buttons.
function St.strip(compact: boolean): any
	return K.row {
		w_full = true, h = 36, pl = 8, gap = 3, items = "center", shrink = 0, window_drag = true,
		-- A right click on its empty part: the window's menu, as the sidebar's.
		context_menu = K.context(function() return Menus.section() end), context_menu_style = K.contextStyle,
		Menus.spaceButton(true),
		compact and K.row { gap = 2, items = "center", ml = 6, shrink = 0,
			B.history(false)[1], B.history(false)[2], B.reloadButton() } or nil,
		compact and K.div { w = 4, shrink = 0 } or nil,
		compact and B.compactAddress() or nil,
		K.div { w = 8, shrink = 0 },
		-- perseus: a tab dropped here pins it (an empty pins row keeps 20 to drop on).
		K.row(K.merge({ gap = 3, items = "center", shrink = 0, min_w = 20, h = 30, rounded = R.sm,
			bg = function() return if pinOver:get() then c("raised") else "#00000000" end,
			ui.each(pins, function(r) return pin(r) end, { key = key }) }, M.pinDrop(pinOver))),
		-- Tabs on top: the tabs stand on the strip's foot, room each side for the active one's feet.
		-- Many tabs: each narrows to its least, then the row scrolls sideways, the mouse wheel moving it (`wheel_across`).
		-- The room there is, but no wider than its tabs at their own width: New tab after it follows the last tab,
		-- then, once they fill the strip, stays at the right.
		ui.scroll_x { grow = 1, shrink = 1, min_w = 0, h = 36, wheel_across = true, overscroll = "contain", window_drag = true,
			max_w = function()
				local w = ({ long = 200, short = 108 })[M.get("tab_size")] or 148
				local total = if compact then 0 else 2 * FOOT
				for _, r in rows:get() do total += if r.rest then (#r.rest + 1) * w * 0.8 + 12 else w + 3 end
				-- shortcut: estimated from the tab size (a tab may come out a little wider), with a foot of slack so the
				-- active tab's left foot is never scrolled off; measure the row if the estimate ever falls short.
				return total + 3 + FOOT
			end,
		K.row { gap = 3, items = "center", h = 36, window_drag = true,
		K.row(K.merge({ shrink = 1, min_w = 0, gap = 3, items = if compact then "center" else "end", rounded = R.sm,
			h = 36, px = if compact then 0 else FOOT,
			bg = function() return if unpinOver:get() then c("raised") else "#00000000" end,
			Drag.rows(rows, function(r) return if r.gap then K.div { w = r.gap, h = 30, shrink = 1 } else tab(r, not compact) end, { key = key, across = true,
				tab = function(r) return if r.rest then nil else r.id end, name = function(r) return r.title or "" end }) }, M.unpinDrop(unpinOver))) } },
		-- New tab, outside the scrolling row: it never scrolls away with the tabs.
		K.div { shrink = 0,
			K.iconButton { icon = "plus", size = 30, glyph = 15, tip = "New tab", keys = "Ctrl+T", run = function() M.newTab() end } },
		-- The rest of the strip moves the window: only what the tabs leave (the row above grows a thousand times more).
		K.div { grow = 0.001, h = 36, window_drag = true },
		B.captions(36, 0, true),
	}
end

return St
