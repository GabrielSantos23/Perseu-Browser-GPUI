--!nocheck
-- Split view (the egui shell's page.rs `web`): two web pages share the card, a handle between them that drags (20 to
-- 80%), the one in front ringed. The host (src/zgx_host.rs `SPLIT`) puts the pages; this draws the gap's handle and
-- the ring over the card.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c = Tk.c
local S = {}

S.state = ui.shared("split", { a = 0, b = 0, share = 0.5 })
local GAP = 8

-- Whether tab `id` is in the split.
function S.has(id: number): boolean
	local s = S.state:get()
	return s.a ~= 0 and (id == s.a or id == s.b)
end
-- Whether tab `id` can go beside the tab in front: both web pages (the tab menu's "Open in split view").
function S.can(id: number): boolean
	local other
	for _, tb in M.tabs:peek() do if tb.id == id then other = tb end end
	local front = M.activeTab()
	return id ~= M.active:peek() and other ~= nil and other.kind == "web" and front ~= nil and front.kind == "web"
end
function S.open(id: number) ui.invoke("split", id) end
function S.close() ui.invoke("unsplit") end

local width = ui.state("split_width", 1)
local hot = ui.state("split_hot", false)
local dragging = ui.state("split_dragging", false)
local press = { x = 0, share = 0.5 }

local function x(): number return width:get() * S.state:get().share end

-- Over the web case of the card: the handle in the gap and the ring around the tab in front.
function S.view(): any
	return K.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, pointer_events = false,
		on_resize = function(r) width:set(math.max(r.w, 1)) end,
		ui.show(function() return S.has(M.active:get()) end, K.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0,
			pointer_events = false,
			-- The handle: the gap, dragged by the pointer's place in the window against where it was pressed (`dx`
			-- comes out wrong as the handle moves under it).
			K.div { absolute = true, top = 0, bottom = 0, w = GAP, cursor = "ew_resize", bg = c("window"),
				left = function() return x() - GAP / 2 end,
				on_hover = function(inside: boolean) hot:set(inside) end,
				on_press = function(e) press.x, press.share = e.x, S.state:peek().share dragging:set(true) end,
				on_pointer_move = function(e)
					if dragging:peek() then
						ui.invoke("split_share", press.share + (e.x - press.x) / width:peek())
					end
				end,
				on_release = function() dragging:set(false) end,
				K.div { absolute = true, top = "50%", left = (GAP - 3) / 2, w = 3, h = 40, y = -20, rounded = 2, pointer_events = false,
					bg = function() return if hot:get() or dragging:get() then c("text_tertiary") else c("line_strong") end } },
			-- The ring: just outside the page in front, in the gap and the card's edge (over the handle).
			K.div { absolute = true, top = 0, bottom = 0, rounded = Tk.radius.lg, border = 1.5, border_color = c("line_focus"),
				pointer_events = false,
				left = function() return if M.active:get() == S.state:get().a then 0 else x() + GAP / 2 - 1.5 end,
				w = function()
					local a = M.active:get() == S.state:get().a
					return if a then x() - GAP / 2 + 1.5 else width:get() - x() - GAP / 2 + 1.5
				end },
		}),
	}
end

-- `--split`: the last two web tabs split 5 s in, to look at.
if table.find(ui.args or {}, "--split") then
	ui.after(5000, function()
		local web = {}
		for _, tb in M.tabs:peek() do if tb.kind == "web" then table.insert(web, tb.id) end end
		if #web >= 2 then M.activate(web[#web - 1]) ui.after(300, function() S.open(web[#web]) end) end
	end)
end

return S
