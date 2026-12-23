--!nocheck
-- Split view: two to four web pages share the card, the third under the right one, the fourth under the left one, with
-- handles between them that drag (20 to 80%), the one in front ringed. The host (src/split.rs) puts the pages; this
-- draws the gaps' handles and the ring over the card.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c = Tk.c
local S = {}

S.state = ui.shared("split", { ids = {}, x = 0.5, y = 0.5 })
local GAP, MOST = 8, 4

-- Whether tab `id` is in the split.
function S.has(id: number): boolean return table.find(S.state:get().ids, id) ~= nil end
-- Whether tab `id` can go beside the tab in front (or into its split, up to four): all web pages (the tab menu's "Open
-- in split view").
function S.can(id: number): boolean
	local other
	for _, tb in M.tabs:peek() do if tb.id == id then other = tb end end
	local front = M.activeTab()
	return id ~= M.active:peek() and other ~= nil and other.kind == "web" and front ~= nil and front.kind == "web"
		and not S.has(id) and not (S.has(front.id) and #S.state:peek().ids >= MOST)
end
function S.open(id: number) ui.invoke("split", id) end
-- The page menu's: a link in a tab beside this page.
function S.openLink(url: string) ui.invoke("split_link", url) end

-- The split's tabs in list order when all are in `list` (M.listed's) and in no folder, for the sidebar and the strip
-- to show together.
function S.together(list: { any }): { number }
	local out = {}
	for _, tb in list do if S.has(tb.id) and not tb.group then table.insert(out, tb.id) end end
	return if #out >= 2 and #out == #S.state:get().ids then out else {}
end

-- The page menu's other half: close it, or split with one of this space's other web pages.
function S.menuItems(): { any }
	local sub, inside = {}, S.has(M.active:peek())
	local out = {}
	for _, tb in M.listed() do
		if #sub >= 8 then break end
		if S.can(tb.id) then table.insert(sub, { label = tb.title, run = function() S.open(tb.id) end }) end
	end
	if #sub > 0 then table.insert(out, { label = if inside then "Add to Split View" else "Split View With", icon = "columns-2", sub = sub }) end
	if inside then
		if #S.state:peek().ids > 2 then
			table.insert(out, { label = "Take Out of Split View", icon = "columns-2", run = function() S.out(M.active:peek()) end })
		end
		table.insert(out, { label = "Close Split View", icon = "columns-2", run = S.close })
	end
	return out
end
function S.close() ui.invoke("unsplit") end
function S.out(id: number) ui.invoke("split_out", id) end

local width = ui.state("split_width", 1)
local height = ui.state("split_height", 1)
-- The handle under the pointer, and the one dragged: "x", "y" or "".
local hot = ui.state("split_hot", "")
local dragging = ui.state("split_dragging", "")
local press = { at = 0, share = 0.5 }

local function x(): number return width:get() * S.state:get().x end
local function y(): number return height:get() * S.state:get().y end

-- The card's size, as split view's layer measures it.
function S.width(): number return width:get() end
function S.height(): number return height:get() end

-- Where tab `id`'s page sits in the card while it's in the split with the tab in front: its left, top, width and
-- height, as the host puts CEF's (split.rs `places`; ui/edge.luau puts WebView2's there). Nil when it isn't.
function S.rect(id: number): (number?, number?, number?, number?)
	local ids = S.state:get().ids
	local i = table.find(ids, id)
	if not i or not S.has(M.active:get()) then return nil, nil, nil, nil end
	local left = i == 1 or i == 4
	local l, w = 0, x() - GAP / 2
	if not left then l, w = x() + GAP / 2, width:get() - x() - GAP / 2 end
	if #ids <= (if left then 3 else 2) then return l, 0, w, height:get() end
	if i <= 2 then return l, 0, w, y() - GAP / 2 end
	return l, y() + GAP / 2, w, height:get() - y() - GAP / 2
end

