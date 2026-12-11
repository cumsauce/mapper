-- A stroke font for signs: letters as lines a pen draws, so they stay sharp
-- at any size.
--
--   local font = require("font")
--   font.strokes(text) -> width, strokes
--       strokes: a list of polylines, each a list of {x, y} with the capitals
--       1 high, the baseline at y = 0 and the text starting at x = 0; width
--       is the text's width in the same units. Lower case letters are 2/3
--       high with ascenders to 1 and descenders to -1/4; accents sit above
--       (up to 1.25 over capitals). Text is UTF-8 (bytes that are not read
--       as Latin-1). Glyphs: A-Z, a-z, 0-9, - . / ' " , ; : & ( ) ! ? + # =
--       _ *, and accented Latin letters (base letter and accent: acute,
--       grave, circumflex, diaeresis, ring, tilde, caron, cedilla, stroke),
--       with ß, æ, Æ, œ, Œ. Every other character leaves a space.
--   font.upper(text) -> text in capitals, accented letters too.
--   font.fit(text, most) -> text no longer than `most` characters, cut at a
--       word where it can be.
--   font.blocks(text) -> width, rects
--       the same text as solid blocks, for paint that holds only rectangles
--       (road lettering): rects are {x0, y0, x1, y1} on a 3 by 5 grid, the
--       capitals 1 high from the baseline at y = 0; width as for strokes.
--       Only A-Z, 0-9 and -, lower case as capitals.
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

-- A small square dot centered on (x, y).
local function dot(x, y)
	return { { x - 0.3, y - 0.3 }, { x + 0.3, y - 0.3 }, { x + 0.3, y + 0.3 }, { x - 0.3, y + 0.3 }, { x - 0.3, y - 0.3 } }
end

-- Lower case: x-height 4, ascenders to 6, descenders to -1.5.
local LOWER = {
	a = { ring(2, 2, 2, 2), { { 4, 4 }, { 4, 0 } } },
	b = { { { 0, 6 }, { 0, 0 } }, ring(2, 2, 2, 2) },
	c = { arc(2.2, 2, 2.2, 2, 40, 320) },
	d = { ring(2, 2, 2, 2), { { 4, 6 }, { 4, 0 } } },
	e = { path({ { 0, 2 }, { 4, 2 } }, arc(2, 2, 2, 2, 0, 320)) },
	f = { path({ { 1.6, 0 } }, arc(2.8, 4.8, 1.2, 1.2, 180, 30)), { { 0.4, 4 }, { 3.2, 4 } } },
	g = { ring(2, 2, 2, 2), path({ { 4, 4 }, { 4, 0 } }, arc(2, 0, 2, 1.5, 0, -160)) },
	h = { { { 0, 6 }, { 0, 0 } }, path(arc(2, 2, 2, 2, 180, 0), { { 4, 0 } }) },
	i = { { { 2, 4 }, { 2, 0 } }, dot(2, 5.3) },
	j = { path({ { 2.8, 4 }, { 2.8, 0 } }, arc(1.4, 0, 1.4, 1.5, 0, -160)), dot(2.8, 5.3) },
	k = { { { 0, 6 }, { 0, 0 } }, { { 3.6, 4 }, { 0, 1.4 } }, { { 1.3, 2.3 }, { 3.8, 0 } } },
	l = { { { 1.2, 6 }, { 2, 6 }, { 2, 0 } } },
	m = {
		{ { 0, 4 }, { 0, 0 } },
		path(arc(1, 3, 1, 1, 180, 0), { { 2, 0 } }),
		path(arc(3, 3, 1, 1, 180, 0), { { 4, 0 } }),
	},
	n = { { { 0, 4 }, { 0, 0 } }, path(arc(2, 2, 2, 2, 180, 0), { { 4, 0 } }) },
	o = { ring(2, 2, 2, 2) },
	p = { { { 0, 4 }, { 0, -1.5 } }, ring(2, 2, 2, 2) },
	q = { ring(2, 2, 2, 2), { { 4, 4 }, { 4, -1.5 } } },
	r = { { { 0, 4 }, { 0, 0 } }, arc(2, 2, 2, 2, 180, 45) },
	s = { path(arc(2, 3, 2, 1, 30, 270), arc(2, 1, 2, 1, 90, -150)) },
	t = { path({ { 1.6, 5.4 }, { 1.6, 0.8 } }, arc(2.6, 0.8, 1, 0.8, 180, 300)), { { 0.4, 4 }, { 3.4, 4 } } },
	u = { path({ { 0, 4 } }, arc(2, 2, 2, 2, 180, 360)), { { 4, 4 }, { 4, 0 } } },
	v = { { { 0, 4 }, { 2, 0 }, { 4, 4 } } },
	w = { { { 0, 4 }, { 1, 0 }, { 2, 2.8 }, { 3, 0 }, { 4, 4 } } },
	x = { { { 0, 0 }, { 4, 4 } }, { { 0, 4 }, { 4, 0 } } },
	y = { { { 0, 4 }, { 2, 0 } }, { { 4, 4 }, { 1.25, -1.5 } } },
	z = { { { 0, 4 }, { 4, 4 }, { 0, 0 }, { 4, 0 } } },
}
for k, v in LOWER do
	GLYPHS[k] = v
