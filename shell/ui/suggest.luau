--!nocheck
-- What's typed, as the command menu and the new tab's field list it (overlay.rs `omni_rows`): the address, the search,
-- the open tabs that match, the pages visited that match (most visited and recent first: the sites the person goes
-- to come before the engine's guesses), then the engine's suggestions. The host answers `suggest` with `suggestions`.
local M = require("./model")
local SG = {}

local answer = ui.shared("suggestions", { q = "", history = {}, searches = {} })
local ENGINES = { google = "Google", duckduckgo = "DuckDuckGo", brave = "Brave Search", bing = "Bing", kagi = "Kagi", startpage = "Startpage",
	ecosia = "Ecosia", perplexity = "Perplexity" }

function SG.ask(q: string) ui.invoke("suggest", q) end

local function trim(s: string): string return (s:gsub("^%s+", ""):gsub("%s+$", "")) end
local function hostOf(url: string): string return (url:gsub("^%a+://", ""):gsub("/.*$", "")) end
local function isAddress(q: string): boolean
	return not q:find(" ") and (q:find("^%a+://") ~= nil or q:find("^localhost") ~= nil or q:find("%.%a%a+") ~= nil)
end

-- A Space right after a leading "!bang" makes it a pill (overlay.rs `chip_on_space`): the field keeps what comes after,
-- which then searches that site. `query`: the field's text; the pill: { word, name }, or false. Module level only.
local hit = ui.shared("bang_hit", { word = "", name = "", n = 0 })
function SG.pill(query: any, key: string): any
	local chip = ui.state("bang_chip_" .. key, false)
	ui.effect(function()
		local w = query:get():match("^(!%S+) ")
		if w and not chip:peek() then ui.invoke("bang_check", w) end
	end)
	ui.effect(function()
		local h = hit:get()
		if h.name == "" or chip:peek() then return end
		local w, rest = query:peek():match("^(!%S+) (.*)$")
		if w and w:lower() == h.word:lower() then chip:set({ word = w, name = h.name }) query:set(rest) end
	end)
	return chip
end
-- Backspace in an empty field turns the pill back into its word; true when it took the key.
function SG.pillKey(e: any, query: any, chip: any): boolean
	local p = chip:peek()
	if p and e.key == "Backspace" and query:peek() == "" then chip:set(false) query:set(p.word) return true end
	return false
end
-- The pill, before the field's text.
function SG.pillView(chip: any): any
	local Tk = require("./tokens")
	return ui.show(function() return chip:get() ~= false end, ui.div {
		h = 22, px = 8, rounded = 11, shrink = 0, direction = "row", items = "center",
		bg = function() return string.sub(require("./tokens").live("accent"), 1, 7) .. "40" end,
		ui.text { function() local p = chip:get() return if p then p.name else "" end, literal = true, text_size = Tk.t("small"), weight = 600, color = Tk.c("text") } })
end
function SG.pillPlaceholder(chip: any, otherwise: () -> string): () -> string
	return function()
		local p = chip:get()
		if p then return require("./l10n").f("Search {}", p.name) end
		return otherwise()
	end
end

-- Rows are data: { icon?, tab?, label, second?, meta?, go? (what to open), sep? }. With a pill: its site's search.
function SG.rows(typed: string, pill: any?): { any }
	local q = trim(typed)
	local out = {}
	if pill then
		if q == "" then return { { icon = "globe", label = pill.name, meta = "Open", go = pill.word } } end
		return { { icon = "search", label = q, second = require("./l10n").f("Search {}", pill.name), go = pill.word .. " " .. q } }
	end
	if q == "" then return out end
	local bang = q:match("^!%S+") or q:match("%s!%S+$")
	if isAddress(q) and not bang then
		table.insert(out, { icon = "globe", label = q, meta = "Open", go = q })
	end
	table.insert(out, { icon = "search", label = q, second = if bang then "" else require("./l10n").f("Search with {}", (ENGINES[M.pref("search_engine")] or M.pref("custom_engine"):match("^([^|]+)|") or "Google")), go = q })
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
