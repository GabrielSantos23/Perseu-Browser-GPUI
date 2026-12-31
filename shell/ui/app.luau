--!nocheck
-- The zgx shell (docs/zgx-migration-plan.md): ask-browser's interface (tokens, kit, menus, sidebar, bar: copied from
-- it as they are) around the page's card. model.luau binds it to the host (src/zgx_host.rs): the tabs, spaces and
-- settings are the profile's, and CEF's page sits on the card, where the host puts it (`card_left`, `sidebar_cover`).
local Tk = require("./tokens")
local M = require("./model")
local K = require("./kit")
-- Loaded here, outside any computation: the sidebar and the strip read it from theirs, which would own its timers.
require("./split")
-- First: loaded from inside a computed of the bar or the sidebar, its own would go with that one's next turn.
local CH = require("./chat")
local B = require("./bar")
local SB = require("./sidebar")
local St = require("./strip")
local NT = require("./newtab")
local BM = require("./bookmarks")
local CM = require("./command")
local c, S, R, t = Tk.c, Tk.size, Tk.radius, Tk.t

local page = ui.shared("page", { url = "", title = "", loading = false, back = false, forward = false })
local presses = ui.shared("page_press", 0)
local permission = ui.shared("permission", { ticket = 0, origin = "", what = "", devices = {} })
local toast = ui.shared("toast", { n = 0, text = "" })
local page_key = ui.shared("page_key", { n = 0, keys = "" })

Tk.setTextScale(({ 0.92, 1, 1.08, 1.16 })[M.peek("text_size")] or 1)
M.applyTheme(true)

