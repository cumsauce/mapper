local presets = require("road/presets")

return {
	a_street_is_ten_point_eight_meters_curb_to_curb = function()
		local street = presets.preset("street")
		assert(street, "no street preset")
		assert(math.abs(presets.width(street) - 10.8) < 1e-4, presets.width(street))
	end,
	unknown_presets_are_nil = function()
		assert(presets.preset("no such road") == nil)
	end,
	profile_fills_in_defaults_and_keeps_changes = function()
		local p = presets.profile({ sidewalk = 4 })
		assert(math.abs(p.sidewalk - 4) < 1e-6)
		assert(p.lane_width and p.lane_width > 0)
		assert(type(p.layers) == "table" and type(p.sweeps) == "table")
	end,
	wider_roads_are_wider = function()
		assert(presets.width(presets.preset("highway")) > presets.width(presets.preset("alley")))
	end,
}
