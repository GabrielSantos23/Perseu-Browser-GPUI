--!nocheck
-- Adding from the Chrome Web Store (the egui shell's overlay.rs `draw_install`): a card hanging from the page's top
-- left, under the address, as Chrome's. Downloading, its bar fills and Hide leaves it to finish unseen; then "Add …?"
-- with what it can do; added, the bar full, Pin to toolbar and Done; failed, why, and Close. The host runs the job
-- and shares it as `install`.
local Tk = require("./tokens")
local K = require("./kit")
local c, t = Tk.c, Tk.t
local IN = {}

local job = ui.shared("install", { stage = "" })
local hidden = ui.state("install_hidden", false)
local pin = ui.state("install_pin", false)
local seen = ""
ui.effect(function()
	local stage = job:get().stage
	-- A question or the end brings a hidden card back.
	if stage ~= seen then hidden:set(false) end
	if stage == "" then pin:set(false) end
	seen = stage
end)
local open = ui.computed(function() return job:get().stage ~= "" and not hidden:get() end)

local function mb(n: number): string return string.format("%.1f MB", n / 1e6) end
local function name(): string
	local n = job:get().name
	return if n == nil or n == "" then "the extension" else n
end
local function pill(label: string, primary: boolean, run: () -> ()): any
	return K.button { h = 32, px = 14, rounded = 16, shrink = 0, on_click = run, label = label,
		bg = if primary then c("ink") else c("raised"), hover = { bg = if primary then c("ink_hover") else c("selected") },
		color = if primary then c("on_ink") else c("text"),
		ui.text { require("./l10n").wrap(label), literal = true, text_size = t("body"), weight = 500, color = "currentColor" } }
end

local function card(): any
	local p = job:peek()
	local stage = p.stage
	local title, detail
	if stage == "downloading" then title, detail = require("./l10n").f("Adding “{}”", (name())), "Downloading from the Chrome Web Store."
	elseif stage == "asking" then title, detail = require("./l10n").f("Add “{}”?", (name())), nil
	elseif stage == "installed" then
		title = require("./l10n").f("“{}” is added", (name()))
		detail = if p.ready then "It's on. Manage it any time from Extensions in the toolbar."
			else "Restart Perseus to turn it on. Manage it any time from Extensions in the toolbar."
	else title, detail = require("./l10n").f("Couldn't add “{}”", (name())), if (p.error or "") == "" then "Something went wrong." else p.error end
	-- The question's lines: the lead-in, each ability, then the sites (three and "and N more").
	local lines = {}
	if stage == "asking" then
		local items = table.clone(p.abilities or {})
		local sites = p.sites or {}
		if #sites > 0 and #items == 0 then table.insert(items, "Read and change your data on these sites") end
		table.insert(lines, K.text(if #items == 0 and #sites == 0 then "It asks for no special access." else "It can:", "label", c("text_secondary")))
		for _, s in items do
			table.insert(lines, K.row { gap = 8, items = "start", w_full = true,
				K.div { w = 4, h = 4, rounded = 2, bg = c("text_muted"), mt = 6, shrink = 0 },
				K.text(s, "label", c("text_secondary"), { wrap = true, grow = 1, min_w = 0 }) })
		end
		local shown = if #sites <= 4 then #sites else 3
		for i = 1, shown do table.insert(lines, K.text("    " .. sites[i], "label", c("text_secondary"))) end
		if #sites > shown then table.insert(lines, K.text(require("./l10n").f("    and {} more", (#sites - shown)), "label", c("text_secondary"))) end
	end
	local bar = nil
	if stage == "downloading" or stage == "installed" then
		local goal = if stage == "installed" then 1 elseif (p.total or 0) > 0 then math.clamp(p.received / p.total, 0, 1)
			else 0.9 * (1 - math.exp(-(p.received or 0) / 1.5e6))
		bar = K.div { w_full = true, h = 4, rounded = 2, bg = c("raised"), mt = 4,
			K.div { h = 4, rounded = 2, bg = c("text"), w = string.format("%.1f%%", goal * 100) } }
	end
	local foot
	if stage == "downloading" then
		local said = if (p.total or 0) > 0 then require("./l10n").f("{} of {}", (mb(p.received)), (mb(p.total))) elseif (p.received or 0) > 0 then mb(p.received) else "Starting…"
		foot = K.row { w_full = true, items = "center", K.text(said, "body", c("text_tertiary")), K.div { grow = 1 },
			pill("Hide", false, function() hidden:set(true) end) }
	elseif stage == "asking" then
		foot = K.row { w_full = true, gap = 6, items = "center", K.div { grow = 1 },
			pill("Cancel", false, function() ui.invoke("install_answer", false) end),
			pill("Add extension", true, function() ui.invoke("install_answer", true) end) }
	elseif stage == "installed" then
		foot = K.row { w_full = true, items = "center",
			K.row { gap = 8, items = "center", on_click = function() pin:set(not pin:peek()) end,
				K.div { w = 16, h = 16, rounded = 5, items = "center", justify = "center",
					bg = function() return if pin:get() then c("ink") else c("raised") end,
					K.icon("check", 12, c("on_ink"), { hidden = function() return not pin:get() end }) },
				K.text("Pin to toolbar", "body", c("text_secondary")) },
			K.div { grow = 1 },
			pill("Done", true, function() ui.invoke("install_close", pin:peek()) end) }
	else
		foot = K.row { w_full = true, items = "center", K.div { grow = 1 }, pill("Close", true, function() ui.invoke("install_close", false) end) }
	end
	local body = { w = 400, p = 16, gap = 12,
		K.row { w_full = true, gap = 10, items = if detail then "start" else "center",
			K.div { w = 32, h = 32, rounded = 8, bg = c("raised"), items = "center", justify = "center", shrink = 0,
				K.icon("puzzle", 16, c("text_secondary")) },
			K.column { grow = 1, min_w = 0, gap = 3,
				K.text(title, "field", c("text"), { weight = 500, truncate = true }),
				detail and K.text(detail, "body", c("text_secondary"), { wrap = true, w_full = true }) or nil } } }
	if #lines > 0 then table.insert(body, K.column { w_full = true, gap = 6, px = 4, table.unpack(lines) }) end
	if bar then table.insert(body, K.div { w_full = true, px = 4, bar }) end
	table.insert(body, foot)
	return K.column(body)
end

-- Hung from the page's top left: a popup over the page that lets presses outside it through (`at_caret`).
function IN.anchor(): any
	return ui.popover {
		open = open, at_caret = true, autofocus = false, label = "Adding an extension",
		anchor = ui.div { absolute = true, left = 12, top = 10, w = 1, h = 1, pointer_events = false },
		placement = { side = "bottom", align = "start", offset = 0 },
		p = 0, w = 402, rounded = 18, bg = c("elevated"), border = 1, border_color = c("line"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
		-- Rebuilt as the job moves (its stage, its bytes).
		build = function()
			return ui.each(ui.computed(function() local p = job:get() return { `{p.stage}|{p.received}|{p.total}|{p.error}` } end),
				function() return card() end, { key = function(k) return k end })
		end,
	}
end

return IN
