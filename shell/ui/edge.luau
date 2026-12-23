--!nocheck
-- Tabs on DRM sites (src/drm.rs) shown by WebView2 rather than CEF: web.rs says what each page does (`edge_cmd`:
-- open, load, back, forward, reload, stop, zoom, close), and each page says back what it did (`edge_report`), so the
-- bar, the tab's title and the way back to CEF follow it. Only the tab in front is mounted; the others' pages live on.
local M = require("./model")
local E = {}

local cmds = ui.shared("edge_cmd", { n = 0, list = {} })
-- Tab id → its page's handle, and the zoom each was given (web.rs's steps, half a level as CEF's).
local pages, zooms = {}, {}
local open = ui.state("edge_open", {})

local function handle(id: number): any
	if pages[id] == nil then pages[id] = ui.web("edge:" .. id, { profile = ui.shared("webview_profile", "ephemeral"):peek(), favicons = true }) end
	return pages[id]
end

local function setOpen(id: number, on: boolean)
	local now = table.clone(open:peek())
	now[tostring(id)] = if on then true else nil
	open:set(now)
end

local seen = 0
ui.effect(function()
	local c = cmds:get()
	if c.n == seen then return end
	seen = c.n
	for _, x in c.list do
		local id, arg = x.id, x.arg
		if x.cmd == "open" then
			handle(id):load(arg)
			setOpen(id, true)
		elseif x.cmd == "close" then
			if pages[id] then pages[id]:close() end
			pages[id], zooms[id] = nil, nil
			setOpen(id, false)
		elseif pages[id] then
			local h = pages[id]
			if x.cmd == "load" then h:load(arg)
			elseif x.cmd == "back" then h:back()
			elseif x.cmd == "forward" then h:forward()
			elseif x.cmd == "reload" then h:reload()
			elseif x.cmd == "stop" then h:stop()
			elseif x.cmd == "run" then h:run(arg)
			elseif x.cmd == "zoom" then
				local step = tonumber(arg) or 0
				zooms[id] = if step == 0 then 1 else math.clamp((zooms[id] or 1) * (1.1 ^ step), 0.25, 5)
				h:zoom(zooms[id])
				M.zoomed(math.round(zooms[id] * 100), math.abs(zooms[id] - 1) > 0.01)
			end
		end
	end
end)

-- The mouse's back and forward buttons go to the shell's Back and Forward, which cross to CEF (web.rs `back`):
-- WebView2's own stop at its first page.
-- A press anywhere in it says so too: in split view, its half becomes the tab in front, as a CEF page's does.
local MOUSE_NAV = [[(function(){if(window.__perseusNav)return;window.__perseusNav=1;
addEventListener('mousedown',function(){try{window.chrome.webview.postMessage({pressed:1})}catch(_){}},true);
addEventListener('mouseup',function(e){
if(e.button!==3&&e.button!==4)return;e.preventDefault();var m={nav:e.button===3?'back':'forward'};
try{window.chrome.webview.postMessage(m)}catch(_){try{window.webkit.messageHandlers.zgx.postMessage(m)}catch(_){}}},true)})()]]

-- The player's script (web.rs MEDIA_SCRIPT) talks on the console, as CEF hears it: here its lines are posted.
local CONSOLE = [[(function(){if(window.__perseusLog)return;window.__perseusLog=1;var log=console.log;console.log=function(x){
if(typeof x==='string'&&x.charCodeAt(0)===1){try{window.chrome.webview.postMessage({console:x})}catch(_){}return}
return log.apply(console,arguments)}})()]]
local media = ui.shared("media_script", "")

local function report(id: number, fields: any)
	local h = pages[id]
	if h == nil then return end
	fields.back, fields.forward = h.can_go_back, h.can_go_forward
	ui.invoke("edge_report", `{id}\n{ui.json.encode(fields)}`)
end

-- A page's icon as web.rs keeps one: its size, then its RGBA in hex.
local HEX = {}
for i = 0, 255 do HEX[i] = string.format("%02x", i) end
local function iconData(b: any): string?
	if b.w < 1 or b.h < 1 or b.w > 256 or b.h > 256 then return nil end
	local px, out = b:pixels(), table.create(b.w * b.h * 4)
	for i = 0, buffer.len(px) - 1 do out[i + 1] = HEX[buffer.readu8(px, i)] end
	return `{b.w}x{b.h}:{table.concat(out)}`
end

-- What WebView2 says of a page by itself: the link under the pointer and its icon.
local function follow(id: number)
	local h = handle(id)
	ui.effect(function() report(id, { link = h.hovered_link or "" }) end)
	ui.effect(function()
		local data = h.favicon and iconData(h.favicon)
		if data then report(id, { icon = data }) end
	end)
end

-- Whether tab `id` is shown by WebView2.
function E.has(id: number?): boolean
	return id ~= nil and open:get()[tostring(id)] == true
end

-- Whether the tab in front is shown by WebView2, where extensions don't reach (bar.luau greys them).
function E.active(): boolean
	return E.has(M.active:get())
end

-- WebView2's pages: the tab in front's over the card's content.
function E.view(): any
	-- Every page stays mounted, so the ones behind still report (the player, the tab's sound): those sit outside
	-- the card, which clips them, so WebView2 hides them.
	return ui.each(ui.computed(function()
		local ids = {}
		for k in open:get() do table.insert(ids, tonumber(k)) end
		table.sort(ids)
		return ids
	end), function(id: number)
		local S = require("./split")
		follow(id)
		-- In the split, its half; in front, the card; otherwise outside it.
		local function left(): number
			local l = S.rect(id)
			-- Nor over the card that says why there is no page (ui/broken.luau).
			return l or (if M.active:get() == id and (M.page:get().broke or 0) == 0 then 0 else -100000)
		end
		return ui.div { absolute = true, z = 1, left = left,
			top = function() local _, t = S.rect(id) return t or 0 end,
			w = function() local _, _, w = S.rect(id) return w or S.width() end,
			h = function() local _, _, _, h = S.rect(id) return h or S.height() end,
			ui.webview { web = handle(id), w_full = true, h_full = true,
				on_navigate = function(e) report(id, { url = e.url, loading = e.kind == "started" or e.kind == "committed" }) end,
				on_load = function(url) if pages[id] then pages[id]:run(MOUSE_NAV) pages[id]:run(CONSOLE .. ";" .. media:peek()) end report(id, { url = url, loading = false }) end,
				on_message = function(m, _, main)
					if main and type(m) == "table" then
						if m.nav == "back" then ui.invoke("page_back") elseif m.nav == "forward" then ui.invoke("page_forward")
						elseif type(m.console) == "string" then report(id, { console = m.console })
						elseif m.pressed and M.active:peek() ~= id and require("./split").has(id) then M.activate(id) end
					end
				end,
				-- A window the page opens (target=_blank, a sign-in) becomes a tab, as CEF's do.
				on_new_window = function(url) ui.invoke("tab_open", url) end,
				on_title = function(title) report(id, { title = title }) end,
				-- Its process ended, with no address (a page that didn't load has its own, and WebView2's words): ui/broken.luau.
				on_error = function(url) if url == "" then report(id, { crashed = true }) end end } }
	end, { key = function(id) return tostring(id) end })
end

return E
