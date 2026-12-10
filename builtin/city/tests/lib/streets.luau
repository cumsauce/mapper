-- Helpers for the street tests (road features, trams, walks, transit and the
-- road editing ops): building a map from ops, the generators' published
-- data, the road network, the roads report, and small measures.
local common = require("test/common")
local network = require("road/network")

local M = {}

-- A plain road op through points.
function M.road(id, points)
	return { op = "road", id = id, points = points }
end

-- The message `op` stops with (it must fail).
function M.fails(op)
	local ok, err = pcall(map.shape, op)
	assert(not ok, `expected {op.op} to fail`)
	return tostring(err)
end

-- A named list the generators publish, or an empty one.
function M.data(name)
	return generated.data(name) or {}
end

-- The road network as the generators see it.
function M.net()
	return network.new(require("ops/mapctx")())
end

-- The degree of each intersection, in order.
function M.degrees(net)
	local out = {}
	for _, id in net.order do
		table.insert(out, #net.nodes[id].legs)
	end
	return out
end

-- The `roads` report on the map as it stands.
function M.report()
	return plugin.report("roads")
end

-- How many of `list` have `t[field] == true`.
function M.flagged(list, field)
	local n = 0
	for _, t in list do
		if t[field] == true then
			n += 1
		end
	end
	return n
end

-- The IDs of everything the generators made.
function M.generated_ids()
	local out = {}
	for _, e in generated.entities() do
		table.insert(out, e.id)
	end
	return out
end

function M.count_containing(ids, part)
	local n = 0
	for _, id in ids do
		if M.has(id, part) then
			n += 1
		end
	end
	return n
end

-- Every vertex of the drawn meshes whose entity passes `keep`.
function M.vertices(keep)
	local out = {}
	for _, m in generated.meshes() do
		if keep(m) then
			for _, p in m.positions do
				table.insert(out, p)
			end
		end
	end
	return out
end

-- Every vertex of the meshes drawn for road nodes.
function M.node_vertices()
	return M.vertices(function(m)
		return M.has(m.entity, "node")
	end)
end

-- The triangle marks painted into a node's pavement (meshes of entities
-- named `...node...`), each its three corners in world {x, z}.
function M.junction_marks()
	local out = {}
	for _, m in generated.meshes({ material = "surface:" }) do
		if not M.has(m.entity, "node") then
			continue
		end
		local sheet = M.json(string.sub(m.material, #"surface:" + 1))
		for _, mark in (sheet.recipe and sheet.recipe.marks) or {} do
			if mark.kind ~= 2 then
				continue
			end
			local r, q = mark.rect, mark["repeat"]
			table.insert(out, { { r[1], r[2] }, { r[3], r[4] }, { q[1], q[2] } })
		end
	end
	return out
end

-- How many pieces the walks make, joining endpoints within 5 cm.
function M.pieces(walks)
	local ends, parent = {}, {}
	local function find(i)
		while parent[i] ~= i do
			parent[i] = parent[parent[i]]
			i = parent[i]
		end
		return i
	end
	local function index(p)
		for i, q in ends do
			if (p[1] - q[1]) ^ 2 + (p[2] - q[2]) ^ 2 + (p[3] - q[3]) ^ 2 < 0.05 * 0.05 then
				return i
			end
		end
		table.insert(ends, p)
		table.insert(parent, #ends)
		return #ends
	end
	for _, w in walks do
		local a, b = index(w.a), index(w.b)
		parent[find(a)] = find(b)
	end
	local roots = {}
	local n = 0
	for i = 1, #ends do
		local r = find(i)
		if not roots[r] then
			roots[r] = true
			n += 1
		end
	end
	return n
end

-- Shared with the other test helpers.
M.shape = common.shape
M.show = common.show
M.has = common.has
M.starts = common.starts
M.clear = common.clear
M.to_line = common.to_line
M.json = json.decode

return M