end

local PUNCTUATION = {
	["'"] = { { { 2, 6 }, { 2, 4.6 } } },
	['"'] = { { { 1.3, 6 }, { 1.3, 4.6 } }, { { 2.7, 6 }, { 2.7, 4.6 } } },
	[","] = { dot(2, 0.3), { { 2.3, 0 }, { 1.6, -1 } } },
	[";"] = { dot(2, 3.4), dot(2, 0.3), { { 2.3, 0 }, { 1.6, -1 } } },
	[":"] = { dot(2, 3.4), dot(2, 0.3) },
	["!"] = { { { 2, 6 }, { 2, 1.8 } }, dot(2, 0.3) },
	["?"] = { path(arc(2, 4.5, 2, 1.5, 160, -60), { { 2, 2.4 }, { 2, 1.8 } }), dot(2, 0.3) },
	["("] = { arc(3.8, 3, 2.2, 3.2, 110, 250) },
	[")"] = { arc(0.2, 3, 2.2, 3.2, 70, -70) },
	["+"] = { { { 2, 1 }, { 2, 5 } }, { { 0, 3 }, { 4, 3 } } },
	["#"] = {
		{ { 1.2, 0.5 }, { 1.6, 5.5 } },
		{ { 2.6, 0.5 }, { 3, 5.5 } },
		{ { 0.2, 2 }, { 3.8, 2 } },
		{ { 0.4, 4 }, { 4, 4 } },
	},
	["&"] = {
		{
			{ 4, 0 },
			{ 0.9, 4 },
			{ 0.8, 5 },
			{ 1.3, 5.9 },
			{ 2.2, 6 },
			{ 2.8, 5.4 },
			{ 2.7, 4.6 },
			{ 0.6, 2.8 },
			{ 0.1, 1.6 },
			{ 0.4, 0.5 },
			{ 1.3, 0 },
			{ 2.4, 0.1 },
			{ 3.4, 1 },
			{ 4, 2.2 },
		},
	},
	["="] = { { { 0.5, 2 }, { 3.5, 2 } }, { { 0.5, 4 }, { 3.5, 4 } } },
	["_"] = { { { 0, -0.6 }, { 4, -0.6 } } },
	["*"] = { { { 2, 3 }, { 2, 6 } }, { { 0.7, 3.75 }, { 3.3, 5.25 } }, { { 0.7, 5.25 }, { 3.3, 3.75 } } },
}
for k, v in PUNCTUATION do
	GLYPHS[k] = v
end

-- Letters with no accent of their own.
GLYPHS.dotless_i = { { { 2, 4 }, { 2, 0 } } }
GLYPHS.dotless_j = { path({ { 2.8, 4 }, { 2.8, 0 } }, arc(1.4, 0, 1.4, 1.5, 0, -160)) }

-- Accents over a letter whose top is at `top`, centered on x = 2.
local ACCENTS = {
	acute = function(y)
		return { { { 1.6, y }, { 2.6, y + 1 } } }
	end,
	grave = function(y)
		return { { { 2.4, y }, { 1.4, y + 1 } } }
	end,
	circumflex = function(y)
		return { { { 1, y }, { 2, y + 1 }, { 3, y } } }
	end,
	caron = function(y)
		return { { { 1, y + 1 }, { 2, y }, { 3, y + 1 } } }
	end,
	diaeresis = function(y)
		return { dot(1.2, y + 0.4), dot(2.8, y + 0.4) }
	end,
	ring = function(y)
		return { ring(2, y + 0.5, 0.5, 0.5) }
	end,
	tilde = function(y)
		return { { { 0.8, y + 0.3 }, { 1.4, y + 0.8 }, { 2.6, y + 0.3 }, { 3.2, y + 0.8 } } }
	end,
	-- Below the baseline.
	cedilla = function(_)
		return { { { 2.1, 0 }, { 2.1, -0.5 }, { 2.7, -0.9 }, { 1.6, -1.4 } } }
	end,
	-- Through the letter, from its foot to its top.
	stroke = function(y)
		return { { { 0.2, -0.3 }, { 3.8, y - 0.2 } } }
	end,
	bar = function(_)
		return { { { -0.5, 2 }, { 1.2, 3.6 } } }
	end,
	thin_bar = function(_)
		return { { { 1.2, 2.4 }, { 2.8, 3.6 } } }
	end,
}

