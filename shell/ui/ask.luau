--!nocheck
-- Ask: the new tab's field and the command menu switch between Search and Ask. Asked, what's typed opens as a chat
-- with the assistant picked here (ChatGPT until another is), on its own site: nothing is sent anywhere else. Its
-- window (Settings › General › Ask) picks the assistant and how the switch behaves.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local c, t, R = Tk.c, Tk.t, Tk.radius
local A = {}

-- id, name, the site, where a question goes (%s: the question), the tile's colour.
A.PROVIDERS = {
	{ id = "chatgpt", name = "ChatGPT", site = "chatgpt.com", url = "https://chatgpt.com/?q=%s", tile = "#0D0D0D" },
	{ id = "claude", name = "Claude", site = "claude.ai", url = "https://claude.ai/new?q=%s", tile = "#D97757" },
	{ id = "perplexity", name = "Perplexity", site = "perplexity.ai", url = "https://www.perplexity.ai/search?q=%s", tile = "#1F7A80" },
	{ id = "copilot", name = "Copilot", site = "copilot.microsoft.com", url = "https://copilot.microsoft.com/?q=%s", tile = "#2B5FD9" },
	{ id = "grok", name = "Grok", site = "grok.com", url = "https://grok.com/?q=%s", tile = "#2A2A2A" },
	{ id = "lechat", name = "Le Chat", site = "chat.mistral.ai", url = "https://chat.mistral.ai/chat?q=%s", tile = "#E8590C" },
}

-- Whether the fields ask (else they search): one switch for both.
A.mode = ui.state("ask_mode", false)
A.windowOpen = ui.state("ask_window_open", false)

function A.provider(): any
	local id = M.pref("ask_provider")
	for _, p in A.PROVIDERS do if p.id == id then return p end end
	return A.PROVIDERS[1]
end

local function encode(s: string): string
	return (s:gsub("[^%w%-_%.~]", function(ch) return string.format("%%%02X", string.byte(ch)) end))
end
-- The chat for question `q`; `here`: in the tab it's asked from (the new tab's own field), else as Settings says.
function A.send(q: string, here: boolean?)
	q = q:gsub("^%s+", ""):gsub("%s+$", "")
	if q == "" then return end
	local url = string.format(A.provider().url, encode(q))
	if here or M.pref("ask_open") == "current" then M.navigate(url) else ui.invoke("tab_open", url) end
end

-- A field opens: in Search unless the last mode is kept.
function A.fieldOpened()
	if M.pref("ask_remember") ~= "1" then A.mode:set(false) end
end
-- Tab in a field flips Search and Ask (Settings may turn that off); true when it took the key.
function A.key(e: any): boolean
	if e.key == "Tab" and M.pref("ask_tab") ~= "0" then A.mode:set(not A.mode:peek()) return true end
	return false
end
function A.placeholder(search: string): () -> string
	return function()
		if A.mode:get() then return L.f("Ask {}", A.provider().name) end
		return L.now(search)
	end
end

-- The field's switch: Search | Ask, the pill sliding to the one that's on.
function A.switch(): any
	return K.Segmented {
		h = 28, rounded = 14,
		options = { { "search", "Search", "search" }, { "ask", "Ask AI", "sparkles" } },
		get = function() return if A.mode:get() then "ask" else "search" end,
		set = function(v) A.mode:set(v == "ask") end,
	}
end

---------- The window ----------

local function tile(p: any, size: number): any
	return K.div { w = size, h = size, rounded = 8, shrink = 0, items = "center", justify = "center", bg = p.tile,
		border = 1, border_color = "#FFFFFF1A",
		ui.text { string.sub(p.name, 1, 1), text_size = t("label"), weight = 700, color = "#FFFFFF", literal = true } }
end

local function section(title: string, aside: string?): any
	return K.row { w_full = true, items = "center", px = 4, pt = 20, pb = 8,
		K.text(title, "label", c("text_secondary"), { weight = 600, grow = 1 }),
		aside and K.text(aside, "small", c("text_muted")) or nil }
end

