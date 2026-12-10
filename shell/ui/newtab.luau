--!nocheck
-- The new tab's page (the egui shell's page.rs `new_tab`): the swoop crossing it as it arrives and Perseus's mark in
-- dots coming out of a blur, both pictures the host draws (`host:nt_swoop`, `host:nt_mark`, from swoop.rs and page.rs),
-- the search field under the mark (overlay.rs `new_tab_field`), the toolbar's tools at the top right with no bar
-- over it, Report bug at the bottom left and Appearance at the bottom right.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local SG = require("./suggest")
local c, t, R = Tk.c, Tk.t, Tk.radius
local NT = {}

local query = ui.state("nt_query", "")
local hl = ui.state("nt_hl", 1)
local rows = ui.computed(function() return SG.rows(query:get()) end)
ui.effect(function()
	local q = query:get()
	hl:set(1)
	if q:match("%S") then SG.ask(q) end
end)
-- Takes row `i` (the lit one; the search when there are none yet).
local function take(i: number)
	local r = rows:peek()[i]
	local q = query:peek()
	query:set("")
	if r and r.tab then M.activate(r.tab) elseif r and r.go then M.navigate(r.go) elseif q:match("%S") then M.navigate(q) end
end
-- The tab whose pictures the host has drawn: an image made before its picture exists stays empty.
local ready = ui.shared("nt_ready", 0)

local function field(): any
	local focused = ui.state("nt_focused", false)
	local function typing(): boolean return query:get():match("%S") ~= nil end
	local function go() take(hl:peek()) end
	local function chip(icon: string, label: string, ink: string, bg: string?): any
		return K.row { h = 26, pl = 8, pr = 10, gap = 5, rounded = 13, items = "center", shrink = 0, bg = bg or "#00000000",
			K.icon(icon, 12, ink), ui.text { label, text_size = t("label"), weight = 500, color = ink } }
	end
	return K.row {
		absolute = true, top = "36%", left = "50%", y = 70 + 86 - 23, x = -317, w = 634, h = 46, pl = 16, pr = 8, gap = 8,
		rounded = 23, items = "center", bg = c("panel"), hover = { bg = c("raised") },
		border = 1, border_color = function() return if focused:get() then c("line_strong") else c("line") end,
		shadow = { x = 0, y = 10, blur = 30, spread = 0, color = "#00000059" },
		ui.input { id = "nt_field", value = query, grow = 1, min_w = 0, placeholder = "Search or type a URL", placeholder_color = c("text_muted"),
			bg = "#00000000", border = 0, px = 0, text_size = t("field"), color = c("text"), focus = { border = 0 },
			label = "Search or type a URL",
			-- Opening a new tab puts the keyboard here (it comes back from a page's window first).
			on_mount = function(el) ui.invoke("window_focus") el:focus() end,
			-- The keyboard comes back from the page (a page's window keeps it, so typing went there).
			on_press = function() ui.invoke("window_focus") end,
			on_focus = function(on: boolean) if on then ui.invoke("window_focus") end focused:set(on) end,
			on_key = function(e)
				local n = #rows:peek()
				if e.key == "ArrowDown" and n > 0 then hl:set(hl:peek() % n + 1) return true end
				if e.key == "ArrowUp" and n > 0 then hl:set((hl:peek() - 2) % n + 1) return true end
				if e.key == "Enter" then go() return true end
				if e.key == "Escape" then query:set("") return true end
				return false
			end },
		K.icon("mic", 14, c("text_tertiary")),
		-- Empty: Search and Ask; typing: a round Search that goes.
		ui.show(typing,
			K.div { w = 30, h = 30, rounded = 15, bg = c("ink"), hover = { bg = c("ink_hover") }, items = "center", justify = "center",
				on_click = go, K.icon("search", 14, c("on_ink")) },
			K.row { gap = 4, items = "center",
				chip("search", "Search", c("text"), c("raised")),
				chip("sparkles", "Ask", c("text_secondary")) }),
	}
end

-- The rows under the field while something is typed (the command menu's, overlay.rs `new_tab_field`).
local function list(): any
	return ui.show(function() return #rows:get() > 0 end, K.column {
		absolute = true, top = "36%", left = "50%", y = 70 + 86 + 23 + 8, x = -317, w = 634, p = 5, gap = 0,
		rounded = 18, bg = c("elevated"), border = 1, border_color = c("line"), shadow = K.SHADOW_RAISED,
		ui.each(rows, function(r: any, i: number)
			local lit = function() return hl:get() == i end
			local tb = r.tab and M.tab(r.tab)
			return K.column { w_full = true, gap = 0,
				r.sep and K.div { h = 1, w_full = true, bg = c("line"), my = 4 } or nil,
				K.row { w_full = true, h = 34, pl = 10, pr = 6, gap = 10, rounded = 10, items = "center",
					bg = function() return if lit() then c("selected") else "#00000000" end,
					on_hover = function(inside: boolean) if inside then hl:set(i) end end,
					on_click = function() take(i) end,
					if tb then B.favicon(tb, 16) else K.icon(r.icon, 15, c("text_secondary")),
					K.text(r.label, "field", c("text"), { truncate = true, shrink = 1, min_w = 0 }),
					r.second and r.second ~= "" and K.text(r.second, "small", c("text_muted"), { shrink = 0 }) or nil,
					K.div { grow = 1 },
					r.meta and K.text(r.meta, "small", c("text_muted"), { shrink = 0 }) or nil,
					K.div { w = 22, h = 22, rounded = R.sm, shrink = 0, items = "center", justify = "center", bg = c("raised"),
						opacity = function() return if lit() then 1 else 0 end, K.icon("corner-down-left", 12, c("text_secondary")) } } }
		end) })
end

function NT.view(): any
	return K.div { w_full = true, h_full = true, relative = true, overflow = "hidden",
		ui.show(function() return ready:get() == M.active:get() end, K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, pointer_events = false,
			ui.image { src = "host:nt_swoop", absolute = true, left = 0, top = 0, w_full = true, h_full = true, pointer_events = false },
			ui.image { src = "host:nt_mark", absolute = true, top = "36%", left = "50%", y = -75, x = -75, w = 150, h = 150,
				pointer_events = false } }),
		field(),
		list(),
		-- With no bar over it, the toolbar's tools sit at the page's top right.
		K.row { absolute = true, top = 10, right = 14, gap = 4, items = "center", B.tools("nt") },
		K.row { absolute = true, left = 14, bottom = 14, h = 28, pl = 10, pr = 12, gap = 6, rounded = 8, items = "center",
			bg = c("raised"), opacity = 0.9, hover = { bg = c("selected") },
			-- shortcut: the feedback dialog isn't in this shell yet; it says so until it is.
			on_click = function() M.toast("Feedback comes with the shell's dialogs") end,
			K.icon("bug", 13, c("text_secondary")), ui.text { "Report bug", text_size = t("label"), weight = 500, color = c("text_secondary") } },
		-- The Appearance tray (ui/tray.luau), rising from the palette button.
		K.div { absolute = true, right = 14, bottom = 14, require("./tray").button() },
	}
end

return NT
