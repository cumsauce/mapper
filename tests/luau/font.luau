-- The stroke font signs are lettered in.
local font = require("font")

local function bounds(strokes)
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, line in strokes do
		for _, p in line do
			lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
			hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
		end
	end
	return lo, hi
end

return {
	capitals_are_one_high_on_the_baseline = function()
		local width, strokes = font.strokes("EXIT")
		local lo, hi = bounds(strokes)
		assert(math.abs(lo[2]) < 1e-6 and math.abs(hi[2] - 1) < 1e-6, `{lo[2]} to {hi[2]}`)
		assert(lo[1] >= 0 and hi[1] <= width + 1e-6, `{lo[1]} to {hi[1]} of {width}`)
		-- Four letters, each two thirds as wide as high, with gaps between.
		assert(math.abs(width - (4 * 4 + 3 * 1.6) / 6) < 1e-6, `{width}`)
	end,
	every_letter_and_digit_has_a_glyph = function()
		local text = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-./"
		for i = 1, #text do
			local c = string.sub(text, i, i)
			local _, strokes = font.strokes(c)
			assert(#strokes > 0, c)
			local lo, hi = bounds(strokes)
			-- Within its cell, give or take a tail.
			assert(lo[1] > -0.05 and hi[1] < 0.8 and lo[2] > -0.1 and hi[2] < 1.05, c)
		end
	end,
	lower_case_reads_as_capitals_and_unknowns_as_spaces = function()
		local a, upper = font.strokes("Ab")
		local b, lower = font.strokes("AB")
		assert(a == b and #upper == #lower)
		local w, none = font.strokes("A?B")
		local _, two = font.strokes("A B")
		assert(#none == #two and w > b)
		assert(font.strokes("") == 0)
	end,
	fit_cuts_long_names_at_a_word = function()
		assert(font.fit("MAIN", 20) == "MAIN")
		assert(font.fit("NORTH CIRCULAR ROAD", 16) == "NORTH CIRCULAR", font.fit("NORTH CIRCULAR ROAD", 16))
		assert(font.fit("ABCDEFGHIJKLMNOPQRSTU", 10) == "ABCDEFGHIJ")
	end,
}
