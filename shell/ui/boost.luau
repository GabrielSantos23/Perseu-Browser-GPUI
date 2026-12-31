--!strict
-- Boost (boost.rs): a site's own CSS and JavaScript, run on each of its pages as it loads. Opened from the site's
-- information and the site menu; Save keeps it (`boost_set`) and reloads the page so it shows at once.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t = Tk.c, Tk.t

local B = {}
local W = 560
local open = ui.state("boost_open", false)
local site = ui.state("boost_site", "")
local css = ui.state("boost_css", "")
local js = ui.state("boost_js", "")
local on = ui.state("boost_on", true)
local had = ui.state("boost_had", false)
local shown = ui.state("boost_shown", 0)
local saved = ui.shared("boosts", {})

function B.open(host: string)
	if host == "" then return end
	local b = (saved:peek() or {})[host]
	site:set(host)
	css:set(b and b.css or "")
	js:set(b and b.js or "")
	on:set(not b or b.on ~= false)
	had:set(b ~= nil)
	ui.invoke("window_focus")
	open:set(true)
	shown:set(0)
	anime.animate(shown, { value = 1, duration = Tk.motion.medium, ease = Tk.ease.enter })
end

local function save(clear: boolean?)
	open:set(false)
	ui.invoke("boost_set", ui.json.encode({ host = site:peek(), css = if clear then "" else css:peek(),
		js = if clear then "" else js:peek(), on = on:peek() }))
	M.toast(if clear then "Boost removed" else "Boost saved")
	M.reload()
end

local function editor(label: string, value: any, h: number, hint: string): any
	return K.column { w_full = true, gap = 6, mt = 14,
		K.text(label, "small", c("text_secondary"), { weight = 500 }),
		ui.textarea { value = value, w_full = true, h = h, px = 12, py = 10, rounded = 10, bg = c("panel"), border = 1,
			border_color = c("line"), color = c("text"), text_size = t("small"), font = "mono", label = label,
			focus = { border = 1, border_color = c("line_strong") },
			placeholder = hint, placeholder_color = c("text_muted"), on_press = function() ui.invoke("window_focus") end } }
end

-- An element pointed at in the page (page_scripts/pick.js): what's changed there is added to this Boost.
local function pick()
	open:set(false)
	local L = require("./l10n").now
	ui.invoke("boost_pick", ui.json.encode { hint = L("Click what you want to change. Esc cancels."), title = L("Change this"), hide = L("Hide"), color = L("Text colour"),
		back = L("Background"), font = L("Font"), same = L("As it is"), size = L("Size"), smaller = L("Smaller"), larger = L("Larger"), cancel = L("Cancel"), save = L("Save") })
end

B.isOpen = open
B.view = ui.popover {
	open = open, autofocus = false, label = "Boost",
	anchor = ui.div { absolute = true, left = "50%", top = "18%", w = 1, h = 1 },
	placement = { side = "bottom", align = "center", offset = 0 },
	w = W, p = 20, rounded = 18, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
	build = function()
		return K.column { w_full = true, gap = 0,
			opacity = function() return shown:get() end,
			y = function() return (1 - shown:get()) * 8 end,
			on_key = function(e: any): boolean
				if e.key == "Enter" and ui.modifiers.control:peek() then save() return true end
				if e.key == "Escape" then open:set(false) return true end
				return false
			end,
			K.row { w_full = true, items = "center", gap = 10,
				K.icon("zap", 16, c("text_secondary")),
				K.text(require("./l10n").wrap(function() return require("./l10n").f("Boost for {}", site:get()) end), "field", c("text"),
					{ weight = 600, grow = 1, truncate = true }),
				K.iconButton { icon = "x", size = 26, glyph = 14, tip = "Close", run = function() open:set(false) end } },
			K.text("Runs on every page of this site after it loads.", "small", c("text_tertiary"), { mt = 4, wrap = true, w_full = true }),
			K.row { w_full = true, items = "center", mt = 14, h = 32, px = 12, rounded = 10, bg = c("raised"),
				on_click = function() on:set(not on:peek()) end,
				K.text("On for this site", "field", c("text"), { grow = 1 }),
				K.switch(on, function(v) on:set(v) end) },
			-- The page has to be in front: this can be another site's.
			ui.show(function() local tb = M.activeTab() return tb ~= nil and tb.kind == "web" and tb.host == site:get() end,
				K.row { w_full = true, items = "center", mt = 8, h = 48, px = 12, gap = 12, rounded = 10, bg = c("raised"), hover = { bg = c("selected") }, on_click = pick, role = "button", label = "Pick an element",
					K.icon("crosshair", 16, c("text_secondary")),
					K.column { grow = 1, gap = 1, K.text("Pick an element", "field", c("text")),
						K.text("Click it in the page to hide it or change its colours and font.", "small", c("text_tertiary")) },
					K.icon("chevron-right", 14, c("text_tertiary")) }),
			editor("CSS", css, 150, "body { font-size: 18px; }"),
			editor("JavaScript", js, 110, "document.querySelector('.banner')?.remove()"),
			K.row { w_full = true, items = "center", gap = 8, mt = 18,
				ui.show(had, K.button { h = 32, px = 12, rounded = 16, items = "center", label = "Remove boost",
					on_click = function() save(true) end, bg = "transparent", hover = { bg = c("raised") }, color = c("text_secondary"),
					ui.text { require("./l10n").wrap("Remove boost"), text_size = t("label"), color = "currentColor" } }),
				K.div { grow = 1 },
				K.text("Ctrl+Enter", "small", c("text_tertiary")),
				K.button { h = 32, px = 16, rounded = 16, items = "center", label = "Save and reload", on_click = function() save() end,
					bg = c("ink"), hover = { bg = c("ink_hover") }, color = c("on_ink"),
					ui.text { require("./l10n").wrap("Save and reload"), text_size = t("label"), weight = 600, color = "currentColor" } } } }
	end,
}

return B
