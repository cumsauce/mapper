-- Road grids and interchanges, read the way the `roads` report reads them.
local t = require("test/shapes")

return {
	a_low_crossing_is_reported_but_bridges_and_junctions_are_not = function()
		local function crossing(gap)
			t.clear()
			t.shape({
				{ op = "road", id = "a", points = { { -80, 0, 0 }, { 80, 0, 0 } } },
				{ op = "road", id = "b", points = { { 0, gap, -80 }, { 0, gap, 80 } } },
			})
			return t.roads_report().warnings
		end
		local low = crossing(4)
		assert(t.any_has(low, "pass over each other"), t.show(low))
		for _, gap in { 0, 9 } do
			local other = crossing(gap)
			assert(not t.any_has(other, "pass over each other"), `{gap}: {t.show(other)}`)
		end
	end,

	a_road_grid_follows_the_hills_and_makes_one_network = function()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 520, 520 }, spacing = 4 },
			{ op = "terrain_noise", id = "land", amount = 18, feature = 150, seed = 11 },
			{
				op = "road_grid",
				id = "g",
				lines = { 4, 4 },
				spacing = 90,
				terrain = "land",
				max_grade = 0.08,
				main_x = { -45 },
				junction = "signals",
			},
		})
		local report = t.roads_report()
		-- Three blocks each way, every crossing an intersection, and nothing
		-- steeper than asked.
		assert(#report.blocks == 9, `{#report.blocks} blocks`)
		local steepest = 0
		for _, road in report.roads do
			steepest = math.max(steepest, road.max_grade_percent)
		end
		assert(steepest <= 8.0, `{steepest}% grade`)
		local controlled = 0
		for _, e in map.list("road_node") do
			if e.kind.control == "signals" then
				controlled += 1
			end
		end
		assert(controlled == 4, `{controlled} signalled crossings, not the 4 interior ones`)
		assert(#report.warnings == 0, t.show(report.warnings))
	end,

	a_diamond_interchange_fits_its_roads_without_being_told = function()
		t.shape({
			{ op = "road", id = "hw", preset = "highway", points = { { -300, 8, 0 }, { 300, 8, 0 } } },
			{ op = "road", id = "over", points = { { 0, 0, -70 }, { 0, 0, 70 } } },
			{ op = "road_interchange", id = "ic", highway = "hw-1", cross = "over-1" },
		})
		local report = t.roads_report()
		assert(#report.warnings == 0, t.show(report.warnings))
		local ramps = 0
		for _, e in map.list("road") do
			if t.starts(e.id, "ic") then
				ramps += 1
			end
		end
		assert(ramps == 4, `{ramps} ramps`)
		-- Too little cross road is refused, with what to do about it.
		t.clear()
		t.shape({
			{ op = "road", id = "hw", preset = "highway", points = { { -300, 8, 0 }, { 300, 8, 0 } } },
			{ op = "road", id = "over", points = { { 0, 0, -30 }, { 0, 0, 30 } } },
		})
		local ok, err = pcall(map.shape, { op = "road_interchange", id = "ic", highway = "hw-1", cross = "over-1" })
		assert(not ok, "a short cross road was taken")
		assert(t.has(tostring(err), "extend it"), tostring(err))
	end,
}
