--!strict
-- Addresses and cards on forms: a form that takes one opens this list once, under the address; its button there opens
-- it again. A click fills the page (src/autofill.rs), a card after Windows Hello. From the host's `site_form` (the form
-- in front) and `autofill` (what's kept, a card only by its last digits).
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t = Tk.c, Tk.t

local A = {}
local form = ui.shared("site_form", { n = 0, kind = "", site = "" })
local kept = ui.shared("autofill", { addresses = {}, cards = {} })
local open = ui.state("autofill_open", false)
A.kept = kept

-- An address or a card in two lines, for the list and Settings.
function A.lines(kind: string, e: any): (string, string)
	if kind == "card" then
		return `•••• {e.last}`, if e.name ~= "" then `{e.name} · {e.exp}` else e.exp
	end
	local place = {}
	for _, k in { "address-level2", "address-level1", "postal-code" } do if e[k] then table.insert(place, e[k]) end end
	return e["street-address"], table.concat(place, ", ")
end

local function list(): { any }
	local kind = form:get().kind
	return if kind == "card" then kept:get().cards or {} elseif kind == "address" then kept:get().addresses or {} else {}
end
local seen = 0
ui.effect(function()
	local n, some = form:get().n or 0, #list() > 0
	ui.after(0, function()
		if n == 0 then open:set(false) elseif n > seen and some then seen = n open:set(true) end
	end)
end)

A.view = ui.popover {
	open = open, autofocus = false, label = "Addresses & cards",
	on_close = function() open:set(false) end,
	anchor = ui.div { absolute = true, right = 14, top = 50, w = 1, h = 1, pointer_events = false },
	placement = { side = "bottom", align = "end", offset = 4 },
	w = 330, p = 16, rounded = 18, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_RAISED,
	build = function()
		local f = form:peek()
		local card = f.kind == "card"
		local col: any = { w_full = true, gap = 2,
			K.text(if card then "Fill a card" else "Fill an address", "field", c("text"), { weight = 600 }),
			K.text(f.site, "small", c("text_tertiary"), { mt = 2, mb = 8, truncate = true, literal = true }) }
		for i, e in list() do
			if i > 5 then break end
			local a, b = A.lines(f.kind, e)
			table.insert(col, K.button { w_full = true, h = 46, px = 6, gap = 10, rounded = 10, items = "center", justify = "start", bg = "#00000000",
				hover = { bg = c("raised") }, label = `{a}, {b}`,
				on_click = function() open:set(false) ui.invoke("autofill_fill", i - 1) end,
				K.div { w = 28, h = 28, rounded = 8, shrink = 0, items = "center", justify = "center", bg = c("selected"),
					K.icon(if card then "credit-card" else "map-pin", 14, c("text_secondary")) },
				K.column { grow = 1, min_w = 0, gap = 2,
					K.text(a, "body", c("text"), { weight = 500, truncate = true, literal = true }),
					K.text(b, "small", c("text_muted"), { truncate = true, literal = true }) } })
		end
		table.insert(col, K.row { w_full = true, justify = "end", mt = 10,
			K.button { h = 32, px = 14, rounded = 16, items = "center", label = "Manage", bg = c("raised"), hover = { bg = c("selected") }, color = c("text"),
				on_click = function() open:set(false) M.openSettings("autofill") end,
				ui.text { require("./l10n").wrap("Manage"), literal = true, text_size = t("body"), weight = 600, color = "currentColor" } } })
		return K.column(col)
	end,
}

-- The address's button: shown while the page in front has a form for something kept.
function A.key(size: number, glyph: number, rounded: number?, round: boolean?): any
	return K.div { shrink = 0, hidden = function() return #list() == 0 end,
		K.iconButton { icon = function() return if form:get().kind == "card" then "credit-card" else "map-pin" end, size = size, glyph = glyph,
			rounded = rounded, round = round, tip = "Addresses & cards", run = function() open:set(not open:peek()) end } }
end

return A
