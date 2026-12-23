--!strict
-- Passwords on pages (the egui shell's site.rs `passwords`, Ask's navbar/passwords.luau): after a sign-in, Save
-- password? (or Update password?) over the tab that signed in: the account, which may be corrected, the password
-- behind its eye, Never for this site, Not now and Save. The key in the address opens the site's saved accounts,
-- each filled into the page with a click. From the host's `login_offer` and `site_logins`.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c, t = Tk.c, Tk.t

local L = {}
local W = 330
local offer = ui.shared("login_offer", { n = 0, tab = 0 })
local logins = ui.shared("site_logins", { site = "", logins = {} })
local user = ui.state("login_user", "")
local reveal = ui.state("login_reveal", false)
-- The accounts list, opened from the key.
local listing = ui.state("login_listing", false)

local function waiting(): boolean
	local o = offer:get()
	return (o.n or 0) > 0 and o.tab == M.active:get()
end
ui.effect(function()
	local o = offer:get()
	if (o.n or 0) > 0 then
		ui.after(0, function() user:set(o.user or "") reveal:set(false) listing:set(false) end)
	end
end)
-- A form asking for a new password opens the list once, for its Use a strong password.
local seenSignup = 0
ui.effect(function()
	local n = logins:get().signup or 0
	if n > seenSignup then
		seenSignup = n
		ui.after(0, function() if not waiting() then listing:set(true) end end)
	end
end)
local open = ui.computed(function() return waiting() or listing:get() end)

local function answer(a: string)
	ui.invoke("login_answer", if a == "save" then "save\n" .. user:peek() else a)
end

local function pill(label: string, primary: boolean, run: () -> ()): any
	return K.button { h = 32, px = 14, rounded = 16, items = "center", label = label, on_click = run,
		bg = if primary then c("ink") else c("raised"), hover = { bg = if primary then c("ink_hover") else c("selected") },
		color = if primary then c("on_ink") else c("text"),
		ui.text { label, text_size = t("body"), weight = 600, color = "currentColor" } }
end

local function field(icon: string, ...): any
	return K.row { w_full = true, h = 40, pl = 14, pr = 6, gap = 10, rounded = 12, items = "center", bg = c("raised"),
		K.icon(icon, 14, c("text_tertiary")), ... }
end

local function offerCard(): any
	local o = offer:peek()
	return K.column { w_full = true, gap = 0,
		K.text(if o.update then "Update password?" else "Save password?", "field", c("text"), { weight = 600 }),
		K.text(o.site or "", "small", c("text_tertiary"), { mt = 4, truncate = true }),
		K.column { w_full = true, gap = 8, mt = 14,
			field("user", ui.input { value = user, grow = 1, min_w = 0, h = 40, px = 0, bg = "#00000000", border = 0, focus = { border = 0 },
				placeholder = require("./l10n").wrap("Username"), placeholder_color = c("text_muted"), text_size = t("body"), color = c("text"), label = "Username",
				on_press = function() ui.invoke("window_focus") end }),
			field("lock",
				ui.text { require("./l10n").wrap(function() return if reveal:get() then (o.pass or "") else string.rep("•", math.min(#(o.pass or ""), 16)) end),
					text_size = t("body"), color = c("text"), grow = 1, min_w = 0, truncate = true },
				K.iconButton { icon = function() return if reveal:get() then "eye-off" else "eye" end, size = 28, glyph = 14,
					tip = "Show password", run = function() reveal:set(not reveal:peek()) end }) },
		K.row { w_full = true, items = "center", gap = 6, mt = 14,
			K.button { h = 32, px = 2, items = "center", grow = 1, justify = "start", bg = "#00000000",
				color = c("text_secondary"), hover = { color = c("text") }, label = "Never for this site", on_click = function() answer("never") end,
				ui.text { require("./l10n").wrap("Never for this site"), text_size = t("small"), color = "currentColor" } },
			pill("Not now", false, function() answer("later") end),
			pill(if o.update then "Update" else "Save", true, function() answer("save") end) } }
end

local function accountsCard(): any
	local s = logins:peek()
	local col: any = { w_full = true, gap = 2,
		K.text(require("./l10n").f("Passwords for {}", (s.site)), "field", c("text"), { weight = 600, mb = 8, truncate = true }) }
	local signup = (s.signup or 0) > 0
	if signup then
		table.insert(col, K.text("Perseus can make a strong password, fill it in and offer to save it.", "body", c("text_secondary"), { wrap = true, w_full = true, mb = 10 }))
	elseif #s.logins == 0 then
		table.insert(col, K.text("Sign in here and Perseus offers to save it.", "body", c("text_secondary"), { wrap = true, w_full = true, py = 10 }))
	end
	for n, l in s.logins do
		if n > 4 then break end
		local name = if (l.user or "") == "" then "No username" else l.user
		table.insert(col, K.row(K.tipProps({ w_full = true, h = 46, px = 6, gap = 10, rounded = 10, items = "center", hover = { bg = c("raised") },
			on_click = function() listing:set(false) ui.invoke("login_fill", l.i) end,
			K.div { w = 28, h = 28, rounded = 8, shrink = 0, items = "center", justify = "center", bg = c("selected"),
				K.text(name:sub(1, 1):upper(), "body", c("text"), { weight = 600 }) },
			K.column { grow = 1, min_w = 0, gap = 2,
				K.text(name, "body", c("text"), { weight = 500, truncate = true }),
				K.text(l.site or "••••••••", "small", c("text_muted"), { truncate = true }) },
			K.iconButton { icon = "copy", size = 28, glyph = 14, tip = "Copy password", run = function() ui.invoke("pw_copy", l.i) end } }, "Fill in this page")))
	end
	table.insert(col, K.row { w_full = true, justify = "end", mt = 10,
		gap = 6,
		pill("Manage passwords", false, function() listing:set(false) M.openSettings("passwords") end),
		if signup then pill("Use strong password", true, function() listing:set(false) ui.invoke("login_generate") end) else nil })
	return K.column(col)
end

L.view = ui.popover {
	open = open, autofocus = false, label = "Passwords",
	on_close = function()
		if listing:peek() then listing:set(false) elseif waiting() then answer("later") end
	end,
	anchor = ui.div { absolute = true, right = 14, top = 50, w = 1, h = 1, pointer_events = false },
	placement = { side = "bottom", align = "end", offset = 4 },
	w = W, p = 16, rounded = 18, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_RAISED,
	build = function()
		return K.column { w_full = true,
			on_key = function(e: any): boolean
				if e.key == "Enter" and waiting() then answer("save") return true end
				return false
			end,
			if waiting() then offerCard() else accountsCard() }
	end,
}

-- The address's key: shown where the site has saved accounts, or a sign-in waits to be saved.
function L.key(size: number, glyph: number, rounded: number?, round: boolean?): any
	return K.div { shrink = 0,
		hidden = function() return not (#logins:get().logins > 0 or (logins:get().signup or 0) > 0 or waiting()) end,
		K.iconButton { icon = "key-round", size = size, glyph = glyph, rounded = rounded, round = round, tip = "Passwords",
			run = function() if not waiting() then listing:set(not listing:peek()) end end } }
end

return L
