--!strict
-- A screenshot marked up (Edit, on the notice it leaves): arrows, parts of it hidden under squares, a background of
-- its own; then copied, or saved to Downloads beside the plain one. What shows is what's drawn into the file
-- (`paint`). The picture and its squares are the host's (`host:shot`, `host:shot_squares`, zgx_host/looks.rs).
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local c = Tk.c

local MK = {}
type Mark = { kind: string, x1: number, y1: number, x2: number, y2: number }
MK.isOpen = ui.state("markup_open", false)
local size = ui.state("markup_size", { w = 1, h = 1 })
local marks = ui.state("markup_marks", {} :: { any })
local tool = ui.state("markup_tool", "arrow")
local back = ui.state("markup_back", 0)
local busy = ui.state("markup_busy", false)
local BACKS = { { "No background" }, { "Sunset", "#FF9A8B", "#A855F7" }, { "Sea", "#38BDF8", "#4F46E5" }, { "Forest", "#BEF264", "#0D9488" }, { "Night", "#475569", "#0F172A" } }
local RED = "#FF3B30"

local shot = ui.shared("shot", { n = 0 })
local seen = shot:peek().n
ui.effect(function()
	local s = shot:get()
	if s.n == seen then return end
	seen = s.n
	M.toast(if s.copied then "Screenshot copied · saved to Downloads" else "Screenshot saved to Downloads", "camera", nil, { label = "Edit", run = function() MK.open(s.w, s.h) end })
	-- Not wanted: the host lets go of it.
	ui.after(10000, function() if shot:peek().n == s.n and not MK.isOpen:peek() then ui.invoke("shot_edit", "") end end)
end)

function MK.open(w: number, h: number)
	if MK.isOpen:peek() then return end
	ui.invoke("window_focus")
	ui.invoke("modal_cover", true)
	ui.invoke("shot_edit", "1")
	size:set({ w = w, h = h })
	marks:set({})
	back:set(0)
	busy:set(false)
	MK.isOpen:set(true)
end
function MK.close()
	if not MK.isOpen:peek() then return end
	MK.isOpen:set(false)
	ui.invoke("shot_edit", "")
	ui.invoke("modal_cover", false)
	ui.invoke("page_focus")
end

-- The room the background takes around the picture, in its pixels.
local function pad(s: any, b: number): number return if b == 0 then 0 else math.floor(math.max(s.w, s.h) * 0.07) end

-- All of it, `k` points to a pixel of the picture.
local function paint(cv: any, k: number, s: any, b: number, list: { Mark })
	local p, w, h = pad(s, b) * k, s.w * k, s.h * k
	local round = if b == 0 then 0 else math.max(s.w, s.h) * 0.012 * k
	if b > 0 then
		cv:rect(0, 0, w + 2 * p, h + 2 * p, ui.linear(0, 0, w + 2 * p, h + 2 * p, { BACKS[b + 1][2], BACKS[b + 1][3] }))
		cv:shadow(ui.path():rect(p, p, w, h, round), { y = p * 0.2, blur = p * 0.7, color = "#00000066" })
	end
	cv:image("host:shot", p, p, w, h, { radius = round })
	for _, m in list do
		if m.kind == "blur" then
			cv:clip(ui.path():rect(p + math.min(m.x1, m.x2) * k, p + math.min(m.y1, m.y2) * k, math.abs(m.x2 - m.x1) * k, math.abs(m.y2 - m.y1) * k))
			cv:image("host:shot_squares", p, p, w, h, { radius = round })
			cv:restore()
		end
	end
	local thick = math.clamp(math.max(s.w, s.h) * 0.0045, 3, 12) * k
	for _, m in list do
		if m.kind == "arrow" then
			local x1, y1, x2, y2 = p + m.x1 * k, p + m.y1 * k, p + m.x2 * k, p + m.y2 * k
			local at = math.atan2(y2 - y1, x2 - x1)
			local head = math.min(thick * 5, math.sqrt((x2 - x1) ^ 2 + (y2 - y1) ^ 2) * 0.6)
			local tip = ui.path():move(x2 - head * math.cos(at - 0.5), y2 - head * math.sin(at - 0.5)):line(x2, y2):line(x2 - head * math.cos(at + 0.5), y2 - head * math.sin(at + 0.5))
			-- White under it, so red shows on red too.
			for _, pen in { { "#FFFFFFD9", thick * 1.7 }, { RED, thick } } :: { any } do
				cv:line(x1, y1, x2, y2, pen[1], pen[2], { cap = "round" })
				cv:stroke(tip, pen[1], pen[2], { cap = "round", join = "round" })
			end
		end
	end
end

local function undo()
	local now = table.clone(marks:peek())
	table.remove(now)
	marks:set(now)
end

local function finish(what: string)
	if busy:peek() then return end
	busy:set(true)
	local s, b, list = size:peek(), back:peek(), marks:peek()
	local p = pad(s, b)
	local w, h = s.w + 2 * p, s.h + 2 * p
	-- shortcut: a picture given back to the script holds 8 million pixels, so one from a 4K window comes out a little
	-- smaller; draw it in the host if that is ever noticed.
	local k = math.min(1, math.sqrt(7.8e6 / (w * h)))
	ui.task(function()
		local ok, png = pcall(function() return ui.render_canvas(function(cv) paint(cv, k, s, b, list) end, { width = math.floor(w * k), height = math.floor(h * k) }):await() end)
		busy:set(false)
		if not ok or not MK.isOpen:peek() then if not ok then M.toast("Couldn't keep the screenshot") end return end
		ui.invoke("shot_done", what .. "\n" .. png)
		MK.close()
	end)
