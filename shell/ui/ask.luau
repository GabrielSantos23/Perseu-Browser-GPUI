--!nocheck
-- Ask: the new tab's field and the command menu switch between Search and Ask. Asked, what's typed opens as a chat
-- with the assistant picked in Settings › Ask AI (ChatGPT until another is), on its own site: nothing is sent anywhere
-- else.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local c, t, R = Tk.c, Tk.t, Tk.radius
local A = {}

-- The assistants' marks (lobe-icons and Simple Icons, filled, 24 square), white on their tiles.
local LOGO = {
	chatgpt = [[<path d="M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"/>]],
	claude = [[<path d="m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z"/>]],
	perplexity = [[<path d="M22.3977 7.0896h-2.3106V.0676l-7.5094 6.3542V.1577h-1.1554v6.1966L4.4904 0v7.0896H1.6023v10.3976h2.8882V24l6.932-6.3591v6.2005h1.1554v-6.0469l6.9318 6.1807v-6.4879h2.8882V7.0896zm-3.4657-4.531v4.531h-5.355l5.355-4.531zm-13.2862.0676 4.8691 4.4634H5.6458V2.6262zM2.7576 16.332V8.245h7.8476l-6.1149 6.1147v1.9723H2.7576zm2.8882 5.0404v-3.8852h.0001v-2.6488l5.7763-5.7764v7.0111l-5.7764 5.2993zm12.7086.0248-5.7766-5.1509V9.0618l5.7766 5.7766v6.5588zm2.8882-5.0652h-1.733v-1.9723L13.3948 8.245h7.8478v8.087z"/>]],
	copilot = [[<path d="M16.295 5.29l-0.242 0.986h-2.32c-1.721 0-3.22 1.197-3.638 2.902l-2.101 8.593H3.798c-2.44 0-4.229-2.342-3.637-4.761l2.106-8.612c0.557-2.274 2.556-3.87 4.85-3.87h5.54c2.44 0 4.23 2.343 3.638 4.761"/><path d="M7.752 18.758l0.242-0.986h2.321c1.72 0 3.22-1.197 3.637-2.903l2.102-8.593h4.196c2.439 0 4.228 2.343 3.637 4.762l-2.107 8.611c-0.556 2.274-2.555 3.87-4.85 3.87h-5.54c-2.44 0-4.229-2.342-3.638-4.761"/>]],
	grok = [[<path d="M9.27 15.29l7.978-5.897c.391-.29.95-.177 1.137.272.98 2.369.542 5.215-1.41 7.169-1.951 1.954-4.667 2.382-7.149 1.406l-2.711 1.257c3.889 2.661 8.611 2.003 11.562-.953 2.341-2.344 3.066-5.539 2.388-8.42l.006.007c-.983-4.232.242-5.924 2.75-9.383.06-.082.12-.164.179-.248l-3.301 3.305v-.01L9.267 15.292M7.623 16.723c-2.792-2.67-2.31-6.801.071-9.184 1.761-1.763 4.647-2.483 7.166-1.425l2.705-1.25a7.808 7.808 0 00-1.829-1A8.975 8.975 0 005.984 5.83c-2.533 2.536-3.33 6.436-1.962 9.764 1.022 2.487-.653 4.246-2.34 6.022-.599.63-1.199 1.259-1.682 1.925l7.62-6.815"/>]],
	gemini = [[<path d="M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z"/>]],
	lechat = [[<path d="M17.143 3.429v3.428h-3.429v3.429h-3.428V6.857H6.857V3.43H3.43v13.714H0v3.428h10.286v-3.428H6.857v-3.429h3.429v3.429h3.429v-3.429h3.428v3.429h-3.428v3.428H24v-3.428h-3.43V3.429z"/>]],
}

