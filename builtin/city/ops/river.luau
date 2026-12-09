-- The `river` op: cut a river through a terrain and fill it with water. Point
-- heights are the water's surface. The bed is the `terrain.carve` native.
local v = require("vec")
local net = require("ops/net")

return function(args)
	local id, points, width, depth = args.id, args.points, args.width, args.depth
	if map.has(id) then
		net.fail(`\`{id}\` is already in use`)
	end
	if #points < 2 or not (width >= 2 and width <= 500) or not (depth >= 0.3 and depth <= 50) then
		net.fail("a river needs two points, width 2 to 500 and depth 0.3 to 50")
	end
	terrain.carve(args.terrain, points, width, depth)
	-- The water reaches a little into each bank, which climbs twice as far as
	-- the water is deep.
	local half = width / 2 + depth * 2 * 0.25
	local function side(sign)
		local out = {}
		for i = 1, #points do
			local a = net.flat(points[math.max(i - 1, 1)])
			local b = net.flat(points[math.min(i + 1, #points)])
			local p = v.add(net.flat(points[i]), v.scale(v.right(v.unit(v.sub(b, a))), half * sign))
			out[i] = { p[1], points[i][2], p[2] }
		end
		return out
	end
	local outline = side(1)
	local back = side(-1)
	for i = #back, 1, -1 do
		outline[#outline + 1] = back[i]
	end
	map.put({
		id = id,
		name = id,
		kind = { type = "ground", outline = outline, surface = "water", fence = 0, trees = 0, cars = 0 },
	})
end
