local v = require("@std/vec")

return {
	arithmetic = function()
		assert(v.add({ 1, 2 }, { 3, 4 })[2] == 6)
		assert(v.sub({ 5, 5 }, { 2, 1 })[1] == 3)
		assert(v.scale({ 1, -2 }, 3)[2] == -6)
		assert(v.dot({ 1, 2 }, { 3, 4 }) == 11)
		assert(v.cross({ 1, 0 }, { 0, 1 }) == 1)
	end,
	unit_and_length = function()
		assert(v.length({ 3, 4 }) == 5)
		local u = v.unit({ 0, 9 })
		assert(u[1] == 0 and u[2] == 1)
		-- Too short to point anywhere: east.
		assert(v.unit({ 0, 0 })[1] == 1)
	end,
	right_is_clockwise_from_above = function()
		local r = v.right({ 1, 0 })
		assert(r[1] == 0 and r[2] == 1)
	end,
	at_lifts_a_ground_point = function()
		local p = v.at({ 1, 2 }, 7)
		assert(p[1] == 1 and p[2] == 7 and p[3] == 2)
	end,
}
