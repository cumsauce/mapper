-- Trees scattered over an area on a loose grid.
--
--   local trees = require("@nature/trees")
--   trees.scatter(ring, to_local, to_world, spacing, chance, accept) -> { {Vec3, n} }  world points with their cell number n (stable)
--       `ring` {Vec2} the area; `to_local(p)` and `to_world(q)` convert between
--       world points and the area's own frame; one tree per `spacing` m
--       square, wandered by `chance(n)` (0..1) and kept where `accept(p)`
--       is true. At most 600 trees.
local vec = require("@std/vec")

local M = {}

local MAX = 600

function M.scatter(ring, to_local, to_world, spacing, chance, accept)
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in ipairs(ring) do
		local q = to_local(p)
		lo = { math.min(lo[1], q[1]), math.min(lo[2], q[2]) }
		hi = { math.max(hi[1], q[1]), math.max(hi[2], q[2]) }
	end
	local columns = math.min(math.max(math.floor((hi[1] - lo[1]) / spacing), 0), 200)
	local rows = math.min(math.max(math.floor((hi[2] - lo[2]) / spacing), 0), 200)
	local found = {}
	local m = 0
	for j = 0, rows - 1 do
		for i = 0, columns - 1 do
			if m >= MAX then
				return found
			end
			local q = { lo[1] + (i + 0.5) * spacing, lo[2] + (j + 0.5) * spacing }
			local wander = { chance(m * 3) - 0.5, chance(m * 3 + 1) - 0.5 }
			local p = to_world(vec.add(q, vec.scale(wander, spacing * 0.6)))
			if accept(p) then
				table.insert(found, { p, m })
			end
			m = m + 1
		end
	end
	return found
end

return M
