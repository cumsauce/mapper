-- A wall a neighbour stands against is blind: no windows, doors, balconies
-- or cornice, and the front and service doors go on free walls.
local IDENTITY = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } }

local function building(id, footprint, facade)
	map.put({
		id = id,
		name = id,
		transform = IDENTITY,
		kind = { type = "building", footprint = footprint, facade = facade },
	})
end

-- Near triangles of `id` lying in the plane x = `x`, above the ground floor.
local function on_plane(id, x)
	local n = 0
	for _, m in generated.meshes({ entity = id }) do
		local P, I = m.positions, m.indices
		for t = 1, #I, 3 do
			local a, b, c = P[I[t] + 1], P[I[t + 1] + 1], P[I[t + 2] + 1]
			if
				math.abs(a[1] - x) < 0.35
				and math.abs(b[1] - x) < 0.35
				and math.abs(c[1] - x) < 0.35
				and math.min(a[2], b[2], c[2]) > 3.5
			then
				n += 1
			end
		end
	end
	return n
end

return {
	a_shared_long_wall_is_blind_and_the_door_is_on_a_free_one = function()
		-- Narrow, deep row houses: the shared wall is the longest one.
		building("a", { { 0, 0 }, { 8, 0 }, { 8, 20 }, { 0, 20 } }, { floors = 3 })
		building("b", { { 8, 0 }, { 16, 0 }, { 16, 20 }, { 8, 20 } }, { floors = 3 })
		local free, shared = on_plane("a", 0), on_plane("a", 8)
		assert(free > 0, "the free long wall has nothing drawn")
		assert(shared * 4 < free, `the shared wall has {shared} triangles above the ground floor, the free one {free}`)
		for _, b in generated.data("buildings") or {} do
			if b.id == "a" and b.entrance then
				local x = b.entrance.at[1]
				assert(math.abs(x - 8) > 0.5, `a's door is on the shared wall at x {x}`)
			end
		end
	end,
}
