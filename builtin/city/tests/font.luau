-- The stroke font signs are lettered in.
local font = require("@std/font")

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
	lower_case_has_its_own_letters_and_unknowns_leave_spaces = function()
		local a, mixed = font.strokes("Ab")
		local b, upper = font.strokes("AB")
		assert(a == b, `{a} {b}`)
		assert(#mixed > 0 and #upper > 0)
		-- A small a stands two thirds as high as an A.
		local _, small = bounds(select(2, font.strokes("a")))
		local _, big = bounds(select(2, font.strokes("A")))
		assert(small[2] < 0.7 and big[2] > 0.99, `{small[2]} {big[2]}`)
		-- A character without a glyph, one byte or several, is one space.
		local spaced, two = font.strokes("A B")
		for _, odd in { "A~B", "A\u{20AC}B", "A\xFEB" } do
			local w, none = font.strokes(odd)
			assert(#none == #two and math.abs(w - spaced) < 1e-6, odd)
		end
		assert(font.strokes("") == 0)
	end,
	every_small_letter_and_sign_has_a_glyph = function()
		local text = "abcdefghijklmnopqrstuvwxyz'\",;:&()!?+#=_*"
		for i = 1, #text do
			local c = string.sub(text, i, i)
			local _, strokes = font.strokes(c)
			assert(#strokes > 0, c)
			local lo, hi = bounds(strokes)
			-- Descenders reach a quarter below the baseline.
			assert(lo[1] > -0.05 and hi[1] < 0.8 and lo[2] > -0.3 and hi[2] < 1.05, c)
		end
		-- x-height two thirds of the capitals.
		local _, x = font.strokes("x")
		local _, top = bounds(x)
		assert(math.abs(top[2] - 2 / 3) < 1e-6, `{top[2]}`)
	end,
	accented_letters_are_the_letter_and_an_accent = function()
		for _, pair in { { "\u{E9}", "e" }, { "\u{C9}", "E" }, { "\u{F6}", "o" }, { "\u{D6}", "O" }, { "\u{E7}", "c" }, { "\u{F1}", "n" }, { "\u{E5}", "a" }, { "\u{F8}", "o" }, { "\u{E8}", "e" }, { "\u{EA}", "e" }, { "\u{EB}", "e" }, { "\u{E0}", "a" }, { "\u{E2}", "a" }, { "\u{E4}", "a" }, { "\u{FC}", "u" }, { "\u{161}", "s" } } do
			local w, accented = font.strokes(pair[1])
			local v, plain = font.strokes(pair[2])
			assert(w == v and #accented > #plain, pair[1])
			local lo, hi = bounds(accented)
			assert(lo[1] > -0.1 and hi[1] < 0.8 and lo[2] > -0.3 and hi[2] < 1.3, pair[1])
		end
		-- Without accents of their own.
		for _, c in { "\u{DF}", "\u{E6}", "\u{C6}", "\u{153}", "\u{152}" } do
			local _, strokes = font.strokes(c)
			assert(#strokes > 0, c)
		end
		-- The same letters read from Latin-1 bytes.
		local _, latin = font.strokes("\xE9")
		local _, utf = font.strokes("\u{E9}")
		assert(#latin == #utf)
	end,
	upper_makes_accented_capitals = function()
		assert(font.upper("M\u{FC}nchen") == "M\u{DC}NCHEN", font.upper("M\u{FC}nchen"))
		assert(font.upper("stra\u{DF}e") == "STRA\u{DF}E")
		assert(font.upper("\u{161}koda") == "\u{160}KODA")
	end,
	fit_cuts_long_names_at_a_word = function()
		assert(font.fit("MAIN", 20) == "MAIN")
		assert(font.fit("NORTH CIRCULAR ROAD", 16) == "NORTH CIRCULAR", font.fit("NORTH CIRCULAR ROAD", 16))
		assert(font.fit("ABCDEFGHIJKLMNOPQRSTU", 10) == "ABCDEFGHIJ")
		-- Characters, not bytes.
		assert(font.fit("\u{C9}\u{C9}\u{C9}\u{C9}", 4) == "\u{C9}\u{C9}\u{C9}\u{C9}")
		assert(font.fit("\u{C9}\u{C9}\u{C9}\u{C9}", 2) == "\u{C9}\u{C9}")
	end,
}
