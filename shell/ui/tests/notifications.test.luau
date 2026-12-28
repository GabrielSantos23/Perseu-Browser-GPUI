local function note(id: string, title: string, actions: { string }?): any
	return { id = id, site = "web.whatsapp.com", title = title, body = "Incoming call", actions = actions or {}, icon = false }
end
test("several notifications show one card, the one with an answer first", function()
	local app = mount("notifications.luau")
	app:set_state("notes", { note("1", "Ana", { "Accept", "Decline" }), note("2", "Bia"), note("3", "Caio") })
	app:frames(20)
	expect(app:has("\"Ana\"")).to_be_truthy()
	expect(app:has("\"Caio\"")).to_be(false)
	expect(app:has("\"2 more\"")).to_be_truthy()
	app:set_state("notes_open", true)
	app:frames(20)
	expect(app:has("\"Caio\"")).to_be_truthy()
	expect(app:has("\"Bia\"")).to_be_truthy()
	expect(app:has("\"Show less\"")).to_be_truthy()
	app:set_state("notes_open", false)
	app:frames(20)
	expect(app:has("\"Bia\"")).to_be(false)
end)
