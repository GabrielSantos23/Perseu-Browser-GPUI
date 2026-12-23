--!nocheck
-- The assistant's panel: a chat beside the page, which goes along with what's said (src/assistant). Each tab has its own,
-- open or not. Only beside a web page: a new tab, Settings and Perseus's other pages have none, and neither do private
-- windows. The same chat has a page of its own too (ui/agent.luau). The host keeps the chats and does the work; this
-- shows `chat` (the one in front) and says what was typed.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local c, t, R, S = Tk.c, Tk.t, Tk.radius, Tk.size
local CH = {}

local known = ui.shared("assistant", { off = true })
local chat = ui.shared("chat", { id = "", items = {}, running = false })
local runs = ui.shared("assistant_runs", {})
local done = ui.shared("assistant_done", { n = 0 })
local picked_file = ui.shared("assistant_file", { n = 0 })

local function list(name: string): { any } return known:get()[name] or {} end
-- The chat the tab in front has open, by its id ("": a new one; false: none): beside its page, or on a page of its own.
local beside = ui.state("assistant_tabs", {} :: { [string]: any }) -- by the tab's id as text
local wanted = ui.computed(function(): any
	local tb = M.activeTab()
	if tb == nil or M.private or known:get().off or M.pref("ai_on") ~= "1" then return false end
	if tb.kind == "agent" then return tb.url:match("^perseus://agent/(%x+)") or "" end
	return beside:get()[tostring(tb.id)] or false
end)
CH.wanted = wanted
-- What the host last sent is still another tab's chat for a moment after going to this one: nothing of it shows.
local function here(): boolean return wanted:get() == chat:get()["for"] end
CH.here = here
ui.effect(function()
	local id = wanted:get()
	if id and chat:peek()["for"] ~= id then ui.invoke("chat_show", id) end
end)
local function items(): { any } return if here() then chat:get().items or {} else {} end
CH.items = items
local function item(i: number): any return items()[i] or {} end
-- A list of Settings › Assistant changed: `it` put in under `id`, or taken out.
function CH.edit(which: string, id: string, it: any?) ui.invoke("assistant_edit", ui.json.encode { list = which, id = id, item = it }) end
local made = 0
function CH.newId(): string made += 1 return string.format("%x%x%x", os.time(), math.random(0, 0xffff), made) end

---------- Whether it shows ----------
function CH.enabled(): boolean return not M.private and not known:get().off and M.pref("ai_on") == "1" end
function CH.available(): boolean
	local tb = M.activeTab()
	return CH.enabled() and tb ~= nil and tb.kind == "web"
end
-- Settings › Assistant › Open when Perseus starts: beside the tab in front then.
if M.pref("ai_panel_start") == "1" and M.active:peek() then beside:set_key({ tostring(M.active:peek()) }, "") end
CH.room = ui.state("assistant_room", 0)
local function shown(): boolean return wanted:get() ~= false and CH.available() end
CH.shown = shown
function CH.full(): boolean
	local tb = M.activeTab()
	return tb ~= nil and tb.kind == "agent" and CH.enabled()
end
-- The chat `id` is on screen.
function CH.showing(id: string): boolean return wanted:get() == id and (shown() or CH.full()) end
local function width(): number
	local w = ui.window.size:get().width
	return math.floor(math.min(380, w * 0.42))
end
-- It slides as it's opened or closed; going to another tab, or resizing the window, it's there or gone at once.
local last = { open = nil, tab = nil, going = nil :: any }
ui.effect(function()
	local to = if shown() then width() + S.gutter else 0
	local open, tab = shown(), M.active:get()
	-- One still sliding would write over what's set now.
	if last.going then last.going:cancel() last.going = nil end
	if tab == last.tab and open ~= last.open then
		last.going = anime.animate(CH.room, { value = to, duration = 240, ease = Tk.ease.move })
	else CH.room:set(to) end
	last.open, last.tab = open, tab
end)

---------- The model ----------
local EFFORT = { { "low", "Low" }, { "medium", "Medium" }, { "high", "High" }, { "xhigh", "Very high" }, { "max", "Maximum" } }
CH.EFFORT = EFFORT
-- What answers: its provider, the model and how hard it thinks (mod.rs `picked`).
function CH.pick(): any
	local ok, p = pcall(ui.json.decode, M.pref("ai_model"))
	if not ok or type(p) ~= "table" then p = {} end
	local all = list("providers")
	local pr = all[1]
	for _, x in all do if x.id == p.provider then pr = x end end
	if not pr then return nil end
	local models = pr.models or {}
	local id = if pr.id == p.provider and (p.model or "") ~= "" then p.model else (models[1] or {}).id or ""
	local name = id
	for _, m in models do if m.id == id then name = m.name or id end end
	return { provider = pr, model = id, name = if name ~= "" then name else pr.name, effort = if (p.effort or "") ~= "" then p.effort else "medium" }
end
function CH.setPick(provider: string, model: string, effort: string)
	M.setPref("ai_model", ui.json.encode { provider = provider, model = model, effort = effort })
end
local function effortAt(id: string): number
	for i, e in EFFORT do if e[1] == id then return i end end
	return 2
end
function CH.loadout(n: number)
	local l = list("loadouts")[n]
	if not l then M.toast(L.f("No loadout {} yet. Save one in the model menu.", n), "layers") return end
	CH.setPick(l.provider, l.model, l.effort)
	M.toast(L.f("Now on {}", l.name), "layers")
end
function CH.addProvider() M.openSettings("ai_providers") end

---------- What goes with what's said ----------
local draft = ui.state("assistant_draft", "")
local field: any = nil -- the one shown last: beside the page or on its own
-- The tab in front goes along until it's taken off; `extra` are other tabs, `files` from this computer.
local current = ui.state("assistant_current", true)
local extra = ui.state("assistant_extra", {})
local files = ui.state("assistant_files", {})
local shot = ui.state("assistant_shot", false)
local project = ui.state("assistant_project", "")
local modelOpen = ui.state("assistant_model_open", false)
local offerAt = ui.state("assistant_offer_at", 1)
local offerOff = ui.state("assistant_offer_off", "")

local function reads(): boolean return M.pref("ai_read") == "1" end
local function goesAlong(): boolean return current:get() and reads() and M.pref("ai_attach") == "1" end
local function focus()
	ui.invoke("window_focus")
	ui.after(30, function() if field then field:focus() end end)
end
-- What was being written waits in its tab.
local kept: { [number]: any } = {}
local writingIn: number? = nil
local carried = "" -- what was being written, on its way to the tab coming in front
ui.effect(function()
	local id = M.active:get()
	ui.after(0, function()
		if id == writingIn then return end
		if writingIn then kept[writingIn] = { draft:peek(), extra:peek(), files:peek(), shot:peek(), current:peek(), project:peek() } end
		writingIn = id
		local k = kept[id] or { "", {}, {}, false, true, "" }
		draft:set(k[1]) extra:set(k[2]) files:set(k[3]) shot:set(k[4]) current:set(k[5]) project:set(k[6])
		if carried ~= "" then draft:set(carried) carried = "" end
	end)
end)
-- The tab in front has the chat `id` from here on ("": a new one, false: none).
local function bind(id: any)
	local tb = M.activeTab()
	if tb == nil then return end
	if tb.kind == "agent" then ui.invoke("own_go", if id == "" then `{tb.id},agent` else `{tb.id},agent/{id}`)
	else beside:set_key({ tostring(tb.id) }, id) end