-- Accented letters by code point: {base, accent}.
local ACCENTED = {
	[0xC0] = { "A", "grave" },
	[0xC1] = { "A", "acute" },
	[0xC2] = { "A", "circumflex" },
	[0xC3] = { "A", "tilde" },
	[0xC4] = { "A", "diaeresis" },
	[0xC5] = { "A", "ring" },
	[0xC7] = { "C", "cedilla" },
	[0xC8] = { "E", "grave" },
	[0xC9] = { "E", "acute" },
	[0xCA] = { "E", "circumflex" },
	[0xCB] = { "E", "diaeresis" },
	[0xCC] = { "I", "grave" },
	[0xCD] = { "I", "acute" },
	[0xCE] = { "I", "circumflex" },
	[0xCF] = { "I", "diaeresis" },
	[0xD1] = { "N", "tilde" },
	[0xD2] = { "O", "grave" },
	[0xD3] = { "O", "acute" },
	[0xD4] = { "O", "circumflex" },
	[0xD5] = { "O", "tilde" },
	[0xD6] = { "O", "diaeresis" },
	[0xD8] = { "O", "stroke" },
	[0xD9] = { "U", "grave" },
	[0xDA] = { "U", "acute" },
	[0xDB] = { "U", "circumflex" },
	[0xDC] = { "U", "diaeresis" },
	[0xDD] = { "Y", "acute" },
	[0xE0] = { "a", "grave" },
	[0xE1] = { "a", "acute" },
	[0xE2] = { "a", "circumflex" },
	[0xE3] = { "a", "tilde" },
	[0xE4] = { "a", "diaeresis" },
	[0xE5] = { "a", "ring" },
	[0xE7] = { "c", "cedilla" },
	[0xE8] = { "e", "grave" },
	[0xE9] = { "e", "acute" },
	[0xEA] = { "e", "circumflex" },
	[0xEB] = { "e", "diaeresis" },
	[0xEC] = { "dotless_i", "grave" },
	[0xED] = { "dotless_i", "acute" },
	[0xEE] = { "dotless_i", "circumflex" },
	[0xEF] = { "dotless_i", "diaeresis" },
	[0xF1] = { "n", "tilde" },
	[0xF2] = { "o", "grave" },
	[0xF3] = { "o", "acute" },
	[0xF4] = { "o", "circumflex" },
	[0xF5] = { "o", "tilde" },
	[0xF6] = { "o", "diaeresis" },
	[0xF8] = { "o", "stroke" },
	[0xF9] = { "u", "grave" },
	[0xFA] = { "u", "acute" },
	[0xFB] = { "u", "circumflex" },
	[0xFC] = { "u", "diaeresis" },
	[0xFD] = { "y", "acute" },
	[0xFF] = { "y", "diaeresis" },
	[0x106] = { "C", "acute" },
	[0x107] = { "c", "acute" },
	[0x10C] = { "C", "caron" },
	[0x10D] = { "c", "caron" },
	[0x11A] = { "E", "caron" },
	[0x11B] = { "e", "caron" },
	[0x141] = { "L", "bar" },
	[0x142] = { "l", "thin_bar" },
	[0x143] = { "N", "acute" },
	[0x144] = { "n", "acute" },
	[0x147] = { "N", "caron" },
	[0x148] = { "n", "caron" },
	[0x158] = { "R", "caron" },
	[0x159] = { "r", "caron" },
	[0x15A] = { "S", "acute" },
	[0x15B] = { "s", "acute" },
	[0x160] = { "S", "caron" },
	[0x161] = { "s", "caron" },
	[0x178] = { "Y", "diaeresis" },
	[0x179] = { "Z", "acute" },
	[0x17A] = { "z", "acute" },
	[0x17D] = { "Z", "caron" },
	[0x17E] = { "z", "caron" },
}

-- Glyphs by code point.
local BY_CODE = {}
for k, v in GLYPHS do
	if #k == 1 then
		BY_CODE[string.byte(k)] = v
	end
end
for code, how in ACCENTED do
	local base = GLYPHS[how[1]]
	-- Capitals are 6 high and lower case 4; accents sit a little above.
	local top = if string.match(how[1], "^%u$") then 6 else 4
	local out = table.clone(base)
	for _, stroke in ACCENTS[how[2]](top + 0.5) do
		table.insert(out, stroke)
	end
	BY_CODE[code] = out
