-- A terrace of houses. Parameters and defaults are in plugin.json.
local walls = require("palette")
local count, width, depth = args.count, args.width, args.depth
local x, z = args.at[1], args.at[2]
-- Mapper names the run, and clears what it made before running it again.
local id = run or "terrace"

for i = 1, count do
	map.put({
		id = `{id}-{i}`,
		group = id,
		transform = { translation = { x + (i - 1) * width, 0, z } },
		kind = {
			type = "building",
			interior = if args.inside then {} else nil,
			footprint = { { 0, 0 }, { width, 0 }, { width, depth }, { 0, depth } },
			facade = {
				floors = math.random(2, 3),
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
end
