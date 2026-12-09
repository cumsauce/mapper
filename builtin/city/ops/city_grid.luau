-- The `city_grid` op: a whole town in one call. A graded street grid like
-- `road_grid`, the terrain levelled under it, and every block filled like
-- `city_fill`: towers in the middle, then midtown, then houses, industry, parks
-- and parking round the edge. Filling again with the same `id` replaces it.
--   {"op": "city_grid", "id": "town", "terrain": "land", "lines": [5, 5], "spacing": 90,
--    "main_x": [0], "main_z": [0], "junction": "signals", "roundabouts": [[0, 0]], "seed": 3}
local v = require("vec")
local net = require("ops/net")
local grid = require("ops/grid")
local conform = require("ops/conform")
local fill = require("ops/fill")

-- Towers within DOWNTOWN of the way out to the farthest block, midtown within
-- MIDTOWN, and the edge after that.
local DOWNTOWN, MIDTOWN = 0.4, 0.75
local EDGE = { { "houses", 0.4 }, { "industrial", 0.2 }, { "park", 0.2 }, { "parking", 0.2 } }

local function edge_district()
	local pick, total = math.random(), 0
	for _, option in EDGE do
		total += option[2]
		if pick <= total then
			return option[1]
		end
	end
	return EDGE[1][1]
end

return function(args)
	local xs, zs = grid.roads(args)
	if args.terrain and args.conform ~= false then
		conform({ terrain = args.terrain, margin = args.margin })
	end
	local centre = { (xs[1] + xs[#xs]) / 2, (zs[1] + zs[#zs]) / 2 }
	local blocks, farthest = {}, 1
	for _, block in net.blocks() do
		local middle = { 0, 0 }
		for _, p in block.corners do
			middle = v.add(middle, v.scale(p, 1 / #block.corners))
		end
		local out = v.length(v.sub(middle, centre))
		farthest = math.max(farthest, out)
		blocks[#blocks + 1] = { middle = middle, out = out }
	end
	for n, block in blocks do
		local share = block.out / farthest
		local district = if share <= DOWNTOWN then "downtown" elseif share <= MIDTOWN then "midtown" else edge_district()
		fill({
			id = `{args.id}-b{n}`,
			district = district,
			within = { block.middle[1] - 1, block.middle[2] - 1, block.middle[1] + 1, block.middle[2] + 1 },
			lit = args.lit,
			terrain = args.terrain,
			level = args.level,
		})
	end
end
