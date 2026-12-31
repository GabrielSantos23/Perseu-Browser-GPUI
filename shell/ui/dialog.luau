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
local done: ((any) -> ())? = nil
local filled: { [string]: any } = {}
-- What's wrong with the fields, said in the dialog: their `run` returned it, and what was typed stays.
local wrong = ui.state("dialog_wrong", "")
-- Behind it, the window as it was, blurred and dimmed: the host pictures it (`window_shot`) and the pages step aside
-- (`modal_cover`), as a page's window would show through anything drawn over it.
local shot = ui.state("dialog_shot", "")
local veil = ui.state("dialog_veil", 0)
ui.effect(function()
	if open:get() then return end
	-- Over Settings, the pages stay aside: Settings is still in front.
	if shot:peek() ~= "" then
		if not require("./model").settingsOpen:peek() then ui.invoke("modal_cover", false) end
		shot:set("")
	end
end)

-- opts: icon, title, text, confirm (the action's label), cancel (the other's, "Cancel"), value (a name to type, else
-- no field), run(value). Or fields ({ key, label, value?, wide? }), two to a row but the wide ones, and run(their values).
function D.ask(opts: any)
	done = opts.run
	value:set(opts.value or "")
	filled = {}
	wrong:set("")
	for _, f in opts.fields or {} do filled[f.key] = ui.state("dialog_field_" .. f.key, "") filled[f.key]:set(f.value or "") end
	spec:set({ n = spec:peek().n + 1, icon = opts.icon or "folder", title = opts.title, text = opts.text or "",
		confirm = opts.confirm or "OK", cancel = opts.cancel or "Cancel", input = opts.value ~= nil or opts.fields ~= nil, fields = opts.fields, kind = opts.kind })
	ui.invoke("window_focus")
	open:set(false)
	ui.invoke("window_shot")
	shot:set("host:swipe_shot")
	ui.invoke("modal_cover", true)
	veil:set(0)
	anime.animate(veil, { value = 1, duration = Tk.motion.medium, ease = Tk.ease.out })
	open:set(true)
end

