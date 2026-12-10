-- Helpers for the road shape, city fill, plan, kind and report tests.
local network = require("road/network")
local ax = require("road/axis")
local mapctx = require("ops/mapctx")

local M = {}

-- Runs each op in order.
function M.shape(ops)
	for _, op in ops do
		map.shape(op)
	end
end

-- Empties the map, for a test that builds a second map.
function M.clear()
	for _, e in map.list() do
		map.delete(e.id)
	end
end

-- The road network as the generators see it.
function M.network()
	return network.new(mapctx())
end

-- The station `s` meters along the `index`th (one-based) road's axis.
function M.sample(index, s)
	return ax.sample(M.network().roads[index].axis, s)
end

-- A point `offset` meters across a station (left positive) and `up` above it.
function M.point(x, offset, up)
	return {
		x.p[1] - x.d[2] * offset,
		x.y + x.lift - offset * x.tilt + up,
		x.p[2] + x.d[1] * offset,
	}
end

-- The steepest grade (rise over run) of the `index`th road.
function M.max_grade(index)
	return ax.max_grade(M.network().roads[index].axis)
end

function M.starts(text, prefix)
	return string.sub(text, 1, #prefix) == prefix
end

function M.has(text, part)
	return string.find(text, part, 1, true) ~= nil
end

-- Whether any of `list` contains `part`.
function M.any_has(list, part)
	for _, text in list do
		if M.has(text, part) then
			return true
		end
	end
	return false
end

-- A list as one line, for messages.
function M.show(list)
	local parts = {}
	for _, v in list do
		parts[#parts + 1] = tostring(v)
	end
	return "[" .. table.concat(parts, "; ") .. "]"
end

function M.no_warnings(what)
	local warnings = generated.warnings()
	assert(#warnings == 0, (if what then what .. ": " else "") .. M.show(warnings))
end

-- The `roads` report, the way `plugin_report` runs it.
function M.roads_report()
	return plugin.report("roads")
end

-- A 240 m hilly terrain and four sloping roads round one block.
function M.hill_block()
	local function y(x, z)
		return 0.04 * x + 0.02 * z
	end
	local function line(id, from, to)
		return { op = "road", id = id, points = {
			{ from[1], y(from[1], from[2]), from[2] },
			{ to[1], y(to[1], to[2]), to[2] },
		} }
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

-- How far the terrain rises over the highest ground's outline (negative:
-- every ground lies over it).
function M.worst_poke()
	local worst = -1e9
	for _, e in map.list("ground") do
		for _, p in e.kind.outline do
			worst = math.max(worst, terrain.ground(p[1], p[3]) - p[2])
		end
	end
	return worst
end

return M
