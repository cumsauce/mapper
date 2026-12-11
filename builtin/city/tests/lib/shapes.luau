-- Helpers for the road shape, city fill, plan, kind and report tests.
local common = require("test/common")
local ax = require("road/axis")

local M = {}

-- The steepest grade (rise over run) of the `index`th road.
function M.max_grade(index)
	return ax.max_grade(M.network().roads[index].axis)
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

-- The `roads` report, the way `plugin_report` runs it.
function M.roads_report()
	return plugin.report("roads")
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

-- The most the terrain stands over a drawn ground, checked at every drawn
-- triangle's corners, edge middles and middle (the outline alone misses a
-- ground cutting under a bend inside it).
function M.worst_drawn_poke()
	local grounds = {}
	for _, e in map.list("ground") do
		grounds[e.id] = true
	end
	local worst = -1e9
	for _, e in generated.entities("mesh_patch") do
		local owner = string.match(e.id, "^([^#]+)#")
		if not (owner and grounds[owner]) then
			continue
		end
		local vs, ix = e.kind.vertices, e.kind.indices
		for i = 1, #ix, 3 do
			local a, b, c = vs[ix[i] + 1], vs[ix[i + 1] + 1], vs[ix[i + 2] + 1]
			-- Upright faces (the sides of steps, footed in the ground) lie
			-- in the ground by design.
			local plan = (b[1] - a[1]) * (c[3] - a[3]) - (b[3] - a[3]) * (c[1] - a[1])
			if math.abs(plan) < 1e-6 then
				continue
			end
			for _, wts in { { 1, 0, 0 }, { 0.5, 0.5, 0 }, { 1 / 3, 1 / 3, 1 / 3 }, { 0, 0.5, 0.5 }, { 0.5, 0, 0.5 } } do
				local x = a[1] * wts[1] + b[1] * wts[2] + c[1] * wts[3]
				local y = a[2] * wts[1] + b[2] * wts[2] + c[2] * wts[3]
				local z = a[3] * wts[1] + b[3] * wts[2] + c[3] * wts[3]
				local g = terrain.ground(x, z)
				if g then
					worst = math.max(worst, g - y)
				end
			end
		end
	end
	return worst
end

-- Shared with the other test helpers.
M.shape = common.shape
M.show = common.show
M.has = common.has
M.starts = common.starts
M.clear = common.clear
M.no_warnings = common.no_warnings
M.hill_block = common.hill_block
M.network = common.network
M.sample = common.sample
M.point = common.point

return M
