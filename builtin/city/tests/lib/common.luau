-- Helpers every city test file shares: building a map from ops, clearing it,
-- reading text and warnings, comparing values, and road stations.
local network = require("road/network")
local ax = require("road/axis")
local mapctx = require("ops/mapctx")

local M = {}

-- Runs each op on the map, in order.
function M.shape(ops)
	for _, op in ops do
		map.shape(op)
	end
end

-- Deletes everything on the map.
function M.clear()
	for _, e in map.list() do
		map.delete(e.id)
	end
end

-- A value as short text, for failure messages.
function M.show(v)
	if type(v) ~= "table" then
		return tostring(v)
	end
	local parts = {}
	for k, x in v do
		local key = if type(k) == "number" then "" else tostring(k) .. "="
		table.insert(parts, key .. M.show(x))
	end
	return "{" .. table.concat(parts, ", ") .. "}"
end

function M.has(text, part)
	return string.find(text, part, 1, true) ~= nil
end

function M.starts(text, prefix)
	return string.sub(text, 1, #prefix) == prefix
end

-- `warnings` without the list of placeholder models in use.
function M.problems(warnings)
	local found = {}
	for _, w in warnings do
		if not M.starts(w, "placeholder models in use") then
			table.insert(found, w)
		end
	end
	return found
end

-- Fails when the generators warn, other than to list the placeholder models
-- in use; returns the (empty) warnings.
function M.no_warnings(context)
	local warnings = M.problems(generated.warnings())
	assert(#warnings == 0, (if context then context .. ": " else "") .. table.concat(warnings, " | "))
	return warnings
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

-- The plan distance from `p` to the polyline `line`.
function M.to_line(p, line)
	local best = math.huge
	for i = 1, #line - 1 do
		local a, b = line[i], line[i + 1]
		local ab = { b[1] - a[1], b[2] - a[2] }
		local l2 = math.max(ab[1] * ab[1] + ab[2] * ab[2], 1e-9)
		local t = math.clamp(((p[1] - a[1]) * ab[1] + (p[2] - a[2]) * ab[2]) / l2, 0, 1)
		best = math.min(best, math.sqrt((a[1] + ab[1] * t - p[1]) ^ 2 + (a[2] + ab[2] * t - p[2]) ^ 2))
	end
	return best
end

-- The road network as the generators see it.
function M.network()
	return network.new(mapctx())
end

-- The station `s` meters along the `index`th road's axis.
function M.sample(index, s)
	return ax.sample(M.network().roads[index].axis, s)
end

-- The point `offset` meters to the right of station `x` (left when negative)
-- and `up` above it.
function M.point(x, offset, up)
	return {
		x.p[1] - x.d[2] * offset,
		x.y + x.lift - offset * x.tilt + up,
		x.p[2] + x.d[1] * offset,
	}
end

-- A 100 m block of four roads conformed to a sloping, noisy terrain.
function M.hill_block()
	local function y(x, z)
		return 0.04 * x + 0.02 * z
	end
	local function line(id, from, to)
		return {
			op = "road",
			id = id,
			points = { { from[1], y(from[1], from[2]), from[2] }, { to[1], y(to[1], to[2]), to[2] } },
		}
	end
	M.shape({
		{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 240 }, spacing = 4 },
		{ op = "terrain_noise", id = "land", amount = 9, feature = 70, seed = 3 },
		line("n", { -100, -50 }, { 100, -50 }),
		line("s", { -100, 50 }, { 100, 50 }),
		line("w", { -50, -100 }, { -50, 100 }),
		line("e", { 50, -100 }, { 50, 100 }),
		{ op = "road_conform", terrain = "land" },
	})
end

-- The top of the generated meshes whose IDs start `prefix` over a plan
-- point (a road split at its junctions is several entities), or nil.
function M.drawn_top(prefix, x, z)
	local top = nil
	for _, e in generated.entities("mesh_patch") do
		if string.sub(e.id, 1, #prefix) ~= prefix then
			continue
		end
		local vs, ix = e.kind.vertices, e.kind.indices
		for i = 1, #ix, 3 do
			local a, b, c = vs[ix[i] + 1], vs[ix[i + 1] + 1], vs[ix[i + 2] + 1]
			local det = (b[3] - c[3]) * (a[1] - c[1]) + (c[1] - b[1]) * (a[3] - c[3])
			if math.abs(det) > 1e-9 then
				local u = ((b[3] - c[3]) * (x - c[1]) + (c[1] - b[1]) * (z - c[3])) / det
				local w = ((c[3] - a[3]) * (x - c[1]) + (a[1] - c[1]) * (z - c[3])) / det
				local r = 1 - u - w
				if u >= -1e-4 and w >= -1e-4 and r >= -1e-4 then
					local y = u * a[2] + w * b[2] + r * c[2]
					if top == nil or y > top then
						top = y
					end
				end
			end
		end
	end
	return top
end

return M
