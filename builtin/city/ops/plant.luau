-- The `plant` op: one `planting` over an outline (or an existing ground's),
-- or along a line, in one call. Writing it again with the same `id`
-- replaces it. Points may be plan `[x, z]` (they take the terrain's height,
-- else 0) or `[x, y, z]`.
--   {"op": "plant", "id": "grove", "outline": [[0, 0], [40, 0], [40, 30], [0, 30]], "mix": "woods"}
--   {"op": "plant", "id": "hedge", "points": [[0, 0], [20, 0]], "mix": "hedge", "jitter": 0}
--   {"op": "plant", "id": "trees", "on": "old-town-3", "mix": "park", "clumps": 0.5}
local net = require("ops/net")

local FIELDS = {
	"closed", "mix", "density", "edge", "clumps", "clump_size", "jitter", "keep_clear", "limit",
}

local function point3(p)
	if #p >= 3 then
		return { p[1], p[2], p[3] }
	end
	return { p[1], terrain.ground(p[1], p[2]) or 0, p[2] }
end

local function ring3(points)
	local out = {}
	for i, p in points do
		out[i] = point3(p)
	end
	return out
end

return function(args)
	local id = args.id
	if id == "" then
		net.fail("plant needs an id")
	end
	local given = (if args.outline then 1 else 0) + (if args.points then 1 else 0) + (if args.on then 1 else 0)
	if given ~= 1 then
		net.fail("plant takes one of outline, points or on")
	end
	local old = map.get(id)
	if old and old.kind.type ~= "planting" then
		net.fail(`\`{id}\` is already in use`)
	end
	local kind: { [string]: any } = { type = "planting" }
	for _, key in FIELDS do
		if args[key] ~= nil then
			kind[key] = args[key]
		end
	end
	if args.seed ~= nil then
		kind.seed = args.seed
	end
	kind.species = net.list(args.species)
	kind.avoid = net.list(args.avoid)
	if args.outline then
		if #args.outline < 3 then
			net.fail("an outline has 3 or more corners")
		end
		kind.outline = ring3(args.outline)
		local holes = {}
		for _, hole in args.holes or {} do
			holes[#holes + 1] = ring3(hole)
		end
		kind.holes = net.list(holes)
	elseif args.points then
		if #args.points < 2 then
			net.fail("a line has 2 or more points")
		end
		kind.points = ring3(args.points)
	else
		local ground = map.get(args.on)
		if not ground or ground.kind.type ~= "ground" then
			net.fail(`no ground \`{args.on}\``)
		end
		local outline = {}
		for i, p in ground.kind.outline do
			outline[i] = geo.transform(p, ground.transform)
		end
		kind.outline = outline
		local holes = {}
		for _, hole in ground.kind.holes or {} do
			local h = {}
			for i, p in hole do
				h[i] = geo.transform(p, ground.transform)
			end
			holes[#holes + 1] = h
		end
		kind.holes = net.list(holes)
	end
	map.put({
		id = id,
		name = args.name or (old and old.name) or "Planting",
		group = args.group or (old and old.group),
		transform = { translation = { 0, 0, 0 } },
		kind = kind,
	})
end
