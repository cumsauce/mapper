-- Generator for the stunt kind: surfaces swept along a path that a road cannot
-- take. Each piece is authored with its entry at the
-- origin, heading +Z; the entity's transform puts it in the world.
local vec = require("@std/vec")
local plus = vec.plus

local THICK = 0.3
local TAU = math.pi * 2
local DEFAULT_SURFACE = "#c8553d"
local DEFAULT_TRIM = "#3b3d40"

-- A slab with its top through `grid` (rows along the path, columns across)
-- and each top point's normal; a grid entry is {point, normal}.
local function slab(grid, top, trim, d)
	local function under(pn)
		return plus(pn[1], pn[2], -THICK)
	end
	local function neg(n)
		return { -n[1], -n[2], -n[3] }
	end
	for r = 1, #grid - 1 do
		local a, b = grid[r], grid[r + 1]
		for i = 1, #a - 1 do
			local n = a[i][2]
			d:quad(top, { a[i][1], a[i + 1][1], b[i + 1][1], b[i][1] }, n)
			d:quad(trim, { under(a[i]), under(a[i + 1]), under(b[i + 1]), under(b[i]) }, neg(n))
		end
		local last = #a
		for _, pair in ipairs({ { 1, 2 }, { last, last - 1 } }) do
			local edge, inward = pair[1], pair[2]
			local outward = {
				a[edge][1][1] - a[inward][1][1],
				a[edge][1][2] - a[inward][1][2],
				a[edge][1][3] - a[inward][1][3],
			}
			d:quad(trim, { under(a[edge]), under(b[edge]), b[edge][1], a[edge][1] }, outward)
		end
	end
	local rows = #grid - 1
	for _, pair in ipairs({ { 1, 2 }, { rows + 1, rows } }) do
		local a, b = grid[pair[1]], grid[pair[2]]
		local outward = {
			a[1][1][1] - b[1][1][1],
			a[1][1][2] - b[1][1][2],
			a[1][1][3] - b[1][1][3],
		}
		for i = 1, #a - 1 do
			d:quad(trim, { under(a[i]), under(a[i + 1]), a[i + 1][1], a[i][1] }, outward)
		end
	end
end

-- Rows 0..count of `row(t)` at t = i / count.
local function rows(count, row)
	local grid = {}
	for i = 0, count do
		grid[i + 1] = row(i / count)
	end
	return grid
end

local function strip(center, side, normal, width)
	return {
		{ plus(center, side, -width / 2), normal },
		{ plus(center, side, width / 2), normal },
	}
end

local function build(piece)
	local shape = piece.shape
	local material = piece.material or DEFAULT_SURFACE
	local trim = piece.trim or DEFAULT_TRIM
	local grid
	if shape == "kicker" then
		local width, length, height = piece.width, piece.length, piece.height
		grid = rows(24, function(t)
			local slope = 2 * height * t / length
			local k = 1 / math.sqrt(slope * slope + 1)
			return strip({ 0, height * t * t, length * t }, { 1, 0, 0 }, { 0, k, -slope * k }, width)
		end)
	elseif shape == "loop" then
		local width, radius = piece.width, piece.radius
		-- Sideways by `shift` over the turn, so the exit clears the way in.
		local shift = piece.shift or (width + 1)
		grid = rows(72, function(t)
			local sin, cos = math.sin(TAU * t), math.cos(TAU * t)
			local x = shift * t * t * (3 - 2 * t)
			return strip({ x, radius * (1 - cos), radius * sin }, { 1, 0, 0 }, { 0, cos, -sin }, width)
		end)
	elseif shape == "corkscrew" then
		local width, length, radius, turns = piece.width, piece.length, piece.radius, piece.turns
		local count = math.max(math.ceil(48 * math.abs(turns)), 24)
		grid = rows(count, function(t)
			local a = TAU * turns * t * t * (3 - 2 * t)
			local sin, cos = math.sin(a), math.cos(a)
			return strip(
				{ radius * sin, radius * (1 - cos), length * t },
				{ cos, sin, 0 },
				{ -sin, cos, 0 },
				width
			)
		end)
	elseif shape == "half_pipe" then
		local length, radius, flat = piece.length, piece.radius, piece.flat
		local across = {}
		for i = 0, 12 do
			local a = (math.pi / 2) * (1 - i / 12)
			local sin, cos = math.sin(a), math.cos(a)
			table.insert(across, { -flat / 2 - radius * sin, radius * (1 - cos), { sin, cos, 0 } })
		end
		for i = 0, 12 do
			local a = (math.pi / 2) * i / 12
			local sin, cos = math.sin(a), math.cos(a)
			table.insert(across, { flat / 2 + radius * sin, radius * (1 - cos), { -sin, cos, 0 } })
		end
		local count = math.max(math.ceil(length / 4), 1)
		grid = rows(count, function(t)
			local row = {}
			for i, c in ipairs(across) do
				row[i] = { { c[1], c[2], length * t }, c[3] }
			end
			return row
		end)
	else
		return nil
	end
	return grid, material, trim
end

return function(ctx)
	for _, e in ipairs(ctx.entities("stunt")) do
		local piece = e.kind.piece
		if not e.hidden and piece then
			local grid, material, trim = build(piece)
			if grid then
				-- Into the world.
				local t = e.transform
				local origin = geo.transform({ 0, 0, 0 }, t)
				for _, row in ipairs(grid) do
					for i, pn in ipairs(row) do
						local p = geo.transform(pn[1], t)
						local tip = geo.transform(pn[2], t)
						local n = { tip[1] - origin[1], tip[2] - origin[2], tip[3] - origin[3] }
						local size = math.max(math.sqrt(n[1] * n[1] + n[2] * n[2] + n[3] * n[3]), 1e-6)
						row[i] = { p, { n[1] / size, n[2] / size, n[3] / size } }
					end
				end
				local d = draw.new()
				slab(grid, material, trim, d)
				d:weather(e.id, 0.4, 0, {})
				d:emit(e.id, e.name, e.group)
			end
		end
	end
end
