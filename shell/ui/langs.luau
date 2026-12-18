--!strict
-- The languages Chromium's translator knows (each to any other): its code, its name.
local L = require("./l10n")
local G = {}
local NAMES: { [string]: string } = {
	ar = "Arabic", bg = "Bulgarian", bn = "Bengali", cs = "Czech", da = "Danish", de = "German", el = "Greek", en = "English",
	es = "Spanish", fi = "Finnish", fr = "French", he = "Hebrew", hi = "Hindi", hr = "Croatian", hu = "Hungarian",
	id = "Indonesian", it = "Italian", ja = "Japanese", kn = "Kannada", ko = "Korean", lt = "Lithuanian", mr = "Marathi",
	nl = "Dutch", no = "Norwegian", pl = "Polish", pt = "Portuguese", ro = "Romanian", ru = "Russian", sk = "Slovak",
	sl = "Slovenian", sv = "Swedish", ta = "Tamil", te = "Telugu", th = "Thai", tr = "Turkish", uk = "Ukrainian",
	vi = "Vietnamese", zh = "Chinese", ["zh-Hant"] = "Traditional Chinese",
}
function G.known(code: string): boolean return NAMES[code] ~= nil end
-- In the interface's language. "English" isn't in the catalog: the interface's own language picker keeps it as it is.
function G.name(code: string): string
	if code == "en" then return if L.lang:get() == "pt" then "Inglês" else "English" end
	return if NAMES[code] then L.now(NAMES[code]) else code
end
-- Within a sentence: Portuguese writes it in small letters.
function G.inText(code: string): string
	return if L.lang:get() == "pt" then (G.name(code):lower():gsub("Á", "á")) else G.name(code)
end
-- Every one but those in `but`, by name, as K.Select's options.
function G.options(but: { [string]: boolean }?): { any }
	local out = {}
	for code in NAMES do if not (but and but[code]) then table.insert(out, { code, G.name(code) }) end end
	-- By its bare letters: an accent doesn't send a name to the end.
	local function plain(s: string): string return (s:lower():gsub("á", "a"):gsub("ê", "e"):gsub("í", "i")) end
	table.sort(out, function(a, b) return plain(a[2]) < plain(b[2]) end)
	return out
end
return G