end
-- Shows the chat `id` ("": a new one, nil: the tab's own) beside the page, or on a page of its own where there is none.
function CH.show(id: string?)
	if not CH.enabled() then return end
	if CH.available() or CH.full() then
		if id or not wanted:peek() then bind(id or "") end
		ui.after(120, focus)
	elseif id then
		ui.invoke("own_open", if id == "" then "agent" else "agent/" .. id)
		ui.after(200, focus)
	else M.toast("The chat shows beside a web page. Open one to see it.", "sparkles") end
end
function CH.close() bind(false) end
function CH.toggle()
	if CH.full() then CH.shrink() elseif shown() then CH.close() else CH.show() end
end
-- The chat on a page of its own, and back beside the page it was opened from (or another, if that one is gone).
local cameFrom: number? = nil
function CH.expand()
	local id = wanted:peek() or ""
	cameFrom, carried = M.active:peek(), draft:peek()
	draft:set("")
	ui.invoke("own_open", if id == "" then "agent" else "agent/" .. id)
	ui.after(200, focus)
end
function CH.shrink()
	local page, id = M.activeTab(), wanted:peek() or ""
	local to = M.tab(cameFrom)
	if to == nil or to.kind ~= "web" then
		to = nil
		for _, tb in M.tabs:peek() do
			if tb.kind == "web" and (to == nil or beside:peek()[tostring(to.id)] ~= id) then to = tb end
		end
	end
	if to == nil then M.toast("The chat shows beside a web page. Open one to see it.", "sparkles") return end
	beside:set_key({ tostring(to.id) }, id)
	carried = draft:peek()
	M.activate(to.id)
	ui.invoke("tab_close", page.id)
	ui.after(200, focus)
end
function CH.fresh()
	extra:set({}) files:set({}) shot:set(false) current:set(true)
	CH.show("")
end
function CH.modelMenu()
	CH.show()
	if CH.available() or CH.full() then ui.after(260, function() modelOpen:set(true) end) end
end

-- The chat this window just began: all of it comes in moving.
local born = ""
local function send(words: string?)
	local text = (words or draft:peek()):gsub("^%s+", ""):gsub("%s+$", "")
	if text == "" and #files:peek() == 0 then return end
	if not CH.pick() then CH.addProvider() return end
	local tabs = {}
	local tb = M.activeTab()
	if tb and tb.kind == "web" and goesAlong() then table.insert(tabs, { id = tb.id, title = tb.title, url = tb.url }) end
	for _, id in extra:peek() do
		local x = M.tab(id)
		if x and not (tabs[1] and tabs[1].id == id) then table.insert(tabs, { id = id, title = x.title, url = x.url }) end
	end
	local now = chat:peek()
	-- A new chat's id is made here, so the tab it's said in has it whatever tab comes in front next.
	local old = (now.id or "") ~= "" and now.id == wanted:peek()
	local id = if old then now.id else CH.newId()
	if not old then born = id end
	ui.invoke("chat_send", ui.json.encode { chat = id, text = text, tabs = tabs, files = files:peek(), shot = shot:peek() and #tabs > 0,
		project = if old then now.project else project:peek() })
	if not old then bind(id) end
	if not words then draft:set("") end
	extra:set({}) files:set({}) shot:set(false)
end
local function stop() ui.invoke("chat_stop", chat:peek().id) end
ui.effect(function()
	local f = picked_file:get()
	if (f.n or 0) > 0 then ui.after(0, function() files:set(table.move(files:peek(), 1, #files:peek(), 2, { { path = f.path, name = f.name } })) focus() end) end
end)

---------- Suggestions ----------
-- Ones the person put away stay away (Settings › Assistant brings them back).
local STARTERS = { { "Summarize this page", "book-open" }, { "What are the main points?", "message-circle" }, { "Explain this page simply", "info" } }
local ACTIONS = { { "Find the best price for this", "search" }, { "Compare this with my other tabs", "layers" }, { "Help me fill in this form", "pencil" } }
local starters = ui.computed(function()
	local out, gone = {}, {}
	for _, d in list("dismissed") do gone[d.id] = true end
	local function add(from: { any }, most: number)
		local n = 0
		for _, s in from do if n < most and not gone[s[1]] then n += 1 table.insert(out, s) end end
	end
	if M.pref("ai_starters") == "1" and reads() then add(STARTERS, 2) end
	if M.pref("ai_actions") == "1" and M.pref("ai_browser") == "1" then add(ACTIONS, 1) end
	return out
end)

-- `@` names a tab, `/` a command or a skill: what fits the word being typed at the end of the field.
local function matches(name: string, q: string): boolean return q == "" or name:lower():find(q:lower(), 1, true) ~= nil end
local COMMANDS = {
	{ "new", "New chat", "square-pen", function() CH.fresh() end },
	{ "summary", "Summarize this page", "book-open", function() send(L.now("Summarize this page")) end },
	{ "picture", "Add a picture of the page", "camera", function() shot:set(true) end },
	{ "file", "Add a file", "file", function() ui.invoke("chat_pick") end },
	{ "model", "Change the model", "zap", function() modelOpen:set(true) end },
}
-- What each one does, by its key: a computed holds no functions.
local does: { [string]: () -> () } = {}
local offers = ui.computed(function()
	local text = draft:get()
	if text == "" or text == offerOff:get() then return {} end
	local out = {}
	local at = (" " .. text):match("%s@([^%s@]*)$")
	if at and reads() then
		for _, tb in M.tabs:get() do
			if #out < 6 and tb.kind == "web" and (matches(tb.title or "", at) or matches(tb.host or "", at)) then
				does["t" .. tb.id] = function()
					draft:set((draft:peek():gsub("@[^%s@]*$", "")))
					local now = extra:peek()
					if not table.find(now, tb.id) then extra:set(table.move(now, 1, #now, 2, { tb.id })) end
				end
				table.insert(out, { key = "t" .. tb.id, label = tb.title, tab = tb.id })
			end
		end
		return out
	end
	local cmd = text:match("^/(%S*)$")
	if cmd then
		for _, s in COMMANDS do
			if matches(s[1], cmd) or matches(L.now(s[2]), cmd) then
				does["c" .. s[1]] = function() draft:set("") s[4]() end
				table.insert(out, { key = "c" .. s[1], label = L.f(s[2]), note = "/" .. s[1], icon = s[3] })
			end
		end
		for _, s in list("skills") do
			if matches(s.name, cmd) then
				does["s" .. s.id] = function() draft:set("/" .. s.name .. " ") end
				table.insert(out, { key = "s" .. s.id, label = s.name, note = s.desc, icon = "zap" })
			end
		end
	end
	return out
end)
ui.effect(function() draft:get() offerAt:set(1) end)
local function take(i: number)
	local o = offers:peek()[i]
	if o then does[o.key]() focus() end
end

---------- Small parts ----------
local function chip(lead: any, label: any, off: (() -> ())?, note: any?): any
	return K.row { h = 26, max_w = "100%", pl = 7, pr = if off then 3 else 8, gap = 6, rounded = 7, items = "center", shrink = 1, min_w = 0, bg = c("set_control"),
		lead,
		K.text(label, "small", c("text"), { truncate = true, literal = true, min_w = 0, shrink = 1 }),
		note and K.text(note, "small", c("text_tertiary"), { truncate = true, literal = true, shrink = 0, max_w = 110 }) or nil,
		off and K.iconButton { icon = "x", size = 20, glyph = 11, tip = "Remove", run = off } or nil }
end
local function tabIcon(id: number): any
	local tb = M.tab(id)
	return if tb then require("./bar").favicon(tb, 13) else K.icon("globe", 13, c("text_tertiary"))
end
local function button(label: string, primary: boolean, run: () -> (), icon: string?): any
	return K.button { h = 28, px = 12, gap = 6, rounded = 14, items = "center", shrink = 0, label = label, on_click = run,
		bg = if primary then c("ink") else c("set_control"), color = if primary then c("on_ink") else c("text"),
		hover = { bg = if primary then c("ink_hover") else c("set_control_hover") },
		icon and K.icon(icon, 13) or nil,
		ui.text { L.wrap(label), literal = true, text_size = t("label"), weight = 600, color = "currentColor" } }
end
-- Working: a ring that turns while it's on screen (still with motion reduced).
local spinCount = 0
local function spinner(size: number): any
	spinCount += 1
	local a = ui.state("assistant_spin_" .. spinCount, 0)
	return K.div { w = size, h = size, shrink = 0,
		on_mount = function(el)
			if M.pref("reduce_motion") == "1" then return end
			local function turn() if el.mounted then anime.animate(a, { value = a:peek() + 360, duration = 900, ease = "linear" }) ui.after(900, turn) end end
			turn()
		end,
		K.icon("loader-circle", size, c("text_secondary"), { rotate = a }) }
end

-- The empty chat's picture: a ball in dots, lit from the top left.
local BALL = (function()
	local out, n = {}, 31
	for y = 0, n - 1 do
		for x = 0, n - 1 do
			local dx, dy = (x - 15) / 15, (y - 15) / 15
			local d = dx * dx + dy * dy
			if d <= 1 then
				local z = math.sqrt(1 - d)
				local light = math.clamp(-0.5 * dx - 0.62 * dy + 0.6 * z, 0, 1)
				-- Ordered dither: a 4 by 4 Bayer square.
				local B = { 0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5 }
				local edge = (B[(y % 4) * 4 + x % 4 + 1] + 0.5) / 16
				local r = if light > edge then 0.36 + 0.1 * light else (if d > 0.86 then 0.2 else 0)
				if r > 0 then table.insert(out, string.format('<circle cx="%d" cy="%d" r="%.2f"/>', x, y, r)) end
			end
		end
	end
	return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 -1 33 33" fill="#fff">{table.concat(out)}</svg>`
end)()

---------- What was said ----------
local MONTH = { en = "%b %d", pt = "%d/%m" }
local function day(at: number): string
	local d = os.date("%Y-%m-%d", at)
	if d == os.date("%Y-%m-%d") then return L.f("Today") elseif d == os.date("%Y-%m-%d", os.time() - 86400) then return L.f("Yesterday") end
	return os.date(if L.lang:get() == "pt" then MONTH.pt else MONTH.en, at)
end
-- The items as rows: a day over the first said in it, the steps between two answers together, who answers marked.
local rows = ui.computed(function()
	local all, id, out = items(), chat:get().id or "", {}
	local running, before, i = chat:get().running, "", 1
	local answering = false
	local function add(k: string, at: number, more: any?) table.insert(out, K.merge({ key = `{id}{k}{at}`, k = k, i = at }, more or {})) end
	while i <= #all do
		local it = all[i]
		if it.k == "user" then
			local d = os.date("%Y-%m-%d", it.at or 0)
			if d ~= before then before = d add("day", i) end
			add("user", i)
			answering = false
		else
			if not answering and (it.k == "text" or it.k == "step") then answering = true add("who", i) end
			if it.k == "step" then
				local from = i
				while all[i + 1] and all[i + 1].k == "step" do i += 1 end
				add("steps", from)
			else add(it.k, i) end
		end
		i += 1
	end
	local z = all[#all]
	if running and z and (z.k == "user" or (z.k == "step" and z.state ~= "run" and z.state ~= "ask")) then add("work", #all, { first = z.k == "user" }) end
	return out
end)
-- The steps from `i` on, up to the next thing that isn't one.
local function stepsAt(i: number): { any }
	local out, all = {}, items()
	while all[i] and all[i].k == "step" do table.insert(out, all[i]) i += 1 end
	return out
end
local function doing(s: any): string return L.f(s.verb or "", s.arg or "") end
local function seconds(ms: number): string return if ms < 950 then "<1 s" else `{math.floor(ms / 1000 + 0.5)} s` end

-- What comes while its chat is on screen rises into place, once; what was there when it was opened is just there.
local came: { [string]: boolean } = {}
local before = { id = nil :: any, n = 0 }
local Rise = ui.component(function(p: any)
	local k = ui.use_state(if p.still then 1 else 0)
	return K.div { w_full = true, opacity = k, y = function() return (1 - k:get()) * p.by end, scale = function() return 1 - (1 - k:get()) * p.shrink end, origin = { p.at, 1 },
		on_mount = function() if not p.still then anime.animate(k, { value = 1, duration = p.ms, ease = Tk.ease.enter }) end end, p.child }
end)
local function still(key: string, i: number): boolean
	local id = chat:peek().id
	if before.id ~= id then before.id, before.n = id, if id == born then 0 else #(chat:peek().items or {}) end
	local old = came[key] or i <= before.n or M.pref("reduce_motion") == "1"
	came[key] = true
	return old
end
local function risen(r: any, child: any): any
	local mine = r.k == "user"
	return Rise { still = still(r.key, r.i), by = if mine then 22 else 10, shrink = if mine then 0.06 else 0, at = if mine then 1 else 0, ms = if mine then 420 else 340, child = child }
end

local Row = {}
function Row.day(r: any): any
	return K.row { w_full = true, justify = "center", pt = 4, K.text(function() return day(item(r.i).at or 0) end, "small", c("text_tertiary"), { literal = true }) }
end
function Row.user(r: any): any
	local it = item(r.i)
	local with: any = { gap = 4, items = "end", max_w = "88%" }
	for _, tb in it.tabs or {} do table.insert(with, chip(tabIcon(tb.id), tb.title, nil, (tb.url or ""):match("^https?://([^/]+)"))) end
	for _, f in it.files or {} do table.insert(with, chip(K.icon("file", 13, c("text_secondary")), f.name or "", nil)) end
	return K.column { w_full = true, items = "end", gap = 4,
		#with > 0 and K.column(with) or nil,
		(it.text or "") ~= "" and K.div { max_w = "88%", px = 12, py = 8, rounded = 14, bg = c("active"), selectable = true,
			K.text(function() return item(r.i).text or "" end, "chat", c("text"), { literal = true, wrap = true }) } or nil,
		ui.show(function() return item(r.i).wait == true end, K.text("Added to the answer under way", "small", c("text_tertiary"))) }
end
function Row.who(): any
	return K.row { gap = 6, items = "center", h = 20, K.icon("sparkles", 13, c("text_secondary")),
		K.text("AI answer", "small", c("text_secondary"), { weight = 600 }) }
end
-- An answer as plain words: its Markdown signs gone.
local function plain(md: string): string
	return (md:gsub("\n```[^\n]*", ""):gsub("^```[^\n]*\n", ""):gsub("%[([^%]]+)%]%(([^%)]+)%)", "%1 (%2)"):gsub("%*%*(.-)%*%*", "%1"):gsub("`([^`\n]+)`", "%1"):gsub("\n#+ ", "\n"):gsub("^#+ ", ""))
end
local function saidBefore(i: number): any
	local all = items()
	while i > 0 do if all[i] and all[i].k == "user" then return all[i] end i -= 1 end
	return nil
end
local function answerItems(i: number): { any }
	local it, all = item(i), items()
	local by, asked = it.by or {}, saidBefore(i)
	local out: { any } = {}
	if by.model then table.insert(out, { header = `{by.model} · {L.now(EFFORT[effortAt(by.effort or "")][2])}` }) end
	if by.cache ~= nil then table.insert(out, { header = L.f("Read from cache: {}%", by.cache) }) end
	if by.plan then table.insert(out, { header = "Included in your plan" }) end
	if #out > 0 then table.insert(out, "sep") end
	table.insert(out, { label = "Copy as Markdown", icon = "copy", run = function() ui.clipboard.write(it.text or "") M.toast("Copied") end })
	table.insert(out, { label = "Save as a note", icon = "notebook-pen", sub_w = 200, sub = {
		{ label = "In Documents", icon = "file", run = function() ui.invoke("chat_note", ui.json.encode { chat = chat:peek().id, i = i - 1 }) end },
		{ label = "In what it remembers", icon = "bookmark", disabled = M.pref("ai_memory") ~= "1", run = function()
			CH.edit("memory", CH.newId(), { text = plain(it.text or ""):sub(1, 400), at = os.time() }) M.toast("The assistant will remember it") end } } })
	table.insert(out, { label = "Copy link to this chat", icon = "link", run = function() ui.clipboard.write("perseus://agent/" .. chat:peek().id) M.toast("Copied. It opens on this computer only.") end })
	table.insert(out, "sep")
	-- Only the last answer: what came after another would go with it.
	local last = true
	for j = i + 1, #all do if all[j].k == "user" then last = false end end
	local busy = chat:peek().running
	if last then
		table.insert(out, { label = "Run again", icon = "rotate-cw", disabled = busy, run = function() CH.again() end })
		table.insert(out, { label = "Change what you asked…", icon = "pencil", disabled = busy or asked == nil, run = function() CH.reword(asked) end })
	end
	table.insert(out, { label = "Schedule…", icon = "clock", disabled = asked == nil, run = function() require("./aisettings").automation(nil, asked.text) end })
	table.insert(out, "sep")
	table.insert(out, { label = "Report a problem", icon = "bug", run = function() M.feedback() end })
	return out
end
function CH.again(words: string?) ui.invoke("chat_again", ui.json.encode { chat = chat:peek().id, text = words }) end
function CH.reword(asked: any)
	require("./dialog").ask { icon = "pencil", title = "Change what you asked", text = "The last answer is replaced by a new one.", confirm = "Ask again",
		fields = { { key = "text", label = "Message", value = asked.text, area = true, wide = true } },
		run = function(v: any) if not (v.text or ""):match("%S") then return "Write a message" end CH.again(v.text) end }
end
local menus = 0
function Row.text(r: any): any
	-- Its buttons, once it's whole: shown under the pointer, or when the keyboard is on one.
	local whole = function() local n = items()[r.i + 1] return if n then n.k ~= "step" and n.k ~= "text" else not chat:get().running end
	menus += 1
	local open = ui.state("assistant_answer_menu_" .. menus, false)
	local hot, keyed = ui.state("assistant_answer_hot_" .. menus, false), ui.state("assistant_answer_key_" .. menus, false)
	local a = ui.tween(ui.computed(function() return if hot:get() or keyed:get() or open:get() then 1 else 0 end), { duration = Tk.motion.base })
	local on_key = { on_focus = function() keyed:set(true) end, on_blur = function() keyed:set(false) end }
	local function vote(to: string, icon: string, tip: string): any
		local on = function() return item(r.i).vote == to end
		return K.iconButton { icon = icon, size = 26, glyph = 14, tip = tip, color = function() return if on() then c("text") else c("text_tertiary") end,
			extra = K.merge(on_key, { pressed = on, bg = function() return if on() then c("selected") else "#00000000" end }),
			run = function() ui.invoke("chat_vote", ui.json.encode { chat = chat:peek().id, i = r.i - 1, vote = if on() then "" else to }) end }
	end
	return K.column { w_full = true, gap = 4, selectable = true, on_hover = function(inside: boolean) hot:set(inside) end,
		ui.markdown_view { function() return item(r.i).text or "" end, w_full = true, text_size = t("chat"), line_height = function() return 22 * Tk.textScaleNow() end, color = c("text_body") },
		ui.show(whole, K.row { h = 26, gap = 2, ml = -6, items = "center", opacity = a,
			K.iconButton { icon = "copy", size = 26, glyph = 14, tip = "Copy the answer", color = c("text_tertiary"), extra = on_key, run = function() ui.clipboard.write(plain(item(r.i).text or "")) M.toast("Copied") end },
			ui.show(function() local all = items() for j = r.i + 1, #all do if all[j].k == "user" then return false end end return true end,
				K.iconButton { icon = "history", size = 26, glyph = 14, tip = "Run again", color = c("text_tertiary"), extra = on_key, run = function() CH.again() end }),
			vote("up", "thumbs-up", "Good answer"), vote("down", "thumbs-down", "Not a good answer"),
			K.menu(open, K.iconButton { icon = "ellipsis", size = 26, glyph = 14, tip = "More", color = c("text_tertiary"), extra = on_key, run = ui.toggle(open) }, function() return answerItems(r.i) end, { w = 236, placement = { side = "top", align = "start", offset = 6 } }) }) }
end

local function askCard(s: any): any
	local function answer(how: string) return function() ui.invoke("chat_answer", ui.json.encode { chat = chat:peek().id, step = s.id, how = how }) end end
	local now = function(): any for _, x in items() do if x.id == s.id then return x end end return s end
	return K.column { w_full = true, p = 12, gap = 10, rounded = 12, bg = c("elevated"), border = 1, border_color = c("line_strong"), role = "group", label = "Waiting for your answer",
		K.row { gap = 8, items = "center", K.icon("shield", 14, c("waiting")), K.text("May the assistant do this?", "body", c("text"), { weight = 600, grow = 1 }) },
		K.text(function() return doing(now()) end, "body", c("text"), { literal = true, wrap = true, w_full = true }),
		-- All of it, however long: it's what's being allowed.
		K.div { w_full = true, px = 10, py = 8, rounded = 8, bg = c("inset"), selectable = true,
			K.text(function() return now().detail or "" end, "small", c("text_secondary"), { literal = true, wrap = true, w_full = true, font = "mono" }) },
		K.row { w_full = true, gap = 6, flex_wrap = true,
			button("Allow once", true, answer("once")),
			ui.show(function() return now().always == true end, button("Allow in this chat", false, answer("chat"))),
			button("Don't allow", false, answer("no")) } }
end
local MARK = { done = { "check", "text_tertiary" }, failed = { "x", "error" }, stopped = { "x", "text_tertiary" }, ask = { "shield", "waiting" } }
local function stepLine(s: any): any
	local now = function(): any for _, x in items() do if x.id == s.id then return x end end return s end
	local open = ui.state("assistant_step_" .. s.id, false)
	return K.column { w_full = true, gap = 4,
		K.row { w_full = true, min_h = 24, gap = 8, items = "center", rounded = 6, role = "button", label = function() return doing(now()) end,
			on_click = function() open:set(not open:peek()) end,
			ui.switch(function() return now().state or "run" end, {
				run = function() return spinner(12) end, done = function() return K.icon(MARK.done[1], 12, c(MARK.done[2])) end,
				failed = function() return K.icon(MARK.failed[1], 12, c(MARK.failed[2])) end, stopped = function() return K.icon(MARK.stopped[1], 12, c(MARK.stopped[2])) end,
				ask = function() return K.icon(MARK.ask[1], 12, c(MARK.ask[2])) end }),
			K.text(function() return doing(now()) end, "body", c("text_secondary"), { literal = true, truncate = true, grow = 1, min_w = 0 }),
			K.text(function() local n = now() return if n.ms then seconds(n.ms) else "" end, "small", c("text_tertiary"), { literal = true, shrink = 0 }) },
		ui.show(function() return open:get() and (now().out or "") ~= "" end, function()
			local out = now().out
			local text = K.text(out, "small", c("text_tertiary"), { literal = true, wrap = true, w_full = true, font = "mono" })
			local look = { w_full = true, px = 10, py = 8, rounded = 8, bg = c("inset"), selectable = true, text }
			if #out > 400 then look.h = 160 return ui.scroll(look) end
			return K.div(look)
		end) }
end
function Row.steps(r: any): any
	local open = ui.state("assistant_steps_" .. r.key, M.pref("ai_steps") == "open")
	local all = ui.computed(function() return stepsAt(r.i) end)
	local asking = ui.computed(function()
		local out = {}
		for _, s in all:get() do if s.state == "ask" then table.insert(out, s) end end
		return out
	end)
	local made = ui.computed(function()
		local out = {}
		for _, s in all:get() do if s.file then table.insert(out, s) end end
		return out
	end)
	local function head(): string
		local l = all:get()
		local z = l[#l]
		if not z then return "" end
		if z.state == "ask" then return L.f("Waiting for your answer") end
		if #l == 1 or z.state == "run" then return doing(z) end
		return L.f("{} steps", #l)
	end
	local function note(): string
		local ms, bad = 0, 0
		for _, s in all:get() do ms += s.ms or 0 if s.state == "failed" then bad += 1 end end
		if ms == 0 then return "" end
		return (if bad == 0 then "" elseif bad == #all:get() then L.f("Failed") .. " · " else L.f("{} failed", bad) .. " · ") .. seconds(ms)
	end
	return K.column { w_full = true, gap = 6,
		ui.show(function() return M.pref("ai_steps") ~= "hidden" end, K.row { w_full = true, h = 26, gap = 8, items = "center", rounded = 6, role = "button", expanded = function() return open:get() end,
			label = head, on_click = function() open:set(not open:peek()) end,
			ui.show(function() local l = all:get() return l[#l] ~= nil and l[#l].state == "run" end, spinner(13)),
			K.text(head, "body", c("text_secondary"), { literal = true, truncate = true, shrink = 1, min_w = 0 }),
			K.text(note, "small", c("text_tertiary"), { literal = true, shrink = 0 }),
			K.icon(function() return if open:get() then "chevron-down" else "chevron-right" end, 12, c("text_tertiary")) }),
		ui.show(function() return open:get() and M.pref("ai_steps") ~= "hidden" end, K.column { w_full = true, gap = 2, pl = 10, border_sides = { 0, 0, 0, 1 }, border_color = c("line"),
			ui.each(all, stepLine, { key = function(s) return s.id end }) }),
		ui.each(made, function(s) return K.row { w_full = true, h = 40, px = 12, gap = 10, rounded = 10, items = "center", bg = c("elevated"), border = 1, border_color = c("line"),
			K.icon("file", 15, c("text_secondary")), K.text((s.file:match("[^\\/]+$")), "body", c("text"), { literal = true, truncate = true, grow = 1, min_w = 0 }),
			button("Show in folder", false, function() ui.invoke("chat_file", ui.json.encode { chat = chat:peek().id, path = s.file }) end) } end, { key = function(s) return "f" .. s.id end }),
		ui.each(asking, askCard, { key = function(s) return "a" .. s.id end }) }
end
local function retry() ui.invoke("chat_retry", chat:peek().id) end
function Row.error(r: any): any
	local it = item(r.i)
	return K.column { w_full = true, p = 12, gap = 8, rounded = 12, bg = c("elevated"), border = 1, border_color = c("line_strong"), role = "alert",
		K.row { w_full = true, gap = 8, items = "start", K.icon("info", 14, c("error"), { mt = 2 }),
			K.text(function() return L.f(it.text or "", it.arg or "") end, "body", c("text"), { literal = true, wrap = true, grow = 1, min_w = 0, weight = 500 }) },
		(it.detail or "") ~= "" and K.div { w_full = true, selectable = true, K.text(it.detail:sub(1, 400), "small", c("text_tertiary"), { literal = true, wrap = true, w_full = true, font = "mono" }) } or nil,
		ui.show(function() return #items() == r.i end, K.row { gap = 6, flex_wrap = true,
			button("Try again", true, retry), button("Change model", false, function() modelOpen:set(true) end), button("Providers", false, CH.addProvider) }) }
end
function Row.stopped(r: any): any
	return K.row { w_full = true, gap = 8, items = "center",
		K.text("Stopped. What came before stays.", "small", c("text_tertiary"), { grow = 1, min_w = 0, wrap = true }),
		ui.show(function() return #items() == r.i end, button("Try again", false, retry)) }
end
-- Waiting for the model: after 10 s it says so.
function Row.work(r: any): any
	local slow = ui.state("assistant_slow_" .. r.key, false)
	return K.row { w_full = true, h = 26, gap = 8, items = "center", role = "status",
		on_mount = function() slow:set(false) ui.after(10000, function() slow:set(true) end) end,
		spinner(13), K.text(function()
			if slow:get() then return "Taking longer than usual. You can stop it." end
			return if r.first then "Connecting…" else "Thinking…"
		end, "body", c("text_secondary"), { truncate = true }) }
end

---------- The model's menu ----------
local query = ui.state("assistant_model_query", "")
local models = ui.state("assistant_model_list", false)
-- The mark of the two that run on this computer; the others have none.
local MARKS = { claude_code = "claude", codex = "chatgpt" }
function CH.mark(provider: any, size: number): any
	for _, p in require("./ask").PROVIDERS do if provider and p.id == MARKS[provider.id] then return require("./ask").logo(p, size) end end
	return nil
end
local function providerOf(id: string): any
	for _, p in list("providers") do if p.id == id then return p end end
	return nil
end
local function modelRow(o: any): any
	return K.row { w_full = true, min_h = 32, px = 8, gap = 9, rounded = R.sm, items = "center", hover = { bg = c("selected") }, role = "menuitem", label = o.label,
		focusable = true, on_click = o.run, on_key = function(e) if e.key == "Enter" or e.key == " " then o.run() return true end return false end,
		(o.lead or o.icon) and K.div { w = 18, h = 18, shrink = 0, items = "center", justify = "center", o.lead or K.icon(o.icon, 15, c("text_secondary")) } or nil,
		K.row { grow = 1, min_w = 0, gap = 8, items = "center",
			K.text(o.label, "body", c("text"), { literal = o.literal, truncate = true, shrink = 1, min_w = 0, weight = if o.on then 600 else 500 }),
			o.note and K.text(o.note, "small", c("text_tertiary"), { shrink = 0 }) or nil },
		o.keys and K.text(o.keys, "keys", c("text_muted"), { literal = true, shrink = 0 }) or nil,
		o.on and K.icon("check", 13, c("text")) or nil,
		o.tail }
end
local function head(label: string, keys: string?): any
	return K.row { w_full = true, h = 28, px = 8, items = "center", K.text(label, "small", c("text_tertiary"), { grow = 1, weight = 600 }),
		keys and K.div { h = 18, px = 5, rounded = 5, items = "center", border = 1, border_color = c("line_strong"), K.text(keys, "keys", c("text_muted"), { literal = true }) } or nil }
end
local function rule(): any return K.div { w_full = true, h = 1, my = 6, bg = c("line") } end
local function keysOf(id: string): string?
	local k = M.keysOf(id)[1]
	return if k then (k:gsub("%f[%w]%l", string.upper)) else nil
end
-- How hard it thinks, five stops: a thumb on a dark track, slid or pressed.
local function effortSlider(): any
	local PAD, THUMB = 14, 20
	local function at(): number local p = CH.pick() return if p then effortAt(p.effort) else 2 end
	local function set(n: number) local p = CH.pick() if p then CH.setPick(p.provider.id, p.model, EFFORT[math.clamp(math.floor(n + 0.5), 1, 5)][1]) end end
	local place = ui.state("assistant_effort_at", at())
	place:set(at())
	ui.effect(function()
		local to = at()
		if M.pref("reduce_motion") == "1" then place:set(to) else anime.animate(place, { value = to, duration = 260, ease = Tk.ease.enter }) end
	end)
	local track: any, held = nil, false
	local function slide(e: any) if track then set(1 + (e.x - track.x - PAD) / math.max(1, track.width - 2 * PAD) * 4) end end
	-- The room between the first stop and the last; what stands on a stop is placed in it by percent.
	local stops: any = { absolute = true, left = PAD, right = PAD, top = 0, bottom = 0, pointer_events = false }
	for i = 1, 5 do
		table.insert(stops, K.div { absolute = true, left = `{(i - 1) * 25}%`, top = 9, w = 2, h = 8, x = -1, rounded = 1, bg = c("text_muted"),
			opacity = function() return if math.abs(place:get() - i) < 0.45 then 0 else 0.7 end })
	end
	table.insert(stops, K.div { absolute = true, left = function() return `{(place:get() - 1) * 25}%` end, top = 3, x = -THUMB / 2, w = THUMB, h = THUMB, rounded = 6, bg = c("ink"),
		items = "center", justify = "center", shadow = { x = 0, y = 1, blur = 3, spread = 0, color = "#00000059" }, K.div { w = 2, h = 8, rounded = 1, bg = c("on_ink"), opacity = 0.75 } })
	return K.column { w_full = true, px = 8, pt = 2, pb = 6, gap = 8,
		K.row { w_full = true, h = 20, gap = 7, items = "center", K.text("REASONING", "small", c("text_tertiary"), { grow = 1, weight = 600, letter_spacing = 0.8 }),
			K.div { w = 6, h = 6, rounded = 3, bg = c("done") },
			K.text(function() return EFFORT[at()][2] end, "small", c("text"), { weight = 600 }) },
		K.div { w_full = true, h = 28, relative = true, rounded = 9, bg = c("inset"), border = 1, border_color = c("line_strong"), role = "slider", label = "Reasoning", cursor = "pointer",
			value = at, min = 1, max = 5, step = 1, keyboard = true, on_change = set, focus = { outline = 2, outline_color = c("text_secondary"), outline_offset = 1 },
			on_mount = function(el) track = el end,
			on_press = function(e) held = true slide(e) end, on_release = function() held = false end, on_pointer_move = function(e) if held then slide(e) end end,
			K.div(stops) } }
end
local function modelMenu(): any
	models:set(false)
	query:set("")
	local function close() modelOpen:set(false) end
	-- The loadouts: a model and its reasoning, saved under a name.
	local first = K.column { w_full = true, gap = 0,
		head("Loadouts", keysOf("model_menu")),
		ui.each(ui.computed(function() local out = {} for i, l in list("loadouts") do table.insert(out, { i = i, l = l }) end return out end), function(r: any)
			local l, p = r.l, CH.pick()
			local hot = ui.state("assistant_loadout_hot_" .. r.i, false)
			return K.div { w_full = true, on_hover = function(inside: boolean) hot:set(inside) end, modelRow { label = l.name, literal = true, lead = CH.mark(providerOf(l.provider), 18) or K.icon("layers", 15, c("text_secondary")),
				note = EFFORT[effortAt(l.effort)][2], keys = if r.i <= 4 then keysOf("loadout_" .. r.i) else nil,
				on = p and p.provider.id == l.provider and p.model == l.model and p.effort == l.effort, run = function() CH.loadout(r.i) close() end,
				tail = ui.show(hot, function() return K.iconButton { icon = "x", size = 20, glyph = 12, tip = "Remove", run = function() CH.edit("loadouts", l.id) end } end) } }
		end, { key = function(r) local p = CH.pick() return `{r.i}{r.l.id}{r.l.name}{p and p.model}{p and p.effort}` end }),
		ui.show(function() return #list("loadouts") == 0 end, K.text("Save a model and its reasoning to switch to it with a key.", "small", c("text_tertiary"), { wrap = true, w_full = true, px = 8, pb = 6 })),
		modelRow { label = "New loadout…", icon = "plus", run = function()
			local p = CH.pick()
			close()
			if not p then CH.addProvider() return end
			require("./dialog").ask { icon = "layers", title = "Save this as a loadout", text = `{p.name} · {L.now(EFFORT[effortAt(p.effort)][2])}`, value = p.name, confirm = "Save",
				run = function(v: string) CH.edit("loadouts", CH.newId(), { name = v, provider = p.provider.id, model = p.model, effort = p.effort }) end }
		end },
		rule(),
		modelRow { label = "Models", icon = "search", run = function() models:set(true) end,
			tail = K.row { gap = 6, items = "center", shrink = 1, min_w = 0, K.text(function() local p = CH.pick() return if p then p.name else "" end, "small", c("text_tertiary"), { literal = true, truncate = true, max_w = 130 }),
				K.icon("chevron-right", 12, c("text_muted")) } },
		rule(),
		effortSlider() }
	local found = ui.computed(function()
		local out, q, now = {}, query:get(), CH.pick()
		for _, p in list("providers") do
			local mine = {}
			for _, m in p.models or {} do
				if matches(m.name or m.id, q) or matches(m.id, q) or matches(p.name, q) then
					table.insert(mine, { key = p.id .. "|" .. m.id, label = m.name or m.id, on = now ~= nil and now.provider.id == p.id and now.model == m.id, p = p.id, m = m.id })
				end
			end
			if #mine > 0 or q == "" then table.insert(out, { key = "h" .. p.id, head = p.name, pid = p.id, off = if #mine == 0 then (if p.state == "looking" then "Looking for its models…" else "No models yet. Check it in Settings.") else nil }) end
			-- A provider can have hundreds: the first forty, and the search for the rest.
			for i = 1, math.min(#mine, 40) do table.insert(out, mine[i]) end
		end
		return out
	end)
	local second = K.column { w_full = true, gap = 4,
		modelRow { label = "Show loadouts", icon = "layers", run = function() models:set(false) end },
		K.row { w_full = true, h = 32, px = 10, gap = 8, rounded = 8, items = "center", bg = c("set_control"), K.icon("search", 13, c("text_muted")),
			ui.input { value = query, grow = 1, min_w = 0, bg = "#00000000", border = 0, px = 0, color = c("text"), text_size = t("body"), focus = { border = 0 },
				placeholder = L.now("Search models"), placeholder_color = c("text_muted"), label = "Search models", on_press = function() ui.invoke("window_focus") end, on_mount = function(el) ui.invoke("window_focus") ui.after(40, function() el:focus() end) end,
				on_key = function(e) if e.key == "Escape" then close() return true end return false end } },
		ui.scroll { w_full = true, h = function() return math.min(300, 32 * #found:get() + 8) end, scrollbar = true, K.column { w_full = true, gap = 0,
			ui.each(found, function(o: any)
				if not o.head then return modelRow { label = o.label, literal = true, on = o.on, lead = CH.mark(providerOf(o.p), 18),
					run = function() local now = CH.pick() CH.setPick(o.p, o.m, if now then now.effort else "medium") close() end } end
				return K.column { w_full = true, K.row { w_full = true, h = 28, px = 8, gap = 7, items = "center", CH.mark(providerOf(o.pid), 16), K.text(o.head, "small", c("text_tertiary"), { literal = true, weight = 600 }) },
					o.off and K.text(o.off, "small", c("text_muted"), { px = 8, pb = 4 }) or nil }
			end, { key = function(o) return o.key .. (if o.on then "*" else "") .. (o.off or "") end }),
			ui.show(function() return #found:get() == 0 end, K.text("No model by that name", "small", c("text_tertiary"), { px = 8, py = 8 })) } } }
	return K.column { w_full = true, gap = 0,
		ui.switch(function() return if models:get() then "models" else "main" end, { main = function() return first end, models = function() return second end }),
		rule(),
		modelRow { label = "Connect a provider", icon = "plug", run = function() close() CH.addProvider() end } }
end

---------- The field ----------
local function plusItems(): { any }
	local tabs = {}
	for _, tb in M.tabs:peek() do
		if tb.kind == "web" and #tabs < 14 then
			table.insert(tabs, { label = tb.title, lead = function() return tabIcon(tb.id) end, checked = table.find(extra:peek(), tb.id) ~= nil, run = function()
				local now = table.clone(extra:peek())
				local at = table.find(now, tb.id)
				if at then table.remove(now, at) else table.insert(now, tb.id) end
				extra:set(now)
			end })
		end
	end
	return {
		{ label = "The tab in front", icon = "app-window", checked = goesAlong(), disabled = not reads() or M.pref("ai_attach") ~= "1", run = function() current:set(not current:peek()) end },
		{ label = "Another tab", icon = "layers", disabled = not reads() or #tabs == 0, sub = tabs, sub_w = 260 },
		{ label = "A picture of the page", icon = "camera", checked = shot:peek(), disabled = not reads(), run = function() shot:set(not shot:peek()) if shot:peek() then current:set(true) end end },
		{ label = "A file…", icon = "file", run = function() ui.invoke("chat_pick") end },
		"sep",
		{ label = "Commands and skills", icon = "zap", keys = "/", run = function() draft:set("/") focus() end },
	}
end
-- `use`: a new one takes the chat in front too (made in the panel, not in Settings).
local function editProject(p: any?, use: boolean?)
	require("./dialog").ask { icon = "folder", title = if p then "Edit project" else "New project", confirm = if p then "Save" else "Create",
		text = "Its instructions go with every chat in it.",
		fields = { { key = "name", label = "Name", value = p and p.name, wide = true }, { key = "text", label = "Instructions", value = p and p.text, area = true, wide = true } },
		run = function(v: any)
			if (v.name or ""):match("%S") == nil then return end
			local id = if p then p.id else CH.newId()
			CH.edit("projects", id, { name = v.name, text = v.text })
			if use then CH.setProject(id) end
		end }
end
CH.editProject = editProject
function CH.setProject(id: string)
	project:set(id)
	local now = chat:peek()
	if (now.id or "") ~= "" then ui.invoke("chat_edit", ui.json.encode { id = now.id, project = id }) end
end
local function projectNow(): any
	local now = chat:get()
	local id = if (now.id or "") ~= "" then now.project or "" else project:get()
	for _, p in list("projects") do if p.id == id then return p end end
	return nil
end
local function projectItems(): { any }
	local now = projectNow()
	local out: { any } = { { label = "No project", checked = now == nil, run = function() CH.setProject("") end } }
	for _, p in list("projects") do table.insert(out, { label = p.name, icon = "folder", checked = now ~= nil and now.id == p.id, run = function() CH.setProject(p.id) end }) end
	table.insert(out, "sep")
	if now then table.insert(out, { label = "Edit project…", icon = "pencil", run = function() editProject(now) end }) end
	table.insert(out, { label = "New project…", icon = "folder-plus", run = function() editProject(nil, true) end })
	return out
end
local function small(label: any, open: any, tip: string, lead: any?): any
	return K.row { h = 26, px = 7, gap = 4, rounded = R.sm, items = "center", min_w = 0, shrink = 1, hover = { bg = c("raised") }, role = "button", label = tip, on_click = ui.toggle(open), lead,
		K.text(label, "small", c("text_secondary"), { truncate = true, literal = true, min_w = 0, shrink = 1 }),
		-- Gives way first: the hair the row's sum is short by cut the words' last letters ("Méd…").
		ui.div { w = 1, ml = -4, shrink = 1000 }, K.icon("chevron-down", 11, c("text_tertiary")) }
end
local plusOpen = ui.state("assistant_plus_open", false)
local projectOpen = ui.state("assistant_project_open", false)

-- Where what's said goes, said before it does.
local function goes(): string
	local p = CH.pick()
	if not p then return "" end
	local tb = M.activeTab()
	local n = #extra:get() + (if goesAlong() and tb ~= nil and tb.kind == "web" and not table.find(extra:get(), tb.id) then 1 else 0)
	local base = p.provider.base or ""
	if base:match("^https?://localhost") or base:match("^https?://127%.") then
		return if n > 1 then L.f("Stays on this computer, with the text of {} tabs", n) elseif n == 1 then L.f("Stays on this computer, with one tab's text") else L.f("Stays on this computer")
	end
	return if n > 1 then L.f("Goes to {}, with the text of {} tabs", p.provider.name, n) elseif n == 1 then L.f("Goes to {}, with one tab's text", p.provider.name) else L.f("Goes to {}", p.provider.name)
end
local function keys(e: any): boolean
	local o = offers:peek()
	if #o > 0 then
		if e.key == "ArrowDown" then offerAt:set(offerAt:peek() % #o + 1) return true end
		if e.key == "ArrowUp" then offerAt:set((offerAt:peek() - 2) % #o + 1) return true end
		if e.key == "Enter" or e.key == "Tab" then take(offerAt:peek()) return true end
		if e.key == "Escape" then offerOff:set(draft:peek()) return true end
	end
	if e.key == "Enter" and not (e.shift or e.alt or e.ctrl or e.meta) then send() return true end
	-- The reply offered greyed: Tab writes it, for the person to change or send.
	local guess = chat:peek().predicted
	if e.key == "Tab" and not e.shift and draft:peek() == "" and type(guess) == "string" and not chat:peek().running then draft:set(guess) return true end
	return false
end
local PAGE = 760
CH.sheet = ui.ref()
function CH.pageWidth(): number return math.clamp((CH.sheet.width or 0) - 40, 200, PAGE) end
-- `page`: on a page of its own, one rounded row in the middle; else as wide as the panel.
local function composer(page: boolean?): any
	local running = function() return chat:get().running == true end
	local ready = function() return draft:get():match("%S") ~= nil or #files:get() > 0 end
	-- One line to start with, then as tall as what's typed (`"auto"` starts several lines tall).
	local function tall(): number
		local size = Tk.TYPE.field * Tk.textScaleNow()
		return math.clamp(math.ceil(ui.measure_text(if draft:get() == "" then "M" else draft:get(), { size = size, font = "Geist", max_w = math.max(60, if page then CH.pageWidth() - 116 else width() - 50) }).h) + 16, 36, 180)
	end
	local big = if page then 32 else 28
	local along = K.row { w_full = true, gap = 4, flex_wrap = true, hidden = function() return not goesAlong() and #extra:get() == 0 and #files:get() == 0 end,
			ui.each(ui.computed(function() local tb = M.activeTab() return if goesAlong() and tb and tb.kind == "web" then { tb } else {} end), function(tb: any)
				return chip(tabIcon(tb.id), function() return (M.tab(tb.id) or tb).title or "" end, function() current:set(false) end, tb.host)
			end, { key = function(tb) return `{tb.id}{tb.host}{tb.icon}` end }),
			ui.show(function() return shot:get() and goesAlong() end, chip(K.icon("camera", 13, c("text_secondary")), L.wrap("Picture of the page"), function() shot:set(false) end)),
			ui.each(extra, function(id: number)
				return chip(tabIcon(id), function() return (M.tab(id) or {}).title or "" end, function()
					local now = table.clone(extra:peek())
					local at = table.find(now, id)
					if at then table.remove(now, at) extra:set(now) end
				end)
			end, { key = function(id) return id end }),
			ui.each(files, function(f: any)
				return chip(K.icon("file", 13, c("text_secondary")), f.name, function()
					local now = {}
					for _, x in files:peek() do if x.path ~= f.path then table.insert(now, x) end end
					files:set(now)
				end)
			end, { key = function(f) return f.path end }) }
	local words = ui.textarea { on_mount = function(el) field = el end, value = draft, wrap = true, w_full = true, grow = 1, min_w = 0, h = tall, max_h = 180, px = 6, py = 7, bg = "#00000000", border = 0, focus = { border = 0 },
			color = c("text"), text_size = t("field"), label = "Message to the assistant", placeholder_color = c("text_muted"),
			placeholder = function()
				local now = chat:get()
				if now.running then return L.f("Add to this answer, or change its course…") end
				if type(now.predicted) == "string" then return L.f("{}  (Tab to use)", now.predicted) end
				return L.f("Ask anything, @ for tabs, / for commands")
			end, on_key = keys, on_press = function() ui.invoke("window_focus") end }
	local plus = K.menu(plusOpen, K.iconButton { icon = "plus", size = big, glyph = 15, round = true, tip = "Add to the message", run = ui.toggle(plusOpen) }, plusItems, { w = 230, placement = { side = "top", align = "start", offset = 6 } })
	local stopping = ui.show(running, K.button { h = 28, px = 11, gap = 6, shrink = 0, rounded = 14, items = "center", label = "Stop", bg = c("set_control"), hover = { bg = c("set_control_hover") }, color = c("text"), on_click = stop,
				K.div { w = 9, h = 9, rounded = 2, bg = c("text") }, ui.text { L.wrap("Stop"), literal = true, text_size = t("label"), weight = 600, color = "currentColor" } })
	local sending = K.button { w = big, h = big, shrink = 0, rounded = big / 2, px = 0, items = "center", justify = "center", label = function() return if running() then "Send to this answer" else "Send" end,
				disabled = function() return not ready() end, opacity = function() return if ready() then 1 else 0.4 end, bg = c("ink"), hover = { bg = c("ink_hover") }, color = c("on_ink"),
				on_click = function() send() end, K.icon("arrow-up", 15) }
	local where = K.menu(projectOpen, small(function() local p = projectNow() return if p then p.name else L.f("No project") end, projectOpen, "Project"), projectItems, { w = 220, placement = { side = "top", align = "start", offset = 6 } })
	local model = ui.popover(K.merge(K.panelStyle(290), { open = modelOpen, label = "Model", placement = { side = "top", align = "end", offset = 6 }, p = 6,
			anchor = small(function()
				local p = CH.pick()
				return if p then `{p.name} · {L.f(EFFORT[effortAt(p.effort)][2])}` else L.f("Connect a provider")
			end, modelOpen, "Model and reasoning", ui.each(ui.computed(function() local p = CH.pick() return if p and MARKS[p.provider.id] then { p.provider.id } else {} end),
					function(id: string) return CH.mark({ id = id }, 16) end, { key = function(id) return id end })), build = modelMenu }))
	local note = function(o: any) return K.text(goes, "note", c("text_tertiary"), K.merge({ literal = true, truncate = true, align = "center", px = 6 }, o)) end
	return K.column { w_full = true, px = if page then 0 else 10, pb = if page then 10 else 8, gap = if page then 8 else 4, shrink = 0,
		-- What `@` or `/` can be, over the field.
		ui.show(function() return #offers:get() > 0 end, K.column { w_full = true, p = 4, gap = 0, mb = 4, rounded = R.lg, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_RAISED, role = "listbox", label = "Suggestions",
			ui.each(ui.computed(function() local out = {} for i, o in offers:get() do table.insert(out, { i = i, o = o }) end return out end), function(r: any)
				return K.row { w_full = true, h = 30, px = 8, gap = 8, rounded = R.sm, items = "center", role = "option", label = r.o.label, on_click = function() take(r.i) end,
					on_hover = function(inside) if inside then offerAt:set(r.i) end end,
					bg = function() return if offerAt:get() == r.i then c("selected") else "#00000000" end,
					if r.o.tab then tabIcon(r.o.tab) else K.icon(r.o.icon, 13, c("text_secondary")),
					K.text(r.o.label, "body", c("text"), { literal = true, truncate = true, grow = 1, min_w = 0 }),
					r.o.note and K.text(r.o.note, "small", c("text_tertiary"), { literal = true, truncate = true, max_w = 130 }) or nil }
			end, { key = function(r) return r.i .. r.o.key .. r.o.label end }) }),
		if page then K.column { w_full = true, rounded = 25, bg = c("elevated"), border = 1, border_color = c("line_strong"), px = 8, py = 7, gap = 6,
			along, K.row { w_full = true, gap = 4, items = function() return if tall() < 48 then "center" else "end" end, plus, words, stopping, sending } }
		else K.column { w_full = true, rounded = 16, bg = c("elevated"), border = 1, border_color = c("line_strong"), p = 6, gap = 2,
			along, words, K.row { w_full = true, gap = 6, items = "center", plus, ui.div { grow = 1, h = big, cursor = "text", role = "group", focusable = false, on_click = focus }, stopping, sending } },
		K.row { w_full = true, items = "center", gap = 4, justify = "between", px = if page then 6 else 0, where, page and note { grow = 1, min_w = 0 } or nil, model },
		not page and note { w_full = true } or nil }
end

---------- The panel ----------
local chatsOpen = ui.state("assistant_chats_open", false)
local function rename(ch: any)
	require("./dialog").ask { icon = "pencil", title = "Rename chat", value = ch.title, confirm = "Save", run = function(v: string) ui.invoke("chat_edit", ui.json.encode { id = ch.id, title = v }) end }
end
function CH.delete(ch: any)
	require("./dialog").ask { icon = "trash-2", title = "Delete this chat?", text = L.f("“{}” and what the assistant kept for it can't be brought back.", ch.title), confirm = "Delete",
		run = function() ui.invoke("chat_delete", ch.id) end }
end
CH.rename = rename
function CH.archive(id: string, on: boolean)
	ui.invoke("chat_edit", ui.json.encode { id = id, archived = on })
	if on and wanted:peek() == id then CH.show("") end
	M.toast(if on then "Chat archived" else "Chat back in the list", "archive")
end
local function chatItems(): { any }
	local now, out = chat:peek(), {}
	for _, ch in list("chats") do
		if #out >= 14 then break end
		if not ch.archived then table.insert(out, { label = ch.title, checked = ch.id == now.id, note = if ch.running then L.now("Working") else nil, run = function() CH.show(ch.id) end }) end
	end
	if #out == 0 then table.insert(out, { label = "No chats yet", disabled = true }) end
	if (now.id or "") ~= "" then
		table.insert(out, "sep")
		table.insert(out, { label = "Rename…", icon = "pencil", run = function() rename(now) end })
		table.insert(out, { label = "Archive", icon = "archive", run = function() CH.archive(now.id, true) end })
		table.insert(out, { label = "Delete…", icon = "trash-2", danger = true, run = function() CH.delete(now) end })
	end
	return out
end
local function empty(page: boolean?): any
	local none = function() return CH.pick() == nil end
	return K.column { w_full = true, h_full = true, items = "center", justify = "center", px = 24, gap = 16,
		ui.svg { w = 132, h = 132, shrink = 0, code = BALL, tint = c("text_secondary"), pointer_events = false },
		ui.show(none, K.column { items = "center", gap = 12,
			K.text("Connect a model to start", "heading", c("text"), { weight = 600 }),
			K.text("Use your own key, a server on this computer, or Claude Code or Codex if you have them installed.", "body", c("text_secondary"), { wrap = true, align = "center", max_w = 280 }),
			button("Connect a provider", true, CH.addProvider, "plug") }),
		ui.show(function() return not none() end, K.column { items = "center", gap = 6, w_full = true,
			K.text(if page then "What can I help with?" else "Ask about this page", "heading", c("text"), { weight = 600 }),
			K.text(function() return if page then "Type a question below. Use @ to add a tab you have open." elseif reads() then "Type a question below. The assistant reads the page to answer." else "Type a question below. Reading pages is off in Settings." end, "body", c("text_secondary"), { wrap = true, align = "center", max_w = 280 }),
			not page and K.column { w_full = true, gap = 6, mt = 12, items = "center",
				ui.each(starters, function(s: any)
					return K.row { h = 32, pl = 11, pr = 4, gap = 8, rounded = 16, items = "center", border = 1, border_color = c("line_strong"), hover = { bg = c("raised") }, role = "button", label = s[1],
						on_click = function() send(L.now(s[1])) end,
						K.icon(s[2], 13, c("text_secondary")), K.text(s[1], "body", c("text")),
						K.iconButton { icon = "x", size = 24, glyph = 11, round = true, tip = "Don't suggest this", run = function() CH.edit("dismissed", s[1], {}) end } }
				end, { key = function(s) return s[1] end }) } or nil }) }
end
-- The chats, hung from the name of the one that shows.
local function title(): any
	return K.menu(chatsOpen, K.row { h = 30, px = 8, gap = 5, rounded = R.sm, items = "center", min_w = 0, shrink = 1, hover = { bg = c("raised") }, role = "button", label = "Chats", on_click = ui.toggle(chatsOpen),
		K.text(function() local n = chat:get() return if (n.id or "") == "" or not here() then L.f("New chat") else n.title or "" end, "label", c("text"), { literal = true, weight = 600, truncate = true, min_w = 0, shrink = 1 }),
		K.icon("chevron-down", 12, c("text_tertiary")) }, chatItems, { w = 260 })
end
-- What was said, or what to say first.
local function log(page: boolean?): any
	return K.div { w_full = true, grow = 1, min_h = 0, relative = true,
		ui.show(function() return here() and #items() == 0 end, function() return empty(page) end),
		ui.show(function() return #items() > 0 end, function() return ui.scroll { w_full = true, h_full = true, follow = true, scrollbar = true, overscroll = "contain", fade = { 0, 16 },
			-- shortcut: every row of the chat is built, make it a measured ui.list once chats run to many hundreds.
			K.row { w_full = true, justify = "center", K.column { w = if page then CH.pageWidth else "100%", px = if page then 0 else 14, pt = if page then 24 else 4, pb = 20, gap = 14,
				ui.each(rows, function(r: any) return risen(r, Row[r.k](r)) end, { key = function(r) return r.key end }) } } } end) }
end
CH.parts = { title = title, log = log, composer = composer, day = day, spinner = spinner }
function CH.panel(): any
	return K.div { w = CH.room, h_full = true, shrink = 0, overflow = "hidden", hidden = function() return CH.room:get() < 1 end,
		ui.show(function() return CH.room:get() >= 1 end, function() return K.div { h_full = true, w_full = true,
			pl = function() return if M.right() then S.gutter else 0 end, pr = function() return if M.right() then 0 else S.gutter end,
			-- On the window's own colour, with no edge: the page is the only card.
			K.column { w = width, h_full = true, overflow = "hidden", role = "group", label = "Assistant",
				K.row { w_full = true, h = 44, shrink = 0, pl = 6, pr = 6, gap = 2, items = "center",
					title(),
					K.div { grow = 1 },
					K.iconButton { icon = "square-pen", size = 28, glyph = 14, tip = "New chat", run = CH.fresh },
					K.iconButton { icon = "maximize-2", size = 28, glyph = 14, tip = "Full screen", run = CH.expand },
					K.iconButton { icon = "x", size = 28, glyph = 15, tip = "Close", keys = keysOf("assistant"), run = CH.close } },
				log(),
				composer() } } end) }
end

---------- Over the page ----------
-- What it's using: the page in front (with the ring glow.js draws in it), or a Windows app, always with Stop.
local using = ui.computed(function()
	local tb = M.activeTab()
	for _, r in runs:get() do
		if (r.app or "") ~= "" then return { chat = r.chat, app = r.app } end
		if tb and r.tab == tb.id then return { chat = r.chat, app = "" } end
	end
	return nil
end)
CH.using = using
function CH.pill(center: () -> number): any
	return ui.popover { open = ui.computed(function() return using:get() ~= nil end), at_caret = true, autofocus = false, label = "The assistant is using this page",
		anchor = ui.div { absolute = true, left = center, bottom = 28, w = 1, h = 1, pointer_events = false }, placement = { side = "top", align = "center", offset = 0 },
		w = 372, pl = 14, pr = 8, py = 8, rounded = 24, bg = c("elevated"), border = 1, border_color = c("line_strong"), corner_curve = "continuous", shadow = K.SHADOW_OVERLAY,
		build = function()
			return K.row { w_full = true, gap = 12, items = "center",
				K.icon("mouse-pointer", 15, c("text_secondary")),
				K.column { grow = 1, min_w = 0, gap = 1,
					K.text(function() local u = using:get() return if u and u.app ~= "" then L.f("The assistant is using {}", u.app) else L.f("The assistant is using this page") end, "label", c("text"), { weight = 600, literal = true, truncate = true }),
					K.text(function() local u = using:get() return if u and u.app ~= "" then L.f("Esc stops it anywhere") else L.f("Clicking, typing and filling in forms") end, "small", c("text_secondary"), { literal = true, truncate = true }) },
				button("Stop", false, function() local u = using:peek() if u then ui.invoke("chat_stop", u.chat) end end) }
		end }
end
-- Looked at: no longer new.
ui.effect(function()
	local id = chat:get().id or ""
	if id == "" or not CH.showing(id) or not ui.window.active:get() then return end
	for _, ch in list("chats") do if ch.id == id and ch.unread then ui.invoke("chat_seen", id) end end
end)
-- An answer that came while its chat wasn't in front.
local told = ui.state("assistant_told", 0)
ui.effect(function()
	local d = done:get()
	if (d.n or 0) <= told:peek() then return end
	ui.after(0, function()
		told:set(d.n)
		if CH.showing(d.chat) then return end
		M.toast(L.f("Answer ready: {}", d.title), "sparkles", nil, { label = "Open", run = function() CH.show(d.chat) end })
	end)
end)

return CH