-- A tab dragged from the sidebar or the strip over the page's right half: the page in front moves to the left half
-- (the host's `split_preview`) and this shows where the dragged one goes; dropped, they split.
local dropHot = ui.state("split_drop_hot", false)
-- Pressing a tab to drag it brings it to the front: the tab in front before that is the one it goes beside.
local before, current = 0, M.active:peek()
ui.effect(function()
	local id = M.active:get()
	if id ~= current then before, current = current, id end
end)
local function web(id: number): boolean
	local tb = M.tab(id)
	return tb ~= nil and tb.kind == "web"
end
-- The tab the dragged `id` would split with, if the two can.
local function partner(id: number): number?
	local other = if id == M.active:peek() then before else M.active:peek()
	if other ~= 0 and other ~= id and web(id) and web(other) and not (S.has(other) and #S.state:peek().ids >= MOST) then return other end
	return nil
end
local function dropZone(): any
	local function set(on: boolean) dropHot:set(on) ui.invoke("split_preview", on) end
	return K.div { absolute = true, top = 0, bottom = 0, right = 0, w = function() return width:get() / 2 end,
		drop_when = function(p) local id = M.dragged(p) return id ~= nil and not S.has(M.active:peek()) and partner(id) ~= nil end,
		on_drag_over = function() set(true) end,
		on_drag_leave = function() set(false) end,
		on_drop = function(p)
			set(false)
			local id = M.dragged(p)
			local other = id and partner(id)
			if other then M.activate(other) S.open(id) end
		end,
		ui.show(dropHot, K.column { absolute = true, top = 0, bottom = 0, left = GAP / 2, right = 0, rounded = Tk.radius.sm,
			items = "center", justify = "center", gap = 8, pointer_events = false,
			bg = function() return Tk.mix(ui.theme.get("ask.page"), ui.theme.get("ask.accent"), 0.12) end, border = 1.5, border_color = c("line_focus"),
			K.icon("columns-2", 22, c("text_secondary")),
			K.text("Drop to open side by side", "label", c("text_secondary"), { weight = 500 }) }) }
end

-- A handle: its gap, dragged by the pointer's place in the window against where it was pressed (`dx` comes out wrong as
-- the handle moves under it). "x" moves the columns, "y" the rows.
local function handle(axis: string, place: any): any
	local across = axis == "x"
	local grip = { absolute = true, rounded = 2, pointer_events = false,
		bg = function() return if hot:get() == axis or dragging:get() == axis then c("text_tertiary") else c("line_strong") end }
	if across then grip.top, grip.left, grip.w, grip.h, grip.y = "50%", (GAP - 3) / 2, 3, 40, -20
	else grip.left, grip.top, grip.w, grip.h, grip.x = "50%", (GAP - 3) / 2, 40, 3, -20 end
	place.absolute, place.bg, place.cursor = true, c("window"), if across then "ew_resize" else "ns_resize"
	place.on_hover = function(inside: boolean) hot:set(if inside then axis else "") end
	place.on_press = function(e) press.at, press.share = if across then e.x else e.y, S.state:peek()[axis] dragging:set(axis) end
	place.on_pointer_move = function(e)
		if dragging:peek() == axis then
			local moved = (if across then e.x else e.y) - press.at
			ui.invoke("split_share", `{axis} {press.share + moved / (if across then width else height):peek()}`)
		end
	end
	place.on_release = function() dragging:set("") end
	place[1] = K.div(grip)
	return K.div(place)
end

-- Over the web case of the card: the handles in the gaps and the ring around the tab in front; a tab's drop.
function S.view(): any
	-- The ring stands just outside the page in front: in the gaps, and on the card's edge.
	local function ring(): (number, number, number, number)
		local l, t, w, h = S.rect(M.active:get())
		l, t, w, h = l or 0, t or 0, w or 0, h or 0
		local x0, y0 = if l > 0 then l - 1.5 else 0, if t > 0 then t - 1.5 else 0
		local x1, y1 = l + w, t + h
		if x1 < width:get() - 1 then x1 += 1.5 end
		if y1 < height:get() - 1 then y1 += 1.5 end
		return x0, y0, x1 - x0, y1 - y0
	end
	return K.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, pointer_events = false,
		on_resize = function(r) width:set(math.max(r.w, 1)) height:set(math.max(r.h, 1)) end,
		dropZone(),
		ui.show(function() return S.has(M.active:get()) end, K.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0,
			pointer_events = false,
			ui.show(function() return #S.state:get().ids > 2 end,
				handle("y", { right = 0, h = GAP, top = function() return y() - GAP / 2 end,
					left = function() return if #S.state:get().ids > 3 then 0 else x() + GAP / 2 end })),
			handle("x", { top = 0, bottom = 0, w = GAP, left = function() return x() - GAP / 2 end }),
			K.div { absolute = true, rounded = Tk.radius.sm, border = 1.5, border_color = c("line_focus"), pointer_events = false,
				left = function() return (ring()) end,
				top = function() return (select(2, ring())) end,
				w = function() return (select(3, ring())) end,
				h = function() return (select(4, ring())) end },
		}),
	}
end

-- `--split`: the last two web tabs split 5 s in, to look at; `--split=4`, the last four.
local many
for _, a in ui.args or {} do many = many or (if a == "--split" then 2 else tonumber(a:match("^%-%-split=(%d)$"))) end
if many then
	ui.after(5000, function()
		local web = {}
		for _, tb in M.tabs:peek() do if tb.kind == "web" then table.insert(web, tb.id) end end
		if #web < many then return end
		M.activate(web[#web - many + 1])
		for i = 2, many do ui.after(300 * i, function() S.open(web[#web - many + i]) end) end
	end)
end

return S
