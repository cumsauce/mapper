-- Helpers for the street tests (road features, trams, walks, transit and the
-- road editing ops): building a map from ops, the generators' published
-- data, the road network, the roads report, and small measures.
local network = require("road/network")

local M = {}

-- Clears the map.
function M.clear()
	for _, e in map.list() do
		map.delete(e.id)
	end
end

-- Runs each op in turn on the map.
function M.shape(ops)
	for _, op in ops do
		map.shape(op)
	end
end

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

function M.starts(s, prefix)
	return string.sub(s, 1, #prefix) == prefix
end

function M.has(s, part)
	return string.find(s, part, 1, true) ~= nil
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

-- A small JSON reader, for the recipes inside `surface:` materials.
function M.json(text)
	local i = 1
	local function ws()
		i = string.find(text, "[^ \t\r\n]", i) or #text + 1
	end
	local value
	local function str()
		local out = {}
		i += 1
		while true do
			local c = string.sub(text, i, i)
			if c == '"' then
				i += 1
				return table.concat(out)
			elseif c == "\\" then
				local e = string.sub(text, i + 1, i + 1)
				if e == "u" then
					table.insert(out, utf8.char(tonumber(string.sub(text, i + 2, i + 5), 16)))
					i += 6
				else
					local esc = { n = "\n", t = "\t", r = "\r", b = "\b", f = "\f" }
					table.insert(out, esc[e] or e)
					i += 2
				end
			else
				table.insert(out, c)
				i += 1
			end
		end
	end
	function value()
		ws()
		local c = string.sub(text, i, i)
		if c == "{" then
			local out = {}
			i += 1
			ws()
			if string.sub(text, i, i) == "}" then
				i += 1
				return out
			end
			while true do
				ws()
				local k = str()
				ws()
				i += 1 -- :
				out[k] = value()
				ws()
				local d = string.sub(text, i, i)
				i += 1
				if d == "}" then
					return out
				end
			end
		elseif c == "[" then
			local out = {}
			i += 1
			ws()
			if string.sub(text, i, i) == "]" then
				i += 1
				return out
			end
			while true do
				table.insert(out, value())
				ws()
				local d = string.sub(text, i, i)
				i += 1
				if d == "]" then
					return out
				end
			end
		elseif c == '"' then
			return str()
		elseif string.sub(text, i, i + 3) == "true" then
			i += 4
			return true
		elseif string.sub(text, i, i + 4) == "false" then
			i += 5
			return false
		elseif string.sub(text, i, i + 3) == "null" then
			i += 4
			return nil
		else
			local s, e = string.find(text, "^-?[%d%.eE+-]+", i)
			assert(s, `bad JSON at {i}`)
			i = e + 1
			return tonumber(string.sub(text, s, e))
		end
	end
	return value()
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

-- Distance in plan from {x, z} `q` to the polyline `line` of {x, z}.
function M.to_line(line, q)
	local best = math.huge
	for i = 1, #line - 1 do
		local a, b = line[i], line[i + 1]
		local ab = { b[1] - a[1], b[2] - a[2] }
		local l2 = math.max(ab[1] * ab[1] + ab[2] * ab[2], 1e-9)
		local t = math.clamp(((q[1] - a[1]) * ab[1] + (q[2] - a[2]) * ab[2]) / l2, 0, 1)
		local d = math.sqrt((a[1] + ab[1] * t - q[1]) ^ 2 + (a[2] + ab[2] * t - q[2]) ^ 2)
		best = math.min(best, d)
	end
	return best
end

-- Text of a list, for messages.
function M.show(v)
	if type(v) ~= "table" then
		return tostring(v)
	end
	local parts = {}
	for k, x in v do
		table.insert(parts, `{k}={M.show(x)}`)
	end
	return "{" .. table.concat(parts, ", ") .. "}"
end

return M
