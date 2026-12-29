--!nocheck
-- Find in page (Ctrl+F; the egui shell's overlay.rs `draw_find`): a pill at the page's top right with the text, the
-- match count, previous and next. Typing looks again from the start; Enter goes to the next, Shift+Enter the one
-- before; Esc or × closes it and clears the page's marks.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t, R = Tk.c, Tk.t, Tk.radius
local F = {}

F.open = ui.state("find_open", false)
local query = ui.state("find_query", "")

local function find(dir: string)
	ui.invoke("page_find", dir .. "\n" .. query:peek())
end
function F.close() F.open:set(false) end
-- However it closes (zgx closes it on Escape by itself), the page loses its marks.
local was = false
ui.effect(function()
	local open = F.open:get()
	if was and not open then ui.invoke("page_find_stop") end
	was = open
end)
-- Ctrl+F: opens it (again on the same text, looked for anew), or closes it.
function F.toggle()
	local tb = M.activeTab()
	if F.open:peek() then F.close() return end
	if not tb or tb.kind ~= "web" then M.toast("This page is part of the browser") return end
	F.open:set(true)
	-- Told even with nothing to look for: Esc in the page closes the bar from now on.
	find("f")
end
-- Each change to the text looks again from the start (the field writes `query` itself, so it has no on_change).
ui.effect(function()
	query:get()
	if F.open:peek() then find("f") end
end)
-- Another tab or page: the bar goes with the page it looked in.
ui.effect(function()
	M.active:get()
	F.close()
end)

local function found(): (number, number)
	local f = M.page:get().found
	if type(f) ~= "table" then return 0, 0 end
	return f[1] or 0, f[2] or 0
end

-- Hung from the page's top right, inside the card.
function F.anchor(): any
	return ui.popover {
		open = F.open, autofocus = true, dismiss_on_backdrop = false, label = "Find in page",
		anchor = ui.div { absolute = true, right = 12, top = 10, w = 1, h = 1, pointer_events = false },
		placement = { side = "bottom", align = "end", offset = 0 },
		w = 320, p = 0, rounded = R.xl, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
		build = function()
			local L = require("./l10n")
			local function empty(): boolean return query:get() == "" end
			return K.row { w_full = true, h = 38, pl = 10, pr = 6, gap = 4, items = "center",
				K.icon("search", 13, c("text_tertiary"), { shrink = 0, mr = 4 }),
				ui.input { id = "find_field", value = query, grow = 1, min_w = 0, label = "Find in page",
					placeholder = L.wrap("Find in page"), placeholder_color = c("text_muted"),
					bg = "#00000000", border = 0, px = 0, text_size = t("field"), color = c("text"), focus = { border = 0 },
					on_mount = function(el) ui.invoke("window_focus") el:focus() end,
					on_key = function(e)
						if e.key == "Enter" then
							if not empty() then find(if ui.modifiers.shift:peek() then "b" else "f") end
							return true
						end
						if e.key == "Escape" then F.close() return true end
						return false
					end },
				ui.show(function() return not empty() end, ui.text {
					function() local n, at = found() return `{at}/{n}` end,
					text_size = t("small"), color = c("text_muted"), shrink = 0, mr = 4 }),
				K.iconButton { icon = "chevron-up", size = 24, glyph = 13, tip = "Previous match", keys = "Shift+Enter",
					disabled = empty, run = function() find("b") end },
				K.iconButton { icon = "chevron-down", size = 24, glyph = 13, tip = "Next match", keys = "Enter",
					disabled = empty, run = function() find("f") end },
				K.iconButton { icon = "x", size = 24, glyph = 13, tip = "Close", keys = "Esc", run = F.close },
			}
		end,
	}
end

-- `--find <text>`: the bar open on that text 6 s in, to look at.
do
	local at = table.find(ui.args or {}, "--find")
	if at and ui.args[at + 1] then
		ui.after(6000, function() query:set(ui.args[at + 1]) F.open:set(true) find("f") end)
	end
end

return F
