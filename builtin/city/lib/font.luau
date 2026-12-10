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
--   font.blocks(text) -> width, rects
--       the same text as solid blocks, for paint that holds only rectangles
--       (road lettering): rects are {x0, y0, x1, y1} on a 3 by 5 grid, the
--       capitals 1 high from the baseline at y = 0; width as for strokes.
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

-- Block glyphs: five rows of three cells, top row first.
local BLOCKS = {
	A = { ".#.", "#.#", "###", "#.#", "#.#" },
	B = { "##.", "#.#", "##.", "#.#", "##." },
	C = { ".##", "#..", "#..", "#..", ".##" },
	D = { "##.", "#.#", "#.#", "#.#", "##." },
	E = { "###", "#..", "##.", "#..", "###" },
	F = { "###", "#..", "##.", "#..", "#.." },
	G = { ".##", "#..", "#.#", "#.#", ".##" },
	H = { "#.#", "#.#", "###", "#.#", "#.#" },
	I = { "###", ".#.", ".#.", ".#.", "###" },
	J = { "..#", "..#", "..#", "#.#", ".#." },
	K = { "#.#", "#.#", "##.", "#.#", "#.#" },
	L = { "#..", "#..", "#..", "#..", "###" },
	M = { "#.#", "###", "###", "#.#", "#.#" },
	N = { "##.", "#.#", "#.#", "#.#", "#.#" },
	O = { ".#.", "#.#", "#.#", "#.#", ".#." },
	P = { "##.", "#.#", "##.", "#..", "#.." },
	Q = { ".#.", "#.#", "#.#", "##.", ".##" },
	R = { "##.", "#.#", "##.", "#.#", "#.#" },
	S = { ".##", "#..", ".#.", "..#", "##." },
	T = { "###", ".#.", ".#.", ".#.", ".#." },
	U = { "#.#", "#.#", "#.#", "#.#", "###" },
	V = { "#.#", "#.#", "#.#", "#.#", ".#." },
	W = { "#.#", "#.#", "###", "###", "#.#" },
	X = { "#.#", "#.#", ".#.", "#.#", "#.#" },
	Y = { "#.#", "#.#", ".#.", ".#.", ".#." },
	Z = { "###", "..#", ".#.", "#..", "###" },
	["0"] = { "###", "#.#", "#.#", "#.#", "###" },
	["1"] = { ".#.", "##.", ".#.", ".#.", "###" },
	["2"] = { "##.", "..#", ".#.", "#..", "###" },
	["3"] = { "##.", "..#", ".#.", "..#", "##." },
	["4"] = { "#.#", "#.#", "###", "..#", "..#" },
	["5"] = { "###", "#..", "##.", "..#", "##." },
	["6"] = { ".##", "#..", "###", "#.#", "###" },
	["7"] = { "###", "..#", ".#.", ".#.", ".#." },
	["8"] = { "###", "#.#", "###", "#.#", "###" },
	["9"] = { "###", "#.#", "###", "..#", "##." },
	["-"] = { "...", "...", "###", "...", "..." },
}
local CELL = 1 / 5

function M.blocks(text)
	local out = {}
	local x = 0
	for i = 1, #text do
		local rows = BLOCKS[string.upper(string.sub(text, i, i))]
		if rows then
			-- Runs across each row, then runs that repeat down rows joined.
			local open = {}
			for r = 1, 5 do
				local row = rows[r]
				local runs = {}
				local c = 1
				while c <= 3 do
					if string.sub(row, c, c) == "#" then
						local e = c
						while e < 3 and string.sub(row, e + 1, e + 1) == "#" do
							e += 1
						end
						table.insert(runs, { c, e })
						c = e + 1
					else
						c += 1
					end
				end
				local still = {}
				for _, run in runs do
					local key = `{run[1]}:{run[2]}`
					local rect = open[key]
					local top = (5 - r + 1) * CELL
					local bottom = (5 - r) * CELL
					if rect then
						rect[2] = bottom
					else
						rect = { x + (run[1] - 1) * CELL, bottom, x + run[2] * CELL, top }
						table.insert(out, rect)
					end
					still[key] = rect
				end
				open = still
			end
		end
		x += 4 * CELL
	end
	return math.max(x - CELL, 0), out
end

return M
