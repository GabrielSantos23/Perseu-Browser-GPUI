--!strict
-- The sidebar's player (the egui shell's shell.rs `media_player`, the gpui build's `render_media_controls`): one row
-- at rest (the tab's icon, what plays, play / pause, and Show Tab when the tab isn't in front) that opens out under
-- the pointer into the song and who sings it, Identify Song, where it is, and the tab, previous / play / next and
-- mute. From the host's `player` and `song` (song_id: a few seconds of the computer's sound, asked of Shazam).
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local B = require("./bar")
local c, t = Tk.c, Tk.t

local Player = {}
local player = ui.shared("player", { tab = 0 })
local song = ui.shared("song", { tab = 0 })
local hot = ui.state("player_hot", false)
-- The pointer over it right now; `hot` follows it at once in, and out only after a moment away, so a flicker of
-- leave and enter (a tooltip, a control turning disabled, the card changing size) doesn't fold it and open it again.
local inside = false
local function hover(now: boolean)
	inside = now
	if now then hot:set(true) return end
	ui.after(350, function() if not inside then hot:set(false) end end)
end

local function p(): any return player:get() end
local function act(what: string) ui.invoke("player_do", `{what}:{player:peek().tab}`) end
local function tab(): any return M.tab(p().tab) end
-- Shazam's word for this tab, if it said one.
local function said(): any local s = song:get() return if s.tab ~= 0 and s.tab == p().tab then s else nil end

-- A point in a song, as players write it: 3:07, or 1:02:09 past an hour.
local function clock(s: number): string
	s = math.max(0, math.floor(s))
	local h, m, sec = s // 3600, s // 60 % 60, s % 60
	return if h > 0 then string.format("%d:%02d:%02d", h, m, sec) else string.format("%d:%02d", m, sec)
end

local function title(): string
	local s = said()
	return if s and s.state == "found" then s.title else (p().title or "")
end
local function subtitle(): string
	local s = said()
	if s then
		if s.state == "listening" then return "Listening…" elseif s.state == "found" then return s.artist else return s.said end
	end
	return if (p().artist or "") ~= "" then p().artist else (p().host or "")
end

local function button(icon: () -> string, tip: () -> string, run: () -> (), extra: any?): any
	local o: any = { icon = icon, size = 28, glyph = 16, tip = tip(), run = run }
	if extra then for k, v in extra do o[k] = v end end
	return K.iconButton(o)
end
local function playButton(): any
	return button(function() return if p().playing then "player-pause" else "player-play" end,
		function() return if player:peek().playing then "Pause" else "Play" end, function() act("toggle") end)
end
local function fav(size: number): any
	return ui.presence(function() local x = tab() return if x then `{x.id}{x.fav}{x.icon}` else "" end,
		function() return B.favicon(tab(), size) end, { w = size, h = size })
end

-- The song's cover (`host:cover`), or its site's icon while there's none.
local function hasCover(): boolean return (p().cover or "") ~= "" end
local function art(size: number, icon: number): any
	return ui.show(hasCover, function() return ui.each(ui.computed(function() return { p().cover } end), function()
		return ui.image { src = "host:cover", w = size, h = size, rounded = math.min(8, size / 5), fit = "cover", shrink = 0, pointer_events = false }
	end, { key = function(u) return u end }) end, function() return fav(icon) end)
end
-- Three bars that move while it sounds, and lie low when it's paused.
local beat = ui.state("player_beat", 0)
local beating: any = nil
ui.effect(function()
	local on = p().tab ~= 0 and p().playing == true and p().muted ~= true and not M.get("reduce_motion")
	if on == (beating ~= nil) then return end
	if beating then beating:pause() beating = nil
	else beating = anime.animate(beat, { value = { 0, 1 }, duration = 2400, ease = "linear", loop = true }) end
end)
local function bars(): any
	local out = { w = 14, h = 14, gap = 2, items = "end", justify = "center", shrink = 0, aria_hidden = true, pointer_events = false }
	for i = 1, 3 do
		table.insert(out, K.div { w = 3, rounded = 1.5, bg = c("text_secondary"),
			h = function()
				if not (p().playing and not p().muted) then return 3 end
				-- Whole turns of each in the loop, or it would jump as it starts over.
				local a = beat:get() * 2 * math.pi
				return 3 + 10 * (0.5 + 0.5 * math.sin(a * (i + 1) + i * 2)) * (0.65 + 0.35 * math.sin(a * 5 + i))
			end })
	end
	return K.row(out)
end

local function rest(): any
	return K.row { w_full = true, h = 36, pl = 8, pr = 4, gap = 8, items = "center",
		art(24, 16),
		ui.text { title, text_size = t("body"), color = c("text_secondary"), grow = 1, min_w = 0, truncate = true },
		bars(),
		playButton(),
		K.div { hidden = function() return M.active:get() == p().tab end,
			button(function() return "arrow-right" end, function() return "Show Tab" end, function() M.activate(player:peek().tab) end) } }
