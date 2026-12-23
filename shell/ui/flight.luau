--!nocheck
-- A new download's flight (the egui shell's downloads.rs `launch` and `draw_flights`): its tile lifts off the link
-- clicked (where the pointer was as it started; else the page's lower middle) and is tossed in an arc to the downloads button, folding into the download arrow as it lands, which
-- bumps. Where no button shows, or with reduce motion, it says so in a notice instead. The host shares each start
-- as `download_started`.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local c = Tk.c
local FL = {}

local started = ui.shared("download_started", { n = 0 })
local t = ui.state("flight_t", 0)
local flying = ui.state("flight_on", false)
local kind = ui.state("flight_kind", "download")
local trip = { from = { 0, 0 }, to = { 0, 0 }, apex = 0, split = 0.4, d = 500 }
local LIFT = 260

local KINDS = {
	pdf = "book-open", xls = "layout-grid", xlsx = "layout-grid", csv = "layout-grid",
	zip = "archive", rar = "archive", ["7z"] = "archive", gz = "archive",
	png = "image", jpg = "image", jpeg = "image", gif = "image", webp = "image", svg = "image",
	mp4 = "play", mov = "play", mkv = "play", webm = "play", mp3 = "music", wav = "music", flac = "music", m4a = "music",
}

-- A file's glyph by its extension (the downloads panel uses it too).
function FL.glyph(name: string): string
	local ext = name:match("%.([%w]+)$")
	return ext and KINDS[ext:lower()] or "file"
end

local function eOut(p: number, x: number): number return 1 - (1 - math.clamp(x, 0, 1)) ^ p end
local function eIn(p: number, x: number): number return math.clamp(x, 0, 1) ^ p end
local function eInOut(p: number, x: number): number
	x = math.clamp(x, 0, 1)
	return if x < 0.5 then (2 * x) ^ p / 2 else 1 - (2 - 2 * x) ^ p / 2
end

-- Where it is at `ms` into the flight: its middle, scale, tilt, the tile's and the arrow's opacity.
local function at(ms: number): (number, number, number, number, number, number)
	local f = trip.from
	if ms < LIFT then
		local k = eOut(3, ms / LIFT)
		return f[1], f[2] + 28 - 38 * k, 0.9 + 0.16 * k, 0, k, 0
	end
	local u, d = ms - LIFT, trip.d
	local x0, y0 = f[1], f[2] - 10
	local to = trip.to
	local x = x0 + (to[1] - x0) * eInOut(1.4, u / d)
	local up = d * trip.split
	local y = if u < up then y0 + (trip.apex - y0) * eOut(2, u / up) else trip.apex + (to[2] - trip.apex) * eIn(2, (u - up) / (d - up))
	local dir = if to[1] >= x0 then 1 else -1
	local rot = if u < d * 0.45 then 9 * dir * eOut(2, u / (d * 0.45)) else 9 * dir * (1 - eInOut(2, (u - d * 0.45) / (d * 0.55)))
	local tileA = if u < d * 0.5 then 1 else 1 - eIn(1.5, (u - d * 0.5) / (d * 0.3))
	local arrowA = if u < d * 0.5 then 0 else eOut(2, (u - d * 0.5) / (d * 0.25))
	return x, y, 1.06 - 0.06 * eIn(1.6, u / d), rot, tileA, arrowA
end
local function now(): (number, number, number, number, number, number) return at(t:get() * (LIFT + trip.d)) end

local function target(): any
	for _, el in B.dlButtons do
		if el.mounted and (el.width or 0) > 0 then return el end
	end
	return nil
end

ui.effect(function()
	local s = started:get()
	if (s.n or 0) == 0 then return end
	ui.after(0, function()
		local el = target()
		local size = ui.window.size:peek()
		if M.get("reduce_motion") or not el or flying:peek() then
			M.toast("Downloading " .. (s.name or "a file"))
			return
		end
		local ext = (s.name or ""):match("%.([%w]+)$")
		kind:set(ext and KINDS[ext:lower()] or "download")
		-- The pointer over the page, as the host saw it when the download started.
		local onPage = s.x and s.y and s.x > M.pageAt[1]:peek() and s.y > M.pageAt[2]:peek()
		trip.from = if onPage then { s.x, s.y - 10 } else { size.width / 2, size.height - 72 }
		trip.to = { el.x + el.width / 2, el.y + el.height / 2 }
		local from = { trip.from[1], trip.from[2] - 10 }
		local dist = math.sqrt((trip.to[1] - from[1]) ^ 2 + (trip.to[2] - from[2]) ^ 2)
		trip.d = math.clamp(360 + dist * 0.45, 440, 760)
		trip.apex = math.max(math.min(from[2], trip.to[2]) - 34, 4)
		local upH, downH = math.abs(from[2] - trip.apex), math.abs(trip.to[2] - trip.apex)
		trip.split = math.clamp(upH / math.max(upH + downH, 1), 0.2, 0.6)
		t:set(0)
		flying:set(true)
		if s.hold then t:set(s.hold) return end
		anime.animate(t, { value = 1, duration = LIFT + trip.d, ease = "linear" })
		ui.after(LIFT + trip.d + 20, function() flying:set(false) end)
	end)
end)

-- A popup (so it flies over the page) following the flight; it lets presses through.
function FL.view(): any
	return ui.popover {
		open = flying, at_caret = true, autofocus = false, label = "Download",
		anchor = ui.div { absolute = true, w = 1, h = 1, pointer_events = false,
			left = function() local x = now() return x end, top = function() local _, y = now() return y end },
		placement = { side = "bottom", align = "center", offset = -24 },
		p = 0, w = 48, h = 48, bg = "#00000000", border = 0, shadow = {}, rounded = 0, items = "center", justify = "center",
		build = function()
			return ui.overlay { w = 48, h = 48, items = "center", justify = "center",
				K.div { w = 32, h = 32, rounded = 9, bg = c("raised"), border = 1, border_color = c("line_strong"), items = "center", justify = "center",
					corner_curve = "continuous", shadow = K.SHADOW_RAISED,
					scale = function() local _, _, k = now() return k end,
					rotate = function() local _, _, _, r = now() return r end,
					opacity = function() local _, _, _, _, a = now() return a end,
					K.icon(function() return kind:get() end, 16, c("text_secondary")) },
				K.div { w = 32, h = 32, items = "center", justify = "center",
					opacity = function() local _, _, _, _, _, a = now() return a end,
					K.icon("arrow-down-to-line", 16, c("text")) } }
		end,
	}
end

return FL