-- The room around the page's card: none as the window fills the screen (F11).
local function gutter(): number return if M.filling() then 0 else S.gutter end
-- Where the page sits (insets left, top, right), by layout: beside the sidebar's room, under the strip and the
-- docked bar, under the nested bar. A layout change moves it over 420 ms (relayout.rs MOVE_MS); otherwise it follows
-- at once (the sidebar's room has its own easing).
-- Settings › Appearance › Hide the top bar (Tabs on top, Compact, and the sidebar's bar "In page"): the bar goes
-- and the page takes its room; resting at the window's top slides it back over the page, as the hidden sidebar.
local function topHidden(): boolean
	local p = M.get("placement")
	return (M.get("auto_hide_top") == true or M.filling()) and (p == "docked" or p == "compact" or M.nested())
end
local topPeek = ui.state("top_peek", false)
local topPinned = M.topPinned
local topY = ui.state("top_y", -200)
-- The hidden bar's height: the strip, the bar, the bookmarks bar under them.
local function topHeight(): number
	local p, marks = M.get("placement"), if BM.shown() then S.bar else 0
	if p == "docked" then
		local tb = M.activeTab()
		return 36 + (if tb and tb.kind == "web" then S.bar + 1 else 0) + marks
	elseif p == "compact" then return 36 + marks end
	return S.gutter + S.bar + 1 + marks
end
ui.effect(function()
	local shown = topHidden() and topPeek:get()
	anime.animate(topY, { value = if shown then 0 else -(topHeight() + 24), duration = if shown then 240 else 200, ease = Tk.ease.out })
end)
local topTimer: any = nil
local function peekTop(on: boolean, ms: number)
	if topTimer then topTimer() topTimer = nil end
	topTimer = ui.after(ms, function()
		topTimer = nil
		-- A menu open from the bar keeps it out.
		if not on and B.pop:peek() ~= "" then peekTop(false, 400) return end
		topPeek:set((on or topPinned()) and topHidden())
	end)
end
-- Settings › Show it on a new tab: the hidden bar stays out over a new tab, and goes when the tab becomes a page.
local wasPinned = false
ui.effect(function()
	local pinned = topPinned()
	if pinned then peekTop(true, 0) elseif wasPinned then peekTop(false, 0) end
	wasPinned = pinned
end)
-- The window's top over a page or Windows' resize band, which the strip below never hears (the host watches it).
local topHover = ui.shared("top_hover", false)
ui.effect(function()
	if topHover:get() then peekTop(true, 70) elseif not topPeek:peek() then peekTop(false, 0) end
end)
-- The page's window keeps off the bar while it shows over the page.
ui.effect(function()
	local h = if topHidden() then topHeight() + topY:get() else 0
	ui.invoke("top_cover", math.max(h, 0))
end)

-- The sidebar holding the bar, on the left: Windows' buttons alone at the window's top right, hidden until the
-- pointer rests at that corner (a popup, so they show over the page).
local function onNewTab(): boolean
	local tb = M.activeTab()
	return tb == nil or tb.kind == "newtab"
end
-- The window's buttons wait in the corner, shown on hover, where no bar has them: beside a left sidebar, and over a
-- new tab, which has no bar (the Ask reference).
local function cornerCaps(): boolean
	if M.filling() then return false end
	if M.get("placement") ~= "sidebar" then return false end
	return if M.nested() then onNewTab() else not M.right()
end
local capsOpen = ui.state("caps_open", false)
local capsA = ui.state("caps_a", 0)
local capsTimer: any = nil
local function peekCaps(on: boolean, ms: number)
	if capsTimer then capsTimer() capsTimer = nil end
	capsTimer = ui.after(ms, function()
		capsTimer = nil
		if on and not capsOpen:peek() then capsA:set(0) anime.animate(capsA, { value = 1, duration = Tk.motion.medium, ease = Tk.ease.out }) end
		capsOpen:set(on and cornerCaps())
	end)
end
local corner = ui.popover {
	open = capsOpen, autofocus = false, label = "Window",
	anchor = ui.div { absolute = true, right = 0, top = 0, w = 1, h = 1, pointer_events = false },
	placement = { side = "bottom", align = "end", offset = 0 },
	-- Its own width: a popup is wider than three buttons otherwise.
	w = 3 * S.control_w + 6, p = 0, bg = c("raised"), border = 1, border_color = c("line"), rounded = 10, corner_curve = "continuous", shadow = K.SHADOW_RAISED,
	opacity = capsA,
	build = function()
		return K.row { p = 2, gap = 0, on_hover = function(inside: boolean) peekCaps(inside, if inside then 0 else 500) end,
			B.captions(28, 8) }
	end,
}

-- Close reaches the window's top right corner: where its button stands off the corner (the nested bar's inside the
-- card, the corner popup's inside its edge), the strips between them and the corner are Close too, lit as it is.
-- The strip's buttons already sit in the corner. A window not filling the screen resizes from that corner instead.
local function closeCorner(): boolean
	if cornerCaps() then return capsOpen:get() end
	if not M.nested() or (M.right() and SB.room:get() > S.gutter + 0.5) then return false end
	-- The assistant's panel has that corner.
	if not M.right() and CH.room:get() > 1 and not topHidden() then return false end
	return not topHidden() or topPeek:get()
end
local function closeStrip(w: number, h: number): any
	return K.div { absolute = true, right = 0, top = 0, w = w, h = h, z = 7, label = "Close",
		on_hover = function(inside: boolean)
			B.closeHot:set(inside)
			-- What it covers stays out while the pointer is here.
			if cornerCaps() then peekCaps(inside, if inside then 0 else 500) elseif topHidden() then peekTop(inside, if inside then 0 else 400) end
		end,
		on_click = function() K.clearHover() M.closeWindow() end }
end

local insets = ui.computed(function()
	local g, p = gutter(), M.get("placement")
	local l, top, r = g, g, g
	-- The bookmarks bar, when it shows, under the bar (in the card) or over the card.
	local marks = if BM.shown() and not M.filling() then S.bar else 0
	if p == "docked" then
		local tb = M.activeTab()
		top = (if tb and tb.kind == "web" then 36 + S.bar + 1 else 36) + marks
	elseif p == "compact" then
		top = 36 + marks
	else
		local room = math.max(SB.room:get(), g)
		if M.right() then r = room else l = room end
		top = (if M.nested() then g + S.bar + 1 else g) + marks
	end
	-- Something heads the page inside the card (the docked or nested bar, the bookmarks bar under it): the page's
	-- top corners stay square under it, only the card's own are round.
	local headed = p == "docked" or (p ~= "compact" and M.nested())
	if topHidden() then top, headed = g, false end
	-- The assistant's panel (ui/chat.luau), on the side the sidebar isn't.
	if M.right() then l += CH.room:get() else r += CH.room:get() end
	return { l, top, r, headed }
end)
local cl, ct, cr = ui.state("card_l", 0), ui.state("card_t", 0), ui.state("card_r", 0)
-- Where the page starts in the window, for what's drawn over a spot in it (ui/codes.luau).
M.pageAt = { cl, ct }
local moved, moving = 0, false
ui.effect(function()
	local i = insets:get()
	local n = M.relayout:get()
	if n ~= moved then
		moved, moving = n, true
		ui.after(420, function() moving = false end)
	end
	if moving then
		for k, st in { cl, ct, cr } do anime.animate(st, { value = i[k], duration = 420, ease = Tk.ease.move }) end
	else
		cl:set(i[1]) ct:set(i[2]) cr:set(i[3])
	end
end)
ui.effect(function()
	ui.invoke("card", `{cl:get()},{ct:get()},{cr:get()},{if insets:get()[4] then 0 else 1}`)
end)
ui.effect(function()
	local over = M.collapsed() and not M.horizontal() and (SB.peeking:get() or SB.x:get() > -SB.width:peek())
	if not over then ui.invoke("sidebar_cover", "") return end
	local w = SB.width:get() + 12
	local x = if M.right() then ui.window.size:get().width - SB.x:get() - w else SB.x:get()
	ui.invoke("sidebar_cover", `{x},{SB.y:get()},{w}`)
end)
-- While one of these is open the page isn't given the keyboard back (zgx_host.rs `hand_back`), so Escape closes it.
ui.effect(function()
	pcall(ui.invoke, "panel_open", B.pop:get() ~= "" or CM.isOpen:get() or require("./boost").isOpen:get() or require("./feedback").isOpen:get())
end)
-- One closed by Escape, which zgx doesn't say: its button opens it again at the first click.
local panelGone = ui.shared("panel_gone", 0)
ui.effect(function()
	if panelGone:get() > 0 then B.pop:set("") end
end)
-- A press in the page closes the shell's popups: zgx never hears it.
ui.effect(function()
	if presses:get() > 0 then B.pop:set("") K.closeMenus() CM.isOpen:set(false) end
end)
-- Another window in front closes them too, without a word: their states are told, or the next press only closes again.
ui.effect(function()
	if not ui.window.active:get() then ui.after(0, function() B.pop:set("") K.closeMenus() end) end
end)
ui.effect(function()
	local t = toast:get()
	-- A link opened behind (the host's note) shows at the top right, by the tabs it went to.
	if t.n > 0 then M.toast(t.text, nil, if t.text == "Link opened in a new tab" then "top" else nil) end
end)

local noted = ui.shared("page_note", { n = 0, what = "" })
ui.effect(function()
	local n = noted:get()
	if n.n > 0 then ui.after(0, function() M.noted(n.what) end) end
end)
-- Once a page is in: its language and whether it's an article, for the buttons beside the address.
local looked = ui.computed(function()
	local pg, want = M.page:get(), (if M.pref("translate") == "1" then "lang " else "") .. (if M.pref("reader_button") == "1" then "article" else "")
	return if pg.loading or want == "" or not pg.url:find("^https?:") then "" else `{M.active:get()} {pg.url}\n{want}`
end)
ui.effect(function()
	local at = looked:get()
	-- A site that changes its content in place says the new address first.
	if at ~= "" then ui.after(400, function() if looked:peek() == at then ui.invoke("page_look", at:match("\n(.*)$")) end end) end
end)
local zoomed = ui.shared("zoomed", { n = 0 })
ui.effect(function()
	local z = zoomed:get()
	if z.n > 0 then M.zoomed(z.percent, z.changed) end
end)

-- The notice (M.toast): a popup, so it shows over the page, hung from the window's bottom middle.
-- The pill's window takes its size as it opens: a new text while it shows closes it for a frame, so it opens again
-- as wide as the new one (a short toast, then a long one, stayed short and cut the long one).
local noticeReopen = ui.state("notice_reopen", false)
local noticeShown = ""
ui.effect(function()
	local n = M.notice:get()
	local text = if n.text == "" then "" else (n.widest or n.text) .. "|" .. (n.action or "")
	if text ~= "" and noticeShown ~= "" and text ~= noticeShown then
		noticeReopen:set(true)
		ui.after(0, function() noticeReopen:set(false) end)
	end
	noticeShown = text
end)
local noticeOpen = ui.computed(function() return M.notice:get().text ~= "" and M.notice:get().corner ~= "top" and not noticeReopen:get() end)
local cornerOpen = ui.computed(function() return M.notice:get().text ~= "" and M.notice:get().corner == "top" and not noticeReopen:get() end)
-- A popover that takes no focus and lets presses through (`at_caret`): a popup, so it shows over the page (an
-- in-window layer stayed under the page's window), from a point at the window's bottom centre.
-- The pill's width is its text's, measured: left to zgx, a long toast's window came out a third short and cut it.
local function noticeW(): number
	local n = M.notice:get()
	local size = Tk.TYPE.label * Tk.textScaleNow()
	local function wide(s: string): number return ui.measure_text(require("./l10n").now(s), { size = size, weight = 500, font = "Geist" }).w end
	local icon = if n.icon == "" then 0 else 14 + 8
	-- With a button: the gaps around the spacer, its sides, and the pill's end closer to it.
	return math.ceil(wide(n.widest or n.text) + (if n.action then 16 + wide(n.action) + 20 - 10 else 0)) + 12 + 14 + icon + 2
end
local function noticeAt(open: any, anchor: any, placement: any): any
	return ui.popover {
	open = open, at_caret = true, autofocus = false, label = "Notice",
	anchor = anchor,
	placement = placement,
	-- The pill is the popup itself: a popup's window can come out wider than its text (Windows draws its outline).
	w = noticeW,
	-- Its own shadow: without one Windows rounds the popup itself, at 8, and its corners showed past the pill's 16.
	p = 0, bg = c("elevated"), border = 1, border_color = c("line"), corner_curve = "continuous", shadow = K.SHADOW_RAISED, rounded = 16,
	build = function()
		local action = M.notice:peek().action
		return K.row { h = 32, pl = 12, pr = if action then 4 else 14, gap = 8, items = "center", justify = if action then "start" else "center", shrink = 0,
			K.icon(function() return if M.notice:get().icon ~= nil then M.notice:get().icon else "check" end, 14, c("text_secondary"),
				{ hidden = function() return M.notice:get().icon == "" end }),
			ui.text { require("./l10n").wrap(function() return M.notice:get().text end), text_size = t("label"), weight = 500, color = c("text"),
				wrap = false, shrink = 0 },
			action and K.div { grow = 1 } or nil,
			action and K.button { h = 24, px = 10, rounded = 12, items = "center", shrink = 0, label = action, bg = c("selected"), color = c("text"),
				hover = { bg = c("active") },
				on_click = function()
					local run = M.noticeRun
					M.hint(nil)
					if run then run() end
				end,
				ui.text { require("./l10n").wrap(action), text_size = t("label"), weight = 500, color = "currentColor" } } or nil }
	end,
	}
end
local notice = noticeAt(noticeOpen, ui.div { absolute = true, left = "50%", bottom = 64, w = 1, h = 1, pointer_events = false },
	{ side = "top", align = "center", offset = 0 })
-- The top right one, under the window's buttons.
local cornerNotice = noticeAt(cornerOpen, ui.div { absolute = true, right = 14, top = 50, w = 1, h = 1, pointer_events = false },
	{ side = "bottom", align = "end", offset = 0 })

-- The screen taken (F11, a video's button): how to leave it, at the top, as Chrome's, for as long as it takes to read.
local fullKey = ui.state("fullscreen_key", "")
local fullTimer: any = nil
ui.effect(function()
	local what = M.fullscreen:get()
	if fullTimer then fullTimer() fullTimer = nil end
	-- F11's command can have other keys, or none (Settings › Keyboard shortcuts).
	local key = if what == "page" then "esc" elseif what == "window" then M.keysOf("fullscreen")[1] or "" else ""
	fullKey:set("")
	if key == "" then return end
	-- Once the window has its new size: changing it closes every popup.
	fullTimer = ui.after(300, function()
		fullKey:set(key)
		fullTimer = ui.after(5000, function() fullTimer = nil fullKey:set("") end)
	end)
end)
-- Its width is measured, as `noticeW`: left to zgx, a longer language's was cut.
local function fullW(): number
	local function wide(s: string, size: number): number return ui.measure_text(s, { size = size * Tk.textScaleNow(), weight = 500, font = "Geist" }).w end
	local caps = 0
	for part in fullKey:get():gmatch("[^+]+") do caps += math.max(22, wide(part:upper(), Tk.TYPE.small) + 12) + 4 end
	return math.ceil(wide(require("./l10n").now("To exit full screen, press"), Tk.TYPE.title) + 10 + caps - 4) + 2 * 16 + 4
end
local fullNotice = ui.popover {
	open = ui.computed(function() return fullKey:get() ~= "" end), at_caret = true, autofocus = false, label = "Full screen",
	anchor = ui.div { absolute = true, left = "50%", top = 24, w = 1, h = 1, pointer_events = false },
	placement = { side = "bottom", align = "center", offset = 0 },
	w = fullW, p = 0, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_RAISED, rounded = 22,
	build = function()
		return K.row { w_full = true, h = 44, px = 16, gap = 10, items = "center", justify = "center", shrink = 0, live = "polite",
			ui.text { require("./l10n").wrap("To exit full screen, press"), text_size = t("title"), weight = 500, color = c("text"), wrap = false, shrink = 0 },
			K.keycaps(fullKey:peek(), c("text")) }
	end,
}

-- The address of the link under the pointer, at the page's bottom left, as Chrome's; at the right while a notice, the
-- assistant's pill or the pointer itself is where it would sit.
local hoverLink = ui.shared("hover_link", { url = "", low = -1 })
local linkShown = ui.state("hover_link_shown", "")
local linkTimer: any = nil
ui.effect(function()
	local url = hoverLink:get().url or ""
	if linkTimer then linkTimer() end
	-- A pause before it goes: from one link to the next it stays.
	linkTimer = ui.after(if url == "" then 160 else 60, function() linkTimer = nil linkShown:set(url) end)
end)
local function linkParts(): (string, string)
	local url = linkShown:get()
	local host, rest = url:match("^https?://([^/?#]+)(.*)$")
	if not host then return "", url end
	return (host:gsub("^.*@", ""):gsub("^www%.", "")), if rest == "/" then "" else rest
end
local function linkRoom(): number return math.floor(math.clamp((ui.window.size:get().width - cl:get() - cr:get()) * 0.6, 160, 640)) end
local function linkW(): number
	local host, rest = linkParts()
	local size = Tk.TYPE.label * Tk.textScaleNow()
	return math.min(linkRoom(), math.ceil(ui.measure_text(host, { size = size, weight = 600, font = "Geist" }).w + ui.measure_text(rest, { size = size, font = "Geist" }).w) + 9 + 14 + 7 + 12 + 4)
end
local function linkRight(): boolean
	local to, low, middle = cl:get() + 6 + linkW(), hoverLink:get().low or -1, ui.window.size:get().width / 2
	if low >= 0 and low < to + 24 then return true end
	if noticeOpen:get() and middle - noticeW() / 2 < to + 8 then return true end
	return CH.using:get() ~= nil and (cl:get() + ui.window.size:get().width - cr:get()) / 2 - 186 < to + 8
end
local linkPill = ui.popover {
	open = ui.computed(function() return linkShown:get() ~= "" end), at_caret = true, autofocus = false, label = "Link address",
	anchor = ui.div { absolute = true, bottom = S.gutter + 6, w = 1, h = 1, pointer_events = false,
		left = function() return if linkRight() then ui.window.size:get().width - cr:get() - 6 - linkW() else cl:get() + 6 end },
	placement = { side = "top", align = "start", offset = 0 }, w = linkW,
	p = 0, bg = c("elevated"), border = 1, border_color = c("line"), rounded = 13, corner_curve = "continuous", shadow = K.SHADOW_RAISED,
	build = function()
		return K.row { w_full = true, h = 26, pl = 9, pr = 11, gap = 7, items = "center",
			ui.show(function() return hoverLink:get().icon == true end, ui.image { src = "host:favlink", w = 14, h = 14, shrink = 0 }, K.icon("globe", 14, c("text_tertiary"))),
			K.row { grow = 1, min_w = 0, gap = 0, items = "center", overflow = "hidden",
				ui.text { function() return (linkParts()) end, literal = true, text_size = t("label"), weight = 600, color = c("text"), wrap = false, shrink = 0 },
				ui.text { function() local _, rest = linkParts() return rest end, literal = true, text_size = t("label"), color = c("text_tertiary"), truncate = true, shrink = 1, min_w = 0 } } }
	end,
}

-- An update found and staged: a toast at the window's bottom right says it installs on quit, with Restart to take it
-- now (the person's reference: one row, the icon, two lines, the button).
local update = ui.shared("update", { ready = "" })
-- With the sidebar out, its own pill says it (ui/sidebar.luau `updatePill`).
local updateOpen = ui.computed(function() return (update:get().ready or "") ~= "" and M.collapsed() end)
local updateToast = ui.popover {
	-- Not modal (`at_caret`, as the notice): a plain popover held the whole window's presses, the page's too.
	open = updateOpen, at_caret = true, autofocus = false, label = "Update ready",
	anchor = ui.div { absolute = true, right = 20, bottom = 20, w = 1, h = 1, pointer_events = false },
	placement = { side = "top", align = "end", offset = 0 },
	w = 360, pl = 14, pr = 10, py = 10, rounded = R.xl, bg = c("elevated"), border = 1, border_color = c("line"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
	build = function()
		local L = require("./l10n")
		return K.row { w_full = true, gap = 10, items = "center",
			K.icon("circle-arrow-down", 16, c("text_secondary")),
			K.column { grow = 1, min_w = 0, gap = 2,
				K.text(L.wrap(function() return L.f("Perseus {} is ready", update:get().ready or "") end), "label", c("text"), { weight = 600 }),
				K.text("It installs when you quit.", "small", c("text_secondary"), { wrap = true, w_full = true }) },
			K.button { h = 30, px = 12, rounded = R.control, items = "center", shrink = 0, label = "Restart", bg = c("selected"), color = c("text"),
				hover = { bg = c("active") }, 
				on_click = function() ui.invoke("update_restart") end,
				ui.text { L.wrap("Restart"), text_size = t("label"), weight = 500, color = "currentColor" } } }
	end,
}

-- A setting that takes a restart changed (Settings › Protected video › Hardware DRM, read as WebView2 starts:
-- src/drm.rs `prepare`): the update's toast, with Restart. Changed back, it goes; the update's own comes first.
local hardwareAtStart = M.pref("drm_hardware")
local restartOpen = ui.computed(function() return M.pref("drm_hardware") ~= hardwareAtStart and not updateOpen:get() end)
local restartToast = ui.popover {
	open = restartOpen, at_caret = true, autofocus = false, label = "Restart to apply",
	anchor = ui.div { absolute = true, right = 20, bottom = 20, w = 1, h = 1, pointer_events = false },
	placement = { side = "top", align = "end", offset = 0 },
	w = 360, pl = 14, pr = 10, py = 10, rounded = R.xl, bg = c("elevated"), border = 1, border_color = c("line"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
	build = function()
		local L = require("./l10n")
		return K.row { w_full = true, gap = 10, items = "center",
			K.icon("rotate-cw", 16, c("text_secondary")),
			K.column { grow = 1, min_w = 0, gap = 2,
				K.text("Restart to apply", "label", c("text"), { weight = 600 }),
				K.text("Hardware DRM changes when Perseus starts again.", "small", c("text_secondary"), { wrap = true, w_full = true }) },
			K.button { h = 30, px = 12, rounded = R.control, items = "center", shrink = 0, label = "Restart", bg = c("selected"), color = c("text"),
				hover = { bg = c("active") }, 
				on_click = function() ui.invoke("restart") end,
				ui.text { L.wrap("Restart"), text_size = t("label"), weight = 500, color = "currentColor" } } }
	end,
}

-- The last run stopped without closing (src/store.rs `run_started`): said once, at the page's bottom middle, until
-- it's closed. Report starts a bug report with what is known of it.
local lastRun = ui.shared("last_run", { stopped = false, place = "" })
local stoppedOpen = ui.state("stopped_open", false)
local stoppedLeft = lastRun:peek().stopped and M.pref("onboarded") == "1"
local function sayStopped() if stoppedLeft then stoppedOpen:set(true) end end
local function stoppedDone() stoppedLeft = false stoppedOpen:set(false) end
ui.after(1500, sayStopped)
-- zgx closes every popover as another app comes in front: back here, it shows again until its own buttons close it.
ui.effect(function() if ui.window.active:get() then ui.after(300, sayStopped) end end)
local stoppedToast = ui.popover {
	open = stoppedOpen, at_caret = true, autofocus = false, label = "Perseus didn't close normally",
	anchor = ui.div { absolute = true, bottom = 28, w = 1, h = 1, pointer_events = false,
		left = function() return (cl:get() + ui.window.size:get().width - cr:get()) / 2 end },
	placement = { side = "top", align = "center", offset = 0 },
	w = 360, pl = 16, pr = 12, pt = 12, pb = 12, rounded = R.xl, bg = c("elevated"), border = 1, border_color = c("line"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
	build = function()
		return K.row { w_full = true, gap = 10, items = "start",
			K.icon("circle-alert", 16, c("error"), { mt = 1 }),
			K.column { grow = 1, min_w = 0, gap = 4, items = "start",
				K.text("Perseus didn't close normally last time", "label", c("text"), { weight = 600, wrap = true, w_full = true }),
				K.text("It stopped suddenly: it may have crashed, been closed by another app, or the computer turned off.", "small", c("text_secondary"), { wrap = true, w_full = true }),
				K.button { h = 28, px = 12, mt = 6, rounded = R.control, items = "center", shrink = 0, label = "Report", bg = c("selected"), color = c("text"),
					hover = { bg = c("active") },
					on_click = function()
						stoppedDone()
						local place = lastRun:peek().place
						M.feedback("bug", require("./l10n").now("Perseus stopped suddenly last time.") .. (if place ~= "" then ` ({place})` else "") .. "\n")
					end,
					ui.text { require("./l10n").wrap("Report"), text_size = t("label"), weight = 500, color = "currentColor" } } },
			K.iconButton { icon = "x", size = 24, glyph = 14, tip = "Close", run = stoppedDone } }
	end,
}

-- A site's ask, under the sidebar's address as a browser's bubble: a zgx popup, so it shows over the page.
local asking = ui.computed(function() return permission:get().ticket ~= 0 end)
local function site(origin: string): string
	return (origin:gsub("^%a+://", ""):gsub("/.*$", ""))
end
-- What's asked, as a glyph for its tile.
local function askIcon(what: string): string
	for _, k in { { "open ", "external-link" }, { "camera", "camera" }, { "microphone", "mic" }, { "location", "map-pin" }, { "notifications", "bell" },
		{ "clipboard", "clipboard" }, { "download", "arrow-down-to-line" }, { "pointer", "mouse-pointer" }, { "windows", "app-window" },
		{ "connect to a device", "keyboard" } } do
		if what:find(k[1], 1, true) then return k[2] end
	end
	return "shield"
end
local function askButton(label: string, primary: boolean, run: () -> ()): any
	return ui.button { h = 26, px = 12, rounded = 13, label = label, 
		bg = if primary then c("ink") else c("raised"), color = if primary then c("on_ink") else c("text"),
		hover = { bg = if primary then c("ink_hover") else c("selected") }, on_click = run,
		ui.text { require("./l10n").wrap(label), text_size = Tk.t("label"), weight = 600, color = "currentColor" } }
end
-- What sites may reach (src/devices.rs), as a pick changes it: Settings' list follows.
local deviceSites = ui.shared("device_sites", "")
ui.effect(function()
	local list = deviceSites:get()
	if list ~= "" then M.setPref("device_sites", list) end
end)
-- The sites with a permission decided (src/permits.rs), the same way.
local permissionSites = ui.shared("permission_sites", "")
ui.effect(function()
	local list = permissionSites:get()
	if list ~= "" then M.setPref("permission_sites", list) end
end)
-- An ask for a device (src/devices.rs): those that fit, to press the one it gets.
local choosing = ui.computed(function() return permission:get().what == "connect to a device" end)
local function deviceList(): any
	local devices = permission:get().devices or {}
	if #devices == 0 then
		return ui.text { require("./l10n").wrap("No device that fits was found. Plug it in and connect again."), text_size = Tk.t("small"), color = c("text_secondary"), wrap = true }
	end
	local rows = {}
	for i, name in devices do
		table.insert(rows, ui.button { w_full = true, h = 30, px = 10, rounded = 8, items = "center", shrink = 0, label = name, 
			bg = c("raised"), color = c("text"), hover = { bg = c("selected") }, on_click = function() ui.invoke("permission_device", i - 1) end,
			ui.text { name, literal = true, grow = 1, min_w = 0, truncate = true, text_size = Tk.t("label"), weight = 500, color = "currentColor" } })
	end
	return ui.scroll { w_full = true, h = math.min(#devices * 34 - 4, 200), ui.column { w_full = true, gap = 4, table.unpack(rows) } }
end
-- The site, what it asks under it, its glyph in a tile; Block and Allow at the end.
local bubble = ui.menu {
	open = asking, anchor = ui.div { absolute = true, left = 12, top = 76, w = 1, h = 1 },
	placement = { side = "bottom", align = "start", offset = 4 },
	w = 264, p = 10, gap = 10, rounded = 14, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_RAISED,
	ui.row { gap = 10, items = "center",
		ui.div { w = 30, h = 30, rounded = 9, shrink = 0, items = "center", justify = "center", bg = c("raised"),
			K.icon(function() return askIcon(permission:get().what) end, 15, c("text_secondary")) },
		ui.column { grow = 1, min_w = 0, gap = 1,
			ui.text { function() return site(permission:get().origin) end, literal = true, text_size = Tk.t("body"), weight = 600,
				color = c("text"), truncate = true },
			ui.text { require("./l10n").wrap(function()
				-- Another app's link (src/apps.rs): the app's name is in it.
				local what = permission:get().what
				local app = what:match("^open (.+)$")
				return if app then require("./l10n").f("Wants to open {}", app) else "Wants to " .. what
			end),
				text_size = Tk.t("small"), color = c("text_secondary"), wrap = true } } },
	ui.show(choosing, deviceList),
	ui.row { gap = 6, justify = "end",
		ui.show(choosing, function() return askButton("Cancel", false, function() ui.invoke("permission_block") end) end,
			function() return ui.row { gap = 6,
				askButton("Block", false, function() ui.invoke("permission_block") end),
				askButton("Allow", true, function() ui.invoke("permission_allow") end) } end) },
}

-- `--permission`: a site's ask 3 s in, to look at.
if table.find(ui.args or {}, "--permission") then
	ui.after(3000, function() permission:set({ ticket = 1, origin = "https://gemini.google.com", what = "show notifications" }) end)
end

-- The shell's keys (egui's `key_act`): zgx serves them while our window has the keyboard, the host forwards those
-- pressed in a page (`page_key`).
local function address()
	if B.fieldKey == "sb" and M.collapsed() then SB.peeking:set(true) end
	B.openOmni(B.fieldKey)
end
-- What each command of Settings › Keyboard shortcuts does (model.luau's M.SHORTCUTS names them and their keys).
local RUN = {
	-- Settings › Keyboard shortcuts › Ctrl+T opens: a new tab, or the command menu (what's picked opens in a new tab).
	new_tab = function() if M.pref("ctrl_t") == "command" then CM.open(true) else M.newTab() end end,
	close_tab = function() M.close(M.active:peek()) end,
	reopen_tab = function() M.reopen() end,
	-- Ctrl+Tab goes: through the recently used, with their pictures (the switcher), or along the tabs.
	next_tab = function() if M.pref("ctrl_tab") == "order" then ui.invoke("tab_cycle", false) else require("./switcher").step(false) end end,
	prev_tab = function() if M.pref("ctrl_tab") == "order" then ui.invoke("tab_cycle", true) else require("./switcher").step(true) end end,
	reload = M.reload,
	bookmark = BM.toggle,
	copy_link = function()
		local t = M.activeTab()
		if t and t.url ~= "" then ui.clipboard.write(t.url) M.toast("Link copied", nil, "top") end
	end,
	mute_tab = function() local t = M.activeTab() if t then M.mute(t.id) end end,
	duplicate_tab = function() local t = M.activeTab() if t then M.duplicate(t.id) end end,
	pin_tab = function() local t = M.activeTab() if t then M.pin(t.id, not t.pinned) end end,
	close_others = function() local t = M.activeTab() if t then M.closeWhere(t.id, "others") end end,
	overview = function() require("./overview").toggle() end,
	bookmarks_bar = function() BM.setMode(if BM.mode:peek() == "always" or (BM.mode:peek() == "" and BM.shown()) then "never" else "always") end,
	find = function() require("./find").toggle() end,
	zoom_in = function() ui.invoke("page_zoom", 1) end,
	zoom_out = function() ui.invoke("page_zoom", -1) end,
	zoom_reset = function() ui.invoke("page_zoom", 0) end,
	print = function() ui.invoke("page_print") end,
	source = function() ui.invoke("page_source") end,
	reader = function() M.reader() end,
	listen = function() M.reader(true) end,
	capture = M.captureWhole,
	translate = M.translate,
	highlights = function() M.openOwn("highlights") end,
	pick_color = function() require("./grab").pick() end,
	group_tabs = M.groupBySite,
	close_duplicates = M.closeDuplicates,
	ask_page = function() require("./ask").page() end,
	assistant = CH.toggle,
	assistant_new = CH.fresh,
	model_menu = CH.modelMenu,
	loadout_1 = function() CH.loadout(1) end,
	loadout_2 = function() CH.loadout(2) end,
	loadout_3 = function() CH.loadout(3) end,
	loadout_4 = function() CH.loadout(4) end,
	devtools = function() ui.invoke("page_devtools") end,
	fullscreen = function() ui.invoke("window_fullscreen") end,
	-- The tab's video in its own window, or back (ui.invoke "page_pip" with no point).
	pip = function() ui.invoke("page_pip", "") end,
	sidebar = function() M.flip("show_sidebar") end,
	-- Settings › Appearance › Search box: under the address (In the bar) or the command menu (Centred).
	address = address,
	command = CM.open,
	settings = function() M.openSettings() end,
	history = function() M.openOwn("history") end,
	downloads = function() ui.invoke("downloads_open") end,
	downloads_panel = function()
		-- Where its button is: in the hidden bar or sidebar, that comes out with it; with no button, the folder.
		for key, el in B.dlButtons do
			if el.mounted and (el.width or 0) > 0 then
				if key == "foot" then if M.collapsed() then SB.peeking:set(true) end elseif topHidden() then peekTop(true, 0) end
				B.toggle("downloads:" .. key)
				return
			end
		end
		ui.invoke("downloads_open")
	end,
	new_window = function() ui.invoke("window_new") end,
	private = function() ui.invoke("private_window") end,
	quit = M.askQuit,
}
-- Ctrl+1…9: the tabs, or the spaces (Settings › Keyboard shortcuts).
local function digit(n: number): () -> ()
	return function() if M.pref("ctrl_digits") == "spaces" then M.switchSpace(n) else ui.invoke("tab_nth", n) end end
end
-- The command `keys` runs now, if any.
local function KEYS(keys: string): (() -> ())?
	-- Only sent by a page the find bar looks in (web.rs `PageKeys`).
	if keys == "escape" then return require("./find").close end
	for _, sc in M.SHORTCUTS do
		for _, k in M.keysOf(sc[1]) do if k == keys then return RUN[sc[1]] end end
	end
	local n = tonumber(keys:match("^ctrl%+([1-9])$"))
	return if n then digit(n) else nil
end
-- The command menu runs them by name (command.luau).
function M.runCommand(id: string) local run = RUN[id] if run then run() end end
-- Each command run is counted by its name (telemetry.rs).
for id, run in RUN do RUN[id] = function(...) pcall(ui.invoke, "track", "command:" .. id) return run(...) end end
for _, sc in M.SHORTCUTS do
	for slot = 1, 3 do
		ui.command { id = sc[1] .. "#" .. slot, title = sc[2], menu = "Tabs", key = function() return M.keysOf(sc[1])[slot] end, run = RUN[sc[1]] }
	end
end
for n = 1, 9 do
	ui.command { id = "digit#" .. n, menu = "Tabs", key = "ctrl+" .. n, run = digit(n) }
end
-- Back and forward as the page's menu has them (in a page, web.rs `PageKeys`).
ui.command { id = "back", menu = "Tabs", key = "alt+left", run = function() ui.invoke("page_back") end }
ui.command { id = "forward", menu = "Tabs", key = "alt+right", run = function() ui.invoke("page_forward") end }
-- The host lets these through from a page too (web.rs SHELL_KEYS). (No host in ui tests.)
ui.effect(function()
	local all = {}
	for _, sc in M.SHORTCUTS do for _, k in M.keysOf(sc[1]) do table.insert(all, k) end end
	pcall(ui.invoke, "shell_keys", table.concat(all, " "))
end)
ui.effect(function()
	local k = page_key:get()
	-- Looked up and run outside the effect: what a key reads (the tabs, the settings, the keymap) mustn't make it run
	-- again, as any setting saved did (the last key from a page, Ctrl+S, toggled the sidebar on every change).
	if k.n > 0 then ui.after(0, function() local run = KEYS(k.keys) if run then run() end end) end
end)

-- Checks: `--layout <placement>[,<sidebar_bar>,<sidebar_side>]` starts in that layout; `--open-omni` opens the address's omnibox after 3 s, for a screenshot with no one at the keyboard.
do
	local args = ui.args or {}
	local at = table.find(args, "--layout")
	if at and args[at + 1] then
		local v = string.split(args[at + 1], ",")
		M.settings:set_key("placement", v[1])
		if v[2] then M.settings:set_key("sidebar_bar", v[2]) end
		if v[3] then M.settings:set_key("sidebar_side", v[3]) end
	end
end
if table.find(ui.args or {}, "--open-command") then ui.after(3000, CM.open) ui.after(4500, function() M.toast("Saved to bookmarks") end) end
if table.find(ui.args or {}, "--open-folder") then ui.after(3000, function() BM.addFolder() end) end
if table.find(ui.args or {}, "--open-archive") then ui.after(3000, M.archiveBelow) end
-- A notification's settings (ui/notifications.luau): what sites were let do, counted by the host.
local siteSettings = ui.shared("site_settings", 0)
ui.effect(function() if siteSettings:get() > 0 then ui.after(0, function() M.openSettings("privacy") end) end end)
if table.find(ui.args or {}, "--open-settings") then ui.after(1500, function() M.openSettings("general") end) end
if table.find(ui.args or {}, "--install-demo") then
	ui.after(3000, function() ui.shared("install", { stage = "" }):set({ stage = "asking", name = "uBlock Origin Lite", received = 0, total = 0,
		abilities = { "Read and change all your data on all websites", "Block content on any page" }, sites = {}, error = "", ready = true }) end)
end
if table.find(ui.args or {}, "--share") then ui.after(6000, function() ui.invoke("share", `{M.page:peek().url}\n{(M.activeTab() or {}).title or ""}`) end) end
if table.find(ui.args or {}, "--boost") then ui.after(5000, function() require("./boost").open((M.activeTab() or {}).host or "") end) end
if table.find(ui.args or {}, "--profile-new") then ui.after(5000, function() ui.invoke("profile_new") end) end
-- `--fly [x y [t]]`: a download starting, from that point over the page (where the pointer would be); held at `t`
-- (0 to 1) of its flight, to look at.
do
	local at = table.find(ui.args or {}, "--fly")
	if at then ui.after(3500, function() ui.shared("download_started", { n = 0 }):set({ n = 1, name = "report.pdf",
		x = tonumber(ui.args[at + 1]), y = tonumber(ui.args[at + 2]), hold = tonumber(ui.args[at + 3]) }) end) end
end
-- `--store <id>`: opens the extension's Web Store page, adds it once the page is in, and says yes when asked.
do
	local args = ui.args or {}
	local at = table.find(args, "--store")
	if at and args[at + 1] then
		local id = args[at + 1]
		ui.after(1500, function() ui.invoke("tab_open", "https://chromewebstore.google.com/detail/" .. id) end)
		ui.after(9000, function() ui.invoke("ext_install") end)
		local job = ui.shared("install", { stage = "" })
		ui.effect(function()
			local s = job:get().stage
			if s == "asking" then ui.after(1500, function() ui.invoke("install_answer", true) end) end
		end)
	end
end
do
	local args = ui.args or {}
	local at = table.find(args, "--settings")
	if at and args[at + 1] then ui.after(1500, function() M.openSettings(args[at + 1]) end) end
end
-- `--key <combo> [ms]`: a shell key pressed that far in (4 s; `ctrl+u`), to look at what it does.
do
	local at = table.find(ui.args or {}, "--key")
	if at and ui.args[at + 1] then
		ui.after(tonumber(ui.args[at + 2]) or 4000, function() local f = KEYS(ui.args[at + 1]) if f then f() end end)
	end
end
-- `--toasts`: a short toast, then a long one over it (the pill must grow to fit).
if table.find(ui.args or {}, "--toasts") then
	if (ui.args or {})[table.find(ui.args, "--toasts") + 1] ~= "long" then ui.after(2500, function() M.toast("Added") end) end
	ui.after(3200, function() M.toast("Bitwarden Password Manager is already added") end)
end
if table.find(ui.args or {}, "--open-caps") then ui.after(3000, function() peekCaps(true, 0) end) end
if table.find(ui.args or {}, "--history") then ui.after(2500, function() M.openOwn("history") end) end
if table.find(ui.args or {}, "--extensions") then ui.after(2500, function() M.openOwn("extensions") end) end
if table.find(ui.args or {}, "--feedback") then ui.after(2500, function() M.feedback() end) end
-- `--switcher`: Ctrl+Tab as if held (Ctrl isn't down, so it isn't watched: the row stays up).
if table.find(ui.args or {}, "--switcher") then
	ui.after(3000, function() local sw = require("./switcher") sw.unwatched = true sw.step(false) end)
end
-- `--login-offer`: Save password? as a sign-in on the tab in front would bring it (nothing is kept: the host has no offer).
if table.find(ui.args or {}, "--login-offer") then
	ui.after(3000, function()
		ui.shared("login_offer", {}):set({ n = 1, tab = M.active:peek(), site = "web.whatsapp.com", user = "", pass = "1234", update = false })
	end)
end
-- `--code-offer`: a found code under a spot in the page in front, as a code field's search would offer it.
if table.find(ui.args or {}, "--code-offer") then
	ui.after(3000, function()
		ui.shared("code_offer", {}):set({ tab = M.active:peek(), x = 280, y = 220, w = 240, h = 40, state = "found", title = "903 063",
			detail = "GitHub", head = "Code from Gmail · 40 s ago", host = "mail.google.com" })
	end)
end
-- `--ext-window`: the frame an extension's window would get (no page in it: nothing asked for one).
if table.find(ui.args or {}, "--ext-window") then
	ui.after(3000, function()
		ui.shared("ext_window", {}):set({ open = true, url = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html#/lock", x = 470, y = 90, w = 408, h = 456 })
	end)
end
-- `--player` / `--player-open`: the sidebar's player for what a page plays (the host plays nothing: it holds still).
if table.find(ui.args or {}, "--player") or table.find(ui.args or {}, "--player-open") or table.find(ui.args or {}, "--player-listen") then
	ui.after(3000, function()
		local P = require("./player")
		P.demo()
		if table.find(ui.args or {}, "--player-open") then P.demoOpen() end
		-- `--player-listen`: as Identify Song listens (nothing is recorded).
		if table.find(ui.args or {}, "--player-listen") then
			ui.after(2500, function() ui.shared("song", {}):set({ tab = M.active:peek(), state = "listening" }) end)
		end
	end)
end
-- `--ext-popup <id>`: that extension's popup, as its button would open it.
do
	local at = table.find(ui.args or {}, "--ext-popup")
	if at then ui.after(4000, function() B.openExt((ui.args or {})[at + 1]) end) end
end
if table.find(ui.args or {}, "--grab") then ui.after(5000, function() require("./grab").start() end) end
if table.find(ui.args or {}, "--open-tray") then ui.after(2500, function() require("./tray").open:set(true) end) end
do
	local at = table.find(ui.args or {}, "--relayout")
	if at then ui.after(4000, function() M.setPlacement("placement", ui.args[at + 1] or "docked") end) end
end
if table.find(ui.args or {}, "--swipe") then ui.after(3000, function() M.setTheme("theme", if M.peek("theme") == "light" then "dark" else "light") end) end
if table.find(ui.args or {}, "--open-appearance") then ui.after(1500, function() M.openSettings("appearance") end) end
if table.find(ui.args or {}, "--open-page-menu") then
	ui.after(3000, function() ui.shared("page_menu", { n = 0 }):set({ n = 1, link = "", src = "", selection = "GTA 6 - #62: O pior dia de trabalho", title = "", clean = "", x = 420, y = 220 }) end)
end
if table.find(ui.args or {}, "--new-tab") then ui.after(1500, function() M.newTab() end) end
if table.find(ui.args or {}, "--open-site") then ui.after(3000, function() B.toggle("sitemenu:sb") end) end
if table.find(ui.args or {}, "--open-omni") then ui.after(3000, function() B.openOmni("sb") end) end

-- The page's card: CEF's window sits on it, under the bar that heads it in some layouts.
local function card(head: any?): any
	return ui.column { grow = 1, w_full = true, rounded = function() return if M.filling() then 0 else R.sm end, bg = c("page"),
		border = function() return if M.filling() then 0 else 1 end, border_color = c("card_line"),
		overflow = "hidden", head, ui.div { grow = 1, w_full = true, relative = true,
			-- The page's right-click menu hangs from where it was pressed (ui/pagemenu.luau).
			require("./pagemenu").anchor(),
			-- Adding from the Chrome Web Store (ui/install.luau), under the address.
			require("./install").anchor(),
			-- Find in page (ui/find.luau), at the page's top right.
			require("./find").anchor(),
			-- A screenshot frozen over the page while an area is dragged out (ui/grab.luau).
			require("./grab").view(),
			-- A page coming back: its last picture in characters while it loads (ui/wake.luau).
			require("./wake").view(),
			-- A new tab has no page: its own (ui/newtab.luau) shows on the card.
			-- Settings is the shell's own page too (ui/settings.luau).
			ui.switch(function() local tb = M.activeTab() return if tb == nil then "newtab" else tb.kind end, {
				newtab = function() return NT.view() end,
				settings = function() return require("./settings").view() end,
				history = function() return require("./history").view() end,
				extensions = function() return require("./extpage").view() end,
				highlights = function() return require("./highlights").view() end,
				agent = function() return require("./agent").view() end,
				-- Split view's handle and ring (ui/split.luau).
				web = function() return require("./split").view() end }),
			-- A DRM site's page, shown by WebView2 rather than CEF (ui/edge.luau): after split view's drop zone, which
			-- would take its clicks (CEF's page is a window of its own, over all of it).
			require("./edge").view(),
			-- No page to show: it didn't load, or stopped working (ui/broken.luau).
			require("./broken").view() } }
end

-- Sidebar: the room the sidebar's layer draws over, the card beside it (the nested bar heading it "In page").
local beside = ui.row { w_full = true, h_full = true,
	direction = function() return if M.right() then "row_reverse" else "row" end,
	ui.div { w = SB.room, h_full = true, shrink = 0 },
	ui.column { grow = 1, h_full = true, py = gutter,
		pl = function() return if M.collapsed() or M.right() then gutter() else 0 end,
		pr = function() return if M.right() and not M.collapsed() then 0 else gutter() end,
		ui.switch(function() return if topHidden() then "hidden" elseif M.nested() then "nested" else "plain" end, {
			hidden = function() return card() end,
			nested = function() return card(ui.column { w_full = true, gap = 0,
				ui.show(function() return not onNewTab() end, B.attached(true)), BM.bar(true) }) end,
			plain = function() return ui.column { w_full = true, grow = 1, gap = 0, ui.show(function() return not M.filling() end, BM.bar(false)), card() } end }) },
	CH.panel(),
}
-- Tabs on top and Compact: the strip, then the card (headed by the docked bar in Tabs on top).
local on_top = ui.column { w_full = true, h_full = true,
	ui.switch(function() return if topHidden() then "hidden" else M.get("placement") end, {
		hidden = function() return ui.div { h = gutter, shrink = 0 } end,
		docked = function() return St.strip(false) end,
		compact = function() return St.strip(true) end }),
	ui.row { grow = 1, min_h = 0, w_full = true, pb = gutter, items = "stretch",
		ui.column { grow = 1, min_w = 0, h_full = true, px = gutter, ui.switch(function() return if topHidden() then "hidden" else M.get("placement") end, {
			hidden = function() return card() end,
			-- Tabs on top: the docked bar heads a page; a new tab has its own search, as egui's.
			docked = function()
				return card(ui.column { w_full = true, gap = 0,
					ui.show(function() local tb = M.activeTab() return tb ~= nil and tb.kind == "web" end, B.attached(false)),
					BM.bar(true) })
			end,
			compact = function() return ui.column { w_full = true, grow = 1, gap = 0, BM.bar(false), card() } end }) },
		CH.panel() },
}

-- A layout change brings the chrome back as relayout.rs does, once the card has moved (420 ms): the parts by where
-- they sit (M.revealed: sidebar rows downward, strip tabs along), the rest with the bars (40 ms in beside a sidebar,
-- 200 ms over a strip), each over about half a second.
local chrome = M.chrome
local revealing: any = nil
ui.effect(function()
	if M.relayout:get() == 0 then return end
	M.reveal:set(0)
	local p = M.peek("placement")
	local bars = if p == "compact" or p == "docked" then 200 else 40
	anime.animate(chrome, { value = 1, duration = 512, delay = 420 + bars, ease = Tk.ease.out })
	if revealing then revealing() end
	revealing = ui.after(420, function()
		-- `--relayout <placement> <ms>`: held that far in, to look at.
		local hold = table.find(ui.args or {}, "--relayout")
		if hold and tonumber((ui.args or {})[hold + 2]) then chrome:set(1) M.reveal:set(tonumber(ui.args[hold + 2])) return end
		anime.animate(M.reveal, { value = 4200, duration = 4200, ease = "linear" })
		revealing = ui.after(4200, function() revealing = nil M.reveal:set(-1) end)
	end)
end)

local main = ui.div { w_full = true, h_full = true, relative = true, on_mount = require("./swipe").root, on_pointer_move = require("./swipe").track,
	-- A press in the shell closes an extension's popup (before a click on its button opens it again).
	on_press = function() ui.invoke("ext_popup_close") end,
	ui.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, opacity = chrome,
		ui.show(M.horizontal, on_top, beside) },
	SB.layer(),
	SB.edge(),
	-- The hidden top bar: an edge strip at the window's top, and the bar sliding over the page.
	ui.show(topHidden, K.div { absolute = true, left = 0, right = 0, top = 0, h = 6, z = 5,
		on_hover = function(inside: boolean) if inside then peekTop(true, 70) end end }),
	-- The address hidden (the sidebar, the top bar or both): what a page loading shows, until the top bar slides in.
	B.loadingBar(function()
		return M.get("loading_bar") == true and (topHidden() or (M.collapsed() and not M.horizontal())) and not topPeek:get()
	end),
	ui.show(cornerCaps, K.div { absolute = true, right = 0, top = 0, w = 180, h = 8, z = 5,
		on_hover = function(inside: boolean) peekCaps(inside, if inside then 60 else 700) end }),
	corner,
	ui.show(topHidden, ui.column { absolute = true, left = 0, right = 0, top = 0, z = 6, gap = 0, y = topY, bg = c("window"),
		shadow = function() return if topPeek:get() then K.SHADOW_RAISED else {} end,
		on_hover = function(inside: boolean) peekTop(inside, if inside then 0 else 400) end,
		ui.switch(function() return if M.nested() then "nested" else M.get("placement") end, {
			nested = function() return ui.column { w_full = true, gap = 0, pt = S.gutter, px = S.gutter,
				pl = function() return math.max(SB.room:get(), S.gutter) end, B.attached(true), BM.bar(true) } end,
			docked = function() return ui.column { w_full = true, gap = 0, St.strip(false),
				ui.column { w_full = true, px = S.gutter, gap = 0, bg = c("page"),
					ui.show(function() local tb = M.activeTab() return M.topPinned() or (tb ~= nil and tb.kind == "web") end, B.attached(false)), BM.bar(true) } } end,
			compact = function() return ui.column { w_full = true, gap = 0, St.strip(true), BM.bar(false) } end,
			sidebar = function() return ui.div {} end }) }),
	-- After the hidden bar, which would take the pointer over them otherwise.
	ui.show(closeCorner, closeStrip(S.control_w, 10)),
	ui.show(closeCorner, closeStrip(10, 40)),
	bubble,
	notice,
	cornerNotice,
	fullNotice,
	linkPill,
	updateToast,
	restartToast,
	stoppedToast,
	-- What the assistant is using, with Stop, over the page's bottom.
	CH.pill(function() return (cl:get() + ui.window.size:get().width - cr:get()) / 2 end),
	CM.view,
	require("./dialog").view,
	require("./switcher").view,
	require("./feedback").view,
	require("./boost").view,
	require("./logins").view,
	require("./autofill").view,
	require("./codes").view,
	-- An extension's own window over the page (ui/extwin.luau).
	require("./extwin").view(),
	-- A new download's flight to its button (ui/flight.luau).
	require("./flight").view(),
	-- A theme change's wave, over everything (ui/swipe.luau).
	require("./swipe").view(),
}
-- The first run has the whole window (ui/onboarding.luau); the browser comes in once it's done.
local OB = require("./onboarding")
-- Settings › Appearance › Search box: once, a click on the address opens the command menu for everyone.
ui.after(0, function()
	if M.pref("omnibox_v2") ~= "1" then
		M.setPref("omnibox_style", "floating")
		M.setPref("omnibox_v2", "1")
	end
	-- Settings › Tabs › After closing a tab: once, the last used tab for everyone, whatever was saved.
	if M.pref("after_close_v2") ~= "1" then
		M.setPref("after_close", "recent")
		M.setPref("after_close_v2", "1")
	end
end)

-- Help improve Perseus (telemetry.rs), in a build that can send and outside private windows: the window has shown;
-- who set up before setup asked has anonymous usage switched on and is told so once, with Turn off beside it; on the
-- 14th day of use, one question, once.
do
	local tel = ui.shared("telemetry", { ready = false, survey = false }):peek()
	ui.after(0, function() pcall(ui.invoke, "telemetry_shown") end)
	if tel.ready then
		local D = require("./dialog")
		ui.after(20000, function()
			if M.pref("onboarded") == "1" and M.pref("telemetry_asked") ~= "1" then
				M.setPref("telemetry_asked", "1")
				M.setPref("telemetry_usage", "1")
				D.ask { icon = "shield", title = "Perseus now shares anonymous usage", confirm = "Turn off", cancel = "Keep on",
					text = "Which features get used and how fast Perseus runs, to make it better. Never the sites you visit or what you type. Change it any time in Settings › Privacy.",
					run = function() M.setPref("telemetry_usage", "0") end }
			elseif tel.survey then
				M.setPref("survey_done", "1")
				D.ask { icon = "message-square", title = "One question", confirm = "Send", value = "",
					text = "What's one thing Perseus should do better?",
					run = function(v) if (v:gsub("%s", "")) ~= "" then ui.invoke("feedback_send", "survey\n" .. v) M.toast("Thanks, it's sent", "check") end end }
			end
		end)
	end
end

-- Accounts are new (src/account.rs): once, to whoever already uses Perseus and isn't signed in, a word about them,
-- with the spam folder named, where the first codes often land (sent from a Gmail address).
ui.after(30000, function()
	local a = ui.shared("account", {}):peek()
	if M.pref("onboarded") ~= "1" or M.pref("account_news") == "1" or not a.configured or a.signed_in then return end
	local D = require("./dialog")
	if D.isOpen:peek() then return end
	M.setPref("account_news", "1")
	D.ask { icon = "circle-user", title = "Perseus now has accounts", confirm = "Sign in", cancel = "Not now",
		text = "Sign in to sync your history, bookmarks and extensions across computers. If the code doesn't arrive, check your spam folder.",
		run = function() M.openSettings("account") end }
end)

-- A tab dragged here from another window goes into this one, wherever it's let go.
local inbox = require("./tabdrag").inbox()
return ui.div { theme = Tk.OWN, w_full = true, h_full = true, bg = c("window"), relative = true, drop_when = inbox.drop_when, on_drop = inbox.on_drop,
	ui.show(function() return not OB.on:get() end, main),
	OB.view(),
	require("./dissolve").view(),
	-- Every tab at once (ui/overview.luau).
	require("./overview").view(),
	-- A screenshot marked up (ui/markup.luau).
	require("./markup").view(),
	-- Settings, a card over the window (ui/settings.luau), under a dialog it opens.
	require("./settings").modal(),
	-- A dialog's blurred window behind it (ui/dialog.luau), over the sidebar too.
	require("./dialog").backdrop,
	-- Settings › Performance › Show frame counter: frames a second, measured each second.
	ui.show(function() return M.get("dev_frames") == true end, (function()
		local fps = ui.state("dev_fps", 0)
		local function tick()
			if M.peek("dev_frames") ~= true then return end
			ui.frames.measure(function() end, { window_ms = 1000 }):after(function(r) fps:set(r.frames or 0) tick() end)
		end
		return K.div { absolute = true, right = 10, bottom = 10, z = 100, h = 22, px = 8, rounded = 11, items = "center", bg = c("elevated"),
			pointer_events = false, on_mount = function() tick() end,
			ui.text { function() return `{fps:get()} fps` end, literal = true, text_size = t("note"), weight = 600, color = c("text_secondary") } }
	end)()),
}
