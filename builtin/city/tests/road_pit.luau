-- Pits: the driving surface is left out over a pit, which is lined with
-- walls and a floor; the side walls start `slot` meters down.
local t = require("test/network")
local pit = require("road/pit")

local PIT = { along = { 40, 60 }, depth = 8, slot = 0.35 }

local function points(id)
	local out = {}
	for _, m in generated.meshes({ entity = id }) do
		for _, p in m.positions do
			table.insert(out, p)
		end
	end
	return out
end

return {
	pieces_split_at_the_pit_ends = function()
		local pits = { { s = { 40, 60 }, x = { -5, 5 }, depth = 8, slot = 0 } }
		local cut = pit.cut(pits, 0, 100)
		assert(#cut == 3, `{#cut} pieces`)
		assert(cut[2][1] == 40 and cut[2][2] == 60 and cut[2][3] ~= nil, "the middle piece is the pit")
		assert(cut[1][3] == nil and cut[3][3] == nil, "the ends are road")
		local side = pit.outside({ x = { -2, 5 } }, 5)
		assert(#side == 1 and side[1][1] == -5 and side[1][2] == -2, "the strip a narrow pit leaves")
	end,

	no_surface_over_the_pit_and_a_floor_under_it = function()
		t.shape({ { op = "road", id = "a", points = { { 0, 0, 0 }, { 100, 0, 0 } }, profile = { sidewalk = 0, pits = { PIT } } } })
		local over, floor, wall_top = 0, 0, -math.huge
		for _, p in points("a-1") do
			local inside = p[1] > 40.5 and p[1] < 59.5 and math.abs(p[3]) < 5.45
			-- (The kerb's own strips run along the edge, 5.4 m out.)
			if inside and math.abs(p[3]) < 5.3 and math.abs(p[2]) < 0.01 then
				over += 1
			end
			if inside and math.abs(p[2] + 8) < 1e-3 then
				floor += 1
			end
			-- The side walls' tops, at the kerb lines inside the pit.
			if p[1] > 40.5 and p[1] < 59.5 and math.abs(math.abs(p[3]) - 5.4) < 0.05 and p[2] < 0 then
				wall_top = math.max(wall_top, p[2])
			end
		end
		assert(over == 0, `{over} surface points over the pit`)
		assert(floor > 0, "no floor")
		assert(math.abs(wall_top + 0.35) < 1e-3, `side walls start at {wall_top}`)
	end,

	no_underside_across_the_pit = function()
		t.shape({ { op = "road", id = "a", points = { { 0, 0, 0 }, { 100, 0, 0 } }, profile = { sidewalk = 2, pits = { PIT } } } })
		local across, beside = 0, 0
		for _, m in generated.meshes({ entity = "a-1" }) do
			local v, ix = m.positions, m.indices
			assert(ix, "meshes carry indices")
			for i = 1, #ix, 3 do
				local a, b, c = v[ix[i] + 1], v[ix[i + 1] + 1], v[ix[i + 2] + 1]
				local x, y, z = (a[1] + b[1] + c[1]) / 3, (a[2] + b[2] + c[2]) / 3, (a[3] + b[3] + c[3]) / 3
				if math.abs(y + 0.4) < 1e-3 and x > 41 and x < 59 then
					if math.abs(z) < 5.3 then
						across += 1
					else
						beside += 1
					end
				end
			end
		end
		assert(across == 0, `{across} underside triangles across the pit`)
		assert(beside > 0, "the sidewalks' underside beside the pit is gone too")
	end,

	without_pits_the_surface_is_whole = function()
		t.shape({ { op = "road", id = "a", points = { { 0, 0, 0 }, { 100, 0, 0 } }, profile = { sidewalk = 0 } } })
		local over = 0
		for _, p in points("a-1") do
			if p[1] > 40.5 and p[1] < 59.5 and math.abs(p[3]) < 5.45 and math.abs(p[2]) < 0.01 then
				over += 1
			end
		end
		assert(over > 0, "no surface")
	end,
}
