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
function G.start() ui.invoke("grab_start") end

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

function G.view(): any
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
	return ui.show(shown, K.div {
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

return G
