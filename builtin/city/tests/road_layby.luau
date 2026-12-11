-- Lay-bys: bays beside the carriageway at their spacing, clear of
-- intersections, none unless asked, and nothing that z-fights.
local t = require("test/network")
local layby = require("road/layby")

-- The generators' own road network (the helper's `network` is a summary).
local function real_net()
	return require("road/network").new(require("ops/mapctx")())
end

local PROFILE = { sidewalk = 0, laybys = { spacing = 200, length = 30, depth = 3 } }

local function bays(index)
	local net = real_net()
	return layby.places(net, index), net
end

return {
	bays_stand_at_the_spacing_starting_half_way_in = function()
		t.shape({ { op = "road", id = "a", points = { { 0, 0, 0 }, { 1000, 0, 0 } }, profile = PROFILE } })
		local list = bays(1)
		assert(#list == 5, `{#list} bays`)
		for k, bay in list do
			assert(math.abs(bay.s - (100 + 200 * (k - 1))) < 0.01, `bay {k} at {bay.s}`)
			assert(math.abs((bay.to - bay.from) - 30) < 0.01, "length")
		end
	end,

	bays_keep_forty_meters_from_a_junction = function()
		t.shape({
			{ op = "road", id = "a", points = { { -300, 0, 0 }, { 300, 0, 0 } }, profile = PROFILE },
			{ op = "road", id = "b", points = { { 0, 0, -300 }, { 0, 0, 300 } }, profile = PROFILE },
		})
		local net = real_net()
		local total = 0
		for index, road in net.roads do
			local ends = require("road/network").ends(net, road)
			local from = road.setback[1] + (if ends[1] == "open" then 0 else 40)
			local to = road.axis.length - road.setback[2] - (if ends[2] == "open" then 0 else 40)
			for _, bay in layby.places(net, index) do
				total += 1
				assert(bay.from >= from - 1e-6 and bay.to <= to + 1e-6, `bay {bay.from}..{bay.to} of {road.id}`)
			end
		end
		assert(total > 0, "no bays at all")
	end,

	without_the_setting_or_with_a_sidewalk_there_are_none = function()
		t.shape({
			{ op = "road", id = "a", points = { { 0, 0, 0 }, { 1000, 0, 0 } } },
			{ op = "road", id = "b", points = { { 0, 0, 50 }, { 1000, 0, 50 } }, profile = { laybys = PROFILE.laybys } },
		})
		local net = real_net()
		for index in net.roads do
			assert(#layby.places(net, index) == 0, `road {index}`)
		end
	end,

	bays_are_drawn_on_the_right_without_z_fighting = function()
		t.shape({ { op = "road", id = "a", points = { { 0, 0, 0 }, { 1000, 0, 0 } }, profile = PROFILE } })
		local drawn = 0
		for _, m in generated.meshes({ entity = "a-1" }) do
			for _, p in m.positions do
				-- The top of a bay: out past the road's 10.8 m width, 6 mm up.
				if p[3] > 5.5 and math.abs(p[2] - layby.RISE) < 1e-4 then
					drawn += 1
				end
			end
		end
		assert(drawn > 0, "nothing drawn beside the road")
		local found = generated.coincident()
		assert(#found == 0, `{#found} coincident pairs`)
	end,
}
