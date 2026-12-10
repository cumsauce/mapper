-- Alignments: clothoid curves, routes round hills and banked curves.
local t = require("test/network")

return {
	a_curve_eases_between_its_straights = function()
		local c = curve.new({ { 0, 0 }, { 100, 0 }, { 100, 100 } }, 30, 15)
		local stations = c.stations
		local e = stations[#stations]
		assert(math.abs(e.p[1] - 100) < 0.05 and math.abs(e.p[2] - 100) < 0.05, `ends at {e.p[1]}, {e.p[2]}`)
		assert(e.d[2] > 0.999, `ends heading {e.d[2]}`)
		assert(c.min_radius == 30, `min radius {c.min_radius}`)
		-- The clothoid corner meets the outgoing straight without a jog.
		for _, s in stations do
			if s.p[2] > 50 then
				assert(math.abs(s.p[1] - 100) < 0.05, `jog to x = {s.p[1]} at z = {s.p[2]}`)
			end
		end
		-- Heading changes gradually everywhere.
		for i = 2, #stations do
			local a, b = stations[i - 1].d, stations[i].d
			local turn = math.abs(a[1] * b[2] - a[2] * b[1])
			assert(turn < 0.2, `turn of {turn} at station {i}`)
		end
	end,

	a_route_goes_round_a_hill = function()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 200, 200 }, spacing = 4 },
			{ op = "terrain_sculpt", id = "land", mode = "raise", at = { 0, 0 }, radius = 50, amount = 25 },
			{ op = "road_route", id = "pass", terrain = "land", from = { -90, 0 }, to = { 90, 0 }, max_grade = 0.08 },
		})
		local road = t.network().roads[1]
		assert(road.length > 185, `length {road.length}`)
		assert(road.max_grade < 0.1, `max grade {road.max_grade}`)
	end,

	a_banked_curve_raises_its_outside = function()
		map.shape({
			op = "road",
			id = "race",
			points = { { -80, 0, 0 }, { 0, 0, 0 }, { 0, 0, 80 } },
			profile = { bank = 25, sidewalk = 0 },
		})
		local length = t.network().roads[1].length
		local middle = t.sample(1, length / 2)
		local left, right = t.point(middle, -4, 0)[2], t.point(middle, 4, 0)[2]
		-- This curve turns right, so the left edge is the high one.
		assert(left > right + 1, `left {left}, right {right}`)
		assert(right > -0.5, `right {right}`)
		local tilt = t.sample(1, 0).tilt
		assert(tilt == 0, `tilt at start {tilt}`)
	end,
}
