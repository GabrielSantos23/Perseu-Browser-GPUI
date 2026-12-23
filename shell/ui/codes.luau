--!strict
-- Sign-in codes from email (the egui shell's mailcodes.rs `draw`, Ask's navbar/code_offer.luau): under the page's code
-- field, the code found in your inbox with Fill, or that it's looking, that nothing came, or to sign in to a mailbox.
-- From the host's `code_offer` (zgx_codes.rs); the field is in page points, the page at `M.pageAt`.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t = Tk.c, Tk.t

local C = {}
local offer = ui.shared("code_offer", { tab = 0 })
local open = ui.computed(function() local o = offer:get() return (o.tab or 0) ~= 0 and o.tab == M.active:get() end)

-- The arc turns while it looks.
local spin = ui.state("code_spin", 0)
local turning = false
local function turn()
	if offer:peek().state ~= "looking" or not open:peek() then turning = false return end
	spin:set(spin:peek() + 360)
	ui.after(900, turn)
end
ui.effect(function()
	if offer:get().state == "looking" and open:get() and not turning then turning = true ui.after(0, turn) end
end)

local function close() ui.invoke("code_dismiss") end
local function x(): any return K.iconButton { icon = "x", size = 24, glyph = 12, tip = "Dismiss", run = close } end

C.view = ui.popover {
	open = open, at_caret = true, autofocus = false, label = "Sign-in code",
	anchor = ui.div { absolute = true, w = 1, h = 1, pointer_events = false,
		left = function() local o = offer:get() return M.pageAt[1]:get() + (o.x or 0) end,
		top = function() local o = offer:get() return M.pageAt[2]:get() + (o.y or 0) + (o.h or 0) end },
	placement = { side = "bottom", align = "start", offset = 8 },
	w = function() return if offer:get().state == "found" then 340 else 320 end,
	p = 16, rounded = 16, bg = c("elevated"), border = 1, border_color = c("line"), corner_curve = "continuous", shadow = K.SHADOW_RAISED,
	-- Looking turns into found (or nothing came) while it shows: one body per state.
	build = function()
		return K.column { w_full = true,
			ui.each(ui.computed(function() return { offer:get().state or "" } end), function(st: string) return C.body(st) end,
				{ key = function(st) return st end }) }
	end,
}

function C.body(state: string): any
		if state == "found" then
			return K.column { w_full = true, gap = 0,
				K.row { w_full = true, gap = 8, items = "center",
					K.icon("mail", 13, c("text_secondary")),
					K.text(function() return offer:get().head or "" end, "small", c("text_tertiary"), { weight = 500, grow = 1, min_w = 0, truncate = true }),
					x() },
				K.row { w_full = true, gap = 12, items = "center", mt = 6,
					K.column { grow = 1, min_w = 0, gap = 2,
						ui.text { require("./l10n").wrap(function() return offer:get().title or "" end), text_size = 24, weight = 600, color = c("text"), truncate = true },
						K.text(function() return offer:get().detail or "" end, "small", c("text_secondary"), { truncate = true }) },
					K.button(K.tipProps({ h = 36, px = 22, rounded = 18, items = "center", label = "Fill",
						bg = c("ink"), hover = { bg = c("ink_hover") }, color = c("on_ink"), on_click = function() ui.invoke("code_fill") end,
						ui.text { require("./l10n").wrap("Fill"), text_size = t("body"), weight = 600, color = "currentColor" } }, "Put the code in the field")) } }
		end
		return K.row { w_full = true, gap = 12, items = "center",
			K.icon(function() return if offer:get().state == "looking" then "loader-circle" else "mail" end, 16, c("text_secondary"),
				{ rotate = ui.tween(spin, { duration = 900, ease = "linear" }) }),
			K.column { grow = 1, min_w = 0, gap = 2,
				K.text(function() return offer:get().title or "" end, "body", c("text"), { weight = 500, truncate = true }),
				K.text(function() return offer:get().detail or "" end, "small", c("text_tertiary"), { truncate = true }) },
			x() }
end

return C
