--!nocheck
-- The shell's one small dialog (ask's confirm look): its icon in a tile, a title and a line under it, a name to type
-- when one is asked for, then Cancel and the action, Enter taking it. A popup, so it shows over the page.
local Tk = require("./tokens")
local K = require("./kit")
local c, t, R = Tk.c, Tk.t, Tk.radius
local D = {}

local open = ui.state("dialog_open", false)
local spec = ui.state("dialog_spec", { n = 0, icon = "folder", title = "", text = "", confirm = "OK", input = false })
local value = ui.state("dialog_value", "")
local done: ((string) -> ())? = nil
-- Behind it, the window as it was, blurred and dimmed: the host pictures it (`window_shot`) and the pages step aside
-- (`modal_cover`), as a page's window would show through anything drawn over it.
local shot = ui.state("dialog_shot", "")
local veil = ui.state("dialog_veil", 0)
ui.effect(function()
	if open:get() then return end
	if shot:peek() ~= "" then ui.invoke("modal_cover", false) shot:set("") end
end)

-- opts: icon, title, text, confirm (the action's label), value (a name to type, else no field), run(value).
function D.ask(opts: any)
	done = opts.run
	value:set(opts.value or "")
	spec:set({ n = spec:peek().n + 1, icon = opts.icon or "folder", title = opts.title, text = opts.text or "",
		confirm = opts.confirm or "OK", input = opts.value ~= nil })
	ui.invoke("window_focus")
	open:set(false)
	ui.invoke("window_shot")
	shot:set("host:swipe_shot")
	ui.invoke("modal_cover", true)
	veil:set(0)
	anime.animate(veil, { value = 1, duration = Tk.motion.medium, ease = Tk.ease.out })
	open:set(true)
end

local function take()
	local v = value:peek():gsub("^%s+", ""):gsub("%s+$", "")
	if spec:peek().input and v == "" then return end
	open:set(false)
	local run = done
	done = nil
	if run then run(v) end
end
local function keys(e: any): boolean
	if e.key == "Enter" then take() return true end
	if e.key == "Escape" then open:set(false) return true end
	return false
end

local function pill(label: any, primary: boolean, run: () -> (), ...): any
	return K.button { h = 32, px = 14, gap = 6, rounded = 16, items = "center", label = label,
		bg = if primary then c("ink") else c("raised"), hover = { bg = if primary then c("ink_hover") else c("selected") },
		color = if primary then c("on_ink") else c("text"), focus = { border = 0 }, on_click = run,
		ui.text { label, text_size = t("label"), weight = 600, color = "currentColor" }, ... }
end

D.view = ui.popover {
	open = open, autofocus = true, label = "Dialog",
	anchor = ui.div { absolute = true, left = "50%", top = "38%", w = 1, h = 1 },
	placement = { side = "bottom", align = "center", offset = 0 },
	w = 360, p = 14, gap = 14, rounded = 20, bg = c("elevated"), border = 1, border_color = c("line_strong"),
	shadow = K.SHADOW_OVERLAY,
	build = function()
		local s = spec:peek()
		return K.column { w_full = true, gap = 14, on_key = keys, focusable = not s.input,
			on_mount = function(el) if not s.input then el:focus() end end,
			K.row { w_full = true, gap = 12, items = "start",
				K.div { w = 32, h = 32, rounded = 9, shrink = 0, items = "center", justify = "center", bg = c("raised"),
					K.icon(s.icon, 15, c("text_secondary")) },
				K.column { grow = 1, min_w = 0, gap = 3, pt = 1,
					K.text(s.title, "body", c("text"), { weight = 600 }),
					s.text ~= "" and K.text(s.text, "small", c("text_secondary"), { wrap = true, w_full = true }) or nil } },
			s.input and ui.input { value = value, w_full = true, h = 36, px = 12, rounded = 12, bg = c("panel"), border = 0,
				color = c("text"), text_size = t("field"), select_on_focus = true, label = s.title, focus = { border = 0 },
				on_mount = function(el) el:focus() end, on_key = keys } or nil,
			K.row { w_full = true, gap = 8, justify = "end",
				pill("Cancel", false, function() open:set(false) end),
				pill(s.confirm, true, take, K.icon("corner-down-left", 12, c("on_ink"))) } }
	end,
}
D.isOpen = open

D.backdrop = ui.show(function() return shot:get() ~= "" end, ui.div {
	absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 99, opacity = veil, bg = c("window"),
	ui.image { src = shot, absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "fill", blur = 18, pointer_events = false },
	ui.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, bg = "#0000004D", pointer_events = false } })

return D
