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
	if pages[id] == nil then pages[id] = ui.web("edge:" .. id) end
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
			elseif x.cmd == "zoom" then
				local step = tonumber(arg) or 0
				zooms[id] = if step == 0 then 1 else math.clamp((zooms[id] or 1) * (1.1 ^ step), 0.25, 5)
				h:zoom(zooms[id])
			end
		end
	end
end)

-- The mouse's back and forward buttons go to the shell's Back and Forward, which cross to CEF (web.rs `back`):
-- WebView2's own stop at its first page.
local MOUSE_NAV = [[(function(){if(window.__perseusNav)return;window.__perseusNav=1;addEventListener('mouseup',function(e){
if(e.button!==3&&e.button!==4)return;e.preventDefault();var m={nav:e.button===3?'back':'forward'};
try{window.chrome.webview.postMessage(m)}catch(_){try{window.webkit.messageHandlers.zgx.postMessage(m)}catch(_){}}},true)})()]]

local function report(id: number, fields: any)
	local h = pages[id]
	if h == nil then return end
	fields.back, fields.forward = h.can_go_back, h.can_go_forward
	ui.invoke("edge_report", `{id}\n{ui.json.encode(fields)}`)
end

-- Whether tab `id` is shown by WebView2.
function E.has(id: number?): boolean
	return id ~= nil and open:get()[tostring(id)] == true
end

-- Whether the tab in front is shown by WebView2, where extensions don't reach (bar.luau greys them).
function E.active(): boolean
	return E.has(M.active:get())
end

-- The page of the tab in front, if WebView2 shows it: over the card's content.
function E.view(): any
	return ui.each(ui.computed(function()
		local id = M.active:get()
		return if E.has(id) then { id } else {}
	end), function(id: number)
		return ui.div { absolute = true, left = 0, top = 0, right = 0, bottom = 0, z = 1,
			ui.webview { web = handle(id), w_full = true, h_full = true,
				on_navigate = function(e) report(id, { url = e.url, loading = e.kind == "started" or e.kind == "committed" }) end,
				on_load = function(url) if pages[id] then pages[id]:run(MOUSE_NAV) end report(id, { url = url, loading = false }) end,
				on_message = function(m, _, main)
					if main and type(m) == "table" then
						if m.nav == "back" then ui.invoke("page_back") elseif m.nav == "forward" then ui.invoke("page_forward") end
					end
				end,
				-- A window the page opens (target=_blank, a sign-in) becomes a tab, as CEF's do.
				on_new_window = function(url) ui.invoke("tab_open", url) end,
				on_title = function(title) report(id, { title = title }) end } }
	end, { key = function(id) return tostring(id) end })
end

return E