end

local function open(): any
	return K.column { w_full = true, pt = 6, pb = 4, px = 10, gap = 6,
		-- The song and who sings it, Identify Song, and Clear Song once one is named.
		K.row { w_full = true, gap = 4, items = "start", pr = -6,
			ui.show(hasCover, function() return K.div { pt = 4, pr = 6, shrink = 0, art(44, 16) } end),
			K.column { grow = 1, min_w = 0, gap = 2, pt = 4,
				ui.text { title, text_size = t("body"), weight = 500, color = c("text"), truncate = true },
				ui.text { subtitle, text_size = t("small"), color = c("text_secondary"), truncate = true } },
			K.div { hidden = function() local s = said() return not (s and s.state == "found") end,
				button(function() return "x" end, function() return "Clear Song" end, function() ui.invoke("song_clear") end) },
			button(function() return "music-search" end, function() return "Identify Song" end, function() ui.invoke("song_identify", player:peek().tab) end,
				{ disabled = function() local s = said() return s ~= nil and s.state == "listening" end }) },
		-- Where it is; a live stream has no end to measure against.
		K.row { w_full = true, h = 16, gap = 8, items = "center", hidden = function() return (p().duration or 0) <= 0 end,
			ui.text { require("./l10n").wrap(function() return clock(p().pos or 0) end), text_size = t("small"), color = c("text_secondary"), shrink = 0 },
			K.div { grow = 1, h = 3, rounded = 2, bg = c("raised"), overflow = "hidden",
				K.div { h = 3, rounded = 2, bg = c("text_secondary"),
					w = function() local x = p() return string.format("%.2f%%", if (x.duration or 0) > 0 then math.clamp(x.pos / x.duration, 0, 1) * 100 else 0) end } },
			ui.text { require("./l10n").wrap(function() return clock(p().duration or 0) end), text_size = t("small"), color = c("text_secondary"), shrink = 0 } },
		-- The tab (Show Tab when it isn't in front), previous / play / next, mute.
		K.row { w_full = true, h = 28, items = "center", ml = -2, mr = -6,
			K.button(K.tipProps({ w = 28, h = 28, rounded = 7, items = "center", justify = "center", bg = "#00000000", label = "Show Tab",
				hover = { bg = c("raised") }, on_click = function() M.activate(player:peek().tab) end, fav(16) }, "Show Tab")),
			K.row { grow = 1, gap = 4, justify = "center", items = "center",
				K.div { hidden = function() return not p().prev end,
					button(function() return "player-track-prev" end, function() return "Previous Track" end, function() act("prev") end) },
				playButton(),
				K.div { hidden = function() return not p().next end,
					button(function() return "player-track-next" end, function() return "Next Track" end, function() act("next") end) } },
			button(function() return if p().muted then "volume-3" else "volume" end, function() return if player:peek().muted then "Unmute Tab" else "Mute Tab" end,
				function() ui.invoke("tab_mute", player:peek().tab) end) } }
end

function Player.view(): any
	-- Its resting height in the sidebar; the card sits on its foot and opens upward, over the tabs.
	return K.div { w_full = true, h = 38, relative = true, hidden = function() return (p().tab or 0) == 0 end, mt = 6,
		K.column {
			absolute = true, left = 0, right = 0, bottom = 0, z = 5, rounded = 10, bg = c("wash"), border = 1, border_color = c("wash_line"), overflow = "hidden",
			shadow = { x = 0, y = 2, blur = 6, spread = 0, color = "#0000001F" },
			on_hover = hover,
			-- The cover, blurred, colours the card; the theme's own colour over it keeps the text readable.
			ui.show(hasCover, function() return K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, overflow = "hidden", pointer_events = false,
				ui.image { src = "host:cover", absolute = true, left = -20, right = -20, top = -20, bottom = -20, fit = "cover", blur = 24 },
				K.div { absolute = true, left = 0, top = 0, w_full = true, h_full = true, bg = function() return Tk.live("window"):sub(1, 7) .. "B8" end } } end),
			layout = "height", layout_duration = Tk.motion.medium, layout_clip = true,
			-- Open while it listens for the song, too: it says what it heard there.
			ui.each(ui.computed(function()
				local s = said()
				return { hot:get() or (s ~= nil and s.state == "listening") }
			end), function(o: boolean) return if o then open() else rest() end,
				{ key = function(o) return tostring(o) end }) } }
end

-- `--player` (tests): what plays, as a page's media script would report it.
function Player.demo()
	player:set({ tab = M.active:peek(), title = "davy jones panguando de novo", artist = "orochidois", host = "youtube.com",
		duration = 1734, pos = 1064, playing = true, prev = false, next = false, muted = false })
	ui.after(1500, function() hot:set(false) end)
end
function Player.demoOpen() ui.after(2000, function() hot:set(true) end) end

return Player