end
BY_CODE[0xDF] = { path({ { 0, 0 } }, arc(1.5, 4.6, 1.5, 1.4, 180, -90), arc(2.2, 1.7, 1.8, 1.7, 90, -130)) }
BY_CODE[0xC6] = {
	{ { 0, 0 }, { 2, 6 }, { 4, 6 } },
	{ { 2, 6 }, { 2, 0 }, { 4, 0 } },
	{ { 0.8, 2.4 }, { 2, 2.4 } },
	{ { 2, 3 }, { 3.6, 3 } },
}
BY_CODE[0xE6] = {
	ring(1, 1.2, 1, 1.2),
	{ { 0.3, 3.7 }, { 1.2, 4 }, { 2, 3.3 }, { 2, 0.4 } },
	{ { 2, 2 }, { 4, 2 } },
	arc(3, 2, 1, 2, 0, 300),
}
BY_CODE[0x152] = {
	arc(2, 3, 2, 3, 90, 270),
	{ { 2, 6 }, { 4, 6 } },
	{ { 2, 6 }, { 2, 0 }, { 4, 0 } },
	{ { 2, 3 }, { 3.6, 3 } },
}
BY_CODE[0x153] = { ring(1, 2, 1, 2), { { 2, 2 }, { 4, 2 } }, arc(3, 2, 1, 2, 0, 300) }

-- The characters of `text` as {code point, first byte}: UTF-8 where it is,
-- else each byte read as Latin-1.
local function chars(text)
	local out = {}
	local i, n = 1, #text
	while i <= n do
		local b = string.byte(text, i)
		local len = if b >= 0xF0 and b < 0xF8 then 4 elseif b >= 0xE0 then 3 elseif b >= 0xC2 and b < 0xE0 then 2 else 1
		if b >= 0x80 and b < 0xC2 then
			len = 1
		end
		local code = b
		if len > 1 then
			if i + len - 1 > n then
				len = 1
			else
				code = bit32.band(b, bit32.rshift(0x7F, len))
				for k = 1, len - 1 do
					local c = string.byte(text, i + k)
					if c < 0x80 or c >= 0xC0 then
						code, len = b, 1
						break
					end
					code = code * 64 + (c - 0x80)
				end
			end
		end
		table.insert(out, { code, i })
		i += len
	end
	return out
end

-- Lower case to capitals beyond ASCII: code point -> code point.
local UPPER = { [0xFF] = 0x178 }
for code = 0xE0, 0xFE do
	if code ~= 0xF7 then
		UPPER[code] = code - 0x20
	end
end
for _, pair in { { 0x106, 0x107 }, { 0x10C, 0x10D }, { 0x11A, 0x11B }, { 0x143, 0x144 }, { 0x147, 0x148 }, { 0x158, 0x159 }, { 0x15A, 0x15B }, { 0x160, 0x161 }, { 0x152, 0x153 } } do
	UPPER[pair[2]] = pair[1]
end
for _, pair in { { 0x141, 0x142 }, { 0x179, 0x17A }, { 0x17D, 0x17E } } do
	UPPER[pair[2]] = pair[1]
end

local function encode(code)
	if code < 0x80 then
		return string.char(code)
	elseif code < 0x800 then
		return string.char(0xC0 + bit32.rshift(code, 6), 0x80 + bit32.band(code, 0x3F))
	elseif code >= 0x10000 then
		return string.char(
			0xF0 + bit32.rshift(code, 18),
			0x80 + bit32.band(bit32.rshift(code, 12), 0x3F),
			0x80 + bit32.band(bit32.rshift(code, 6), 0x3F),
			0x80 + bit32.band(code, 0x3F)
		)
	end
	return string.char(
		0xE0 + bit32.rshift(code, 12),
		0x80 + bit32.band(bit32.rshift(code, 6), 0x3F),
		0x80 + bit32.band(code, 0x3F)
	)
end

function M.upper(text)
	local out = {}
	for _, c in chars(text) do
		local code = c[1]
		if code >= 0x61 and code <= 0x7A then
			code -= 0x20
		end
		code = UPPER[code] or code
		table.insert(out, encode(code))
	end
	return table.concat(out)
end

function M.strokes(text)
	local out = {}
	local x = 0
	for _, c in chars(text) do
		for _, stroke in BY_CODE[c[1]] or {} do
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
	local all = chars(text)
	if #all <= most then
		return text
	end
	local cut = string.sub(text, 1, all[most + 1][2] - 1)
	local word = string.match(cut, "^(.*%S)%s+%S*$")
	if word and #chars(word) >= most / 2 then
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
