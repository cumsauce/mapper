-- Bus lanes, block lettering, speed bumps and the new presets.
local presets = require("road/presets")
local bus = require("road/bus")
local tram = require("road/tram")
local bumps = require("road/bumps")
local pgeo = require("road/profile_geo")
local font = require("@std/font")

local function road(profile, length)
	return {
		entity = { id = "r" },
		profile = presets.profile(profile),
		axis = curve.new({ { 0, 0 }, { length, 0 } }, 30, 0),
		setback = { 0, 0 },
	}
end

return {
	block_letters_sit_in_one_high_capitals = function()
		local width, rects = font.blocks("BUS")
		assert(math.abs(width - 2.2) < 1e-6, `{width}`)
		assert(#rects > 6 and #rects < 20, `{#rects}`)
		for _, r in rects do
			assert(r[1] >= -1e-6 and r[3] <= width + 1e-6 and r[1] < r[3], "across")
			assert(r[2] >= -1e-6 and r[4] <= 1 + 1e-6 and r[2] < r[4], "up")
		end
	end,
	a_bus_lane_takes_the_outermost_lane_or_adds_one = function()
		local p = presets.profile({ bus_lane = true, lanes_forward = 2, lanes_back = 2 })
		local half = pgeo.width(p) / 2
		local spans = bus.spans(p, half, pgeo.divide_of(p, half, 0), 0)
		assert(#spans == 2)
		for _, s in spans do
			assert(math.abs(math.abs(s[1] + s[2]) / 2 - 1.5 * p.lane_width) < 1e-6, `{s[1]} {s[2]}`)
			assert((s[1] + s[2] > 0) == (s[3] > 0), "travel")
		end
		local added = presets.profile({ bus_lane = 3.5 })
		assert(math.abs(pgeo.width(added) - (6.4 + 7)) < 1e-6)
		local none = presets.profile({})
		assert(#bus.spans(none, 3.2, 0, 0) == 0)
	end,
	tram_tracks_run_in_the_innermost_lanes = function()
		local p = presets.preset("tram")
		local half = pgeo.width(p) / 2
		local tracks = tram.tracks(p, pgeo.divide_of(p, half, 0), 0)
		assert(#tracks == 2)
		assert(#tram.marks(tracks, { 0, 100 }) == 8)
	end,
	speed_bumps_keep_clear_of_the_ends = function()
		local places = bumps.places(road({ speed_bumps = 30 }, 200))
		assert(#places >= 5, `{#places}`)
		for _, s in places do
			assert(s >= bumps.CLEAR and s <= 200 - bumps.CLEAR, `{s}`)
		end
		assert(#bumps.places(road({}, 200)) == 0)
		-- Too short a road has none.
		assert(#bumps.places(road({ speed_bumps = 30 }, 25)) == 0)
	end,
	a_guardrail_model_tips_with_its_run = function()
		local made = {}
		local ctx = { out = { entity = function(e)
			table.insert(made, e)
		end } }
		local placer = require("props").Placer.new(ctx, {})
		local profile = { props = { barrier = { asset = "rail.gltf" } } }
		for _, facing in { { 0, 1 }, { 0, -1 }, { 0.6, 0.8 }, { -1, 0 } } do
			-- Its own +X, in plan, and a 4 m run along it climbing a meter.
			local x = { facing[2], -facing[1] }
			for _, way in { 1, -1 } do
				local ends = { { 0, 10, 0 }, { 4 * way * x[1], 11, 4 * way * x[2] } }
				placer:barrier({}, profile, "r", ends, facing)
				local r = made[#made].kind and made[#made].transform.rotation
				assert(r[1] == 0 and math.abs(r[2] - math.atan2(facing[1], facing[2])) < 1e-6)
				assert(math.abs(r[3] - way * math.atan(0.25)) < 1e-6, `{facing[1]} {facing[2]} {way}: {r[3]}`)
			end
		end
	end,
	the_new_presets_exist = function()
		assert(presets.preset("rail").rail == true)
		assert(presets.preset("footpath").traffic == false)
		assert(presets.preset("pedestrian").traffic == false)
		assert(presets.preset("tram").tram == true)
		assert(presets.preset("street").traffic == true)
		assert(math.abs(presets.width(presets.preset("footpath")) - 2.5) < 1e-6)
	end,
}
