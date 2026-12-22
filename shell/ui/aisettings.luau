--!nocheck
-- Settings › Assistant and the pages under it (settings.luau's shape: sections of rows). What the assistant may do,
-- who answers, and the lists the host keeps for it (src/assistant): a change is saved at once.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local CH = require("./chat")
local c, t, R = Tk.c, Tk.t, Tk.radius
local A = {}

A.PAGES = {
	{ "ai", "Assistant" }, { "ai_files", "Files and commands" }, { "ai_aware", "Context awareness" }, { "ai_computer", "Computer use" },
	{ "ai_providers", "Providers" }, { "ai_models", "Models" }, { "ai_permissions", "Permissions" }, { "ai_skills", "Skills" }, { "ai_servers", "MCP servers" },
	{ "ai_memory", "Memory" }, { "ai_automations", "Automations" }, { "ai_projects", "Projects" },
}
-- What each page is built from: it's built again when that changes.
local USES = { ai = { "dismissed" }, ai_files = { "folders" }, ai_aware = { "aware" }, ai_computer = { "apps" }, ai_providers = { "providers" }, ai_models = { "providers", "loadouts" },
	ai_skills = { "skills" }, ai_servers = { "servers" }, ai_memory = { "memory" }, ai_automations = { "automations" }, ai_projects = { "projects" } }
local PREFS = { ai = { "ai_on", "ai_voice", "keymap" }, ai_models = { "ai_model" }, ai_files = { "ai_files" }, ai_computer = { "ai_computer" } }
local known = ui.shared("assistant", { off = true })
local function list(name: string): { any } return known:get()[name] or {} end
function A.key(route: string): string
	local out = {}
	for _, name in USES[route] or {} do table.insert(out, ui.json.encode(list(name))) end
	for _, name in PREFS[route] or {} do table.insert(out, M.pref(name)) end
	return table.concat(out, "|") .. L.lang:get()
end

---------- Small parts ----------
local function ask(o: any) require("./dialog").ask(o) end
local function filled(s: any): boolean return type(s) == "string" and s:match("%S") ~= nil end
local function drop(which: string, it: any, name: string, tip: string?): any
	return K.iconButton { icon = "trash-2", size = 28, glyph = 14, tip = tip or "Remove", run = function()
		ask { icon = "trash-2", title = L.f("Remove {}?", name), text = "It can't be brought back.", confirm = "Remove", run = function() CH.edit(which, it.id) end }
	end }
end
local function pencil(run: () -> ()): any return K.iconButton { icon = "pencil", size = 28, glyph = 14, tip = "Edit", run = run } end
local function row(...): any return K.row { gap = 6, items = "center", ... } end
local function choose(get: () -> string, set: (string) -> (), opts: { any }, w: number?): any return K.Select { options = opts, get = get, set = set, w = w or 130 } end
local function none(text: string): any return { info = "", title = text } end
-- The list a page is about, or a line where there's nothing in it.
local function rowsOf(which: string, empty: string, one: (any) -> any): { any }
	local out = {}
	for _, it in list(which) do table.insert(out, one(it)) end
	if #out == 0 then table.insert(out, none(empty)) end
	return out
end
local LEVEL = { { "allow", "Allowed" }, { "ask", "Ask first" }, { "off", "Closed" } }

---------- Pictures, in dots ----------
local BAYER = { 0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5 }
-- A picture `w` by `h` cells of `shade(x, y)`: a place between the first and the last of `inks`, dithered.
local function dither(w: number, h: number, inks: { string }, shade: (number, number) -> number): string
	local out = {}
	for y = 0, h - 1 do
		local run, from = nil, 0
		for x = 0, w do
			local ink = nil
			if x < w then
				local v = math.clamp(shade(x, y), 0, 1) * (#inks - 1)
				local low = math.floor(v)
				ink = inks[math.min(#inks, low + 1 + (if v - low > (BAYER[(y % 4) * 4 + x % 4 + 1] + 0.5) / 16 then 1 else 0))]
			end
			if ink ~= run then
				if run then table.insert(out, `<rect x="{from}" y="{y}" width="{x - from + 0.02}" height="1.02" fill="{run}"/>`) end
				run, from = ink, x
			end
		end
	end
	return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid slice">{table.concat(out)}</svg>`
end
local dusk, sea = nil, nil
local function picture(code: string, ...): any
	return K.div { w_full = true, h = 190, relative = true, overflow = "hidden", items = "center", justify = "center",
		ui.svg { absolute = true, left = 0, top = 0, w = 704, h = 220, code = code, pointer_events = false }, ... }
end
local function awarePicture(): any
	dusk = dusk or dither(128, 40, { "#2B2550", "#5B3A6E", "#A8506B", "#E0805A", "#F6C177" }, function(x, y)
		local dx, dy = x - 92, (y - 25) * 1.05
		local hill = 31 + 3.2 * math.sin(x / 13) + 1.6 * math.sin(x / 5 + 2)
		if y > hill then return 0.02 + (y - hill) * 0.006 end
		if dx * dx + dy * dy < 62 then return 1 end
		return (y / 34) ^ 1.25 * 0.86 + math.max(0, 0.22 - math.sqrt(dx * dx + dy * dy) / 130)
	end)
	local function said(text: string, mine: boolean): any
		return K.div { max_w = 300, px = 12, py = 8, rounded = 13, bg = if mine then "#F3EFE6" else "#201C30F2", self = if mine then "end" else "start",
			K.text(text, "body", if mine then "#221F19" else "#F1EDF8", { wrap = true }) }
	end
	return picture(dusk, K.column { w = 420, gap = 8, z = 1,
		K.text("Example", "small", "#F1EDF8", { weight = 600 }),
		said("What was I looking at before lunch?", true), said("A spreadsheet called Budget, then two hotel pages in Lisbon.", false) })
end
local function computerPicture(): any
	sea = sea or dither(128, 40, { "#12333B", "#1E5560", "#3B8286", "#86B8A6", "#DCE3C4" }, function(x, y)
		return 0.12 + 0.5 * (x / 128) + 0.3 * math.sin(x / 17 + y / 9) * math.cos(y / 11) + (y / 40) * 0.12
	end)
	local function window(name: string, x: number, y: number, w: number, lines: { number }, lit: boolean): any
		local body: any = { p = 12, gap = 7 }
		for _, n in lines do table.insert(body, K.div { w = n, h = 6, rounded = 3, bg = "#26241F2E" }) end
		return K.column { absolute = true, left = x, top = y, w = w, rounded = 10, bg = "#F6F3EB", border = if lit then 2 else 1, border_color = if lit then "#A99FE0" else "#0000001F", overflow = "hidden",
			K.row { h = 24, px = 10, items = "center", bg = "#E7E2D5", K.text(name, "small", "#3A362D", { weight = 600 }) }, K.column(body) }
	end
	return picture(sea, K.div { w = 470, h = 160, relative = true, z = 1,
		window("Calendar", 0, 8, 210, { 150, 120, 165, 90 }, false), window("Notes", 176, 34, 250, { 190, 205, 140 }, true),
		K.row { absolute = true, left = 214, bottom = 0, h = 26, px = 11, gap = 6, rounded = 13, items = "center", bg = "#1C1B22", K.icon("mouse-pointer", 12, "#CFC8F5"),
			K.text(L.f("Using {} · Esc", L.now("Notes")), "small", "#F4F2FB", { literal = true, weight = 500 }) } })
end

---------- Who answers ----------
local PRESETS = {
	{ "Anthropic", "anthropic", "https://api.anthropic.com", "console.anthropic.com" }, { "OpenAI", "openai", "https://api.openai.com/v1", "platform.openai.com" },
	{ "Google Gemini", "openai", "https://generativelanguage.googleapis.com/v1beta/openai", "aistudio.google.com" }, { "OpenRouter", "openai", "https://openrouter.ai/api/v1", "openrouter.ai" },
	{ "DeepSeek", "openai", "https://api.deepseek.com", "platform.deepseek.com" }, { "Groq", "openai", "https://api.groq.com/openai/v1", "console.groq.com" },
	{ "Mistral", "openai", "https://api.mistral.ai/v1", "console.mistral.ai" }, { "Ollama", "openai", "http://localhost:11434/v1", nil }, { "LM Studio", "openai", "http://localhost:1234/v1", nil },
}
local function isLocal(base: string): boolean return base:match("^http://localhost") ~= nil or base:match("^http://127%.") ~= nil end
local function putProvider(id: string, it: any)
	CH.edit("providers", id, it)
	ui.invoke("assistant_models", id)
end
-- A provider's own fields: nothing is asked of a server on this computer but its address.
local function editProvider(p: any, new: boolean, where: string?)
	local fields = {}
	if p.custom or not new then table.insert(fields, { key = "name", label = "Name", value = p.name, wide = true }) end
	if p.custom or isLocal(p.base or "") or not new then table.insert(fields, { key = "base", label = "Address", value = p.base, hint = "https://example.com/v1", wide = true }) end
	table.insert(fields, { key = "key", label = if new then "API key" else "New API key (empty keeps the one saved)", secure = true, wide = true })
	ask { icon = "key-round", title = if new and not p.custom then L.f("Connect {}", p.name) elseif new then "Connect another provider" else L.f("Edit {}", p.name), confirm = if new then "Connect" else "Save",
		text = if isLocal(p.base or "") then "Start it on this computer first. It needs no key." elseif where then L.f("Get a key at {}. It's kept encrypted on this computer.", where) else "The key is kept encrypted on this computer.",
		fields = fields, run = function(v: any)
			local base = (v.base or p.base or ""):gsub("%s", ""):gsub("/+$", "")
			local name = if filled(v.name) then v.name else (if filled(p.name) then p.name else base:match("^https?://([^/:]+)") or "")
			if not base:match("^https://[^/]+") and not isLocal(base) then return "The address must start with https, unless it's on this computer" end
			if new and not isLocal(base) and not filled(v.key) then return "It needs a key to connect" end
			putProvider(p.id, { name = name, kind = p.kind, base = base, key = if filled(v.key) then v.key else nil })
		end }
end
local function providerMenu(): { any }
	local out = {}
	for _, p in PRESETS do
		table.insert(out, { label = p[1], icon = if p[4] then "globe" else "monitor", keys = if p[4] then nil else L.now("On this computer"), run = function()
			local id = CH.newId()
			if isLocal(p[3]) then putProvider(id, { name = p[1], kind = p[2], base = p[3] }) else editProvider({ id = id, name = p[1], kind = p[2], base = p[3] }, true, p[4]) end
		end })
	end
	table.insert(out, "sep")
	table.insert(out, { label = "Another, by address…", icon = "plus", run = function() editProvider({ id = CH.newId(), name = "", kind = "openai", base = "", custom = true }, true) end })
	return out
end
local function providerState(p: any): string
	local n = #(p.models or {})
	if p.kind == "claude_code" or p.kind == "codex" then return L.f("Found on this computer, with the account it's signed in to") end
	if p.state == "looking" then return L.f("Looking for its models…") end
	if p.state == "failed" then return L.f(p.error or "", p.name) .. (if filled(p.detail) then " (" .. p.detail:sub(1, 160) .. ")" else "") end
	return if n == 1 then L.f("Ready, 1 model") else L.f("Ready, {} models", n)
end
local function providers(): { any }
	return { { nil, rowsOf("providers", "None yet. Connect one to use the assistant.", function(p)
		local own = p.kind == "claude_code" or p.kind == "codex"
		return { title = p.name, desc = providerState(p), icon = if own then "square-terminal" elseif isLocal(p.base or "") then "monitor" else "globe",
			node = if own then K.icon("check", 14, c("text_secondary")) else row(
				K.iconButton { icon = "rotate-cw", size = 28, glyph = 14, tip = "Look for its models again", run = function() ui.invoke("assistant_models", p.id) end },
				pencil(function() editProvider(p, false) end), drop("providers", p, p.name)) }
	end) }, { nil, { { btn = "Connect…", title = "Connect a provider", desc = "With your own key, or a server on this computer. What you ask, and the pages that go with it, are sent to the provider you pick.", menu = providerMenu, run = function() return true end } } } }
end
local function modelsPage(): { any }
	local p = CH.pick()
	if not p then return { { nil, { { link = "ai_providers", icon = "plug", title = "Connect a provider", desc = "The models come with it." } } } } end
	local opts = {}
	for _, x in list("providers") do table.insert(opts, { x.id, x.name }) end
	local mine = {}
	for i, m in p.provider.models or {} do if i <= 200 then table.insert(mine, { m.id, m.name or m.id }) end end
	return { { nil, {
		{ title = "Provider", node = choose(function() return CH.pick().provider.id end, function(id) CH.setPick(id, "", p.effort) end, opts, 180) },
		{ title = "Model", desc = "For new messages, in every chat.", node = choose(function() return CH.pick().model end, function(id) CH.setPick(p.provider.id, id, p.effort) end, mine, 220) },
		{ title = "Reasoning", desc = "More takes longer and costs more. Models that can't change it ignore it.", node = choose(function() return CH.pick().effort end, function(e) CH.setPick(p.provider.id, p.model, e) end, CH.EFFORT, 130) } } },
		{ "Loadouts", rowsOf("loadouts", "None yet. Save one from the model menu in the panel.", function(l)
			local on = ""
			for _, x in list("providers") do if x.id == l.provider then on = x.name end end
			return { title = l.name, desc = `{on} · {l.model}`, icon = "layers", node = row(pencil(function()
				ask { icon = "layers", title = "Rename loadout", value = l.name, confirm = "Save", run = function(v) CH.edit("loadouts", l.id, { name = v }) end }
			end), drop("loadouts", l, l.name)) }
		end), desc = "The first four have keys: Ctrl+Shift+1 to Ctrl+Shift+4." } }
end

---------- The lists the person writes ----------
local function editSkill(s: any?)
	ask { icon = "zap", title = if s then "Edit skill" else "New skill", confirm = if s then "Save" else "Create", text = "Type / and its name in the chat, or the assistant uses it when it fits.",
		fields = { { key = "name", label = "Name", value = s and s.name, hint = "translate-email" }, { key = "desc", label = "When to use it", value = s and s.desc },
			{ key = "text", label = "What to do", value = s and s.text, area = true, wide = true } },
		run = function(v)
			local name = (v.name or ""):gsub("^/", ""):gsub("%s+", "-")
			if name == "" or not filled(v.text) then return "A skill needs a name and what to do" end
			CH.edit("skills", if s then s.id else CH.newId(), { name = name, desc = v.desc, text = v.text })
		end }
end
local function editServer(s: any?)
	ask { icon = "server", title = if s then "Edit server" else "New MCP server", confirm = if s then "Save" else "Add",
		text = "An address, or a command that runs on this computer. Only add one you trust: it sees what the assistant sends it.",
		fields = { { key = "name", label = "Name", value = s and s.name, wide = true }, { key = "at", label = "Address or command", value = s and s.at, hint = "https://example.com/mcp", wide = true },
			{ key = "token", label = if s then "New token (empty keeps the one saved)" else "Token, if it asks for one", secure = true, wide = true } },
		run = function(v)
			if not filled(v.name) or not filled(v.at) then return "A server needs a name and an address or command" end
			CH.edit("servers", if s then s.id else CH.newId(), { name = v.name, at = v.at, token = if filled(v.token) then v.token else nil, on = if s then s.on ~= false else true })
		end }
end
local DAYS = { { "all", "Every day" }, { "week", "Weekdays" }, { "1", "Mondays" }, { "2", "Tuesdays" }, { "3", "Wednesdays" }, { "4", "Thursdays" }, { "5", "Fridays" }, { "6", "Saturdays" }, { "0", "Sundays" } }
-- `prompt`: what a new one starts with.
local function editAutomation(a: any?, prompt: string?)
	ask { icon = "clock", title = if a then "Edit automation" else "New automation", confirm = if a then "Save" else "Create", text = "It starts a chat with these words at that time, while Perseus is open.",
		fields = { { key = "name", label = "Name", value = a and a.name }, { key = "time", label = "Time", value = if a then a.time else "09:00", hint = "09:00" },
			{ key = "prompt", label = "What to ask", value = if a then a.prompt else prompt, area = true, wide = true } },
		run = function(v)
			local h, m = (v.time or ""):match("^%s*(%d%d?):(%d%d)%s*$")
			if not h or tonumber(h) > 23 or tonumber(m) > 59 then return "Write the time as 09:00" end
			if not filled(v.prompt) then return "Say what to ask" end
			local time = string.format("%02d:%s", tonumber(h), m)
			-- New, or moved to a time already gone by today: its first run is tomorrow's.
			CH.edit("automations", if a then a.id else CH.newId(), { name = if filled(v.name) then v.name else v.prompt:sub(1, 40), time = time, prompt = v.prompt,
				days = if a then a.days else "all", on = if a then a.on ~= false else true, last = if time <= os.date("%H:%M") then os.date("%Y-%m-%d") else (a and a.last) or "" })
		end }
end
A.automation = editAutomation
local function editFact(m: any?)
	ask { icon = "bookmark", title = if m then "Edit what it remembers" else "Something to remember", value = if m then m.text else "", confirm = "Save", run = function(v) CH.edit("memory", if m then m.id else CH.newId(), { text = v, at = os.time() }) end }
end

---------- The pages ----------
function A.sections(id: string, recorder: (any) -> any): { any }
	local on = M.pref("ai_on") == "1"
	if id == "ai" then
		local keys = nil
		for _, sc in M.SHORTCUTS do if sc[1] == "assistant" then keys = sc end end
		local out = { { nil, {
			{ sw = "ai_on", title = "AI features", desc = "Off, the panel goes and nothing is sent to a model." },
			{ sw = "ai_chats", title = "Keep chats", desc = "On this computer. Off, a chat is gone when Perseus closes.", off = not on },
			{ sw = "ai_browser", title = "Use the browser", desc = "It can open pages, click and type in them, after you allow it.", off = not on },
			{ sw = "ai_read", title = "Read pages", desc = "It can read the tabs you add and the ones it opens.", off = not on } } },
			{ "Side panel", {
				{ title = "Open or close", node = recorder(keys), off = not on },
				{ sw = "assistant_button", title = "Button in the toolbar", off = not on },
				{ sw = "ai_panel_start", title = "Open when Perseus starts", off = not on },
				{ sw = "ai_attach", title = "Add the tab in front", desc = "Its text goes with your message. You can take it off each time.", off = not on } } },
			{ "Chats", {
				{ sel = "ai_steps", title = "Steps while it works", w = 140, opts = { { "folded", "Folded" }, { "open", "Open" }, { "hidden", "Hidden" } } },
				{ sel = "ai_style", title = "Writing style", w = 140, opts = { { "default", "Default" }, { "short", "Short" }, { "full", "Detailed" }, { "plain", "Simple words" } } },
				{ sel = "ai_reply", title = "Reply language", w = 200, opts = { { "same", "Same as your message" }, { "en", "English" }, { "pt", "Português" } } },
				{ sw = "ai_voice", title = "Write like me", desc = "What it drafts for you to send follows samples of your writing." } } },
			{ "Suggestions", {
				{ sw = "ai_starters", title = "Questions for a new chat" },
				{ sw = "ai_actions", title = "Suggest actions", desc = "It offers a next thing to do, and waits for your yes." },
				{ sw = "ai_predict", title = "Predict replies", desc = "Shows what you may say next. Tab takes it; nothing is sent until you do. It uses a little more of your model." },
				{ title = "Suggestions you put away", desc = if #list("dismissed") == 0 then "None" else L.f("{} put away", #list("dismissed")), btn = "Bring back", off = #list("dismissed") == 0,
					run = function() for _, d in table.clone(list("dismissed")) do CH.edit("dismissed", d.id) end end } } },
			{ "Web search", { { sel = "ai_search", title = "Search the web with", desc = "What it searches for is sent to Exa.", w = 140, opts = { { "exa", "Exa" }, { "off", "Off" } } } } },
			{ "Automations", { { link = "ai_automations", icon = "clock", title = "Automations", desc = "Questions it asks itself at set times." } } } }
		if M.pref("ai_voice") == "1" then
			table.insert(out[3][2], { title = "Samples of your writing", desc = if filled(M.pref("ai_voice_text")) then "Saved on this computer. They go with your messages." else "None yet. Paste a few messages you wrote.", btn = "Edit samples", run = function()
				ask { icon = "pencil", title = "Samples of your writing", confirm = "Save", fields = { { key = "text", label = "A few messages or emails you wrote", value = M.pref("ai_voice_text"), area = true, wide = true } },
					run = function(v) M.setPref("ai_voice_text", v.text) end }
			end })
		end
		return out
	elseif id == "ai_files" then
		local mode = M.pref("ai_files")
		local out = { { nil, { { seg = "ai_files", title = "What it can reach", opts = { { "chat", "This chat only" }, { "folders", "My folders" }, { "full", "Full access" } },
			desc = if mode == "chat" then "Files you attach, and those it makes. It can't run commands." elseif mode == "folders" then "The folders below, as each one says." else "Every folder on this computer. It still asks before changing a file that's there." } } } }
		if mode ~= "chat" then
			table.insert(out, { "Commands", { { icon = "square-terminal", title = "Every command is shown before it runs", desc = "Windows can't hold a command to one folder, so each waits for your yes, whatever is set above." } } })
		end
		if mode == "folders" then
			local rows = rowsOf("folders", "No folders yet", function(f)
				return { icon = "folder", title = f.path:match("[^\\/]+$") or f.path, desc = f.path, node = row(
					choose(function() return f.level end, function(v) CH.edit("folders", f.id, { level = v }) end, LEVEL, 120),
					K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Remove", run = function() CH.edit("folders", f.id) end }) }
			end)
			table.insert(rows, { btn = "Add folder…", title = "Another folder", run = function() ui.invoke("assistant_folder") end })
			table.insert(out, { "Folders", rows, desc = "With Ask first, it can still save a new document you ask for. It asks before opening or changing what's there." })
		end
		return out
	elseif id == "ai_aware" then
		local rows = {}
		for i, a in list("aware") do
			if i <= 12 then table.insert(rows, { title = if filled(a.title) then a.title else a.app, desc = `{a.app} · {os.date("%H:%M", a.from)}–{os.date("%H:%M", a.to)}` }) end
		end
		if #rows == 0 then table.insert(rows, none("Nothing kept")) end
		return { { nil, { { el = awarePicture }, { sw = "ai_aware", title = "Context awareness", desc = "Keeps the name of the window in front and when, for 7 days, on this computer. Never what's on screen. Private windows are left out." } } },
			{ "Kept lately", rows, { "Forget it all", function()
				ask { icon = "trash-2", title = "Forget what was kept?", text = "It can't be brought back.", confirm = "Forget", run = function() ui.invoke("assistant_forget_activity") end }
			end, "trash-2" }, desc = "It reaches your model only when you ask about what you were doing." } }
	elseif id == "ai_computer" then
		local out = { { nil, { { el = computerPicture }, { sw = "ai_computer", title = "Computer use", desc = "It can look at other apps' windows, click and type in them. Press Esc at any time to stop it." } } } }
		if M.pref("ai_computer") == "1" then
			local rows = rowsOf("apps", "None set apart", function(a)
				return { icon = "app-window", title = a.name, node = row(choose(function() return a.level end, function(v) CH.edit("apps", a.id, { level = v }) end, LEVEL, 120),
					K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Remove", run = function() CH.edit("apps", a.id) end }) }
			end)
			table.insert(rows, { btn = "Add…", title = "An app with its own rule", run = function()
				ask { icon = "app-window", title = "Which app?", text = "Its name as Windows shows it, like Notepad.", value = "", confirm = "Add", run = function(v) CH.edit("apps", v:lower(), { name = v, level = "ask" }) end }
			end })
			table.insert(rows, { sel = "ai_apps_other", title = "Other apps", w = 120, opts = LEVEL })
			table.insert(out, { "Apps", rows, desc = "Terminals, password managers and Windows' own settings stay closed to it." })
		end
		return out
	elseif id == "ai_providers" then return providers()
	elseif id == "ai_models" then return modelsPage()
	elseif id == "ai_permissions" then
		return { { nil, { { sel = "ai_perm_pages", title = "Using a page", desc = "Before it clicks or types on a site.", w = 190, opts = { { "each", "Ask every time" }, { "site", "Ask once for each site" }, { "allow", "Allowed" } } },
			{ link = "ai_files", icon = "folder", title = "Files and commands", desc = "Folders it can open, and commands." },
			{ link = "ai_computer", icon = "app-window", title = "Computer use", desc = "Apps it can use." },
			{ link = "ai_servers", icon = "server", title = "MCP servers", desc = "Whose tools it uses without asking." } } },
			{ "Always asked", { { icon = "square-terminal", title = "Running a command" }, { icon = "file", title = "Changing a file that's already there" }, { icon = "lock", title = "Passwords, codes and cards", desc = "It never fills those in: it asks you to." } },
				desc = "What you allow in a chat ends when Perseus closes." } }
	elseif id == "ai_skills" then
		return { { nil, rowsOf("skills", "None yet", function(s) return { icon = "zap", title = "/" .. s.name, desc = s.desc, node = row(pencil(function() editSkill(s) end), drop("skills", s, "/" .. s.name)) } end) },
			{ nil, { { btn = "New skill…", title = "Teach it a task", desc = "Instructions you'd otherwise type again each time.", run = function() editSkill(nil) end } } } }
	elseif id == "ai_servers" then
		local rows = {}
		for _, s in list("servers") do
			table.insert(rows, { icon = "server", title = s.name, desc = s.at, node = row(pencil(function() editServer(s) end), drop("servers", s, s.name),
				K.switch(function() return s.on ~= false end, function(v) CH.edit("servers", s.id, { on = v }) end)) })
			table.insert(rows, { title = L.f("Use {} without asking", s.name), desc = "Off, each of its tools waits for your yes.", node = K.switch(function() return s.trust == true end, function(v) CH.edit("servers", s.id, { trust = v }) end) })
		end
		if #rows == 0 then table.insert(rows, none("None yet")) end
		return { { nil, rows }, { nil, { { btn = "Add server…", title = "Give it more tools", desc = "A server that speaks MCP, by its address or a command.", run = function() editServer(nil) end } } } }
	elseif id == "ai_memory" then
		return { { nil, { { sw = "ai_memory", title = "Memory", desc = "It keeps what you ask it to remember, and it goes with your messages." } } },
			{ "Remembered", rowsOf("memory", "Nothing yet", function(m) return { title = m.text, node = row(pencil(function() editFact(m) end), drop("memory", m, L.now("this"), "Forget")) } end) },
			{ nil, { { btn = "Add…", title = "Tell it something to remember", run = function() editFact(nil) end } } } }
	elseif id == "ai_automations" then
		return { { nil, rowsOf("automations", "None yet", function(a)
			return { icon = "clock", title = a.name, desc = `{a.time} · {a.prompt}`, node = row(choose(function() return a.days or "all" end, function(v) CH.edit("automations", a.id, { days = v }) end, DAYS, 130),
				pencil(function() editAutomation(a) end), drop("automations", a, a.name), K.switch(function() return a.on ~= false end, function(v) CH.edit("automations", a.id, { on = v }) end)) }
		end) }, { nil, { { btn = "New automation…", title = "Ask something at a set time", desc = "It runs while Perseus is open; one missed today runs when you open it. What needs your yes waits for it.", run = function() editAutomation(nil) end } } } }
	elseif id == "ai_projects" then
		return { { nil, rowsOf("projects", "None yet", function(p) return { icon = "folder", title = p.name, desc = p.text, node = row(pencil(function() CH.editProject(p) end), drop("projects", p, p.name)) } end) },
			{ nil, { { btn = "New project…", title = "Chats with the same instructions", desc = "Pick the project under the message field.", run = function() CH.editProject(nil) end } } } }
	end
	return {}
end

return A
