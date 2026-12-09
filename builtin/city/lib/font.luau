-- A stroke font for signs: letters as lines a pen draws, so they stay sharp
-- at any size.
--
--   local font = require("font")
--   font.strokes(text) -> width, strokes
--       strokes: a list of polylines, each a list of {x, y} with the capitals
--       1 high, the baseline at y = 0 and the text starting at x = 0; width
--       is the text's width in the same units. Letters are upper-cased;
--       characters without a glyph leave a space.
--   font.fit(text, most) -> text no longer than `most` characters, cut at a
--       word where it can be.
local M = {}

-- Glyphs are drawn on a grid 4 wide and 6 high.
local WIDE, HIGH, GAP = 4, 6, 1.6

-- Points round an ellipse centered on (cx, cy) from angle a to b, in degrees.
local function arc(cx, cy, rx, ry, a, b)
	local out = {}
	local steps = math.max(math.ceil(math.abs(b - a) / 15), 2)
	for k = 0, steps do
		local t = math.rad(a + (b - a) * k / steps)
		table.insert(out, { cx + rx * math.cos(t), cy + ry * math.sin(t) })
	end
	return out
end

-- The points of each part in turn, as one stroke.
local function path(...)
	local out = {}
	for _, part in { ... } do
		for _, p in part do
			table.insert(out, p)
		end
	end
	return out
end

local function ring(cx, cy, rx, ry)
	return arc(cx, cy, rx, ry, 0, 360)
end

