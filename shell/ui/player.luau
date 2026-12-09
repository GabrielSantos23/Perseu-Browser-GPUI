--!nocheck
-- The sidebar's player (ask's sidebar.luau requires it): nothing until the host reports what pages play
-- (web.rs `media`). shortcut: empty, comes with the media events.
local Player = {}
function Player.view(): any
	return ui.div { h = 0 }
end
return Player