-- id, name, the site, where a question goes (%s: the question), the tile's colour.
A.PROVIDERS = {
	{ id = "chatgpt", name = "ChatGPT", site = "chatgpt.com", url = "https://chatgpt.com/?q=%s", tile = "#0D0D0D" },
	-- Gemini takes no question in its address: the host types it into the page (zgx_host.rs `ask_gemini`).
	{ id = "gemini", name = "Gemini", site = "gemini.google.com", tile = "#1A73E8" },
	{ id = "claude", name = "Claude", site = "claude.ai", url = "https://claude.ai/new?q=%s", tile = "#D97757" },
	{ id = "perplexity", name = "Perplexity", site = "perplexity.ai", url = "https://www.perplexity.ai/search?q=%s", tile = "#1F7A80" },
	{ id = "copilot", name = "Copilot", site = "copilot.microsoft.com", url = "https://copilot.microsoft.com/?q=%s", tile = "#2B5FD9" },
	{ id = "grok", name = "Grok", site = "grok.com", url = "https://grok.com/?q=%s", tile = "#0D0D0D" },
	{ id = "lechat", name = "Le Chat", site = "chat.mistral.ai", url = "https://chat.mistral.ai/chat?q=%s", tile = "#E8590C" },
}

-- Whether the fields ask (else they search): one switch for both.
A.mode = ui.state("ask_mode", false)

function A.provider(): any
	local id = M.pref("ask_provider")
	for _, p in A.PROVIDERS do if p.id == id then return p end end
	return A.PROVIDERS[1]
end

local function encode(s: string): string
	return (s:gsub("[^%w%-_%.~]", function(ch) return string.format("%%%02X", string.byte(ch)) end))
end
-- The chat for question `q`; `here`: in the tab it's asked from (the new tab's own field), else as Settings says.
function A.send(q: string, here: boolean?)
	q = q:gsub("^%s+", ""):gsub("%s+$", "")
	if q == "" then return end
	local p = A.provider()
	local current = here or M.pref("ask_open") == "current"
	if not p.url then ui.invoke("ask_gemini", (if current then "here\n" else "tab\n") .. q) return end
	local url = string.format(p.url, encode(q))
	if current then M.navigate(url) else ui.invoke("tab_open", url) end
end

-- A question about the page in front: its text goes into the assistant's message box in a new tab, with the question,
-- and waits there to be sent.
function A.page()
	if not M.inPage() then return end
	local p = A.provider()
	require("./dialog").ask { icon = "sparkles", title = L.f("Ask {} about this page", p.name),
		text = L.f("The text of this page goes into a new chat on {}. You send it from there.", p.site),
		value = L.now("Summarize this page"), confirm = "Open chat",
		run = function(q: string) ui.invoke("page_ask", `https://{p.site}/\n{q}`) end }
end

-- A field opens: in Search unless the last mode is kept.
-- Settings › Tabs › New tabs open in: Search, Ask, or the last one used (as Ask's Remember says too).
function A.fieldOpened()
	local mode = M.pref("newtab_mode")
	if mode == "ask" then A.mode:set(true)
	elseif mode ~= "last" and M.pref("ask_remember") ~= "1" then A.mode:set(false) end
end
-- Tab in a field flips Search and Ask (Settings may turn that off); true when it took the key.
function A.key(e: any): boolean
	if e.key == "Tab" and M.pref("ask_tab") ~= "0" then A.mode:set(not A.mode:peek()) return true end
	return false
end
function A.placeholder(search: string): () -> string
	return function()
		if A.mode:get() then return L.f("Ask {}", A.provider().name) end
		return L.now(search)
	end
end

local function logoSvg(id: string): string
	return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff" fill-rule="evenodd">{LOGO[id]}</svg>`
end

-- The field's switch (the person's reference): Search | Ask on a dark track, the one that's on a raised pill sliding
-- under it; Ask wears the chosen assistant's mark.
A.switch = ui.component(function()
	local H, labels = 30, { L.now("Search"), "Ask" }
	local widths = { math.max(56, L.longest("Search") * 7.2 + 38), 64 }
	local x = ui.use_state(0)
	ui.effect(function()
		anime.animate(x, { value = if A.mode:get() then widths[1] else 0, duration = Tk.motion.medium, ease = Tk.ease.out })
	end)
	local function opt(i: number, icon: any): any
		local on = function() return A.mode:get() == (i == 2) end
		local color = function() return if on() then c("text") else c("text_secondary") end
		return ui.div { w = widths[i], h = H - 6, items = "center", justify = "center", direction = "row", gap = 6, z = 1,
			role = "radio", checked = on, label = if i == 1 then "Search" else "Ask AI",
			on_click = function() A.mode:set(i == 2) end,
			icon(color),
			ui.text { if i == 1 then L.wrap("Search") else labels[2], literal = true, text_size = t("body"), pointer_events = false,
				weight = function() return if on() then 600 else 500 end, color = color } }
	end
	return ui.div { h = H, p = 2, rounded = H / 2, bg = c("page"), border = 1, border_color = c("line"), relative = true, shrink = 0,
		direction = "row", items = "center", role = "radiogroup", label = "Search or Ask",
		ui.div { absolute = true, top = 2, left = function() return 2 + x:get() end, w = function() return if A.mode:get() then widths[2] else widths[1] end,
			h = H - 6, rounded = (H - 6) / 2, bg = c("raised"), border = 1, border_color = c("line"), pointer_events = false,
			shadow = { x = 0, y = 1, blur = 2, spread = 0, color = "#0000002E" } },
		opt(1, function(color) return K.icon("search", 13, color) end),
		opt(2, function(color) return ui.svg { w = 13, h = 13, shrink = 0, pointer_events = false, tint = color,
			src = function() return "code:" .. logoSvg(A.provider().id) end } end) }
end)

