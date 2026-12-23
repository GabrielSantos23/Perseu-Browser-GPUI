--!strict
-- The tab switcher (the egui shell's switcher.rs, Ask's features/tabswitcher.luau): Ctrl+Tab held shows a row of
-- tab cards over the page, the space's tabs from the last used, five at a time. The selection starts on the second
-- card, so a tap of Ctrl+Tab flips back to the last tab without the row showing. Ctrl+Tab and Ctrl+Shift+Tab step
-- it, the pointer selects, a click takes a card, and letting go of Ctrl (the host's `ctrl_up`) switches.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local c, t = Tk.c, Tk.t

local SW = {}
local TAP, SHOWN, CARD_W, PIC_H, GAP = 200, 5, 208, 130, 12

-- The tabs by when they were last in front, the newest first.
local recent: { number } = {}
ui.effect(function()
	local a = M.active:get()
	local i = table.find(recent, a)
	if i then table.remove(recent, i) end
	table.insert(recent, 1, a)
end)

local up = false
local open = ui.state("switcher_open", false)
local order = ui.state("switcher_order", {} :: { number })
local sel = ui.state("switcher_sel", 1)

function SW.step(back: boolean)
	if up then
		local n = #order:peek()
		sel:set(if back then (sel:peek() - 2) % n + 1 else sel:peek() % n + 1)
		return
	end
	local ids = {}
	for _, tb in M.tabs:peek() do if tb.space == M.space:peek() then table.insert(ids, tb.id) end end
	if #ids < 2 then return end
	local function rank(id: number): number return table.find(recent, id) or (1000 + id) end
	table.sort(ids, function(a, b) return rank(a) < rank(b) end)
	up = true
	order:set(ids)
	sel:set(if back then #ids else 2)
	if not SW.unwatched then ui.invoke("switcher_watch", true) end
	ui.after(TAP, function() if up then open:set(true) end end)
end

local function finish(take: boolean)
	if not up then return end
	up = false
	open:set(false)
	ui.invoke("switcher_watch", false)
	local id = order:peek()[sel:peek()]
	if take and id then M.activate(id) end
end
local ctrlUp = ui.shared("ctrl_up", { n = 0 })
ui.effect(function()
	if (ctrlUp:get().n or 0) > 0 then ui.after(0, function() finish(true) end) end
end)

local function card(id: number, i: number): any
	local tb = M.tab(id) or { title = "", host = "", kind = "web", snap = 0 }
	local on = function() return sel:get() == i end
	return K.column {
		w = CARD_W, gap = 8, p = 6, rounded = 14, shrink = 0, cursor = "pointer",
		bg = function() return if on() then c("selected") else "#00000000" end,
		on_hover = function(inside: boolean) if inside then sel:set(i) end end,
		on_click = function() sel:set(i) finish(true) end,
		K.div { w_full = true, h = PIC_H, rounded = 10, overflow = "hidden", bg = c("page"), items = "center", justify = "center",
			border = 1.5, border_color = function() return if on() then c("line_focus") else c("line") end,
			if (tb.snap or 0) > 0 then ui.image { src = `host:snap{id}`, w_full = true, h = PIC_H, fit = "cover", object_position = { 0.5, 0 } }
			else B.favicon(tb, 28) },
		K.row { w_full = true, gap = 6, items = "center", px = 2,
			B.favicon(tb, 14),
			K.text(tb.title, "label", c("text"), { truncate = true, grow = 1, shrink = 1, min_w = 0, weight = 500 }) },
	}
end

SW.view = ui.popover {
	open = open, autofocus = false, label = "Tabs",
	on_close = function() finish(false) end,
	anchor = ui.div { absolute = true, left = "50%", top = "40%", w = 1, h = 1, pointer_events = false },
	placement = { side = "bottom", align = "center", offset = 0 },
	-- A popup is as wide as it's told (else its 240 minimum): the cards shown, the gaps and the padding.
	w = function() local n = math.min(SHOWN, #order:get()) return n * (CARD_W + GAP) - GAP + 20 + 2 end,
	p = 10, rounded = 22, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
	build = function()
		return K.row { gap = GAP,
			-- Five at a time, the selection kept in view.
			ui.each(ui.computed(function()
				local ids, s = order:get(), sel:get()
				local first = math.clamp(s - 2, 1, math.max(1, #ids - SHOWN + 1))
				local out = {}
				for i = first, math.min(#ids, first + SHOWN - 1) do table.insert(out, { id = ids[i], i = i }) end
				return out
			end), function(e: any) return card(e.id, e.i) end, { key = function(e) return e.id end }) }
	end,
}

return SW
