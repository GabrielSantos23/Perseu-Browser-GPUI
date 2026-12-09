--!nocheck
-- The command menu (the egui shell's overlay.rs: Ctrl+K and Ctrl+L, centred over the page): the field, then for a
-- page left alone what can be done with it and the other tabs; for what's typed, the bang, the address, the search,
-- then the tabs that match. Enter takes the lit row; the lit row says so at its end.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local c, t, R = Tk.c, Tk.t, Tk.radius
local CM = {}

local open = ui.state("command_open", false)
local query = ui.state("command_query", "")
local hl = ui.state("command_hl", 1)
-- The address it opened with: rows for the page show until it's changed.
local pageUrl = ui.state("command_page", "")
ui.effect(function()
	query:get()
	hl:set(1)
end)

local function rows(): { any }
	local q = query:get():gsub("^%s+", ""):gsub("%s+$", "")
	local out = {}
	local function tabRow(tb: any, sep: boolean)
		table.insert(out, { tab = tb.id, label = tb.title, meta = "Go to tab", sep = sep })
	end
	if q == "" or q == pageUrl:get() then
		if pageUrl:get() ~= "" then
			table.insert(out, { icon = "sparkles", label = "Ask about this page", act = "ask" })
			table.insert(out, { icon = "link", label = "Copy link", keys = "Ctrl+Shift+S", act = "copy" })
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
	local bang = q:match("^!(%S+)")
	if q:find("%.") and not q:find(" ") and not bang then
		table.insert(out, { icon = "globe", label = q, meta = "Open", go = q })
	end
	table.insert(out, { icon = "search", label = q, second = if bang then "" else "Search with Google", go = q })
	local lq = q:lower()
	local first = true
	for _, tb in M.tabs:get() do
		if #out >= 12 then break end
		if tb.kind == "web" and (tb.title:lower():find(lq, 1, true) or (tb.url or ""):lower():find(lq, 1, true)) then
			tabRow(tb, first)
			first = false
		end
	end
	return out
end

function CM.open()
	ui.invoke("window_focus")
	local tb = M.activeTab()
	local url = if tb and tb.kind == "web" then M.page:peek().url or "" else ""
	pageUrl:set(url)
	query:set(url)
	hl:set(1)
	B.pop:set("")
	open:set(false)
	open:set(true)
end

local function take(i: number)
	local r = rows()[i]
	open:set(false)
	if not r then
		if query:peek() ~= "" then M.navigate(query:peek()) end
	elseif r.tab then M.activate(r.tab)
	elseif r.act == "copy" then ui.clipboard.write(pageUrl:peek()) M.toast("Link copied")
	elseif r.act == "ask" then M.toast("The assistant isn't part of this rebuild")
	elseif r.go then M.navigate(r.go) end
	query:set("")
end

local function chip(icon: string, label: string, ink: string, bg: string?): any
	return K.row { h = 26, pl = 8, pr = 10, gap = 5, rounded = 13, items = "center", shrink = 0, bg = bg or "#00000000",
		K.icon(icon, 12, ink), ui.text { label, text_size = t("label"), weight = 500, color = ink } }
end

local function panel(): any
	return K.column { w_full = true, gap = 0,
		K.row { w_full = true, h = 52, pl = 16, pr = 10, gap = 10, items = "center",
			K.icon("search", 15, c("text_tertiary")),
			ui.input { value = query, grow = 1, min_w = 0, placeholder = "Search, enter an address or type !bang",
				placeholder_color = c("text_muted"), bg = "#00000000", border = 0, px = 0, text_size = t("lead"), color = c("text"),
				focus = { border = 0 }, select_on_focus = true, label = "Search or enter address",
				on_mount = function(el) el:focus() end,
				on_key = function(e)
					local n = #rows()
					if e.key == "ArrowDown" then hl:set(hl:peek() % math.max(n, 1) + 1) return true
					elseif e.key == "ArrowUp" then hl:set((hl:peek() - 2) % math.max(n, 1) + 1) return true
					elseif e.key == "Enter" then take(hl:peek()) return true
					elseif e.key == "Escape" then open:set(false) return true end
					return false
				end },
			K.icon("mic", 14, c("text_tertiary")),
			chip("search", "Search", c("text"), c("raised")),
			chip("sparkles", "Ask", c("text_secondary")) },
		ui.show(function() return #rows() > 0 end, K.div { h = 1, w_full = true, bg = c("line") }),
		K.column { w_full = true, p = 6, gap = 0,
			ui.each(ui.computed(rows), function(r: any, i: number)
				local lit = function() return hl:get() == i end
				local tb = r.tab and M.tab(r.tab)
				return K.column { w_full = true, gap = 0,
					r.sep and K.div { h = 1, w_full = true, bg = c("line"), my = 4 } or nil,
					K.row {
						w_full = true, h = 36, pl = 10, pr = 8, gap = 10, rounded = R.md, items = "center",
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
	anchor = ui.div { absolute = true, left = "50%", top = 64, w = 1, h = 1 },
	placement = { side = "bottom", align = "center", offset = 0 },
	w = 740, p = 0, gap = 0, rounded = R.xl, bg = c("elevated"), border = 1, border_color = c("line_strong"), shadow = K.SHADOW_RAISED,
	build = panel,
}
CM.isOpen = open

return CM
