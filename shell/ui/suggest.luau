--!nocheck
-- What's typed, as the command menu and the new tab's field list it (overlay.rs `omni_rows`): the address, the search,
-- the open tabs that match, the pages visited that match (most visited and recent first: the sites the person goes
-- to come before the engine's guesses), then the engine's suggestions. The host answers `suggest` with `suggestions`.
local M = require("./model")
local SG = {}

local answer = ui.shared("suggestions", { q = "", history = {}, searches = {} })
local ENGINES = { google = "Google", duckduckgo = "DuckDuckGo", brave = "Brave Search", bing = "Bing", kagi = "Kagi", startpage = "Startpage" }

function SG.ask(q: string) ui.invoke("suggest", q) end

local function trim(s: string): string return (s:gsub("^%s+", ""):gsub("%s+$", "")) end
local function hostOf(url: string): string return (url:gsub("^%a+://", ""):gsub("/.*$", "")) end
local function isAddress(q: string): boolean
	return not q:find(" ") and (q:find("^%a+://") ~= nil or q:find("^localhost") ~= nil or q:find("%.%a%a+") ~= nil)
end

-- Rows are data: { icon?, tab?, label, second?, meta?, go? (what to open), sep? }.
function SG.rows(typed: string): { any }
	local q = trim(typed)
	local out = {}
	if q == "" then return out end
	local bang = q:match("^!%S+") or q:match("%s!%S+$")
	if isAddress(q) and not bang then
		table.insert(out, { icon = "globe", label = q, meta = "Open", go = q })
	end
	table.insert(out, { icon = "search", label = q, second = if bang then "" else require("./l10n").f("Search with {}", (ENGINES[M.pref("search_engine")] or "Google")), go = q })
	local lq = q:lower()
	local first = true
	local open = {}
	for _, tb in M.tabs:get() do
		open[tb.url or ""] = true
		if tb.kind == "web" and #out < 6 and (tb.title:lower():find(lq, 1, true) or (tb.url or ""):lower():find(lq, 1, true)) then
			table.insert(out, { tab = tb.id, label = tb.title, meta = "Go to tab", sep = first })
			first = false
		end
	end
	local a = answer:get()
	if a.q ~= q then return out end
	first = true
	for _, v in a.history do
		if not open[v.url] then
			table.insert(out, { icon = "history", label = if v.title ~= "" then v.title else v.url, second = hostOf(v.url), go = v.url, sep = first })
			first = false
		end
	end
	first = true
	for i, s in a.searches do
		if i > 5 then break end
		if s ~= q then
			table.insert(out, { icon = "search", label = s, go = s, sep = first })
			first = false
		end
	end
	return out
end

return SG
