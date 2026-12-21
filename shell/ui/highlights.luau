--!strict
-- Highlights (perseus://highlights, src/highlights.rs): what was marked in pages, by page, newest first. A row opens
-- its page at the mark; its note is changed, and the mark taken away, at the row's end.
local Tk = require("./tokens")
local K = require("./kit")
local M = require("./model")
local L = require("./l10n")
local c = Tk.c

local H = {}
local all = ui.shared("highlights", {})

function H.askNote(note: string, run: (string) -> ())
	require("./dialog").ask { icon = "notebook-pen", title = "Highlight with a note", confirm = "Save", fields = { { key = "note", label = "Note", value = note, wide = true } },
		run = function(v: any) run(v.note or "") end }
end

local pages = ui.computed(function()
	local out, at = {}, {}
	local marks = all:get() or {}
	for i = #marks, 1, -1 do
		local m = marks[i]
		local p = at[m.url]
		if not p then
			p = { url = m.url, title = if m.title ~= "" then m.title else m.url, host = m.url:gsub("^%a+://", ""):gsub("/.*$", ""):gsub("^www%.", ""), marks = {} }
			at[m.url] = p
			table.insert(out, p)
		end
		table.insert(p.marks, m)
	end
	return out
end)

local function row(m: any, first: boolean): any
	return K.row { w_full = true, py = 12, pl = 16, pr = 8, gap = 12, items = "start",
		border = if first then 0 else 1, border_sides = { 1, 0, 0, 0 }, border_color = c("line"),
		hover = { bg = c("group_hover") }, cursor = "pointer", role = "link", label = m.text, on_click = function() ui.invoke("mark_open", m.id) end,
		K.div { w = 3, h = 18, mt = 1, rounded = 2, shrink = 0, bg = "#E8B931" },
		K.column { grow = 1, shrink = 1, min_w = 0, gap = 4,
			ui.text { if utf8.len(m.text) and utf8.len(m.text) > 400 then m.text:sub(1, utf8.offset(m.text, 401) - 1) .. "…" else m.text,
				literal = true, wrap = true, text_size = Tk.t("field"), color = c("text") },
			if m.note ~= "" then ui.text { m.note, literal = true, wrap = true, text_size = Tk.t("body"), color = c("text_secondary") } else nil },
		K.iconButton { icon = "pencil", size = 28, glyph = 14, tip = if m.note ~= "" then "Edit note" else "Add note",
			run = function() H.askNote(m.note, function(note) ui.invoke("mark_note", `{string.format("%.0f", m.id)}\n{note}`) end) end },
		K.iconButton { icon = "x", size = 28, glyph = 14, tip = "Remove highlight", run = function()
			ui.invoke("mark_remove", m.id)
			M.toast("Highlight removed")
		end } }
end

function H.view(): any
	return ui.scroll { w_full = true, h_full = true, bg = c("page"),
		K.row { w_full = true, justify = "center", pt = 84, pb = 80, px = 24,
			K.column { w = 760, max_w = "100%", gap = 0,
				K.row { w_full = true, mb = 30, K.text("Highlights", "page_title", c("text"), { weight = 500 }) },
				ui.show(function() return #pages:get() == 0 end,
					K.text("Select text on a page, right-click it and choose Highlight. It shows up here.", "body", c("text_tertiary"), { ml = 2, wrap = true })),
				ui.each(pages, function(p: any)
					local rows: any = { w_full = true, gap = 0, rounded = 12, bg = c("group"), mb = 28, overflow = "hidden" }
					for i, m in p.marks do table.insert(rows, row(m, i == 1)) end
					return K.column { w_full = true, gap = 10,
						K.row { w_full = true, gap = 8, items = "center",
							K.text(p.title, "body", c("text_secondary"), { weight = 500, ml = 2, truncate = true, shrink = 1, min_w = 0 }),
							K.text(p.host, "small", c("text_muted"), { shrink = 0 }) },
						K.column(rows) }
				end, { key = function(p) return p.url .. ui.json.encode(p.marks) end }) } } }
end

return H
