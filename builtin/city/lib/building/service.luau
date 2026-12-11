-- Where a building's service door may go: the middle of a window bay on the
-- ground floor of a wall at least 3 m long that does not face the street,
-- the back first, then the sides; longer walls first, and on each wall the
-- middle bay first.
local v = require("@std/vec")
local C = require("interior/consts")
local M = {}

M.LEAST = 3

-- Candidates {edge (0-based), n (bay), inside (world plan point just inside
-- the doorway), wall (where the doorway's middle meets the wall)} for the
-- ring (wound with positive area) whose `front` edge has the main door.
function M.candidates(ring, front, facade, shared)
	local n = #ring
	local fa, fb = ring[front + 1], ring[(front + 1) % n + 1]
	local street = v.scale(v.right(v.unit(v.sub(fb, fa))), -1)
	local walls = {}
	for i = 0, n - 1 do
		if i ~= front and not (shared and shared[i]) then
			local a, b = ring[i + 1], ring[(i + 1) % n + 1]
			local width = geo.length(a, b)
			local along = v.unit(v.sub(b, a))
			local out = v.scale(v.right(along), -1)
			local facing = v.dot(out, street)
			if width >= M.LEAST and facing < 0.7 then
				walls[#walls + 1] = { i = i, a = a, along = along, out = out, width = width, facing = facing }
			end
		end
	end
	table.sort(walls, function(x, y)
		if math.abs(x.facing - y.facing) > 0.05 then
			return x.facing < y.facing
		end
		if math.abs(x.width - y.width) > 0.05 then
			return x.width > y.width
		end
		return x.i < y.i
	end)
	local out = {}
	for _, w in ipairs(walls) do
		local bays = math.max(1, math.floor(w.width / facade.bay))
		local bay = w.width / bays
		if bay >= 1.3 then
			local middle = math.floor(bays / 2)
			local order = { middle }
			for k = 1, bays do
				if middle - k >= 0 then
					order[#order + 1] = middle - k
				end
				if middle + k < bays then
					order[#order + 1] = middle + k
				end
			end
			for _, nb in ipairs(order) do
				local s = nb * bay + bay / 2
				local function at(depth)
					return v.add(w.a, v.sub(v.scale(w.along, s), v.scale(w.out, depth)))
				end
				out[#out + 1] = { edge = w.i, n = nb, inside = at(C.SHELL + C.BODY + 0.15), wall = at(0) }
				if #out >= 48 then
					return out
				end
			end
		end
	end
	return out
end

return M
