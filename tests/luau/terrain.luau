-- The batch natives a surface of thousands of triangles is built with.
local function area(a, b, c)
	return math.abs((b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1])) / 2
end

return {
	near_ring_finds_what_a_loop_over_the_sides_finds = function()
		local ring = { { 0, 0 }, { 10, 0 }, { 12, 7 }, { 4, 9 }, { 4, 9 }, { -3, 5 } }
		local points = {}
		for x = -5, 14, 1.7 do
			for z = -3, 11, 1.3 do
				points[#points + 1] = { x, z }
			end
		end
		local sides, along, gaps = geo.near_ring(ring, points)
		assert(#sides == #points and #along == #points and #gaps == #points)
		for i, p in points do
			local best, side, at = math.huge, 0, 0
			for a = 1, #ring do
				local b = a % #ring + 1
				local dx, dz = ring[b][1] - ring[a][1], ring[b][2] - ring[a][2]
				local len2 = dx * dx + dz * dz
				local t = 0
				if len2 > 1e-12 then
					t = math.clamp(((p[1] - ring[a][1]) * dx + (p[2] - ring[a][2]) * dz) / len2, 0, 1)
				end
				local gap = math.sqrt((ring[a][1] + dx * t - p[1]) ^ 2 + (ring[a][2] + dz * t - p[2]) ^ 2)
				if gap < best then
					best, side, at = gap, a, t
				end
			end
			assert(sides[i] == side and along[i] == at and gaps[i] == best, `point {i}: side {sides[i]} for {side}`)
		end
	end,

	a_terrain_mesh_is_its_pieces_with_each_point_once = function()
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 40, 40 }, spacing = 2 })
		local ring = { { -7.3, -5.1 }, { 9.2, -6.4 }, { 8.1, 7.7 }, { -6.6, 6.2 } }
		local hole = { { -1, -1 }, { 1, -1 }, { 1, 1 }, { -1, 1 } }
		local pieces = terrain.pieces(ring, { hole })
		local mesh = terrain.mesh(ring, { hole })
		assert(#mesh.indices % 3 == 0 and #mesh.indices <= #pieces * 3)
		assert(#mesh.points * 2 < #pieces * 3, `{#mesh.points} points for {#pieces} pieces`)
		local of_pieces, of_mesh = 0, 0
		for _, t in pieces do
			of_pieces += area(t[1], t[2], t[3])
		end
		for i = 1, #mesh.indices, 3 do
			local ix = mesh.indices
			of_mesh += area(mesh.points[ix[i]], mesh.points[ix[i + 1]], mesh.points[ix[i + 2]])
		end
		assert(math.abs(of_pieces - of_mesh) < 0.01, `{of_pieces} m2 of pieces, {of_mesh} of mesh`)
		local seen = {}
		for _, p in mesh.points do
			local key = `{math.round(p[1] * 1000)} {math.round(p[2] * 1000)}`
			assert(not seen[key], "a point twice")
			seen[key] = true
		end
		assert(terrain.mesh({ { 100, 100 }, { 101, 100 }, { 100, 101 } }) == nil)
	end,
}