end

local function picture(): any
	local el: any = nil
	local drag: Mark? = nil
	-- As large as the window lets it be, its own size at most.
	local function k(): number
		local s, win, p = size:get(), ui.window.size:get(), pad(size:get(), back:get())
		return math.min(1, (win.width - 64) / (s.w + 2 * p), (win.height - 64 - 72) / (s.h + 2 * p))
	end
	local function at(e: any): (number, number)
		local s, p = size:peek(), pad(size:peek(), back:peek())
		return math.clamp((e.x - el.x) / k() - p, 0, s.w), math.clamp((e.y - el.y) / k() - p, 0, s.h)
	end
	local live = ui.state("markup_live", {} :: { any })
	live:set({})
	return ui.canvas {
		w = function() return (size:get().w + 2 * pad(size:get(), back:get())) * k() end, h = function() return (size:get().h + 2 * pad(size:get(), back:get())) * k() end,
		cursor = "crosshair", shrink = 0, label = "Screenshot", role = "img",
		on_mount = function(e) el = e end,
		on_press = function(e) local x, y = at(e) drag = { kind = tool:peek(), x1 = x, y1 = y, x2 = x, y2 = y } end,
		on_pointer_move = function(e)
			if not drag then return end
			local x, y = at(e)
			drag = { kind = drag.kind, x1 = drag.x1, y1 = drag.y1, x2 = x, y2 = y }
			live:set({ drag })
		end,
		on_release = function()
			local m = drag
			drag = nil
			live:set({})
			-- A click without a drag marks nothing.
			if not m or math.abs(m.x2 - m.x1) + math.abs(m.y2 - m.y1) < 8 then return end
			local now = table.clone(marks:peek())
			table.insert(now, m)
			marks:set(now)
		end,
		draw = function(cv)
			local all = table.clone(marks:get())
			for _, m in live:get() do table.insert(all, m) end
			paint(cv, k(), size:get(), back:get(), all)
		end }
end

local function swatch(i: number): any
	local b = BACKS[i + 1]
	local on = function() return back:get() == i end
	return K.div { w = 28, h = 28, rounded = 14, items = "center", justify = "center", border = 2, cursor = "pointer", role = "button", focusable = true,
		label = b[1], border_color = function() return if on() then c("text") else "#00000000" end, on_click = function() back:set(i) end,
		on_key = function(e) if e.key == "Enter" or e.key == " " then back:set(i) return true end return false end,
		if b[2] then K.div { w = 20, h = 20, rounded = 10, gradient = { angle = 135, stops = { b[2], b[3] } }, pointer_events = false }
			else K.div { w = 20, h = 20, rounded = 10, bg = c("set_control"), items = "center", justify = "center", pointer_events = false, K.icon("x", 11, c("text_secondary")) } }
end

local function button(text: string, icon: string, primary: boolean, run: () -> ()): any
	return K.button { h = 32, px = 14, gap = 8, rounded = 16, items = "center", label = text, on_click = run, opacity = function() return if busy:get() then 0.5 else 1 end,
		bg = if primary then c("ink") else c("set_control"), hover = { bg = if primary then c("ink_hover") else c("set_control_hover") }, color = if primary then c("on_ink") else c("text"),
		K.icon(icon, 14, "currentColor"), K.text(text, "body", "currentColor", { weight = 600 }) }
end

function MK.view(): any
	return ui.show(function() return MK.isOpen:get() end, function() return ui.div {
		absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 97, bg = c("window"), role = "dialog", label = "Edit screenshot", focusable = true,
		on_mount = function(el) el:focus() end,
		on_key = function(e)
			if e.key == "Escape" then MK.close() return true end
			if ui.modifiers.control:peek() then
				local key = e.key:lower()
				if key == "z" then undo() return true end
				if key == "c" then finish("copy") return true end
				if key == "s" then finish("save") return true end
			end
			return false
		end,
		K.column { w_full = true, h_full = true, gap = 0,
			K.row { w_full = true, h = 64, px = 20, gap = 16, items = "center", shrink = 0,
				K.Segmented { options = { { "arrow", "Arrow" }, { "blur", "Hide" } }, get = function() return tool:get() end, set = function(v) tool:set(v) end },
				K.div { w = 1, h = 20, bg = c("line_strong") },
				K.row { gap = 4, items = "center", K.text("Background", "body", c("text_secondary"), { mr = 6 }), swatch(0), swatch(1), swatch(2), swatch(3), swatch(4) },
				K.div { grow = 1 },
				K.div { opacity = function() return if #marks:get() > 0 then 1 else 0.4 end, K.iconButton { icon = "undo-2", size = 32, glyph = 16, tip = "Undo", run = undo } },
				button("Save", "download", false, function() finish("save") end),
				button("Copy", "copy", true, function() finish("copy") end),
				K.iconButton { icon = "x", size = 32, glyph = 16, tip = "Close", run = MK.close } },
			K.div { w_full = true, grow = 1, items = "center", justify = "center", pb = 32, picture() } } } end)
end

return MK
