return {
	a_straight_has_no_radius_limit = function()
		local c = curve.new({ { 0, 0 }, { 100, 0 } }, 30, 12)
		assert(math.abs(c.length - 100) < 1e-3, c.length)
		assert(c.min_radius == math.huge)
		local last = c.stations[#c.stations]
		assert(math.abs(last.p[1] - 100) < 1e-3)
	end,
	a_corner_is_eased_and_ends_on_the_last_point = function()
		local c = curve.new({ { 0, 0 }, { 100, 0 }, { 100, 100 } }, 30, 15)
		local last = c.stations[#c.stations]
		assert(math.abs(last.p[1] - 100) < 0.05 and math.abs(last.p[2] - 100) < 0.05)
		assert(c.min_radius == 30, c.min_radius)
		-- The corner is cut, so the way is shorter than the two straights.
		assert(c.length < 200 and c.length > 170, c.length)
	end,
	grading_sets_heights_and_max_grade = function()
		local c = curve.new({ { 0, 0 }, { 200, 0 } }, 30, 12)
		curve.grade(c, { 0, 10 }, { 0, 0 })
		local last = c.stations[#c.stations]
		assert(math.abs(last.y - 10) < 0.1, last.y)
		assert(curve.max_grade(c) > 0.04 and curve.max_grade(c) < 0.12)
	end,
	clones_do_not_share_grading = function()
		local c = curve.new({ { 0, 0 }, { 200, 0 } }, 30, 12)
		local copy = curve.clone(c)
		curve.grade(copy, { 0, 10 }, { 0, 0 })
		assert(curve.max_grade(c) == 0)
	end,
	sampling_is_clamped = function()
		local c = curve.new({ { 0, 0 }, { 100, 0 } }, 30, 12)
		assert(curve.sample(c, -5).s == 0)
		assert(math.abs(curve.sample(c, 500).s - c.length) < 1e-3)
	end,
}
