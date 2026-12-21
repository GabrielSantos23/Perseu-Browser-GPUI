--!strict
-- No page to show: it didn't load (Chromium's network error) or its process ended (`page.broke`, src/web.rs). The host
-- puts the page's window away and this takes the card: what happened, and a way on.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local c = Tk.c

local Br = {}

-- Chromium's errors (net_error_list.h) worth their own words: a title, what to do. `{}` is the site.
local CRASHED, INSECURE, DANGEROUS, FOCUS = 1, 2, 3, 4
local ERRORS: { [number]: { string } } = {
	[CRASHED] = { "This page stopped working", "Reload to open it again. Text you hadn't sent may be lost." },
	[INSECURE] = { "{} isn't secure", "There's no private connection to this site. Others on your network could see or change what you send." },
	[DANGEROUS] = { "{} may be dangerous", "It's on a public list of sites that steal passwords or spread harmful software." },
	[FOCUS] = { "{} is on hold", "Focus mode is on until {}. This site waits until then." },
	[-106] = { "You're offline", "Check your Wi-Fi or network cable, then try again." },
	[-105] = { "Can't find {}", "Check the address for a typo. If it's right, the site may be down." },
	[-118] = { "{} is taking too long", "The site or your connection may be slow. Try again in a moment." },
	[-102] = { "{} isn't answering", "The site may be down. Try again in a moment." },
	[-6] = { "File not found", "It may have been moved, renamed or deleted." },
	[-310] = { "{} keeps redirecting", "Deleting this site's cookies, in its site information, may fix it." },
}
ERRORS[-137], ERRORS[-7] = ERRORS[-105], ERRORS[-118]
for _, code in { -100, -101, -104, -109, -324 } do ERRORS[code] = ERRORS[-102] end
local OTHER = { "This page didn't load", "Try again in a moment." }

local function code(): number
	local tb = M.activeTab()
	-- In a split each half shows what its engine says.
	return if tb and tb.kind == "web" and not require("./split").has(tb.id) then M.page:get().broke or 0 else 0
end
local function words(): { string } return ERRORS[code()] or OTHER end
-- A warning rather than a failure: the site can be opened anyway (src/guard.rs).
local function warned(): boolean return code() == INSECURE or code() == DANGEROUS or code() == FOCUS end
local function focusAt(): string return M.focus:get().at or "" end
local function leave()
	local p = M.page:peek()
	if (p.broke == DANGEROUS or p.broke == FOCUS) and p.url ~= p.stopped then ui.invoke("page_leave")
	elseif p.back then ui.invoke("page_back")
	else M.close(M.active:peek()) end
end
local function host(): string
	return (((if warned() then M.page:get().stopped else M.page:get().url) or ""):gsub("^%a+://", ""):gsub("[/?#].*$", ""):gsub("^www%.", ""))
end

-- The way past a warning; past focus mode, it ends.
local function through(): string return if code() ~= FOCUS then "Open anyway" elseif focusAt() == "" then "Open site" else "End focus mode" end

function Br.view(): any
	return ui.show(function() return code() ~= 0 end, K.column {
		absolute = true, left = 0, top = 0, right = 0, bottom = 0, bg = c("page"), items = "center", justify = "center", px = 24, gap = 8,
		K.icon(function() return if code() == CRASHED then "bug" elseif code() == DANGEROUS then "shield" elseif code() == FOCUS then "target" elseif code() == -106 then "power" else "globe" end, 28, c("text_tertiary"), { mb = 8 }),
		K.text(function() return L.f(words()[1], host()) end, "display", c("text"), { weight = 600, wrap = true, align = "center", max_w = 460 }),
		K.text(function() return if code() ~= FOCUS then words()[2] elseif focusAt() == "" then "Focus mode is over." else L.f(words()[2], focusAt()) end, "field", c("text_secondary"), { wrap = true, align = "center", max_w = 420 }),
		K.button { h = 34, px = 16, mt = 14, rounded = 17, items = "center", bg = c("ink"), color = c("on_ink"), hover = { bg = c("ink_hover") },
			label = function() return if warned() then "Go back" else "Try again" end,
			on_click = function() if warned() then leave() else M.reload() end end,
			ui.text { L.wrap(function() return if warned() then "Go back" elseif code() == CRASHED then "Reload" else "Try again" end), text_size = Tk.t("body"), weight = 500, color = "currentColor" } },
		ui.show(warned, K.button { h = 34, px = 16, rounded = 17, items = "center", color = c("text_secondary"), hover = { bg = c("hover_wash") },
			label = through, on_click = function()
				if code() == FOCUS then ui.invoke("focus", 0) end
				ui.invoke("page_proceed")
			end,
			K.text(through, "body", c("text_secondary")) }),
		-- For looking it up.
		ui.show(function() return code() < 0 end, K.text(function() return L.f("Error {}", tostring(code())) end, "small", c("text_muted"), { mt = 10 })) })
end

return Br
