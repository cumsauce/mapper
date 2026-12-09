local square = { { 0, 0 }, { 10, 0 }, { 10, 10 }, { 0, 10 } }

return {
	area_and_inside = function()
		assert(math.abs(math.abs(geo.area(square)) - 100) < 1e-4)
		assert(geo.inside({ 5, 5 }, square))
		assert(not geo.inside({ 15, 5 }, square))
	end,
	length_is_single_precision = function()
		assert(geo.length({ 0, 0 }, { 3, 4 }) == 5)
	end,
	longest_takes_the_last_of_equal_sides = function()
		assert(geo.longest(square) == 4)
		local wide = { { 0, 0 }, { 20, 0 }, { 20, 5 }, { 0, 5 } }
		assert(geo.longest(wide) == 3)
	end,
	inset_moves_right_of_each_edge_or_gives_up = function()
		-- The inside is to the right of each edge (seen from above, +z down).
		local inner = geo.inset(square, 1)
		assert(inner and math.abs(math.abs(geo.area(inner)) - 64) < 1e-3, "inset")
		assert(geo.inset(square, 6) == nil)
	end,
	nearest_finds_the_closest_point_on_a_path = function()
		local d, t, q = geo.nearest({ { 0, 0, 0 }, { 10, 4, 0 } }, { 5, 3 })
		assert(math.abs(d - 3) < 1e-5)
		assert(math.abs(t - 0.5) < 1e-5)
		assert(math.abs(q[2] - 2) < 1e-5)
	end,
	faces_find_a_block_between_four_streets = function()
		local function edge(id, a, b, p, q)
			return { id = id, a = a, b = b, points = { { p[1], 0, p[2] }, { q[1], 0, q[2] } }, inset = 1 }
		end
		local faces = geo.faces({
			edge("n", "nw", "ne", { 0, 0 }, { 100, 0 }),
			edge("e", "ne", "se", { 100, 0 }, { 100, 100 }),
			edge("s", "se", "sw", { 100, 100 }, { 0, 100 }),
			edge("w", "sw", "nw", { 0, 100 }, { 0, 0 }),
		})
		assert(#faces >= 1, "no face")
		-- 100 m square pulled in 1 m on each side.
		assert(math.abs(faces[1].area_m2 - 98 * 98) < 1, faces[1].area_m2)
		assert(#faces[1].ids == 4)
	end,
}