---------- Settings › Ask AI ----------

-- The assistant's mark, white on its tile.
function A.logo(p: any, size: number): any
	local glyph = math.floor(size * 0.6)
	return K.div { w = size, h = size, rounded = math.floor(size / 4), shrink = 0, items = "center", justify = "center", bg = p.tile,
		border = 1, border_color = "#FFFFFF1A",
		ui.svg { w = glyph, h = glyph, pointer_events = false,
			code = logoSvg(p.id) } }
end

-- One assistant as a Settings row: its logo, name (Default when it's the one), site; a press picks it.
local function providerRow(p: any, last: boolean): any
	local picked = function() return A.provider().id == p.id end
	local function pick() M.setPref("ask_provider", p.id) end
	return K.row { w_full = true, h = 60, px = 16, gap = 12, items = "center",
		role = "radio", checked = picked, focusable = true, label = p.name,
		hover = { bg = c("raised") },
		border_sides = if last then { 0, 0, 0, 0 } else { 0, 0, 1, 0 }, border_color = c("line"),
		on_click = pick,
		on_key = function(e) if e.key == "Enter" or e.key == " " then pick() return true end return false end,
		A.logo(p, 32),
		K.column { grow = 1, min_w = 0, gap = 2,
			K.row { gap = 8, items = "center",
				ui.text { p.name, text_size = t("body"), weight = 500, color = c("text"), literal = true },
				ui.show(picked, K.div { h = 18, px = 6, rounded = 5, items = "center", bg = c("raised"),
					K.text("Default", "small", c("text_secondary")) }) },
			ui.text { p.site, text_size = t("small"), color = c("text_tertiary"), literal = true } },
		K.div { w = 18, h = 18, rounded = 9, shrink = 0, items = "center", justify = "center", border = 1.5,
			border_color = function() return if picked() then c("accent") else c("line_strong") end,
			ui.show(picked, K.div { w = 8, h = 8, rounded = 4, bg = c("accent") }) } }
end

-- Settings › Ask AI's sections (settings.luau's shape: a heading, its rows).
function A.sections(): { any }
	local list = {}
	for i, p in A.PROVIDERS do table.insert(list, { el = function() return providerRow(p, i == #A.PROVIDERS) end, title = p.name, desc = p.site }) end
	return {
		{ "Assistant", list },
		{ "Switching", {
			{ sw = "ask_tab", title = "Tab switches Search and Ask" },
			{ sw = "ask_remember", title = "Keep Ask on", desc = "The fields open in the mode you used last." } } },
		{ "Answers", {
			{ sel = "ask_open", title = "Open answers in", desc = "From the command menu.", w = 140,
				opts = { { "tab", "A new tab" }, { "current", "This tab" } } } } },
	}
end

function A.openWindow()
	M.openSettings("ask")
end

-- `--ask <text>`: that question asked from a new tab 4 s in, as its field's Enter does.
do
	local at = table.find(ui.args or {}, "--ask")
	if at and ui.args[at + 1] then
		ui.after(4000, function() M.newTab() ui.after(500, function() A.send(ui.args[at + 1], true) end) end)
	end
end
-- `--ask-window`: the window open 3 s in, to look at.
if table.find(ui.args or {}, "--ask-window") then ui.after(3000, A.openWindow) end

return A
