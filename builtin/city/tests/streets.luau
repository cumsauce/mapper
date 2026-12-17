-- Street networks laid out by a field: `road_streets` and `city_streets`.
local t = require("test/shapes")

-- The largest grade along any road, over its drawn centre line.
local function steepest()
	local worst = 0
	for _, path in require("ops/net").paths() do
		local p = path.points
		for i = 1, #p - 1 do
			local run = geo.length({ p[i][1], p[i][3] }, { p[i + 1][1], p[i + 1][3] })
			if run > 1 then
				worst = math.max(worst, math.abs(p[i + 1][2] - p[i][2]) / run)
			end
		end
	end
	return worst
end

return {
	a_radial_field_gives_ring_streets_and_spokes_that_meet = function()
		t.shape({
			{
				op = "road_streets",
				id = "old",
				size = 500,
				elements = { { kind = "radial", at = { 0, 0 }, decay = 200 }, { kind = "grid", angle = 10, weight = 0.3 } },
				noise = { amount = 12, scale = 200, seed = 2 },
				seed = 1,
			},
		})
		local report = t.roads_report()
		assert(#require("test/common").problems(report.warnings) == 0, t.show(report.warnings))
		assert(#report.blocks >= 6, `{#report.blocks} blocks`)
		-- Some block is not a rectangle: a ring street curves round it.
		local curved = false
		for _, b in report.blocks do
			if #b.corners > 6 then
				curved = true
			end
		end
		assert(curved, "no curved block")
		local nodes = #map.list("road_node")
		assert(nodes >= 10, `{nodes} intersections`)
	end,

	streets_follow_a_hill_and_keep_their_grade = function()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 520, 520 }, spacing = 4 },
			{ op = "terrain_noise", id = "land", amount = 30, feature = 220, seed = 7 },
			{ op = "road_streets", id = "hill", terrain = "land", size = 420, max_grade = 0.08, seed = 3 },
		})
		local report = t.roads_report()
		assert(#require("test/common").problems(report.warnings) == 0, t.show(report.warnings))
		assert(#report.blocks >= 3, `{#report.blocks} blocks`)
		local worst = steepest()
		assert(worst < 0.1, `a street climbs {worst}`)
	end,

	streets_keep_off_water_and_run_along_its_shore = function()
		map.put({
			id = "lake",
			name = "lake",
			revision = 0,
			transform = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
			kind = {
				type = "ground",
				surface = "water",
				outline = { { 40, 0, -60 }, { 180, 0, -40 }, { 200, 0, 80 }, { 60, 0, 60 } },
			},
		})
		map.shape({ op = "road_streets", id = "shore", size = 500, seed = 2 })
		for _, path in require("ops/net").paths() do
			for _, p in path.points do
				assert(not geo.inside({ p[1], p[3] }, { { 40, -60 }, { 180, -40 }, { 200, 80 }, { 60, 60 } }), `{path.id} runs through the lake`)
			end
		end
	end,

	a_city_streets_town_fills_its_organic_blocks = function()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 520, 520 }, spacing = 4 },
			{ op = "terrain_noise", id = "land", amount = 14, feature = 160, seed = 5 },
			{
				op = "city_streets",
				id = "town",
				terrain = "land",
				size = 400,
				elements = { { kind = "radial", at = { 0, 0 }, decay = 180 }, { kind = "grid", angle = 25 } },
				noise = { amount = 15, scale = 220, seed = 4 },
				levels = { { spacing = 130 }, { spacing = 65 } },
				seed = 2,
			},
		})
		local report = t.roads_report()
		assert(#require("test/common").problems(report.warnings) == 0, t.show(report.warnings))
		local buildings = #map.list("building")
		assert(buildings > 25, `{buildings} buildings`)
		local worst = t.worst_poke()
		assert(worst < 0, `terrain pokes {worst} m through a ground`)
	end,
}
