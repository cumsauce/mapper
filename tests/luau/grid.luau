local function plan(extra)
	local spec = {
		width = 10,
		depth = 10,
		cell = 0.25,
		edge = 0.5,
		clear = 0.4,
		margin = 0.3,
		segments = {},
		boxes = {},
		starts = { { 1, 1 } },
		targets = { { 9, 9 }, { 1, 9 } },
		bounds = false,
	}
	for k, v in extra or {} do
		spec[k] = v
	end
	return spec
end

return {
	an_open_room_is_walkable = function()
		local made = grid.flood(plan())
		assert(made.reached[1] and made.reached[2])
	end,
	a_wall_across_the_room_cuts_it_off = function()
		local made = grid.flood(plan({ segments = { { { 0, 5 }, { 10, 5 } } } }))
		assert(not made.reached[1] and not made.reached[2])
	end,
	a_gap_in_the_wall_lets_a_body_through = function()
		local made = grid.flood(plan({ segments = { { { 0, 5 }, { 4, 5 } }, { { 6, 5 }, { 10, 5 } } } }))
		assert(made.reached[1])
	end,
	boxes_block_the_cells_inside_them = function()
		local made = grid.flood(plan({ boxes = { { 0, 10, 4, 6 } } }))
		assert(not made.reached[1])
	end,
	bounds_cover_the_reached_area_plus_margin = function()
		local made = grid.flood(plan({ bounds = true, targets = {} }))
		assert(made.bounds and made.bounds[1] < 1 and made.bounds[2] > 9)
	end,
}
