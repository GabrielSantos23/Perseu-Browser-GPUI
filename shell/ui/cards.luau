--!nocheck
-- The member card's styles (Settings › Your account): a drawing in pixels, the card's paper and its inks. The first is
-- everyone's; the others open with time, by the days since the account was made.
-- shortcut: the days come from this computer's clock, fine while a style is only a look, check it on the server if one is ever worth something.
local K = require("./kit")
local M = require("./model")
local C = {}
local G = 22

-- A checkerboard's half, to dither between two colours.
local function odd(x: number, y: number): boolean return (x + y) % 2 == 1 end
-- The same noise for a cell every time, 0 to 1.
local function noise(x: number, y: number): number
	local v = math.sin(x * 127.1 + y * 311.7) * 43758.5453
	return v - math.floor(v)
end
local function polar(x: number, y: number): (number, number, number, number)
	local dx, dy = x - 10.5, y - 10.5
	return dx, dy, math.sqrt(dx * dx + dy * dy), math.atan2(dy, dx)
end
local function star(x: number, y: number, color: string): string?
	return if noise(x, y) > 0.985 then color else nil
end

local CR, SR = math.cos(math.rad(-22)), math.sin(math.rad(-22))
local STARS = { ["2,3"] = true, ["19,2"] = true, ["17,19"] = true, ["3,17"] = true, ["20,11"] = true, ["9,1"] = true }
local function planet(x: number, y: number): string?
	local dx, dy, r = polar(x, y)
	local u, v = dx * CR + dy * SR, -dx * SR + dy * CR
	local e = math.sqrt(u * u + (v * 3.4) ^ 2)
	local ring = e >= 9.2 and e <= 11.4
	-- The ring's near half crosses in front of the planet, its far half behind.
	if r <= 7.2 and not (ring and v > 0) then
		local l = (dx + dy) / 10 + (if odd(x, y) then -0.12 else 0.12)
		return if l < -0.45 then "#F0D3A0" elseif l < 0.25 then "#D1A266" elseif l < 0.75 then "#9A6C3E" else "#6B4728"
	elseif ring then return if v > 0 then "#DCD5C4" else "#8D877A"
	elseif STARS[`{x},{y}`] then return "#55534D" end
	return nil
end

local CRATERS = { { 7, 7, 1.9 }, { 13, 6, 1.2 }, { 9, 13, 2.3 }, { 15, 11, 1.4 }, { 5, 11, 1.1 }, { 13, 16, 1.3 } }
local function moon(x: number, y: number): string?
	local dx, dy, r = polar(x, y)
	if r > 8.6 then return star(x, y, "#4A5160") end
	-- The night side: a second disc over the first.
	local shade = math.sqrt((dx + 5.5) ^ 2 + (dy + 3) ^ 2) + (if odd(x, y) then 0.7 else -0.7)
	if shade > 12.6 then return "#2A303B" elseif shade > 10.4 then return "#5C6473" end
	for _, k in CRATERS do
		local d = math.sqrt((x - k[1]) ^ 2 + (y - k[2]) ^ 2)
		if d <= k[3] then return if (x - k[1]) + (y - k[2]) < -0.5 then "#8F97A6" else "#A9B1BF" end
	end
	return if shade < 6 then "#F1F3F7" else "#CDD3DD"
end

local function comet(x: number, y: number): string?
	-- Its head low at the left, the tail widening to the top right.
	local hx, hy = x - 6, y - 15
	local d = math.sqrt(hx * hx + hy * hy)
	if d <= 1.7 then return "#F4FFFB" elseif d <= 3 then return "#A5EBD3" end
	local along, across = (hx - hy) / 1.4142, math.abs(hx + hy) / 1.4142
	local far = along / 17
	if along > 0 and far < 1 and across < 2.6 + along * 0.16 then
		local keep = noise(x, y) > far * 0.95 - (if across < 1.2 then 0.25 else 0)
		if keep then return if far < 0.3 then "#6CC9AE" elseif far < 0.6 then "#3F8E7B" else "#2A5C52" end
	end
	return star(x, y, "#41605A")
end

local function eclipse(x: number, y: number): string?
	local dx, dy, r, a = polar(x, y)
	if r <= 5.8 then return "#0B0807" end
	if r <= 6.9 then return if dx - dy > 5.6 then "#FFF6DF" else "#F6B45A" end
	local reach = 8.2 + 1.7 * math.abs(math.sin(a * 3 + 0.6))
	if r <= reach and (odd(x, y) or r < 7.6) then return if r < 8 then "#D9773A" else "#8B4024" end
	return star(x, y, "#5B4A40")
end

local function galaxy(x: number, y: number): string?
	local dx, dy = x - 10.5, y - 10.5
	local u, v = dx * CR + dy * SR, (-dx * SR + dy * CR) * 1.7
	local r, a = math.sqrt(u * u + v * v), math.atan2(v, u)
	if r < 1.8 then return "#FFF3FA" elseif r < 3 then return "#F0B9DE" end
	-- Two arms, a spiral each.
	local arm = math.cos(2 * (a - math.log(r) * 2.1))
	if r < 10.8 and arm > 0.1 + r * 0.045 and noise(x, y) > r * 0.035 then
		return if r < 5.5 then "#C08BE0" elseif r < 8 then "#8567CC" else "#54509C"
	end
	return star(x, y, "#55506E")
end

local function sunburst(x: number, y: number): string?
	local _, _, r, a = polar(x, y)
	if r <= 4.6 then return if odd(x, y) and r > 2.6 then "#F0A33C" else "#E8862E" end
	local ray = math.cos(a * 8)
	if r > 5.8 and r <= 10.8 and ray > 0.35 + (r - 5.8) * 0.06 then return if r < 8 then "#D8642C" else "#B9472A" end
	return nil
