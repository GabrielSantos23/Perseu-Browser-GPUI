--!strict
-- Send feedback (feedback.rs; the egui shell's overlay.rs feedback): Bug, Idea or Other over a few lines of words, a
-- note on what goes with them, Ctrl+Enter or Send. It opens as a new issue on the project's GitHub, in a tab.
local Tk = require("./tokens")
local K = require("./kit")
local c, t = Tk.c, Tk.t

local F = {}
local W = 520
local open = ui.state("feedback_open", false)
local kind = ui.state("feedback_kind", "bug")
local words = ui.state("feedback_words", "")
-- The panel rises in as it opens (0 → 1).
local shown = ui.state("feedback_shown", 0)

local PLACEHOLDER = { bug = "What happened, and what did you expect?", idea = "What would make Perseus better?", other = "What's on your mind?" }
-- A build that can send (telemetry.rs) sends it from here; one that can't opens it as a GitHub issue.
local direct = ui.shared("telemetry", { ready = false }):peek().ready
local NOTE = if direct then {
	bug = "Bug reports also include this device's details (processor, memory, Windows) and the browser's version.",
	idea = "Only what you write is sent.",
	other = "Only what you write is sent.",
} else {
	bug = "Bug reports also include this device's details (processor, memory, Windows) and the browser's version. It opens as an issue on GitHub, ready to send.",
	idea = "It opens as an issue on GitHub, ready to send.",
	other = "It opens as an issue on GitHub, ready to send.",
}

local noteKind = ui.state("feedback_note_kind", "bug")
local noteLit = ui.state("feedback_note_lit", true)
ui.effect(function()
	local k = kind:get()
	if k == noteKind:peek() then return end
	noteLit:set(false)
	ui.after(Tk.motion.fast, function() noteKind:set(k) noteLit:set(true) end)
end)

local function empty(): boolean return (words:get():gsub("%s", "")) == "" end
local function send()
	if (words:peek():gsub("%s", "")) == "" then return end
	open:set(false)
	if direct then
		ui.invoke("feedback_send", kind:peek() .. "\n" .. words:peek())
		words:set("")
		require("./model").toast("Thanks, it's sent", "check")
	else
		ui.invoke("feedback_open", kind:peek() .. "\n" .. words:peek())
	end
end

function F.open(k: string?, text: string?)
	kind:set(k or "bug")
	noteKind:set(k or "bug")
	words:set(text or "")
	ui.invoke("window_focus")
	open:set(true)
	shown:set(0)
	anime.animate(shown, { value = 1, duration = Tk.motion.medium, ease = Tk.ease.enter })
end

F.isOpen = open
F.view = ui.popover {
	open = open, autofocus = false, label = "Send feedback",
	anchor = ui.div { absolute = true, left = "50%", top = "28%", w = 1, h = 1 },
	placement = { side = "bottom", align = "center", offset = 0 },
	w = W, p = 20, rounded = 18, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
	build = function()
		return K.column { w_full = true, gap = 0,
			opacity = function() return shown:get() end,
			y = function() return (1 - shown:get()) * 8 end,
			scale = function() return 0.97 + 0.03 * shown:get() end,
			on_key = function(e: any): boolean
				if e.key == "Enter" and ui.modifiers.control:peek() then send() return true end
				if e.key == "Escape" then open:set(false) return true end
				return false
			end,
			K.row { w_full = true, items = "center", mb = 16,
				K.text("Send feedback", "field", c("text"), { weight = 600, grow = 1 }),
				K.iconButton { icon = "x", size = 26, glyph = 14, tip = "Close", run = function() open:set(false) end } },
			K.Segmented { options = { { "bug", "Bug", "bug" }, { "idea", "Idea", "lightbulb" }, { "other", "Other", "message-circle" } },
				option_w = (W - 40 - 4) / 3, h = 32, rounded = 10,
				get = function() return kind:get() end, set = function(v) kind:set(v) end },
			ui.textarea { value = words, w_full = true, h = 220, mt = 12, px = 14, py = 12, rounded = 12, bg = c("panel"), border = 0,
				color = c("text"), text_size = t("body"), label = "Your feedback", focus = { border = 0 },
				placeholder = require("./l10n").wrap(function() return PLACEHOLDER[kind:get()] end), placeholder_color = c("text_muted"),
				on_mount = function(el) el:focus() end },
			-- What goes with the words, fading out and back in as the kind changes.
			K.text(function() return NOTE[noteKind:get()] end, "small", c("text_tertiary"), { wrap = true, w_full = true, mt = 12, px = 2,
				opacity = ui.tween(noteLit, { duration = Tk.motion.fast, ease = Tk.ease.out }) }),
			K.row { w_full = true, items = "center", gap = 8, mt = 16,
				K.row { h = 20, px = 6, gap = 3, rounded = 5, items = "center", bg = c("raised"), border = 1, border_color = c("line"),
					K.text("Ctrl", "small", c("text_secondary"), { weight = 500 }), K.icon("corner-down-left", 11, c("text_secondary")) },
				K.text("send", "small", c("text_tertiary"), { grow = 1 }),
				K.button { h = 32, px = 16, rounded = 16, items = "center", label = "Send", on_click = send,
					disabled = empty, opacity = function() return if empty() then 0.45 else 1 end,
					bg = c("ink"), hover = { bg = c("ink_hover") }, color = c("on_ink"),
					ui.text { require("./l10n").wrap("Send"), text_size = t("label"), weight = 600, color = "currentColor" } } } }
	end,
}

return F
