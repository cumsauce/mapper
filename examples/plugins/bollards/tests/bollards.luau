return {
	a_row_draws_one_mesh = function()
		map.put({ id = "b", name = "Bollards", kind = { type = "bollard_row", count = 4 } })
		assert(#generated.meshes({ entity = "b" }) > 0, "nothing drawn")
	end,

	a_row_that_is_too_long_is_refused = function()
		local err = plugin.check({ type = "bollard_row", count = 200, spacing = 10 })
		assert(err ~= nil, "a 2 km row was accepted")
	end,

	the_op_puts_a_row = function()
		map.shape({ op = "bollards/bollard_row", id = "o", from = { 3, 4 }, count = 2 })
		assert(#generated.meshes({ entity = "o" }) > 0, "the op drew nothing")
	end,
}
