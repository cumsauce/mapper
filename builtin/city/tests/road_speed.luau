-- Speed limits: published on lanes, carried by presets, checked by the kind,
-- and warned about where roads with very different limits meet.
local t = require("test/network")
local s = require("test/shapes")
local presets = require("road/presets")

return {
	a_limit_is_published_on_the_roads_lanes = function()
		s.shape({
			{ op = "road", id = "a", points = { { -80, 0, 0 }, { 0, 0, 0 } }, profile = { speed_limit = 35 } },
			{ op = "road", id = "b", points = { { 0, 0, 0 }, { 80, 0, 0 } } },
		})
		local seen = 0
		for _, lane in t.lanes() do
			if lane.on == "a-1" then
				assert(lane.speed_limit == 35, `lane on {lane.on}: {lane.speed_limit}`)
				seen += 1
			elseif lane.on == "b-1" then
				-- The default `street` preset carries its own limit.
				assert(lane.speed_limit == 30, `lane on {lane.on}: {lane.speed_limit}`)
			end
		end
		assert(seen > 0, "no lanes on a")
	end,

	presets_carry_limits = function()
		local want = { alley = 20, street = 30, avenue = 50, boulevard = 50, highway = 100, dirt = 40 }
		for name, limit in want do
			assert(presets.preset(name).speed_limit == limit, `{name} limit`)
		end
		for _, name in { "footpath", "pedestrian", "track", "race", "rail" } do
			assert(presets.preset(name).speed_limit == nil, `{name} has a limit`)
		end
	end,

	the_kind_refuses_an_out_of_range_limit = function()
		local function road(limit)
			return { type = "road", from = "a", to = "b", radius = 30, profile = { speed_limit = limit } }
		end
		assert(plugin.check(road(50)) == nil)
		for _, bad in { 0, 4, 131, 30.5 } do
			assert(plugin.check(road(bad)) ~= nil, `limit {bad} accepted`)
		end
	end,

	a_big_jump_at_an_uncontrolled_node_warns = function()
		s.shape({
			{ op = "road", id = "a", points = { { -80, 0, 0 }, { 0, 0, 0 } }, profile = { speed_limit = 100 } },
			{ op = "road", id = "b", points = { { 0, 0, 0 }, { 80, 0, 0 } }, profile = { speed_limit = 20 } },
		})
		assert(s.any_has(generated.warnings(), "20 and 100"), s.show(generated.warnings()))
	end,

	a_small_jump_does_not_warn = function()
		s.shape({
			{ op = "road", id = "a", points = { { -80, 0, 0 }, { 0, 0, 0 } }, profile = { speed_limit = 50 } },
			{ op = "road", id = "b", points = { { 0, 0, 0 }, { 80, 0, 0 } }, profile = { speed_limit = 30 } },
		})
		assert(not s.any_has(generated.warnings(), "km/h meet"), s.show(generated.warnings()))
	end,
}
