--!nocheck
-- The command menu (the egui shell's overlay.rs: Ctrl+K and Ctrl+L, centred over the page): the field, then for a
-- page left alone what can be done with it and the other tabs; for what's typed, the bang, the address, the search,
-- then the tabs that match. Enter takes the lit row; the lit row says so at its end.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local SG = require("./suggest")
local c, t, R = Tk.c, Tk.t, Tk.radius
local CM = {}

local open = ui.state("command_open", false)
-- Its entrance (overlay.rs's: up from 96 % and 8 points higher, fading in) and the rows' height as they change.
local enterK = ui.state("command_k", 1)
local enterA = ui.state("command_a", 1)
local enterY = ui.state("command_y", 0)
local query = ui.state("command_query", "")
local hl = ui.state("command_hl", 1)
-- The address it opened with: rows for the page show until it's changed.
local pageUrl = ui.state("command_page", "")
local asking = require("./ask").mode
local pill = SG.pill(query, "command")
ui.effect(function()
	local q = query:get()
	hl:set(1)
	if open:peek() and q ~= pageUrl:peek() and not asking:peek() and not pill:peek() then SG.ask(q) end
end)

local function rows(): { any }
	-- Asking (ui/ask.luau): Enter sends what's typed, nothing else is offered.
	if asking:get() then return {} end
	local q = query:get():gsub("^%s+", ""):gsub("%s+$", "")
	if pill:get() then return SG.rows(q, pill:get()) end
	local out = {}
	local function tabRow(tb: any, sep: boolean)
		table.insert(out, { tab = tb.id, label = tb.title, meta = "Go to tab", sep = sep })
	end
	if q == "" or q == pageUrl:get() then
		if pageUrl:get() ~= "" then
			table.insert(out, { icon = "link", label = "Copy link", keys = "Ctrl+Shift+S", act = "copy" })
			table.insert(out, { icon = "camera", label = "Take a screenshot", act = "grab" })
			table.insert(out, { icon = "camera", label = "Capture the whole page", act = "whole" })
		end
		local first = true
		for _, tb in M.tabs:get() do
			if #out >= 8 then break end
			if tb.id ~= M.active:get() and tb.kind ~= "newtab" then
				tabRow(tb, first and #out > 0)
				first = false
			end
		end
		return out
	end
	-- The browser's own commands (model.luau `SHORTCUTS`) whose name, in English or the interface's language, has
	-- what's typed: up to three, before the searches.
	if #q >= 2 then
		local L, low = require("./l10n"), q:lower()
		for _, sc in M.SHORTCUTS do
			if #out >= 3 then break end
			if sc[1] ~= "command" and (sc[2]:lower():find(low, 1, true) or L.now(sc[2]):lower():find(low, 1, true)) then
				local k = M.keysOf(sc[1])[1]
				table.insert(out, { icon = "command", label = sc[2], cmd = sc[1], meta = if k then nil else "Command",
					keys = k and (k:gsub("%f[%w]%w", string.upper)) })
			end
		end
	end
	for _, r in SG.rows(q) do table.insert(out, r) end
	return out
end

-- `newTab`: Ctrl+T's (Settings › General): what's picked opens in a new tab, and it opens empty.
local inNewTab = false
function CM.open(newTab: boolean?)
	ui.invoke("window_focus")
	inNewTab = newTab == true
	local tb = M.activeTab()
	require("./ask").fieldOpened()
	local url = if tb and tb.kind == "web" and not inNewTab and not asking:peek() then M.page:peek().url or "" else ""
	pill:set(false)
	pageUrl:set(url)
	query:set(url)
	hl:set(1)
	B.pop:set("")
	open:set(false)
	enterK:set(0.96) enterA:set(0) enterY:set(-8)
	open:set(true)
	local long = if M.get("reduce_motion") then 90 else Tk.motion.medium
	anime.animate(enterK, { value = 1, duration = long, ease = Tk.ease.out })
	anime.animate(enterA, { value = 1, duration = long * 0.7, ease = Tk.ease.out })
	anime.animate(enterY, { value = 0, duration = long, ease = Tk.ease.out })
end

local function take(i: number)
	if asking:peek() then
		open:set(false)
		require("./ask").send(query:peek(), inNewTab and M.activeTab() == nil)
		query:set("")
		return
	end
	local r = rows()[i]
	open:set(false)
	pill:set(false)
	if not r then
		if query:peek() ~= "" then if inNewTab then ui.invoke("tab_open", query:peek()) else M.navigate(query:peek()) end end
	elseif r.tab then M.activate(r.tab)
	elseif r.act == "grab" then ui.after(60, function() require("./grab").start() end)
	elseif r.act == "whole" then M.captureWhole()
	elseif r.cmd then local id = r.cmd ui.after(0, function() M.runCommand(id) end)
	elseif r.act == "copy" then ui.clipboard.write(pageUrl:peek()) M.toast("Link copied")
	elseif r.go then if inNewTab then ui.invoke("tab_open", r.go) else M.navigate(r.go) end end
	query:set("")
end


local function panel(): any
	return K.column { w_full = true, gap = 0,
		K.row { w_full = true, h = 46, pl = 14, pr = 8, gap = 10, items = "center",
			K.icon(function() return if asking:get() then "sparkles" else "search" end, 15, c("text_tertiary")),
			SG.pillView(pill),
			ui.input { value = query, grow = 1, min_w = 0, placeholder = require("./l10n").wrap(SG.pillPlaceholder(pill, require("./ask").placeholder("Search, enter an address or type !bang"))),
				placeholder_color = c("text_muted"), bg = "#00000000", border = 0, px = 0, text_size = t("field"), color = c("text"),
				focus = { border = 0 }, select_on_focus = true, label = "Search or enter address",
				on_mount = function(el) el:focus() end,
				on_key = function(e)
					if SG.pillKey(e, query, pill) then return true end
					if require("./ask").key(e) then return true end
					local n = #rows()
					if e.key == "ArrowDown" then hl:set(hl:peek() % math.max(n, 1) + 1) return true
					elseif e.key == "ArrowUp" then hl:set((hl:peek() - 2) % math.max(n, 1) + 1) return true
					elseif e.key == "Enter" then take(hl:peek()) return true
					elseif e.key == "Escape" then open:set(false) return true end
					return false
				end },
			K.icon("mic", 14, c("text_tertiary")),
			require("./ask").switch({}) },
		ui.show(function() return #rows() > 0 end, K.div { h = 1, w_full = true, bg = c("line") }),
		K.column { w_full = true, p = 5, gap = 0, layout = "height", layout_duration = 160, layout_ease = Tk.ease.out, layout_clip = true,
			ui.each(ui.computed(rows), function(r: any, i: number)
				local lit = function() return hl:get() == i end
				local tb = r.tab and M.tab(r.tab)
				return K.column { w_full = true, gap = 0,
					r.sep and K.div { h = 1, w_full = true, bg = c("line"), my = 4 } or nil,
					K.row {
						w_full = true, h = 34, pl = 10, pr = 6, gap = 10, rounded = 10, items = "center",
						bg = function() return if lit() then c("selected") else "#00000000" end,
						on_hover = function(inside: boolean) if inside then hl:set(i) end end,
						on_click = function() take(i) end,
						if tb then B.favicon(tb, 16) else K.icon(r.icon, 15, c("text_secondary")),
						K.text(r.label, "field", c("text"), { truncate = true, shrink = 1, min_w = 0 }),
						r.second and r.second ~= "" and K.text(r.second, "small", c("text_muted"), { shrink = 0 }) or nil,
						K.div { grow = 1 },
						r.keys and K.text(r.keys, "keys", c("text_muted"), { shrink = 0 }) or nil,
						r.meta and K.text(r.meta, "small", c("text_muted"), { shrink = 0 }) or nil,
						K.div { w = 22, h = 22, rounded = R.sm, shrink = 0, items = "center", justify = "center", bg = c("raised"),
							opacity = function() return if lit() then 1 else 0 end,
							K.icon("corner-down-left", 12, c("text_secondary")) },
					} }
			end) },
	}
end

-- A popup (so it shows over the page) hung from the window's top middle.
CM.view = ui.popover {
	open = open, autofocus = true, label = "Command menu",
	anchor = ui.div { absolute = true, left = "50%", top = "16%", w = 1, h = 1 },
	placement = { side = "bottom", align = "center", offset = 0 },
	w = 640, p = 0, gap = 0, rounded = 18, scale = enterK, opacity = enterA, y = enterY, origin = { 0.5, 0 }, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_RAISED,
	build = panel,
}
CM.isOpen = open

return CM
