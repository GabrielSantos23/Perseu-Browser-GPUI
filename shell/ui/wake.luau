--!strict
-- A page coming back (a sleeping tab opened, last run's at the start): its last picture in dots on the card while it
-- loads (the egui shell showed it blurred), a light passing down it; once the page has loaded the picture fades and the
-- page shows (the host's `wake`, `host:wake`, `wake_done`).
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local c = Tk.c

local Wk = {}
local wake = ui.shared("wake", { tab = 0 })
local fade = ui.state("wake_fade", 0)
local scan = ui.state("wake_scan", -0.3)
local shownTab = ui.state("wake_tab", 0)
-- The dots alone: they fade into the loaded page's picture, the whole cover only when there's none.
local dots = ui.state("wake_dots", 1)

ui.effect(function()
	local w = wake:get()
	local slow = M.get("reduce_motion") == true
	if (w.tab or 0) ~= 0 and not w.done then
		if shownTab:peek() ~= w.tab then
			shownTab:set(w.tab)
			fade:set(0)
			dots:set(1)
			anime.animate(fade, { value = 1, duration = if slow then 0 else 220, ease = Tk.ease.out })
		end
	elseif w.done then
		local id = w.tab or 0
		anime.animate(if (w.live or 0) > 0 then dots else fade, { value = 0, duration = if slow then 120 else 520, ease = Tk.ease.out })
		ui.after(if slow then 130 else 530, function()
			-- The page first (over the cover, which is its own picture), the cover a moment later: no empty frame.
			if (wake:peek().tab or 0) == id then pcall(ui.invoke, "wake_done") end
		end)
	else
		ui.after(300, function() if (wake:peek().tab or 0) == 0 then shownTab:set(0) end end)
	end
end)

function Wk.view(): any
	return ui.show(function() return shownTab:get() ~= 0 and (wake:get().n or 0) > 0 end, K.div {
		absolute = true, left = 0, top = 0, right = 0, bottom = 0, z = 20, bg = c("page"), opacity = fade, overflow = "hidden",
		pointer_events = false,
		on_mount = function()
			-- The light: down the page and round again, every 1.6 s.
			local function pass()
				if shownTab:peek() == 0 then return end
				scan:set(-0.3)
				anime.animate(scan, { value = 1.1, duration = 1600, ease = Tk.ease.move })
				ui.after(1700, pass)
			end
			if not M.get("reduce_motion") then pass() end
		end,
		-- The loaded page's picture under the dots, so they fade straight into it; then the page itself shows.
		ui.show(function() return (wake:get().live or 0) > 0 end,
			ui.image { src = "host:wake_live", absolute = true, left = 0, top = 0, w_full = true, h_full = true, fit = "cover", object_position = { 0.5, 0 } }),
		K.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, opacity = dots,
			ui.image { src = "host:wake", w_full = true, h_full = true, fit = "cover", object_position = { 0.5, 0 } },
			-- The light passing down the dots, as the new tab's mark is lit.
			ui.div { absolute = true, left = 0, right = 0, top = 0, h = 220, y = function() return scan:get() * 1100 end,
				gradient = { angle = 180, stops = { "#FFFFFF00", "#FFFFFF0C", "#FFFFFF00" } } } },
	})
end

return Wk
