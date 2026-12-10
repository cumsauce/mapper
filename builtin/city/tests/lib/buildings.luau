-- Helpers for the building, garage and interior tests: putting a building,
-- the triangles drawn in a material, the game data the generators publish,
-- and walking that data's segments.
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

-- Fails with the warnings when the generators warn.
function M.no_warnings(context)
	local warnings = generated.warnings()
	assert(#warnings == 0, (context or "") .. " warnings: " .. table.concat(warnings, " | "))
	return warnings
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

function M.show(warnings)
	return "[" .. table.concat(warnings, " | ") .. "]"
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

-- Whether two values are equal all the way down.
function M.same(a, b)
	if type(a) ~= "table" or type(b) ~= "table" then
		return a == b
	end
	for k, v in a do
		if not M.same(v, b[k]) then
			return false
		end
	end
	for k in b do
		if a[k] == nil then
			return false
		end
	end
	return true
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

-- A minimal JSON decoder, for the sheets in `surface:` materials.
function M.decode(s)
	local i = 1
	local value
	local function skip()
		i = string.find(s, "[^ \t\r\n]", i) or #s + 1
	end
	local function str()
		local out = {}
		i += 1
		while true do
			local c = string.sub(s, i, i)
			if c == '"' then
				i += 1
				return table.concat(out)
			elseif c == "\\" then
				local e = string.sub(s, i + 1, i + 1)
				local map = { n = "\n", t = "\t", r = "\r", b = "\b", f = "\f" }
				if e == "u" then
					table.insert(out, utf8.char(tonumber(string.sub(s, i + 2, i + 5), 16)))
					i += 6
				else
					table.insert(out, map[e] or e)
					i += 2
				end
			elseif c == "" then
				error("unterminated JSON string")
			else
				table.insert(out, c)
				i += 1
			end
		end
	end
	function value()
		skip()
		local c = string.sub(s, i, i)
		if c == "{" then
			local out = {}
			i += 1
			skip()
			if string.sub(s, i, i) == "}" then
				i += 1
				return out
			end
			while true do
				skip()
				local key = str()
				skip()
				assert(string.sub(s, i, i) == ":", "JSON: expected ':'")
				i += 1
				out[key] = value()
				skip()
				local d = string.sub(s, i, i)
				i += 1
				if d == "}" then
					return out
				end
				assert(d == ",", "JSON: expected ','")
			end
		elseif c == "[" then
			local out = {}
			i += 1
			skip()
			if string.sub(s, i, i) == "]" then
				i += 1
				return out
			end
			while true do
				table.insert(out, value())
				skip()
				local d = string.sub(s, i, i)
				i += 1
				if d == "]" then
					return out
				end
				assert(d == ",", "JSON: expected ','")
			end
		elseif c == '"' then
			return str()
		elseif string.sub(s, i, i + 3) == "true" then
			i += 4
			return true
		elseif string.sub(s, i, i + 4) == "false" then
			i += 5
			return false
		elseif string.sub(s, i, i + 3) == "null" then
			i += 4
			return nil
		else
			local a, b = string.find(s, "^-?[%d%.eE+-]+", i)
			assert(a, "JSON: unexpected " .. c)
			i = b + 1
			return tonumber(string.sub(s, a, b))
		end
	end
	return value()
end

return M
