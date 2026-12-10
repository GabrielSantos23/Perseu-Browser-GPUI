--!strict
-- An extension's own window (the egui shell's extwin.rs `draw`, as Ask opens it): a password manager's unlock or
-- passkey page in a dark frame with its address on top, and round buttons beside it to close it or open it as a tab.
-- The host places the page inside and cuts the frame out of the tab's page; this draws the frame where `ext_window` says.
local K = require("./kit")
local Tk = require("./tokens")
local M = require("./model")
local t = Tk.t

local X = {}
local win = ui.shared("ext_window", { open = false })
local HEAD, BUTTON = 32, 34
local DARK, PAGE, LINE = "#1E1E1F", "#121214", "#FFFFFF16"

local function parts(): (string, string)
	local rest = (win:get().url or ""):gsub("^%a[%w%-]*://", "")
	local host, path = rest:match("^([^/]*)(.*)$")
	return host or rest, path or ""
end

local function round(icon: string, tip: string, run: () -> ()): any
	return K.button(K.tipProps({ w = BUTTON, h = BUTTON, rounded = BUTTON / 2, items = "center", justify = "center", label = tip,
		bg = "#262628", hover = { bg = "#3A3A3D" }, border = 1, border_color = "#FFFFFF12", focus = { border = 0 }, on_click = run,
		K.icon(icon, 15, "#FFFFFFE1") }, tip))
end

function X.view(): any
	return ui.div { absolute = true, left = 0, top = 0, w = 0, h = 0, overflow = "visible",
		hidden = function() return not win:get().open end,
		ui.div { absolute = true, rounded = 12, bg = DARK, border = 1, border_color = LINE, shadow = K.SHADOW_OVERLAY,
			left = function() return win:get().x or 0 end, top = function() return win:get().y or 0 end,
			w = function() return win:get().w or 0 end, h = function() return win:get().h or 0 end,
			K.row { w_full = true, h = HEAD, pl = 12, pr = 8, gap = 7, items = "center",
				K.icon("globe", 13, "#FFFFFF96"),
				ui.text { require("./l10n").wrap(function() return (parts()) end), text_size = t("small"), weight = 500, color = "#FFFFFFE6", shrink = 0 },
				ui.text { require("./l10n").wrap(function() local _, p = parts() return p end), text_size = t("small"), color = "#FFFFFF78", grow = 1, min_w = 0, truncate = true },
				K.iconButton { icon = "link", size = 24, glyph = 13, color = "#FFFFFF96", tip = "Copy link",
					run = function() ui.clipboard.write(win:peek().url or "") M.toast("Copied") end } },
			-- Under the page, as its edge.
			ui.div { absolute = true, left = 3.5, top = HEAD - 0.5, right = 3.5, bottom = 3.5, rounded = 9, bg = PAGE } },
		K.column { absolute = true, gap = 6,
			left = function() local w = win:get() return (w.x or 0) + (w.w or 0) + 10 end, top = function() return win:get().y or 0 end,
			round("x", "Close", function() ui.invoke("ext_window_close") end),
			-- shortcut: no "Open beside this page" (the zgx shell has no split view yet); a tab only.
			round("maximize-2", "Open in a tab", function() ui.invoke("ext_window_tab") end) } }
end

return X
