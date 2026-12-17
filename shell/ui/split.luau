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
-- The page menu's: a link in a tab beside this page.
function S.openLink(url: string) ui.invoke("split_link", url) end

-- The split's two tabs in list order when both are in `list` (M.listed's) and in no folder (egui's `split_pair`),
-- for the sidebar and the strip to show side by side.
function S.pair(list: { any }): (number?, number?)
	local s = S.state:get()
	if s.a == 0 then return nil, nil end
	local first, second
	for _, tb in list do
		if (tb.id == s.a or tb.id == s.b) and not tb.group then
			if first then second = tb.id else first = tb.id end
		end
	end
	if first and second then return first, second end
	return nil, nil
end

-- The page menu's other half: close it, or split with one of this space's other web pages.
function S.menuItems(): { any }
	if S.has(M.active:peek()) then
		return { { label = "Close Split View", icon = "columns-2", run = S.close } }
	end
	local sub = {}
	for _, tb in M.listed() do
		if #sub >= 8 then break end
		if S.can(tb.id) then table.insert(sub, { label = tb.title, run = function() S.open(tb.id) end }) end
	end
	if #sub == 0 then return {} end
	return { { label = "Split View With", icon = "columns-2", sub = sub } }
end
function S.close() ui.invoke("unsplit") end

local width = ui.state("split_width", 1)
local hot = ui.state("split_hot", false)
local dragging = ui.state("split_dragging", false)
local press = { x = 0, share = 0.5 }

local function x(): number return width:get() * S.state:get().share end

-- The card's width, as split view's layer measures it.
function S.width(): number return width:get() end

-- Where tab `id`'s page sits in the card while it's in the split with the tab in front: its left and width, as the
-- host puts CEF's (ui/edge.luau puts WebView2's there). Nil when it isn't.
function S.rect(id: number): (number?, number?)
	local s = S.state:get()
	if not (S.has(id) and S.has(M.active:get())) then return nil, nil end
	if id == s.a then return 0, x() - GAP / 2 end
	return x() + GAP / 2, width:get() - x() - GAP / 2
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
	if other ~= 0 and other ~= id and web(id) and web(other) then return other end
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
		ui.show(dropHot, K.column { absolute = true, top = 0, bottom = 0, left = GAP / 2, right = 0, rounded = Tk.radius.lg,
			items = "center", justify = "center", gap = 8, pointer_events = false,
			bg = function() return Tk.mix(ui.theme.get("ask.page"), ui.theme.get("ask.accent"), 0.12) end, border = 1.5, border_color = c("line_focus"),
			K.icon("columns-2", 22, c("text_secondary")),
			K.text("Drop to open side by side", "label", c("text_secondary"), { weight = 500 }) }) }
end

-- Over the web case of the card: the handle in the gap and the ring around the tab in front; a tab's drop.
function S.view(): any
	return K.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, pointer_events = false,
		on_resize = function(r) width:set(math.max(r.w, 1)) end,
		dropZone(),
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
