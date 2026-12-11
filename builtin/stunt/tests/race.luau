-- Racing: the grid, checkpoints and course the op lays on a race road, the data
-- they publish and what their kinds refuse.
local function track()
	map.shape({ op = "road", id = "track", preset = "race", points = { { 0, 0, 0 }, { 600, 0, 0 } } })
	map.shape({ op = "race_course", id = "gp", road = "track-1", checkpoints = 6, laps = 3, grid = 8, start_line = false })
end

local function entries(kind)
	local out = {}
	for _, entry in generated.data("race") or {} do
		if entry.kind == kind then
			out[#out + 1] = entry
		end
	end
	return out
end

return {
	the_op_lays_a_grid_gates_and_a_course = function()
		track()
		local grid = map.get("gp-grid")
		assert(grid and grid.kind.slots == 8 and grid.group == "gp", "no grid")
		assert(grid.transform.translation[1] > 0 and grid.transform.translation[1] < 100, "grid not at the start")
		for i = 1, 6 do
			local cp = map.get(`gp-cp-{i}`)
			assert(cp and cp.kind.index == i, `checkpoint {i}`)
			assert(cp.kind.lap == (i == 6), `lap on {i}`)
			assert(math.abs(cp.transform.translation[1] - 100 * i) < 1, `checkpoint {i} at {cp.transform.translation[1]}`)
		end
		local course = map.get("gp-course")
		assert(course.kind.laps == 3 and #course.kind.checkpoints == 6, "course record")
		assert(course.kind.roads[1] == "track-1", "course roads")
	end,

	a_gate_clears_a_stunt_piece_on_its_stretch = function()
		map.shape({ op = "road", id = "track", preset = "race", points = { { 0, 0, 0 }, { 600, 0, 0 } } })
		map.shape({ op = "stunt_place", id = "jump", road = "track-1", at = 96, piece = { shape = "kicker", length = 8 } })
		map.shape({ op = "race_course", id = "gp", road = "track-1", checkpoints = 6, laps = 3, grid = 8, start_line = false })
		local x = map.get("gp-cp-1").transform.translation[1]
		-- The kicker runs 96..104 and its air time 12 m on; the gate would have stood at 100.
		assert(x > 104 + 12 and x < 125, `gate 1 at {x}`)
		assert(math.abs(map.get("gp-cp-2").transform.translation[1] - 200) < 1, "other gates stay put")
	end,

	a_game_reads_one_race_list = function()
		track()
		local grids, gates, courses = entries("grid"), entries("checkpoint"), entries("course")
		assert(#grids == 1 and #gates == 6 and #courses == 1, `{#grids} {#gates} {#courses}`)
		assert(#grids[1].slots == 8, "slots")
		for i, slot in grids[1].slots do
			assert(slot.index == i, "slot index")
			assert(math.abs(slot.heading - 90) < 0.5, `slot heading {slot.heading}`)
		end
		-- The pole is in front of every other slot.
		for i = 2, 8 do
			assert(grids[1].slots[i].at[1] < grids[1].slots[1].at[1] + 0.01, `slot {i} ahead of the pole`)
		end
		table.sort(gates, function(a, b)
			return a.index < b.index
		end)
		for i, g in gates do
			assert(g.index == i and g.width == 12 and g.lap == (i == 6), `gate {i}`)
			assert(i == 1 or g.at[1] > gates[i - 1].at[1], "gates out of order along the road")
		end
		assert(math.abs(courses[1].length - 600) < 1 and courses[1].laps == 3, `course length {courses[1].length}`)
		assert(courses[1].checkpoints[6] == "gp-cp-6", "course order")
	end,

	a_good_course_draws_and_does_not_warn = function()
		track()
		for _, id in { "gp-grid", "gp-cp-1", "gp-cp-6" } do
			assert(#generated.meshes({ entity = id }) > 0, `{id} draws nothing`)
		end
		for _, w in generated.warnings() do
			assert(not string.find(w, "gp-course", 1, true), w)
		end
		local found = generated.coincident()
		assert(#found == 0, `{#found} coincident pairs`)
	end,

	out_of_order_or_off_road_checkpoints_warn = function()
		track()
		local cp = map.get("gp-cp-3")
		cp.kind.index = 1
		map.put(cp)
		local far = map.get("gp-cp-4")
		far.transform.translation = { far.transform.translation[1], 0, 80 }
		map.put(far)
		local text = table.concat(generated.warnings(), " | ")
		assert(string.find(text, "not past", 1, true), `no order warning: {text}`)
		assert(string.find(text, "m from the road", 1, true), `no off-road warning: {text}`)
	end,

	kinds_refuse_a_bad_index_or_width = function()
		assert(plugin.check({ type = "checkpoint", index = 2, width = 12, lap = false }) == nil)
		assert(plugin.check({ type = "start_grid", slots = 8, columns = 2 }) == nil)
		for i, kind in {
			{ type = "checkpoint", index = -1 },
			{ type = "checkpoint", index = 1.5 },
			{ type = "checkpoint" },
			{ type = "checkpoint", index = 1, width = 1 },
			{ type = "checkpoint", index = 1, width = 500 },
			{ type = "start_grid", slots = 0 },
			{ type = "start_grid", columns = 10 },
			{ type = "race_course", laps = 0 },
		} do
			assert(plugin.check(kind) ~= nil, `bad kind {i} accepted`)
		end
	end,

	an_id_in_use_is_refused = function()
		track()
		local ok = pcall(map.shape, { op = "race_course", id = "gp", road = "track-1" })
		assert(not ok, "a second course with the same id was accepted")
		ok = pcall(map.shape, { op = "race_course", id = "other", road = "nowhere" })
		assert(not ok, "a missing road was accepted")
		ok = pcall(map.shape, { op = "race_course", id = "short", road = "track-1", checkpoints = 200 })
		assert(not ok, "a grid longer than the first stretch was accepted")
	end,

	a_start_line_stands_ahead_of_the_grid_and_ends_no_lap = function()
		map.shape({ op = "road", id = "track", preset = "race", points = { { 0, 0, 0 }, { 600, 0, 0 } } })
		map.shape({ op = "race_course", id = "gp", road = "track-1", checkpoints = 6 })
		local start, grid = map.get("gp-cp-0"), map.get("gp-grid")
		assert(start and start.kind.index == 0 and start.kind.start and not start.kind.lap, "no start line")
		assert(start.transform.translation[1] > grid.transform.translation[1], "the line is behind the grid's front row")
		assert(start.transform.translation[1] < 100, "the line is past the first gate")
		local course = map.get("gp-course")
		assert(#course.kind.checkpoints == 7 and course.kind.checkpoints[1] == "gp-cp-0", "the course does not begin at the line")
		local found
		for _, g in entries("checkpoint") do
			if g.id == "gp-cp-0" then
				found = g
			end
		end
		assert(found and found.start == true and found.lap == false and found.index == 0, "published data")
		assert(#generated.meshes({ entity = "gp-cp-0" }) > #generated.meshes({ entity = "gp-cp-1" }), "no chequered strip")
		assert(#generated.coincident() == 0, "faces overlap")
		-- Only the finish line ends a lap.
		for _, g in entries("checkpoint") do
			assert(g.lap == (g.id == "gp-cp-6"), `lap on {g.id}`)
		end
	end,

	start_line_false_leaves_it_out = function()
		track()
		assert(not map.has("gp-cp-0"), "a start line")
		assert(#map.get("gp-course").kind.checkpoints == 6, "course gates")
	end,
}
