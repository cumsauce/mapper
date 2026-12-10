-- Helpers for the lot and district tests: blocks between streets, fills,
-- water, and plan distances.
local places = {}

local IDENTITY = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } }

-- A square block between four streets `half` meters out, running on 30 m:
-- roads `x-half`, `z-half`, `xhalf`, `zhalf`.
function places.block(half)
	local reach = half + 30
	for _, v in { -half, half } do
		map.shape({ op = "road", id = "x" .. v, points = { { -reach, 0, v }, { reach, 0, v } } })
		map.shape({ op = "road", id = "z" .. v, points = { { v, 0, -reach }, { v, 0, reach } } })
	end
end

-- Fills the block as `district`, group `d`, seed 3, with `extra` fields.
function places.fill(district, extra)
	local op = { op = "city_fill", id = "d", district = district, seed = 3 }
	for k, v in extra or {} do
		op[k] = v
	end
	map.shape(op)
end

-- A water ground of this outline (points `[x, y, z]`).
function places.water(id, outline)
	map.put({
		id = id,
		name = id,
		revision = 0,
		transform = IDENTITY,
		kind = { type = "ground", surface = "water", outline = outline },
	})
end

-- A ring of 32 points round the origin, radius `r`, a meter down.
function places.circle(r)
	local ring = {}
	for k = 0, 31 do
		local a = k / 32 * 2 * math.pi
		table.insert(ring, { r * math.sin(a), -1, r * math.cos(a) })
	end
	return ring
end

-- A ±50 block filled as waterfront beside water of this outline.
function places.waterfront_beside(outline)
	places.block(50)
	places.water("water", outline)
	places.fill("waterfront")
end

-- A ±50 block with water beyond a bent edge: z = 12 at x = 0, rising to 30
-- at x = ±90, filled as waterfront.
function places.bent_waterfront()
	places.waterfront_beside({ { -90, -1, 30 }, { 0, -1, 12 }, { 90, -1, 30 }, { 90, -1, 75 }, { -90, -1, 75 } })
end

-- A block of four roads conformed to a noisy terrain sloping up east and south.
function places.hill_block()
	local function y(x, z)
		return 0.04 * x + 0.02 * z
	end
	local function line(id, from, to)
		map.shape({
			op = "road",
			id = id,
			points = { { from[1], y(from[1], from[2]), from[2] }, { to[1], y(to[1], to[2]), to[2] } },
		})
	end
	map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 240 }, spacing = 4 })
	map.shape({ op = "terrain_noise", id = "land", amount = 9, feature = 70, seed = 3 })
	line("n", { -100, -50 }, { 100, -50 })
	line("s", { -100, 50 }, { 100, 50 })
	line("w", { -50, -100 }, { -50, 100 })
	line("e", { 50, -100 }, { 50, 100 })
	map.shape({ op = "road_conform", terrain = "land" })
end

-- Plan distance from `p` to the segment `a`–`b` (all `[x, z]`).
function places.to_segment(p, a, b)
	local d = { b[1] - a[1], b[2] - a[2] }
	local t = math.clamp(((p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / math.max(d[1] * d[1] + d[2] * d[2], 1e-12), 0, 1)
	return math.sqrt((a[1] + d[1] * t - p[1]) ^ 2 + (a[2] + d[2] * t - p[2]) ^ 2)
end

-- Plan distance from `p` to the open polyline `line`.
function places.to_line(p, line)
	local best = math.huge
	for i = 1, #line - 1 do
		best = math.min(best, places.to_segment(p, line[i], line[i + 1]))
	end
	return best
end

-- Plan distance from `p` to the closed ring `ring`.
function places.to_ring(p, ring)
	local best = math.huge
	for i = 1, #ring do
		best = math.min(best, places.to_segment(p, ring[i], ring[i % #ring + 1]))
	end
	return best
end

-- The road IDs outside group `d` (sorted), the nodes where exactly two
-- roads meet, and the streets of group `d`.
function places.census()
	local outside, two, streets = {}, 0, 0
	for _, e in map.list("road") do
		if e.group == "d" then
			streets += 1
		else
			table.insert(outside, e.id)
		end
	end
	for _, n in map.list("road_node") do
		local legs = 0
		for _, r in map.list("road") do
			if r.kind.from == n.id then
				legs += 1
			end
			if r.kind.to == n.id then
				legs += 1
			end
		end
		if legs == 2 then
			two += 1
		end
	end
	table.sort(outside)
	return { outside = outside, two = two, streets = streets }
end

-- Empties the map, to build another in the same test.
function places.reset()
	for _, e in map.list() do
		map.delete(e.id)
	end
end

-- Evaluates everything the map draws, raising if it cannot.
function places.evaluates()
	-- No entity has the empty ID, so nothing is copied back.
	generated.meshes({ entity = "" })
end

-- A value as text with sorted keys, to compare two values whole.
function places.encode(value)
	local t = type(value)
	if t == "table" then
		local keys = {}
		for k in value do
			table.insert(keys, k)
		end
		table.sort(keys, function(a, b)
			return tostring(a) < tostring(b)
		end)
		local parts = {}
		for _, k in keys do
			table.insert(parts, tostring(k) .. "=" .. places.encode(value[k]))
		end
		return "{" .. table.concat(parts, ",") .. "}"
	elseif t == "number" then
		return string.format("%.17g", value)
	elseif t == "string" then
		return string.format("%q", value)
	end
	return tostring(value)
end

-- Whether two lists of strings are equal.
function places.same(a, b)
	if #a ~= #b then
		return false
	end
	for i = 1, #a do
		if a[i] ~= b[i] then
			return false
		end
	end
	return true
end

-- Meters from the promenade's back to the quay, every meter along it clear
-- of the side streets. At least four.
function places.promenade_widths()
	local v = require("vec")
	local quays, outline = {}, nil
	for _, e in map.list("ground") do
		if e.group == "d" and e.kind.surface == "plaza" then
			outline = {}
			for i, p in e.kind.outline do
				outline[i] = { p[1], p[3] }
			end
			for _, item in e.kind.items or {} do
				if item.kind == "quay" then
					table.insert(quays, item)
				end
			end
		end
	end
	assert(outline, "no promenade")
	local function to_quay(p)
		local best = math.huge
		for _, q in quays do
			local ab = v.sub(q.to, q.at)
			local t = math.clamp(v.dot(v.sub(p, q.at), ab) / v.dot(ab, ab), 0, 1)
			best = math.min(best, v.length(v.sub(p, v.add(q.at, v.scale(ab, t)))))
		end
		return best
	end
	-- The promenade's back: sides of its outline off the quay, sampled
	-- every meter clear of the side streets.
	local widths = {}
	for i, p in outline do
		local q = outline[i % #outline + 1]
		if to_quay(p) > 1 and to_quay(q) > 1 then
			local long = v.length(v.sub(q, p))
			for k = 0, math.floor(long) do
				local x = v.add(p, v.scale(v.sub(q, p), k / math.max(long, 1e-6)))
				if math.abs(x[1]) < 35 then
					table.insert(widths, to_quay(x))
				end
			end
		end
	end
	assert(#widths >= 4, "promenade widths: " .. #widths)
	return widths
end

-- Asserts the promenade is at least 7.5 m wide and varies by at most 10%.
function places.assert_even_promenade(label)
	local widths = places.promenade_widths()
	local low, high = math.huge, -math.huge
	for _, w in widths do
		low, high = math.min(low, w), math.max(high, w)
	end
	assert(low >= 7.5 and high <= low * 1.1, `{label or ""}: widths {low} to {high}`)
end

return places
