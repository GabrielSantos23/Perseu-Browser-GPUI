--!nocheck
-- A tab's drag, in its list and out of it: to another place (`Drag.rows`), out of the window into one of its own, and
-- into another window of the same kind (`Drag.inbox`). zgx's own `reorder` of a list has no way out of the window.
local Tk = require("./tokens")
local M = require("./model")
local K = require("./kit")
local Drag = {}

-- A tab or pin is being dragged: the hidden sidebar's card stays out until it's let go (ui/sidebar.luau).
Drag.active = ui.state("tab_dragging", false)
-- What a drag's source takes: its payload, marked as dragging until it ends, dropped anywhere or not.
function Drag.source(payload: () -> any): any
	local el: any = nil
	return {
		on_mount = function(e) el = e end,
		on_drag = function()
			Drag.active:set(true)
			-- Let go of the keyboard first: dropped in another list it's gone from its own, whose next row took the focus,
			-- and a press on a row that has it moves it inside, which zgx takes for the end of that row's drag.
			if el then el:blur() end
			return payload()
		end,
		on_drag_end = function() Drag.active:set(false) end,
	}
end

-- Let go outside every window: a window of its own, held where it was.
function Drag.out(id: number): any
	return { on_drag_outside = function(_, e) ui.invoke("tab_out", `{id},{e.grab_x},{e.grab_y}`) end }
end

-- The whole window takes a tab from another one.
function Drag.inbox(): any
	return {
		drop_when = function(p) return M.foreign(p) ~= nil end,
		on_drop = function(p)
			local id = M.foreign(p)
			if not id then return end
			-- The new tab page goes as the tab comes: its field's focus would pass to the next control, the Close button.
			if M.ntField then M.ntField:blur() end
			ui.invoke("tab_in", id)
		end,
	}
end

-- A pin's tile as a place to drop on: a tab let go there is pinned, a pin moves, before or after it by the half it's
-- over. Its props, and the line that says where.
function Drag.onPin(id: number): (any, any)
	local target = ui.state("pin_drop", { id = 0, after = false })
	local function here(after: boolean): boolean local at = target:get() return at.id == id and at.after == after end
	local function off() if target:peek().id == id then target:set({ id = 0, after = false }) end end
	local function late(e): boolean return e.local_x > e.w / 2 end
	return {
		relative = true,
		drop_when = function(p) local from = M.dragged(p) return from ~= nil and from ~= id end,
		on_drag_over = function(_, e) target:set({ id = id, after = late(e) }) end,
		on_drag_leave = off,
		on_drop = function(p, e)
			off()
			local from = M.dragged(p)
			if not from then return end
			M.pin(from, true)
			M.placeBeside(from, id, late(e))
		end,
	}, ui.div { absolute = true, top = 0, bottom = 0, w = 2, bg = "$accent", aria_hidden = true, pointer_events = false,
		hidden = function() return target:get().id ~= id end,
		left = function() return if here(false) then 0 else nil end, right = function() return if here(true) then 0 else nil end }
end

type Rows = { key: (any) -> string, tab: (any) -> number?, name: (any) -> string, across: boolean?, animate: any? }

-- `ui.each` of rows that drag (the ones `tab` gives an id for): a line shows where the row would go, Alt+Up and
-- Alt+Down move it from the keyboard (Alt+Left is the page's Back).
function Drag.rows(list: any, build: (any) -> any, o: Rows): any
	-- Where a drag would drop: the row's key, and whether after it.
	local target = ui.state("tab_drop_" .. (if o.across then "across" else "down"), { key = "", after = false })
	local function late(e): boolean return if o.across then e.local_x > e.w / 2 else e.local_y > e.h / 2 end
	local function position(k: string): number?
		for i, item in list:peek() do if o.key(item) == k then return i end end
		return nil
	end
	local function move(from: number?, to: number?)
		local l = list:peek()
		local a, b = from and l[from] and o.tab(l[from]), to and l[to] and o.tab(l[to])
		if a and b and a ~= b then M.place(a, b) end
	end
	return ui.each(list, function(item: any)
		local k, id = o.key(item), o.tab(item)
		local heard = ui.use_state("")
		local row = build(item)
		if not id then return row end
		local function here(after: boolean): boolean local at = target:get() return at.key == k and at.after == after end
		local line = { absolute = true, bg = "$accent", aria_hidden = true, hidden = function() return target:get().key ~= k end }
		if o.across then
			line.top, line.bottom, line.w = 4, 4, 2
			line.left = function() return if here(false) then 0 else nil end
			line.right = function() return if here(true) then 0 else nil end
		else
			line.left, line.right, line.h = 0, 0, 2
			line.top = function() return if here(false) then 0 else nil end
			line.bottom = function() return if here(true) then 0 else nil end
		end
		return ui.div(K.merge(Drag.source(function() return { key = k, tab = id } end), {
			relative = true,
			focusable = true, role = "button", label = o.name(item), description = "Alt+Up and Alt+Down move it",
			-- A window's only tab takes the window along.
			drag_moves_window = function() return M.tabCount() == 1 end,
			on_drag_outside = Drag.out(id).on_drag_outside,
			drop_when = function(p) return M.dragged(p) ~= nil and not p.pin and p.key ~= k end,
			on_drag_over = function(_, e) target:set({ key = k, after = late(e) }) end,
			on_drag_leave = function() if target:peek().key == k then target:set({ key = "", after = false }) end end,
			on_drop = function(p, e)
				target:set({ key = "", after = false })
				local from, at = position(p.key), position(k)
				if not from or not at then return end
				local to = if late(e) then at + 1 else at
				move(from, if from < to then to - 1 else to)
			end,
			on_key = function(e)
				if not e.alt or (e.key ~= "ArrowUp" and e.key ~= "ArrowDown") then return false end
				local from = position(k)
				local to = from and (if e.key == "ArrowUp" then from - 1 else from + 1)
				if to and to >= 1 and to <= #list:peek() then
					move(from, to)
					heard:set(`{o.name(item)}: {to} / {#list:peek()}`)
				end
				return true
			end,
			row,
			ui.div(line),
			-- What a keyboard move says, heard and not seen.
			ui.text { absolute = true, w = 0, h = 0, overflow = "hidden", live = "polite", function() return heard:get() end },
		}))
	end, { key = o.key, animate = o.animate or { duration = Tk.motion.medium } })
end

return Drag