-- Editing a space (the person's reference picture): its name, colour and icon, each change kept as it's made.
D.SPACE_COLORS = { "#A3A199", "#D9B77E", "#E0906B", "#E07FA0", "#A88BF0", "#6FA3EC", "#5CC4B0", "#8CC56B" } -- theme.rs
D.SPACE_ICONS = { "briefcase", "house", "flask-conical", "book-open", "code", "palette", "plane", "heart", "graduation-cap",
	"shopping-bag", "music", "gamepad-2", "globe", "star", "sprout", "coffee", "camera", "sparkles", "rocket", "lightbulb",
	"chart-line", "paw-print", "life-buoy", "map-pin", "users", "tv", "sun", "moon", "sparkle", "layout-grid" }
local editing = ui.state("dialog_space", { i = 0, name = "", icon = "sparkle", color = 0, look = "" })
local query = ui.state("dialog_space_query", "")
function D.editSpace(i: number)
	local sp = require("./model").spaces:peek()[i]
	if not sp then return end
	editing:set({ i = i, name = sp.name, icon = sp.icon, color = sp.color or 0, look = sp.look })
	query:set("")
	D.ask { kind = "space", title = "Edit space", value = sp.name, run = function(v: string)
		if v ~= sp.name then ui.invoke("space_edit", `{i - 1}|{v}`) end
	end }
end

local function take()
	local v: any = value:peek():gsub("^%s+", ""):gsub("%s+$", "")
	if spec:peek().fields then
		v = {}
		for key, state in filled do v[key] = state:peek() end
		local n = spec:peek().n
		local no = done and done(v)
		if type(no) == "string" then wrong:set(no) return end
		-- It may have asked something else.
		if spec:peek().n == n then open:set(false) end
		return
	elseif spec:peek().input and v == "" then return end
	open:set(false)
	local run = done
	done = nil
	if run then run(v) end
end
local function keys(e: any): boolean
	if e.key == "Enter" then take() return true end
	if e.key == "Escape" then if spec:peek().kind == "space" then take() else open:set(false) end return true end
	return false
end

local function spaceEditor(): any
	local function pick(): string return D.SPACE_COLORS[editing:get().color + 1] or D.SPACE_COLORS[1] end
	local function set(field: string, v: any)
		editing:set_key({ field }, v)
		ui.invoke("space_edit", `{editing:peek().i - 1}|{field}:{v}`)
	end
	local swatches = {}
	for n, hex in D.SPACE_COLORS do
		table.insert(swatches, K.button { w = 26, h = 26, rounded = 13, bg = hex, items = "center", justify = "center", label = "Colour " .. n,
			border = function() return if editing:get().color == n - 1 then 2 else 0 end, border_color = c("elevated"),
			hover = { scale = 1.08 }, focus = { border = 2 }, on_click = function() set("color", n - 1) end,
			ui.show(function() return editing:get().color == n - 1 end, K.icon("check", 14, "#1A1A1A")) })
	end
	local tiles = {}
	for _, ic in D.SPACE_ICONS do
		local chosen = function() return editing:get().icon == ic end
		table.insert(tiles, ui.show(function() local q = query:get():lower() return q == "" or ic:find(q, 1, true) ~= nil end,
			K.button { w = 40, h = 40, rounded = 10, items = "center", justify = "center", label = ic:gsub("%-", " "),
				bg = function() return if chosen() then Tk.mix(Tk.live("elevated"), pick(), 0.28) else "#00000000" end,
				hover = { bg = c("selected") }, on_click = function() set("icon", ic) end,
				K.icon(ic, 18, function() return if chosen() then pick() else c("text_secondary") end) }))
	end
	-- Its own theme: the browser's until a mode or a tint is picked here ("theme,tint,seed", ui/model.luau `M.look`).
	local M = require("./model")
	local function look(n: number): string return string.split(editing:get().look or "", ",")[n] or "" end
	local function own(theme: string?, tint: string?)
		local now = string.split(editing:peek().look or "", ",")
		if #now ~= 3 then now = { M.peek("theme"), M.peek("tint"), "" } end
		set("look", `{theme or now[1]},{tint or now[2]},{if tint then "" else now[3]}`)
	end
	local tints = {}
	for _, tn in Tk.TINTS do
		local p = Tk.preset(tn[1])
		local on = function() return look(2) == tn[1] and look(3) == "" end
		table.insert(tints, K.button { w = 26, h = 26, px = 0, rounded = 13, items = "center", justify = "center", bg = "#00000000", border = 1.5, label = tn[2],
			tooltip = K.tip(tn[2]), border_color = function() return if on() then c("text") else "#00000000" end, on_click = function() own(nil, tn[1]) end,
			K.div { w = 18, h = 18, shrink = 0, rounded = 9, bg = "#" .. p.page, border = 1, border_color = c("line_strong"), items = "center", justify = "center",
				K.div { w = 8, h = 8, rounded = 4, bg = "#" .. p.accent } } })
	end
	return K.column { w_full = true, gap = 16, on_key = keys,
		K.row { w_full = true, gap = 10, items = "center",
			K.div { w = 40, h = 40, rounded = 11, shrink = 0, items = "center", justify = "center",
				bg = function() return Tk.mix(Tk.live("elevated"), pick(), 0.22) end,
				K.icon(function() return editing:get().icon end, 19, pick) },
			ui.input { value = value, grow = 1, min_w = 0, h = 36, px = 8, rounded = 10, bg = "#00000000", border = 0,
				hover = { bg = c("panel") }, color = c("text"), text_size = t("title"), weight = 600, label = "Space name",
				focus = { bg = c("panel"), border = 0 }, on_key = keys },
			K.iconButton { icon = "x", size = 30, glyph = 15, tip = "Close", run = take } },
		K.column { w_full = true, gap = 8,
			K.text("Colour", "small", c("text_secondary"), { weight = 600 }),
			K.row { w_full = true, gap = 8, items = "center", table.unpack(swatches) } },
		K.column { w_full = true, gap = 8,
			K.text("Theme", "small", c("text_secondary"), { weight = 600 }),
			K.Segmented { options = { { "", "Browser's" }, { "dark", "Dark" }, { "light", "Light" }, { "system", "System" } }, option_w = 82,
				get = function() return look(1) end, set = function(v) if v == "" then set("look", "") else own(v) end end },
			K.row { w_full = true, gap = 8, items = "center", table.unpack(tints) } },
		K.column { w_full = true, gap = 8,
			K.text("Icon", "small", c("text_secondary"), { weight = 600 }),
			K.row { w_full = true, h = 36, px = 10, gap = 8, items = "center", rounded = 10, bg = c("panel"),
				K.icon("search", 14, c("text_tertiary")),
				ui.input { value = query, grow = 1, min_w = 0, h = 36, bg = "#00000000", border = 0, color = c("text"),
					text_size = t("field"), placeholder = "Search icons", label = "Search icons", focus = { border = 0 }, on_key = keys } },
			K.row { w_full = true, flex_wrap = true, gap = 4, table.unpack(tiles) } } }
end

local function pill(label: any, primary: boolean, run: () -> (), ...): any
	return K.button { h = 32, px = 14, gap = 6, rounded = 16, items = "center", label = label,
		bg = if primary then c("ink") else c("raised"), hover = { bg = if primary then c("ink_hover") else c("selected") },
		color = if primary then c("on_ink") else c("text"), on_click = run,
		ui.text { require("./l10n").wrap(label), literal = true, text_size = t("label"), weight = 600, color = "currentColor" }, ... }
end

-- The fields, each under its label.
local function form(fields: { any }): any
	local out: any = { w_full = true, gap = 10 }
	local row: any = nil
	for i, f in fields do
		local box = K.column { w = 0, grow = 1, min_w = 0, gap = 4,
			K.text(f.label, "small", c("text_secondary")),
			-- `area`: several lines (Enter goes in it). `secure`: a key, shown as dots. `note`: a line under it.
			f.area and ui.textarea { value = filled[f.key], w_full = true, h = 110, px = 10, py = 8, rounded = 10, bg = c("panel"), border = 0, color = c("text"),
				text_size = t("field"), label = f.label, placeholder = f.hint and require("./l10n").now(f.hint), placeholder_color = c("text_muted"), wrap = true, focus = { border = 1, border_color = c("line_focus") },
				on_key = function(e) if e.key == "Escape" then return keys(e) end return false end } or
			ui.input { value = filled[f.key], w_full = true, h = 34, px = 10, rounded = 10, bg = c("panel"), border = 0, color = c("text"),
				secure = f.secure, placeholder = f.hint and require("./l10n").now(f.hint), placeholder_color = c("text_muted"),
				text_size = t("field"), label = f.label, focus = { border = 1, border_color = c("line_focus") }, on_key = keys, on_mount = i == 1 and function(el) el:focus() end or nil } }
		if row and not f.wide then
			table.insert(row, box)
			table.insert(out, K.row(row))
			row = nil
		else
			if row then table.insert(out, K.row(row)) row = nil end
			row = { w_full = true, gap = 10, box }
			if f.wide then table.insert(out, K.row(row)) row = nil end
		end
	end
	if row then table.insert(out, K.row(row)) end
	return K.column(out)
end

D.view = ui.popover {
	open = open, autofocus = true, label = "Dialog",
	anchor = ui.div { absolute = true, left = "50%", top = "38%", w = 1, h = 1 },
	placement = { side = "bottom", align = "center", offset = 0 },
	w = 360, p = 14, gap = 14, rounded = 20, bg = c("elevated"), border = 1, border_color = c("line_strong"),
	corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
	build = function()
		local s = spec:peek()
		if s.kind == "space" then return spaceEditor() end
		return K.column { w_full = true, gap = 14, on_key = keys, focusable = not s.input,
			on_mount = function(el) if not s.input then el:focus() end end,
			K.row { w_full = true, gap = 12, items = "start",
				K.div { w = 32, h = 32, rounded = 9, shrink = 0, items = "center", justify = "center", bg = c("raised"),
					K.icon(s.icon, 15, c("text_secondary")) },
				K.column { grow = 1, min_w = 0, gap = 3, pt = 1,
					K.text(s.title, "body", c("text"), { weight = 600 }),
					s.text ~= "" and K.text(s.text, "small", c("text_secondary"), { wrap = true, w_full = true }) or nil } },
			s.fields and form(s.fields) or nil,
			s.fields and ui.show(function() return wrong:get() ~= "" end, K.text(function() return wrong:get() end, "small", c("error"), { wrap = true, w_full = true, role = "alert" })) or nil,
			s.input and not s.fields and ui.input { value = value, w_full = true, h = 36, px = 12, rounded = 12, bg = c("panel"), border = 0,
				color = c("text"), text_size = t("field"), select_on_focus = true, label = s.title, focus = { border = 0 },
				on_mount = function(el) el:focus() end, on_key = keys } or nil,
			K.row { w_full = true, gap = 8, justify = "end",
				pill(s.cancel or "Cancel", false, function() open:set(false) end),
				pill(s.confirm, true, take, K.icon("corner-down-left", 12, c("on_ink"))) } }
	end,
}
D.isOpen = open

D.backdrop = ui.show(function() return shot:get() ~= "" end, ui.div {
	absolute = true, left = 0, top = 0, w_full = true, h_full = true, z = 99, opacity = veil, bg = c("window"),
	-- The space editor shows the window as it is behind it, unblurred (the person asked); the other dialogs blur it.
	ui.image { src = shot, absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "fill", pointer_events = false,
		blur = function() return if spec:get().kind == "space" then 0 else 18 end },
	ui.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, bg = "#0000004D", pointer_events = false } })

return D
