-- The `river` op: cut a river through a terrain and fill it with water. Point
-- heights are the water's surface. The bed is the `terrain.carve` native.
-- The water is the entity the plugins' water.json `river` entry describes
-- ({kind = fields of the entity's kind, outline = the field the outline goes
-- in}); with none, only the bed is cut.
local v = require("@std/vec")
local ops = require("ops")
local data = require("data")

return function(args)
	local id, points, width, depth = args.id, args.points, args.width, args.depth
	if map.has(id) then
		ops.fail(`\`{id}\` is already in use`)
	end
	if #points < 2 or not (width >= 2 and width <= 500) or not (depth >= 0.3 and depth <= 50) then
		ops.fail("a river needs two points, width 2 to 500 and depth 0.3 to 50")
	end
	terrain.carve(args.terrain, points, width, depth)
	local water = data("water.json").river
	if type(water) ~= "table" or type(water.kind) ~= "table" then
		return
	end
	-- The water reaches a little into each bank, which climbs twice as far as
	-- the water is deep.
	local half = width / 2 + depth * 2 * 0.25
	local function side(sign)
		local out = {}
		for i = 1, #points do
			local a = ops.flat(points[math.max(i - 1, 1)])
			local b = ops.flat(points[math.min(i + 1, #points)])
			local p = v.add(ops.flat(points[i]), v.scale(v.right(v.unit(v.sub(b, a))), half * sign))
			out[i] = { p[1], points[i][2], p[2] }
		end
		return out
	end
	local outline = side(1)
	local back = side(-1)
	for i = #back, 1, -1 do
		outline[#outline + 1] = back[i]
	end
	local kind = {}
	for key, x in water.kind do
		kind[key] = x
	end
	kind[water.outline or "outline"] = outline
	map.put({ id = id, name = id, kind = kind })
end