-- One assistant: its tile, name (Default when it's the one), site; a press picks it.
local function providerRow(p: any, last: boolean): any
	local picked = function() return A.provider().id == p.id end
	return K.row { w_full = true, h = 56, px = 12, gap = 12, items = "center", rounded = 10,
		role = "radio", checked = picked, focusable = true, label = p.name,
		hover = { bg = c("raised") },
		border_sides = if last then { 0, 0, 0, 0 } else { 0, 0, 1, 0 }, border_color = c("line"),
		on_click = function() M.setPref("ask_provider", p.id) end,
		on_key = function(e) if e.key == "Enter" or e.key == " " then M.setPref("ask_provider", p.id) return true end return false end,
		tile(p, 30),
		K.column { grow = 1, min_w = 0, gap = 2,
			K.row { gap = 8, items = "center",
				ui.text { p.name, text_size = t("field"), weight = 500, color = c("text"), literal = true },
				ui.show(picked, K.div { h = 18, px = 6, rounded = 5, items = "center", bg = c("raised"),
					K.text("Default", "small", c("text_secondary")) }) },
			ui.text { p.site, text_size = t("small"), color = c("text_tertiary"), literal = true } },
		K.div { w = 18, h = 18, rounded = 9, shrink = 0, items = "center", justify = "center", border = 1.5,
			border_color = function() return if picked() then c("accent") else c("line_strong") end,
			ui.show(picked, K.div { w = 8, h = 8, rounded = 4, bg = c("accent") }) } }
end

-- A setting: title, the line under it, the control at the end.
local function settingRow(title: string, desc: string?, control: any, last: boolean): any
	return K.row { w_full = true, py = 12, px = 4, gap = 16, items = "center",
		border_sides = if last then { 0, 0, 0, 0 } else { 0, 0, 1, 0 }, border_color = c("line"),
		K.column { grow = 1, min_w = 0, gap = 3,
			K.text(title, "field", c("text"), { weight = 500 }),
			desc and K.text(desc, "small", c("text_tertiary"), { wrap = true, w_full = true }) or nil },
		control }
end
local function prefSwitch(key: string, default: string): any
	return K.switch(function() local v = M.pref(key) return (if v == "" then default else v) == "1" end,
		function(on) M.setPref(key, if on then "1" else "0") end)
end

A.view = ui.popover {
	open = A.windowOpen, autofocus = true, label = "Ask AI",
	anchor = ui.div { absolute = true, left = "50%", top = 48, w = 1, h = 1 },
	placement = { side = "bottom", align = "center", offset = 0 },
	w = 620, p = 0, rounded = 18, bg = c("elevated"), border = 1, border_color = c("line_strong"), shadow = K.SHADOW_OVERLAY,
	build = function()
		local rows = {}
		for i, p in A.PROVIDERS do table.insert(rows, providerRow(p, i == #A.PROVIDERS)) end
		return K.column { w_full = true, gap = 0, px = 20, pt = 18, pb = 16,
			on_key = function(e) if e.key == "Escape" then A.windowOpen:set(false) return true end return false end,
			K.row { w_full = true, items = "center", gap = 10,
				K.text("Ask AI", "page_title", c("text"), { weight = 600, grow = 1 }),
				K.button { h = 30, px = 12, rounded = 9, items = "center", label = "Sign in",
					bg = c("text"), color = c("page"), hover = { bg = c("text_secondary") }, focus = { border = 0 },
					on_click = function()
						A.windowOpen:set(false)
						ui.invoke("tab_open", "https://" .. A.provider().site .. "/")
					end,
					ui.text { L.wrap(function() return L.f("Open {}", A.provider().name) end), text_size = t("label"), weight = 600,
						color = "currentColor" } },
				K.iconButton { icon = "x", size = 28, glyph = 15, tip = "Close", keys = "Esc", run = function() A.windowOpen:set(false) end } },
			section("Assistant", "Your question opens on its site"),
			K.column(K.merge({ w_full = true, gap = 0, role = "radiogroup", label = "Assistant" }, rows)),
			section("Switching"),
			settingRow("Tab switches Search and Ask", nil, prefSwitch("ask_tab", "1"), false),
			settingRow("Keep Ask on", "The fields open in the mode you used last.", prefSwitch("ask_remember", "0"), true),
			section("Answers"),
			settingRow("Open answers in", "From the command menu.",
				K.Select { w = 140, options = { { "tab", "A new tab" }, { "current", "This tab" } },
					get = function() return if M.pref("ask_open") == "current" then "current" else "tab" end,
					set = function(v) M.setPref("ask_open", v) end }, true),
		}
	end,
}

function A.openWindow()
	ui.invoke("window_focus")
	A.windowOpen:set(true)
end

-- `--ask <text>`: that question asked from a new tab 4 s in, as its field's Enter does.
do
	local at = table.find(ui.args or {}, "--ask")
	if at and ui.args[at + 1] then
		ui.after(4000, function() M.newTab() ui.after(500, function() A.send(ui.args[at + 1], true) end) end)
	end
end
-- `--ask-window`: the window open 3 s in, to look at.
if table.find(ui.args or {}, "--ask-window") then ui.after(3000, A.openWindow) end

return A
