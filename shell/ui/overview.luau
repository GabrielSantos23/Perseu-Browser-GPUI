--!strict
-- Every tab at once (Ctrl+Shift+A): the window steps back and each tab shows as its page's picture, a space under the
-- other. A click opens one, × closes it, and one dragged onto another space's part goes there. The arrows move
-- between them and Escape closes, the page having the keyboard again.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local L = require("./l10n")
local c, t = Tk.c, Tk.t

local O = {}
local CARD_W, PIC_H = 208, 130
O.isOpen = ui.state("overview_open", false)
-- 0: as the window is; 1: stepped back.
local back = ui.state("overview_back", 0)
local over = ui.state("overview_over", 0)
local cards: { [number]: any } = {}

function O.close()
	if not O.isOpen:peek() then return end
	O.isOpen:set(false)
	table.clear(cards)
	ui.invoke("modal_cover", false)
	ui.invoke("page_focus")
end
function O.toggle()
	if O.isOpen:peek() then return O.close() end
	if M.settingsOpen:peek() or require("./dialog").isOpen:peek() then return end
	ui.invoke("window_focus")
	-- The pages are windows over this one: they step aside behind a picture, as for Settings.
	ui.invoke("window_shot", "overview_shot")
	ui.invoke("modal_cover", true)
	back:set(if M.peek("reduce_motion") then 1 else 0)
	anime.animate(back, { value = 1, duration = 260, ease = Tk.ease.enter })
	O.isOpen:set(true)
end

local function pick(id: number) O.close() M.activate(id) end

-- The card nearest to `from` the way the arrow points.
local function step(from: number, key: string): boolean
	local a = cards[from]
	local way = ({ ArrowLeft = { -1, 0 }, ArrowRight = { 1, 0 }, ArrowUp = { 0, -1 }, ArrowDown = { 0, 1 } } :: any)[key]
	if not a or not way then return false end
	local best, far = nil, math.huge
	for id, el in cards do
		local dx, dy = el.x - a.x, el.y - a.y
		local along, aside = dx * way[1] + dy * way[2], math.abs(dx * way[2]) + math.abs(dy * way[1])
		if id ~= from and M.tab(id) and along > 4 and along + aside * 3 < far then best, far = el, along + aside * 3 end
	end
	if best then best:focus() best:scroll_into_view({ inline = "nearest", animate = true }) end
	return true
end

local function card(id: number): any
	local function tb(): any return M.tab(id) or { title = "", host = "", kind = "web", snap = 0, fav = "858379" } end
	local on = function() return M.active:get() == id end
	local hot = ui.state(`overview_hot_{id}`, false)
	return K.column(K.merge(require("./tabdrag").source(function() return { tab = id } end), {
		w = CARD_W, gap = 8, p = 6, rounded = 14, shrink = 0, cursor = "pointer", relative = true, focusable = true, role = "button",
		label = function() return tb().title end, bg = function() return if on() then c("selected") else "#00000000" end, hover = { bg = c("raised") },
		on_mount = function(el) cards[id] = el if M.active:peek() == id then ui.after(0, function() el:focus() el:scroll_into_view({ inline = "nearest" }) end) end end,
		on_hover = function(inside: boolean) hot:set(inside) end,
		on_click = function() pick(id) end,
		on_aux_click = function(e) if e.button == "middle" then M.close(id) end end,
		on_key = function(e)
			if e.key == "Enter" then pick(id) return true end
			if e.key == "Delete" then M.close(id) return true end
			return step(id, e.key)
		end,
		K.div { w_full = true, h = PIC_H, rounded = 10, overflow = "hidden", bg = c("page"), items = "center", justify = "center", pointer_events = false,
			border = 1.5, border_color = function() return if on() then c("line_focus") else c("line") end,
			ui.show(function() return (tb().snap or 0) > 0 end,
				ui.image { src = `host:snap{id}`, w_full = true, h = PIC_H, fit = "cover", object_position = { 0.5, 0 } },
				function() return B.favicon(tb(), 28) end) },
		K.row { w_full = true, gap = 6, items = "center", px = 2, pointer_events = false,
			B.favicon(tb(), 14),
			ui.text { L.wrap(function() return tb().title end), text_size = t("label"), color = c("text"), weight = 500, truncate = true, grow = 1, shrink = 1, min_w = 0 } },
		K.div { absolute = true, top = 12, right = 12, rounded = 8, bg = c("glass"), opacity = function() return if hot:get() then 1 else 0 end,
			K.iconButton { icon = "x", size = 26, glyph = 13, tip = "Close tab", run = function() M.close(id) end } },
	}))
