--!nocheck
-- The interface in English or Portuguese (l10n.rs): the egui shell's catalog (src/l10n_pt.json, English → Portuguese),
-- given by the host as `l10n`. `L.t` is what shows a string: the same string where the catalog has none, else one that
-- follows Settings › Language as it changes. `{}` in a template takes the next argument (`L.f`), as `l10n::f` does.
local L = {}
local shared = ui.shared("l10n", { system = "en", pt = {} })
local PT = shared:peek().pt or {}
local prefs = ui.shared("prefs", {}):peek()
L.lang = ui.state("l10n_lang", if (prefs.language or "") ~= "" then prefs.language else shared:peek().system or "en")

local function fill(template: string, args: { any }): string
	local i = 0
	return (template:gsub("{(%d*)}", function(n)
		i += 1
		local v = args[if n == "" then i else tonumber(n) + 1]
		return if v == nil then "" else tostring(v)
	end))
end

-- What a string reads as in the language picked, now (no following).
function L.now(s: string): string
	if L.lang:peek() == "pt" and PT[s] then return PT[s] end
	return s
end
-- A string as text shows it: itself, or a function following the language when the catalog has it.
function L.t(s: any): any
	if type(s) ~= "string" or not PT[s] then return s end
	return function() return if L.lang:get() == "pt" then PT[s] else s end
end
-- A template's `{}` filled, in the language picked: a string (what builds it again as the language changes, a
-- computed or a row, follows it).
function L.f(template: string, ...: any): string
	return fill(if PT[template] and L.lang:get() == "pt" then PT[template] else template, { ... })
end
-- Its longer wording's length, in characters (room for either).
function L.longest(s: string): number
	return math.max(utf8.len(s) or #s, if PT[s] then utf8.len(PT[s]) or #PT[s] else 0)
end
-- A function's text, looked up as it changes.
function L.wrap(content: any): any
	if type(content) == "string" then return L.t(content) end
	if type(content) == "function" then
		return function()
			local s = content()
			if type(s) == "string" and PT[s] and L.lang:get() == "pt" then return PT[s] end
			return s
		end
	end
	return content
end

return L