end

-- `days`: how long until it opens. `rise`: the drawing's row that tops the avatar's horizon. `stamps`: the inks of the two stamps.
C.LIST = {
	{ id = "planet", name = "Planet", days = 0, draw = planet, rise = 3, bg = "#161614", edge = "#2E2D2A", ink = "#F3F1EA", ink2 = "#B4B0A5", ink3 = "#8A867C", stamps = { "#D9B77E", "#8FB3E0" } },
	{ id = "moon", name = "Moon", days = 7, draw = moon, rise = 2, bg = "#13161C", edge = "#2A2F39", ink = "#F1F3F7", ink2 = "#AEB5C2", ink3 = "#838A98", stamps = { "#C9D3E6", "#8FB3E0" } },
	{ id = "comet", name = "Comet", days = 30, draw = comet, rise = 12, bg = "#0F1917", edge = "#24352F", ink = "#EDF7F3", ink2 = "#A3B9B1", ink3 = "#7A9188", stamps = { "#8FE0C6", "#E3C48A" } },
	{ id = "eclipse", name = "Eclipse", days = 90, draw = eclipse, rise = 3, bg = "#1B120E", edge = "#38281F", ink = "#FBF0E6", ink2 = "#C5AD9D", ink3 = "#9A8375", stamps = { "#F6B45A", "#E58E77" } },
	{ id = "galaxy", name = "Galaxy", days = 180, draw = galaxy, rise = 8, bg = "#16121F", edge = "#302A42", ink = "#F5F0FB", ink2 = "#B7AECB", ink3 = "#8D84A3", stamps = { "#F0B9DE", "#A9B6F5" } },
	{ id = "sun", name = "Sun", days = 365, draw = sunburst, rise = 6, bg = "#F2ECDD", edge = "#D9CFB8", ink = "#26221A", ink2 = "#5E5646", ink3 = "#786F5C", stamps = { "#A8431F", "#2F5F8F" } },
}

function C.style(id: string): any
	for _, s in C.LIST do if s.id == id then return s end end
	return C.LIST[1]
end
-- The days since `iso` ("2026-11-26…"), and how many are left for a style.
function C.age(iso: string?): number
	local y, m, d = (iso or ""):match("^(%d+)-(%d+)-(%d+)")
	if not y then return 0 end
	return math.max(0, (os.time() - os.time { year = tonumber(y), month = tonumber(m), day = tonumber(d), hour = 0 }) // 86400)
end
function C.left(style: any, iso: string?): number return math.max(0, style.days - C.age(iso)) end

-- A style's drawing, each cell `cell` points: every row in runs of one colour. Kept as it's drawn once.
local runs = {}
function C.picture(style: any, cell: number): any
	local list = runs[style.id]
	if not list then
		list = {}
		for y = 0, G - 1 do
			local run, from = nil, 0
			for x = 0, G do
				local col = if x < G then style.draw(x, y) else nil
				if col ~= run then
					if run then table.insert(list, { from, y, x - from, run }) end
					run, from = col, x
				end
			end
		end
		runs[style.id] = list
	end
	local kids: any = { w = G * cell, h = G * cell, relative = true, shrink = 0, pointer_events = false }
	for _, p in list do
		table.insert(kids, ui.div { absolute = true, left = p[1] * cell, top = p[2] * cell, w = p[3] * cell, h = cell, bg = p[4] })
	end
	return ui.div(kids)
end

---------- Whose it is (src/account.rs) ----------
C.account = ui.shared("account", { configured = false, signed_in = false, email = "", stage = "", error = "", card = {},
	device = "", sync = { on = true, busy = false, at = 0, error = "", locked = false, code = "", code_saved = false }, offers = {} })
-- The name on the card, or the address's before the @.
function C.who(a: any): string
	local n = (a.card and a.card.name) or ""
	return if n ~= "" then n else (a.email:match("^[^@]+") or a.email)
end
-- Its first letter, a capital: `upper` knows only a to z, and À to Þ are 32 under à to þ.
function C.initial(a: any): string
	local ok, p = pcall(utf8.codepoint, C.who(a), 1)
	if not ok or not p then return "" end
	return if p >= 0xE0 and p <= 0xFE and p ~= 0xF7 then utf8.char(p - 32) else utf8.char(p):upper()
end
-- The style on: the one picked, or the first while that is still closed.
function C.worn(a: any): any
	local s = C.style(M.pref("card_style"))
	return if C.left(s, (a.card or {}).joined_at) > 0 then C.LIST[1] else s
end
-- Who's signed in as a small round picture: the card's paper, its drawing rising from the foot, the initial over it.
-- Signed out, a person on the first style's.
function C.avatar(size: number): any
	return ui.presence(function()
		local a = C.account:get()
		return if a.signed_in then `{C.worn(a).id}|{C.initial(a)}` else "out"
	end, function()
		local a = C.account:peek()
		local s = if a.signed_in then C.worn(a) else C.LIST[1]
		return K.div { w = size, h = size, rounded = size / 2, relative = true, overflow = "hidden", bg = s.bg, border = 1, border_color = s.edge,
			items = "center", justify = "center", pointer_events = false,
			a.signed_in and K.div { absolute = true, left = 0, right = 0, bottom = 0, h = size * 0.4, overflow = "hidden",
				K.div { absolute = true, left = size / 2 - G, top = -2 * s.rise, C.picture(s, 2) } } or nil,
			if a.signed_in then K.div { absolute = true, left = 0, right = 0, top = 1, h = size * 0.6, items = "center", justify = "center",
				K.text(C.initial(a), "small", s.ink, { weight = 700, literal = true }) }
			else K.icon("user", size / 2, s.ink) }
	end, { w = size, h = size, shrink = 0 })
end

return C
