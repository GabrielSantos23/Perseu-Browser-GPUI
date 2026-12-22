--!nocheck
-- The page's own menu (the egui shell's shell.rs `page_menu`): a right-click in the page (CEF tells the host, which
-- shares `page_menu`) opens it where the pointer is. A link: open, download, copy it three ways; an image: open,
-- download, copy it or its address; else the selection's Copy and search, then Back, Forward, Reload, Print, View
-- Page Source; always Inspect.
local K = require("./kit")
local M = require("./model")
local PM = {}

local asked = ui.shared("page_menu", { n = 0 })
local open = ui.state("page_menu_open", false)
local at = ui.state("page_menu_at", { x = 0, y = 0 })
local ENGINES = { google = "Google", duckduckgo = "DuckDuckGo", brave = "Brave Search", bing = "Bing", kagi = "Kagi", startpage = "Startpage" }

ui.effect(function()
	local a = asked:get()
	if (a.n or 0) == 0 then return end
	at:set({ x = a.x or 0, y = a.y or 0 })
	-- After whatever else this turn closes (a press in the page closes every menu).
	ui.after(30, function()
		K.closeMenus()
		ui.invoke("window_focus")
		open:set(true)
	end)
end)

local function items(): { any }
	local m = asked:peek()
	local out = {}
	local function copy(text: string) return function() ui.clipboard.write(text) M.toast("Copied") end end
	local function opened(url: string) return function() ui.invoke("tab_open", url) M.toast("Opened in a new tab") end end
	if (m.link or "") ~= "" then
		local text = (m.selection or ""):match("^%s*(.-)%s*$")
		if text == "" then text = (m.title or ""):match("^%s*(.-)%s*$") end
		if text == "" then text = m.clean end
		text = text:gsub("[%[%]]", "")
		table.insert(out, { label = "Open Link in New Tab", icon = "plus", run = opened(m.link) })
		table.insert(out, { label = "Open Link in New Window", icon = "app-window", run = function() ui.invoke("window_new", m.link) end })
		table.insert(out, { label = "Open Link in Split View", icon = "columns-2", run = function() require("./split").openLink(m.link) end })
		table.insert(out, "sep")
		table.insert(out, { label = "Read Link Later", icon = "book-open", run = function() require("./bookmarks").later(m.link, if text ~= m.clean then text else "") end })
		table.insert(out, { label = "Download Linked File", icon = "arrow-down-to-line", run = function() ui.invoke("page_download", m.link) end })
		table.insert(out, { label = "Copy Link Address", icon = "link", run = copy(m.link) })
		table.insert(out, { label = "Copy Clean Link", icon = "link", run = copy(m.clean) })
		table.insert(out, { label = "Copy as Markdown", icon = "copy", run = copy(`[{text}]({m.clean})`) })
		table.insert(out, "sep")
	end
	if m.video then
		table.insert(out, { label = "Picture in Picture", icon = "picture-in-picture", keys = "Ctrl+Shift+P", run = function() ui.invoke("page_pip", `{m.x},{m.y}`) end })
		table.insert(out, "sep")
	end
	if (m.src or "") ~= "" then
		table.insert(out, { label = "Open Image in New Tab", icon = "image", run = opened(m.src) })
		table.insert(out, { label = "Download Image", icon = "arrow-down-to-line", run = function() ui.invoke("page_download", m.src) end })
		table.insert(out, { label = "Copy Image", icon = "copy", run = function() ui.invoke("page_copy_image", m.src) M.toast("Image copied") end })
		table.insert(out, { label = "Copy Text in Image", icon = "type", run = function() ui.invoke("page_copy_text", m.src) end })
		table.insert(out, { label = "Copy Image Address", icon = "link", run = copy(m.src) })
		table.insert(out, "sep")
	end
	if #out == 0 then
		local sel = (m.selection or ""):gsub("%s+", " "):match("^%s*(.-)%s*$")
		if sel ~= "" then
			local short = if utf8.len(sel) and utf8.len(sel) > 32 then sel:sub(1, utf8.offset(sel, 33) - 1) .. "…" else sel
			table.insert(out, { label = "Copy", icon = "copy", keys = "Ctrl+C", run = copy(m.selection) })
			if not M.private and not require("./edge").active() then
				table.insert(out, { label = "Highlight", icon = "highlighter", run = function() ui.invoke("mark_add", "") end })
				table.insert(out, { label = "Highlight with a Note…", icon = "notebook-pen", run = function()
					require("./highlights").askNote("", function(note) ui.invoke("mark_add", note) end)
				end })
			end
			table.insert(out, { label = require("./l10n").f("Search {} for “{}”", (ENGINES[M.pref("search_engine")] or "Google"), (short)), icon = "search", run = opened(sel) })
			table.insert(out, "sep")
		end
		table.insert(out, { label = "Back", icon = "arrow-left", keys = "Alt+Left", disabled = not M.page:peek().back, run = function() ui.invoke("page_back") end })
		table.insert(out, { label = "Forward", icon = "arrow-right", keys = "Alt+Right", disabled = not M.page:peek().forward, run = function() ui.invoke("page_forward") end })
		table.insert(out, { label = "Reload", icon = "rotate-cw", keys = "Ctrl+R", run = M.reload })
		table.insert(out, "sep")
		for _, it in require("./split").menuItems() do table.insert(out, it) end
		table.insert(out, "sep")
		table.insert(out, { label = "Reader Mode", icon = "book-open", keys = "F9", run = function() M.reader() end })
		table.insert(out, { label = "Listen to This Page", icon = "volume-2", run = function() M.reader(true) end })
		table.insert(out, { label = "Capture the Whole Page", icon = "camera", run = M.captureWhole })
		table.insert(out, { label = "Ask About This Page…", icon = "sparkles", run = function() require("./ask").page() end })
		if M.pref("translate") == "1" then table.insert(out, { label = "Translate Page", icon = "languages", run = M.translate }) end
		table.insert(out, "sep")
		table.insert(out, { label = "Print…", icon = "printer", keys = "Ctrl+P", run = function() ui.invoke("page_print") end })
		table.insert(out, { label = "View Page Source", icon = "code", keys = "Ctrl+U", run = function() ui.invoke("page_source") end })
		table.insert(out, "sep")
	end
	table.insert(out, { label = "Inspect", icon = "square-dashed-mouse-pointer", keys = "F12", run = function() ui.invoke("page_inspect", `{m.x},{m.y}`) end })
	return out
end

-- Where the page was pressed, in the card that holds the page: the menu hangs from that point.
function PM.anchor(): any
	return K.menu(open, ui.div { absolute = true, w = 1, h = 1, pointer_events = false,
		left = function() return at:get().x end, top = function() return at:get().y end }, items,
		{ w = 260, placement = { side = "bottom", align = "start", offset = 0 } })
end

return PM