local GLYPHS = {
	A = { { { 0, 0 }, { 2, 6 }, { 4, 0 } }, { { 0.7, 2 }, { 3.3, 2 } } },
	B = {
		path({ { 0, 3 }, { 0, 6 }, { 2.6, 6 } }, arc(2.6, 4.5, 1.4, 1.5, 90, -90), { { 0, 3 } }),
		path({ { 0, 3 }, { 2.6, 3 } }, arc(2.6, 1.5, 1.4, 1.5, 90, -90), { { 0, 0 }, { 0, 3 } }),
	},
	C = { arc(2.2, 3, 2.2, 3, 40, 320) },
	D = { path({ { 0, 0 }, { 0, 6 }, { 1.4, 6 } }, arc(1.4, 3, 2.6, 3, 90, -90), { { 0, 0 } }) },
	E = { { { 4, 6 }, { 0, 6 }, { 0, 0 }, { 4, 0 } }, { { 0, 3 }, { 3, 3 } } },
	F = { { { 4, 6 }, { 0, 6 }, { 0, 0 } }, { { 0, 3 }, { 3, 3 } } },
	G = { path(arc(2.2, 3, 2.2, 3, 40, 360), { { 4.4, 2.6 }, { 2.4, 2.6 } }) },
	H = { { { 0, 0 }, { 0, 6 } }, { { 4, 0 }, { 4, 6 } }, { { 0, 3 }, { 4, 3 } } },
	I = { { { 2, 0 }, { 2, 6 } }, { { 1, 6 }, { 3, 6 } }, { { 1, 0 }, { 3, 0 } } },
	J = { path({ { 4, 6 }, { 4, 1.6 } }, arc(2, 1.6, 2, 1.6, 0, -180)) },
	K = { { { 0, 0 }, { 0, 6 } }, { { 4, 6 }, { 0, 2 } }, { { 1.4, 3.4 }, { 4, 0 } } },
	L = { { { 0, 6 }, { 0, 0 }, { 4, 0 } } },
	M = { { { 0, 0 }, { 0, 6 }, { 2, 2.2 }, { 4, 6 }, { 4, 0 } } },
	N = { { { 0, 0 }, { 0, 6 }, { 4, 0 }, { 4, 6 } } },
	O = { ring(2, 3, 2, 3) },
	P = { path({ { 0, 0 }, { 0, 6 }, { 2.4, 6 } }, arc(2.4, 4.4, 1.6, 1.6, 90, -90), { { 0, 2.8 } }) },
	Q = { ring(2, 3, 2, 3), { { 2.4, 1.4 }, { 4.2, -0.4 } } },
	R = {
		path({ { 0, 0 }, { 0, 6 }, { 2.4, 6 } }, arc(2.4, 4.4, 1.6, 1.6, 90, -90), { { 0, 2.8 } }),
		{ { 2, 2.8 }, { 4, 0 } },
	},
	S = { path(arc(2, 4.5, 2, 1.5, 30, 270), arc(2, 1.5, 2, 1.5, 90, -150)) },
	T = { { { 0, 6 }, { 4, 6 } }, { { 2, 6 }, { 2, 0 } } },
	U = { path({ { 0, 6 } }, arc(2, 2, 2, 2, 180, 360), { { 4, 6 } }) },
	V = { { { 0, 6 }, { 2, 0 }, { 4, 6 } } },
	W = { { { 0, 6 }, { 1, 0 }, { 2, 4 }, { 3, 0 }, { 4, 6 } } },
	X = { { { 0, 0 }, { 4, 6 } }, { { 0, 6 }, { 4, 0 } } },
	Y = { { { 0, 6 }, { 2, 3 }, { 4, 6 } }, { { 2, 3 }, { 2, 0 } } },
	Z = { { { 0, 6 }, { 4, 6 }, { 0, 0 }, { 4, 0 } } },
	["0"] = { ring(2, 3, 2, 3), { { 0.9, 1 }, { 3.1, 5 } } },
	["1"] = { { { 0.8, 4.8 }, { 2, 6 }, { 2, 0 } }, { { 0.8, 0 }, { 3.2, 0 } } },
	["2"] = { path(arc(2, 4.2, 2, 1.8, 160, -35), { { 0, 0 }, { 4, 0 } }) },
	["3"] = { path(arc(2, 4.5, 2, 1.5, 150, -90), arc(2, 1.5, 2, 1.5, 90, -150)) },
	["4"] = { { { 3, 0 }, { 3, 6 }, { 0, 2 }, { 4, 2 } } },
	["5"] = { path({ { 3.8, 6 }, { 0.4, 6 }, { 0.2, 3.3 } }, arc(1.9, 1.9, 2.1, 1.9, 140, -150)) },
	["6"] = { { { 3.4, 6 }, { 1.4, 4.4 }, { 0.3, 2.6 } }, ring(2, 1.8, 2, 1.8) },
	["7"] = { { { 0, 6 }, { 4, 6 }, { 1.5, 0 } } },
	["8"] = { ring(2, 4.6, 1.7, 1.4), ring(2, 1.6, 2, 1.6) },
	["9"] = { ring(2, 4.2, 2, 1.8), { { 3.7, 3.4 }, { 2.6, 1.6 }, { 0.6, 0 } } },
	["-"] = { { { 0.8, 3 }, { 3.2, 3 } } },
	["."] = { { { 1.7, 0 }, { 2.3, 0 }, { 2.3, 0.6 }, { 1.7, 0.6 }, { 1.7, 0 } } },
	["/"] = { { { 0.5, 0 }, { 3.5, 6 } } },
}

function M.strokes(text)
	local out = {}
	local x = 0
	for i = 1, #text do
		local glyph = GLYPHS[string.upper(string.sub(text, i, i))]
		for _, stroke in glyph or {} do
			local line = {}
			for _, p in stroke do
				table.insert(line, { (x + p[1]) / HIGH, p[2] / HIGH })
			end
			table.insert(out, line)
		end
		x += WIDE + GAP
	end
	return math.max(x - GAP, 0) / HIGH, out
end

function M.fit(text, most)
	if #text <= most then
		return text
	end
	local cut = string.sub(text, 1, most)
	local word = string.match(cut, "^(.*%S)%s+%S*$")
	if word and #word >= most / 2 then
		return word
	end
	return cut
end

return M
