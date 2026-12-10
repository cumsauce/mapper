-- Helpers for the building, garage and interior tests: putting a building,
-- the triangles drawn in a material, the game data the generators publish,
-- and walking that data's segments.
local common = require("test/common")
local M = {}

-- Materials of the inside of a building (lib/interior/consts.luau).
M.FLOOR = "#8a7a66"
M.PLASTER = "#d9d5cb"
M.STEP = "#77726a"
M.WOOD = "#8c6a48"
M.RAIL = "#4d4033"

-- An L, 20 m each way and 10 m deep in each arm.
M.L = { { 0, 0 }, { 20, 0 }, { 20, 10 }, { 10, 10 }, { 10, 20 }, { 0, 20 } }

-- A 16 by 14 m rectangle about the origin.
M.HOUSE = { { -8, -7 }, { 8, -7 }, { 8, 7 }, { -8, 7 } }

-- Puts an entity of `kind` as `id` (default "b").
function M.put(kind, id, group)
	id = id or "b"
	map.put({ id = id, name = id, group = group, kind = kind })
end

-- Whether any warning starts with `prefix` (or nil) and contains every text.
function M.warned(warnings, prefix, ...)
	local texts = { ... }
	for _, w in warnings do
		local ok = prefix == nil or string.sub(w, 1, #prefix) == prefix
		for _, t in texts do
			ok = ok and string.find(w, t, 1, true) ~= nil
		end
		if ok then
			return true
		end
	end
	return false
end

-- The generated mesh patches, or those given.
function M.patches()
	return generated.entities("mesh_patch")
end

-- The near (or every-distance) triangles drawn exactly in `material`, as
-- {{x, y, z} x3}. `patches` defaults to the map's generated ones.
function M.triangles(material, patches)
	local out = {}
	for _, e in patches or M.patches() do
		local k = e.kind
		if k.material == material and k.detail ~= "far" then
			local v, ix = k.vertices, k.indices
			for i = 1, #ix, 3 do
				table.insert(out, { v[ix[i] + 1], v[ix[i + 1] + 1], v[ix[i + 2] + 1] })
			end
		end
	end
	return out
end

function M.plan_area(t)
	local a, b, c = t[1], t[2], t[3]
	return math.abs((b[1] - a[1]) * (c[3] - a[3]) - (c[1] - a[1]) * (b[3] - a[3])) / 2
end

-- Whether a generated entity `id` exists.
function M.has_generated(id)
	for _, e in generated.entities() do
		if e.id == id then
			return true
		end
	end
	return false
end

-- The game data the generators publish: buildings, walks, parking.
function M.game_data()
	return generated.data("buildings") or {}, generated.data("walks") or {}, generated.data("parking") or {}
end

local function near(a, b)
	for k = 1, 3 do
		if math.abs(a[k] - b[k]) >= 0.05 then
			return false
		end
	end
	return true
end

-- Whether walking the segments from `from`, joined where ends meet within
-- 5 cm, reaches one that `goal` accepts.
function M.reaches(walks, from, goal)
	local seen = {}
	local front = { from }
	while #front > 0 do
		local q = table.remove(front)
		for i, w in walks do
			if not seen[i] and (near(w.a, q) or near(w.b, q)) then
				seen[i] = true
				if goal(w) then
					return true
				end
				table.insert(front, w.a)
				table.insert(front, w.b)
			end
		end
	end
	return false
end

-- Where the building's door segment ends outside.
function M.outside(walks)
	for _, w in walks do
		if w.kind == "door" then
			return w.b
		end
	end
	error("no door walk")
end

-- Walks of a kind, or of a kind and level.
function M.is(kind, level)
	return function(w)
		return w.kind == kind and (level == nil or w.level == level)
	end
end

-- The walks that are not ramps.
function M.on_foot(walks)
	local out = {}
	for _, w in walks do
		if w.kind ~= "ramp" then
			table.insert(out, w)
		end
	end
	return out
end

-- A short text of a value, for messages.
function M.text(v, depth)
	depth = depth or 0
	if type(v) ~= "table" then
		return tostring(v)
	end
	if depth > 3 then
		return "{...}"
	end
	local parts = {}
	for k, x in v do
		table.insert(parts, tostring(k) .. "=" .. M.text(x, depth + 1))
		if #parts > 12 then
			table.insert(parts, "...")
			break
		end
	end
	return "{" .. table.concat(parts, ", ") .. "}"
end

-- Whether plan point `p` lies inside `ring`.
function M.inside_ring(p, ring)
	local inside = false
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		if (a[2] > p[2]) ~= (b[2] > p[2]) and p[1] < a[1] + (p[2] - a[2]) / (b[2] - a[2]) * (b[1] - a[1]) then
			inside = not inside
		end
	end
	return inside
end

-- Shared with the other test helpers.
M.show = common.show
M.no_warnings = common.no_warnings
M.same = common.same
M.decode = json.decode

return M
