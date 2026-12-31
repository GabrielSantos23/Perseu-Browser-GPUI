--!strict
-- The region screenshot (the egui shell's overlay.rs `draw_grab`): the page's picture (`host:grab`, taken by the
-- host's `grab_start`) stands frozen in the card, dimmed; a drag lights the area it covers and, let go, copies it
-- and saves it to Downloads (`grab_take`). A click takes all that shows, Enter the whole page; Esc or a right click puts it away.
local Tk = require("./tokens")
local K = require("./kit")
local c, t = Tk.c, Tk.t

local G = {}
local grab = ui.shared("grab", { n = 0 })
local closed = ui.state("grab_closed", 0)
local from = ui.state("grab_from", { -1, -1 })
local to = ui.state("grab_to", { -1, -1 })
local box = ui.state("grab_box", { w = 1, h = 1 })
local DIM = "#00000078"

local function shown(): boolean return (grab:get().n or 0) > closed:get() end
-- The page's picture serves the eyedropper too: the pixels around the pointer, magnified, and a click copies the colour
-- in the middle. The host reads them (`grab_look`): 11 by 11, "RRGGBB" one after the other.
local dropping = ui.state("grab_dropping", false)
local at = ui.state("grab_at", { 0, 0 })
local pixels = ui.shared("grab_pixels", "")
local SIDE, CELL = 11, 12
function G.start() dropping:set(false) ui.invoke("grab_start") end
function G.pick() dropping:set(true) ui.invoke("grab_start") end
local function lookAt(x: number, y: number)
	local b = box:peek()
	at:set({ math.clamp(x, 0, b.w - 0.01), math.clamp(y, 0, b.h - 0.01) })
	ui.invoke("grab_look", string.format("%.6f,%.6f", at:peek()[1] / b.w, at:peek()[2] / b.h))
end
local function middle(): string
	local n = (SIDE * SIDE - 1) / 2 * 6
	return "#" .. pixels:get():sub(n + 1, n + 6)
end

-- The area dragged out, in the card's points (nil before a drag).
local function sel(): (any, any, any, any)
	local a, b = from:get(), to:get()
	if a[1] < 0 then return nil end
	local x0, y0 = math.min(a[1], b[1]), math.min(a[2], b[2])
	return x0, y0, math.abs(b[1] - a[1]), math.abs(b[2] - a[2])
end
local function finish(area: string)
	closed:set(grab:peek().n)
	from:set({ -1, -1 })
	ui.invoke("grab_take", area)
end
local function clampPt(e: any): { number }
	local b = box:peek()
	return { math.clamp(e.local_x, 0, b.w), math.clamp(e.local_y, 0, b.h) }
end
local function release(e: any)
	if from:peek()[1] < 0 then return end
	to:set(clampPt(e))
	local x, y, w, h = sel()
	local b = box:peek()
	if w < 2 and h < 2 then return finish("0,0,1,1") end
	-- A drag too small to mean an area: nothing taken, try again.
	if w < 4 or h < 4 then from:set({ -1, -1 }) return end
	finish(string.format("%.5f,%.5f,%.5f,%.5f", x / b.w, y / b.h, w / b.w, h / b.h))
end

local function take()
	if #pixels:peek() ~= SIDE * SIDE * 6 then return end
	local hex = middle()
	finish("")
	ui.clipboard.write(hex)
	require("./model").toast(require("./l10n").f("{} copied", hex), "pipette")
end

local function dropper(): any
	local W = SIDE * CELL
	return ui.show(function() return shown() and dropping:get() end, function() return K.div {
		absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 20, cursor = "crosshair", focusable = true, label = "Pick a colour", overflow = "hidden",
		on_mount = function(el) el:focus() end,
		on_resize = function(s) box:set({ w = math.max(s.w, 1), h = math.max(s.h, 1) }) lookAt(s.w / 2, s.h / 2) end,
		on_key = function(e)
			if e.key == "Escape" then finish("") return true end
			if e.key == "Enter" then take() return true end
			-- A pixel of the picture at a time; ten with Shift.
			local way = ({ ArrowLeft = { -1, 0 }, ArrowRight = { 1, 0 }, ArrowUp = { 0, -1 }, ArrowDown = { 0, 1 } } :: any)[e.key]
			if not way then return false end
			local by = (if e.shift then 10 else 1) * box:peek().w / (grab:peek().w or box:peek().w)
			lookAt(at:peek()[1] + way[1] * by, at:peek()[2] + way[2] * by)
			return true
		end,
		on_aux_click = function(e) if e.button == "right" then finish("") end end,
		on_pointer_move = function(e) lookAt(e.local_x, e.local_y) end,
		on_click = take,
		ui.image { src = "host:grab", absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "fill", pointer_events = false },
		K.column { absolute = true, gap = 8, items = "center", pointer_events = false, w = W + 6,
			-- Beside the pointer, on the side that has room.
			left = function() local x = at:get()[1] return if x + W + 34 < box:get().w then x + 22 else x - W - 28 end,
			top = function() local y = at:get()[2] return if y + W + 64 < box:get().h then y + 22 else y - W - 58 end,
			K.div { w = W + 6, h = W + 6, rounded = (W + 6) / 2, overflow = "hidden", border = 3, border_color = "#FFFFFF", bg = "#000000", shadow = { x = 0, y = 6, blur = 24, spread = 0, color = "#00000080" },
				ui.canvas { w = W, h = W, draw = function(cv)
					local all = pixels:get()
					cv:clip(ui.path():ellipse(0, 0, W, W))
					for i = 0, #all // 6 - 1 do cv:rect(i % SIDE * CELL, i // SIDE * CELL, CELL + 0.5, CELL + 0.5, "#" .. all:sub(i * 6 + 1, i * 6 + 6)) end
					cv:restore()
					local m = (SIDE - 1) / 2 * CELL
					cv:stroke(ui.path():rect(m - 1, m - 1, CELL + 2, CELL + 2), "#000000", 1)
					cv:stroke(ui.path():rect(m, m, CELL, CELL), "#FFFFFF", 1.5)
				end } },
			K.row { h = 28, px = 10, gap = 7, rounded = 8, bg = "#000000D9", items = "center",
				K.div { w = 14, h = 14, rounded = 4, border = 1, border_color = "#FFFFFF66", bg = function() return if #pixels:get() > 0 then middle() else "#000000" end },
				ui.text { middle, literal = true, text_size = t("body"), weight = 600, tabular = true, color = "#FFFFFF" } } } } end)
end

local function shotView(): any
	-- The dimming around the area: full across above and below it, beside it on its own rows.
	local function dim(side: string): any
		local function area(): (number, number, number, number, number, number)
			local x, y, w, h = sel()
			local b = box:get()
			if not x then return 0, b.h, 0, 0, b.w, b.h end
			return x, y, w, h, b.w, b.h
		end
		return K.div { absolute = true, bg = DIM, pointer_events = false,
			left = function() local x, _, w = area() return if side == "l" or side == "t" or side == "b" then 0 else x + w end,
			top = function() local _, y, _, h = area() return if side == "t" then 0 elseif side == "b" then y + h else y end,
			w = function() local x, _, w, _, bw = area() return if side == "l" then x elseif side == "r" then bw - x - w else bw end,
			h = function() local _, y, _, h, _, bh = area() return if side == "t" then y elseif side == "b" then bh - y - h else h end }
	end
	return ui.show(function() return shown() and not dropping:get() end, K.div {
		absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 20, cursor = "crosshair", focusable = true,
		label = "Screenshot",
		on_mount = function(el) el:focus() end,
		on_resize = function(s) box:set({ w = math.max(s.w, 1), h = math.max(s.h, 1) }) end,
		on_key = function(e) if e.key == "Escape" then finish("") return true end
			if e.key == "Enter" then finish("") ui.after(60, require("./model").captureWhole) return true end
			return false end,
		on_aux_click = function(e) if e.button == "right" then finish("") end end,
		-- A press while one is held (the button never seen up) carries the drag on.
		on_press = function(e) local p = clampPt(e) if from:peek()[1] < 0 then from:set(p) end to:set(p) end,
		on_pointer_move = function(e) if from:peek()[1] >= 0 then to:set(clampPt(e)) end end,
		on_release = release,
		ui.image { src = "host:grab", absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "fill", pointer_events = false },
		dim("t"), dim("b"), dim("l"), dim("r"),
		-- The area's edge, and its size in the picture's pixels under it (over it at the page's foot).
		K.div { absolute = true, border = 1.5, border_color = "#FFFFFF", pointer_events = false,
			hidden = function() return sel() == nil end,
			left = function() local x = sel() return x or 0 end, top = function() local _, y = sel() return y or 0 end,
			w = function() local _, _, w = sel() return w or 0 end, h = function() local _, _, _, h = sel() return h or 0 end },
		K.row { absolute = true, h = 22, px = 7, rounded = 6, bg = "#000000C8", items = "center", pointer_events = false,
			hidden = function() return sel() == nil end,
			left = function() local x = sel() return x or 0 end,
			top = function()
				local _, y, _, h = sel()
				if not y then return 0 end
				return if y + h + 28 < box:get().h then y + h + 6 else y - 28
			end,
			ui.text { function()
				local _, _, w, h = sel()
				local g, b = grab:get(), box:get()
				if not w then return "" end
				return `{math.floor(w * (g.w or b.w) / b.w + 0.5)} × {math.floor(h * (g.h or b.h) / b.h + 0.5)}`
			end, text_size = t("small"), weight = 500, color = "#FFFFFF" } },
		K.row { absolute = true, top = 17, left = "50%", x = function() return -0.5 * 660 end, w = 660, h = 34, rounded = 12, bg = "#000000C8",
			justify = "center", items = "center", pointer_events = false, hidden = function() return sel() ~= nil end,
			ui.text { require("./l10n").wrap("Drag to capture an area · Click for what's on screen · Enter for the whole page · Esc to cancel"), literal = true,
				text_size = t("body"), weight = 500, color = "#FFFFFF" } },
	})
end
function G.view(): any return K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 20, hidden = function() return not shown() end, shotView(), dropper() } end
	-- Another tab in front: the picture isn't of it.
	local front = 0
	ui.effect(function()
		local now = require("./model").active:get()
		if front ~= 0 and front ~= now and grab:peek().n > closed:peek() then finish("") end
		front = now
	end)

return G
