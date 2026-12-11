-- The `city_grid` op: a whole town in one call. A graded street grid like
-- `road_grid`, the terrain levelled under it, and every block filled like
-- `city_fill`: towers in the middle, then midtown, then houses, industry, parks
-- and parking round the edge (or the `edge` mix given). With `waterfront`,
-- blocks beside water are waterfront. Filling again with the same `id`
-- replaces it.
--   {"op": "city_grid", "id": "town", "terrain": "land", "lines": [5, 5], "spacing": 90,
--    "main_x": [0], "main_z": [0], "junction": "signals", "roundabouts": [[0, 0]], "seed": 3}
local v = require("vec")
local net = require("ops/net")
local grid = require("ops/grid")
local conform = require("ops/conform")
local fill = require("ops/fill")
local waterfront = require("lot/waterfront")
local clear = require("lot/clear")

-- Towers within DOWNTOWN of the way out to the farthest block, midtown within
-- MIDTOWN, and the edge after that.
local DOWNTOWN, MIDTOWN = 0.4, 0.75
local EDGE = { { "houses", 0.4 }, { "industrial", 0.2 }, { "park", 0.2 }, { "parking", 0.2 } }

-- A district for an edge block from `mix`: {{district, share}}, shares
-- summing to 1 (or scaled to).
local function edge_district(mix)
	local sum = 0
	for _, option in mix do
		sum += option[2]
	end
	local pick, total = math.random() * (if mix == EDGE then 1 else sum), 0
	for _, option in mix do
		total += option[2]
		if pick <= total then
			return option[1]
		end
	end
	return mix[1][1]
end

return function(args)
	local xs, zs = grid.roads(args)
	if args.terrain and args.conform ~= false then
		conform({ terrain = args.terrain, margin = args.margin, bridge = args.bridge, tunnel = args.tunnel })
	end
	local centre = { (xs[1] + xs[#xs]) / 2, (zs[1] + zs[#zs]) / 2 }
	-- An earlier fill's groups go first: a suburb's streets would change
	-- the blocks.
	local prefix = `{args.id}-b`
	local groups, seen = {}, {}
	for _, e in map.list() do
		local g = e.group
		if g and not seen[g] and string.sub(g, 1, #prefix) == prefix and tonumber(string.sub(g, #prefix + 1)) then
			seen[g] = true
			groups[#groups + 1] = g
		end
	end
	table.sort(groups)
	for _, g in groups do
		clear(g)
	end
	local mix = EDGE
	if args.edge then
		mix = {}
		for _, option in args.edge do
			mix[#mix + 1] = { option.district, option.share }
		end
	end
	local waters = {}
	if args.waterfront then
		for _, e in map.list("ground") do
			if e.kind.surface == "water" then
				local ring, points = {}, {}
				for i, p in e.kind.outline do
					local w = geo.transform(p, e.transform)
					points[i] = w
					ring[i] = { w[1], w[3] }
				end
				waters[#waters + 1] = { ring = ring, points = points }
			end
		end
	end
	local blocks, farthest = {}, 1
	local found = net.blocks()
	for _, block in found do
		local middle = { 0, 0 }
		for _, p in block.corners do
			middle = v.add(middle, v.scale(p, 1 / #block.corners))
		end
		local out = v.length(v.sub(middle, centre))
		farthest = math.max(farthest, out)
		local wet = args.waterfront and waterfront.side(block.corners, waters, args.water_level) ~= nil
		blocks[#blocks + 1] = { middle = middle, out = out, wet = wet }
	end
	-- The streets as drawn, read once for every block (a suburb's own
	-- streets come after; a fill falls back to their points).
	local lanes = generated.data("lanes") or {}
	local streets = net.paths()
	for n, block in blocks do
		local share = block.out / farthest
		local district = if share <= DOWNTOWN then "downtown" elseif share <= MIDTOWN then "midtown" else edge_district(mix)
		if block.wet then
			district = "waterfront"
		end
		fill({
			id = `{args.id}-b{n}`,
			district = district,
			within = { block.middle[1] - 1, block.middle[2] - 1, block.middle[1] + 1, block.middle[2] + 1 },
			lit = args.lit,
			terrain = args.terrain,
			level = args.level,
			drape = args.drape,
			plants = args.plants,
			garages = args.garages,
			water_level = args.water_level,
			margin = args.margin,
			lanes = lanes,
			blocks = found,
			streets = streets,
			cleared = true,
		})
	end
end
