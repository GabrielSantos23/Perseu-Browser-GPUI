local function row(id: number, name: string, state: string, missing: boolean): any
	return { id = id, name = name, path = `C:\\Downloads\\{name}`, received = 5, total = 10, speed = 0, paused = false, state = state, missing = missing }
end
test("a download's row drags without opening it, whatever its state", function()
	local app = mount()
	app:frames(5)
	app:set_state("downloads", { row(1, "done.pdf", "done", false), row(2, "going.zip", "going", false), row(3, "gone.txt", "done", true) })
	app:click("\"Downloads\"[1]")
	app:frames(20)
	for _, name in { "done.pdf", "going.zip", "gone.txt" } do
		app:drag(`"{name}"`, "\"Open the downloads folder\"[2]")
		app:frames(5)
		-- A click opens the file and closes the panel.
		expect(app:has(`"{name}"`)).to_be_truthy()
	end
end)
