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