end

-- A space (or the pins, `n` 0) and its tabs; a tab let go here comes to it.
local function section(n: number): any
	local ids = ui.computed(function()
		local out = {}
		for _, tb in M.tabs:get() do
			if (n == 0 and tb.pinned) or (n > 0 and not tb.pinned and tb.space == n) then table.insert(out, tb.id) end
		end
		return out
	end)
	local function sp(): any return M.spaces:get()[n] or { name = "Pinned", icon = "pin", color = 0 } end
	return K.column {
		w_full = true, gap = 8, p = 10, rounded = 18, border = 1.5,
		border_color = function() return if over:get() == n and n > 0 then c("line_focus") else "#00000000" end,
		drop_when = function(p) local id = M.dragged(p) local tb = id and M.tab(id) return n > 0 and tb ~= nil and not tb.pinned and tb.space ~= n end,
		on_drag_over = function() over:set(n) end,
		on_drag_leave = function() if over:peek() == n then over:set(0) end end,
		on_drop = function(p) over:set(0) local id = M.dragged(p) if id then M.update(id, { space = n }) end end,
		K.row { gap = 8, px = 6, h = 24, items = "center",
			K.icon(function() return sp().icon end, 15, function() return if n == 0 then Tk.live("text_secondary") else require("./dialog").SPACE_COLORS[sp().color + 1] end),
			ui.text { L.wrap(function() return sp().name end), text_size = t("title"), weight = 600, color = c("text") },
			ui.text { function() return tostring(#ids:get()) end, literal = true, text_size = t("label"), color = c("text_tertiary") } },
		ui.show(function() return #ids:get() == 0 end, K.text("No tabs here. Drop one to move it to this space.", "body", c("text_tertiary"), { px = 6, py = 8 })),
		K.row { w_full = true, flex_wrap = true, gap = 8,
			ui.each(ids, function(id: number) return card(id) end, { key = function(id) return id end }) } }
end

function O.view(): any
	return ui.show(function() return O.isOpen:get() end, function() return ui.div {
		absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 97, bg = c("window"), role = "dialog", label = "All tabs",
		-- The tab in front takes the keyboard once its card is there.
		focusable = true, on_mount = function(el) el:focus() end,
		on_key = function(e) if e.key == "Escape" then O.close() return true end return false end,
		ui.image { src = "host:overview_shot", absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "fill", pointer_events = false,
			blur = 24, opacity = 0.35, scale = function() return 1.06 - 0.06 * back:get() end },
		ui.scroll { absolute = true, left = 0, top = 0, w_full = true, h_full = true, on_click = O.close,
			opacity = function() return back:get() end, scale = function() return 1.08 - 0.08 * back:get() end,
			K.column { w_full = true, px = 24, pt = 24, pb = 40, gap = 16,
				K.row { w_full = true, px = 16, items = "center",
					K.text("All tabs", "page_title", c("text"), { weight = 500, grow = 1 }),
					K.iconButton { icon = "x", size = 32, glyph = 16, tip = "Close", run = O.close } },
				ui.each(ui.computed(function()
					local out = {}
					for _, tb in M.tabs:get() do if tb.pinned then out[1] = 0 break end end
					for i in M.spaces:get() do table.insert(out, i) end
					return out
				end), section, { key = function(n) return n end }) } } } end)
end

return O
