local util = require("road/util")

return {
	clamp = function()
		assert(util.clamp(5, 0, 3) == 3)
		assert(util.clamp(-1, 0, 3) == 0)
		assert(util.clamp(2, 0, 3) == 2)
	end,
	rem_is_never_negative = function()
		assert(util.rem(-1, 4) == 3)
		assert(util.rem(9, 4) == 1)
	end,
	sort_is_stable = function()
		local list = { { 2, "a" }, { 1, "b" }, { 2, "c" }, { 1, "d" } }
		util.sort(list, function(x, y)
			return x[1] < y[1]
		end)
		local order = ""
		for _, item in list do
			order ..= item[2]
		end
		assert(order == "bdac", order)
	end,
	maxf_takes_the_last_of_ties_and_minf_the_first = function()
		local list = { { k = 1, id = "a" }, { k = 3, id = "b" }, { k = 3, id = "c" }, { k = 1, id = "d" } }
		local function key(x)
			return x.k
		end
		assert(util.maxf(list, key).id == "c")
		assert(util.minf(list, key).id == "a")
	end,
	meet_of_a_right_angle = function()
		local m = util.meet(math.pi / 2, 2, 3)
		assert(math.abs(m[1] - 3) < 1e-9 and math.abs(m[2] - 2) < 1e-9)
	end,
}
