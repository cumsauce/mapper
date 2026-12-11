-- Road props: models or nothing, lamps and their light, listed props and
-- dropped curbs.
local t = require("test/shapes")

local function lights()
	return #generated.entities("light")
end

return {
	a_prop_takes_a_model_or_is_left_out = function()
		local off = { off = true }
		map.shape({
			op = "road",
			id = "a",
			points = { { -80, 0, 0 }, { 80, 0, 0 } },
			profile = { props = { lamp = { prefab = "post" }, bin = off, hydrant = off, speed_sign = off } },
		})
		local warnings = generated.warnings()
		-- The named group does not exist yet, and nothing stands in for the rest.
		assert(t.any_has(warnings, "no group named `post`"), t.show(warnings))
		for _, w in warnings do
			assert(not t.starts(w, "placeholder"), t.show(warnings))
		end
	end,

	roads_light_drop_their_curbs_and_take_listed_props = function()
		t.shape({
			{
				op = "road",
				id = "a",
				preset = "avenue",
				points = { { -90, 0, 0 }, { 90, 0, 0 } },
				profile = { props = { parked_car = {}, cone = { along = { 10, 30 } } } },
			},
			{ op = "road", id = "b", points = { { 0, 0, -90 }, { 0, 0, 90 } } },
			{ op = "road", id = "d", preset = "dirt", points = { { -90, 0, 200 }, { 90, 0, 200 } } },
		})
		t.no_warnings()
		local lit = lights()
		assert(lit > 8, `{lit} lights`)
		-- A curb corner sits low where a crosswalk meets it.
		local low = false
		for _, mesh in generated.meshes() do
			if t.starts(mesh.entity, "b-1") then
				for _, p in mesh.positions do
					low = low or (p[2] >= 0.035 and p[2] < 0.08)
				end
			end
		end
		assert(low, "no dropped curb on b-1")
		t.clear()
		map.shape({ op = "road", id = "a", points = { { -90, 0, 0 }, { 90, 0, 0 } }, profile = { lamp_light = 0 } })
		local dark = lights()
		assert(dark == 0, `{dark} lights on a dark road`)
	end,

	a_lit_and_furnished_city_exports = function()
		t.shape({
			{ op = "road", id = "a", points = { { -90, 0, 0 }, { 90, 0, 0 } } },
			{ op = "road", id = "b", points = { { 0, 0, -90 }, { 0, 0, 90 } } },
		})
		local err = generated.export_error()
		assert(err == nil, `export fails: {err}`)
	end,
	parked_cars_sit_along_a_climbing_street = function()
		-- An avenue climbing 8%: a car's wheels meet the road at both ends.
		map.shape({
			op = "road",
			id = "a",
			preset = "avenue",
			points = { { -90, -7.2, 0 }, { 90, 7.2, 0 } },
			profile = { props = { parked_car = {} } },
		})
		-- Each car's points in the world, by car.
		local by_car, cars = {}, 0
		for _, e in generated.entities("mesh_patch") do
			local car = string.match(e.id, "^(.-#parked_car[^/]*)")
			if car then
				if not by_car[car] then
					by_car[car] = {}
					cars += 1
				end
				for _, p in e.kind.vertices do
					table.insert(by_car[car], geo.transform(p, e.transform))
				end
			end
		end
		local worst = 0
		for _, points in by_car do
			local mid = { 0, 0 }
			for _, p in points do
				mid = { mid[1] + p[1] / #points, mid[2] + p[3] / #points }
			end
			-- The lowest point of each end over the road's 8% line: the
			-- same at both ends when the car sits along the street.
			local ends = {}
			for _, p in points do
				local half = if p[1] > mid[1] then 1 else 2
				local gap = p[2] - 0.08 * p[1]
				ends[half] = if ends[half] then math.min(ends[half], gap) else gap
			end
			worst = math.max(worst, math.abs(ends[1] - ends[2]))
		end
		assert(cars > 4, `{cars} parked cars`)
		assert(worst < 0.03, `one end of a car stands {worst} m higher off the road than the other`)
	end,
}
