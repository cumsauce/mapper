-- One house on its own. Parameters and defaults are in plugin.json.
local walls = require("palette")
local width, depth = args.width, args.depth
local x, z = args.at[1], args.at[2]
local id = run or "detached"

map.put({
	id = id,
	group = id,
	transform = { translation = { x, 0, z } },
	kind = {
		type = "building",
		interior = if args.inside then {} else nil,
		footprint = { { 0, 0 }, { width, 0 }, { width, depth }, { 0, depth } },
		facade = {
			floors = args.floors,
			shopfront = false,
			wall = walls[math.random(#walls)],
			bay = 2.9,
			window_width = 1.2,
			roof_shape = args.roof,
			roof_height = 2.2,
			parapet = 0,
		},
	},
})
