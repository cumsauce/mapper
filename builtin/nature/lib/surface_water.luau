-- Water for a `ground` of surface `water`: a glossy procedural sheet with
-- ripple relief, and a lighter, shallow band with a line of foam along the
-- banks. Built from the generic paint sheet (see src/procedural.rs); UVs
-- count meters, and in the band they run `[meters in from the bank, meters
-- along it]`.
--
--   local water = require("@nature/surface_water")
--   water.draw(d, ring, world, uv_of, seed)   ring {Vec2}, world {Vec3} at the same index;
--                                             uv_of(p) gives the open water's UVs
local vec = require("@std/vec")

local M = {}

M.DEEP = "#24485a"
-- How much of the bed shows through open water, and through the shallows.
M.CLEAR = 0.25
M.CLEAR_SHALLOW = 0.4
-- Meters of shallows along the bank, tried in turn.
local BANDS = { 3, 1.5 }
local WIDE = 1e5

local function mark(kind, rect, color, height, roughness, every, slant)
	local m = {
		kind = kind,
		rect = rect,
		color = color,
		height = height,
		roughness = roughness,
		metallic = 0,
		slot = -1,
		slant = slant or 0,
		wears = false,
	}
	m["repeat"] = every or { 0, 0, 0, 0 }
	return m
end

-- Glassy everywhere, with two crossing sets of ripples.
local function ripples()
	return {
		mark(0, { -WIDE, WIDE, -WIDE, WIDE }, { 0, 0, 0, 0 }, 0, 0.05),
		mark(1, { -WIDE, WIDE, -WIDE, WIDE }, { 0.55, 0.7, 0.75, 0.06 }, 0.006, -1, { 2.3, 1.6, 3.1, 2.2 }, 0.45),
		mark(1, { -WIDE, WIDE, -WIDE, WIDE }, { 0.08, 0.18, 0.24, 0.05 }, -0.004, -1, { 1.3, 0.8, 1.7, 1.1 }, -0.8),
	}
end

function M.open(seed)
	return paint.material({
		materials = { M.DEEP },
		recipe = { age = 0, grain = 0.2, seed = seed, clear = M.CLEAR, marks = ripples() },
	})
end

-- The shallows: lighter toward the bank in steps, foam at the very edge.
function M.shallows(seed, band)
	local marks = ripples()
	for _, share in { 1, 0.66, 0.33 } do
		marks[#marks + 1] = mark(0, { -1, band * share, -WIDE, WIDE }, { 0.4, 0.6, 0.58, 0.2 }, 0, -1)
	end
	marks[#marks + 1] = mark(0, { -1, 0.3, -WIDE, WIDE }, { 0.86, 0.9, 0.88, 0.55 }, 0.002, 0.6)
	return paint.material({
		materials = { M.DEEP },
		recipe = { age = 0, grain = 0.2, seed = seed, clear = M.CLEAR_SHALLOW, marks = marks },
	})
end

function M.draw(d, ring, world, uv_of, seed)
	local n = #ring
	-- Inset needs the winding with positive area.
	if geo.area(ring) < 0 then
		local r, w = {}, {}
		for i = n, 1, -1 do
			r[#r + 1] = ring[i]
			w[#w + 1] = world[i]
		end
		ring, world = r, w
	end
	local inner, band = nil, 0
	for _, try in BANDS do
		inner = geo.inset(ring, try)
		if inner and #inner == n then
			band = try
			break
		end
		inner = nil
	end
	local open = M.open(seed)
	local deep = inner or ring
	local function lifted(i, p)
		return { p[1], world[i][2], p[2] }
	end
	for _, t in geo.triangulate(deep) do
		local p = { lifted(t[1], deep[t[1]]), lifted(t[2], deep[t[2]]), lifted(t[3], deep[t[3]]) }
		local uv = { uv_of(deep[t[1]]), uv_of(deep[t[2]]), uv_of(deep[t[3]]) }
		d:textured(open, { p[1], p[2], p[3], p[3] }, { uv[1], uv[2], uv[3], uv[3] }, { 0, 1, 0 })
	end
	if not inner then
		return
	end
	local shallow = M.shallows(seed, band)
	local s = 0
	for i = 1, n do
		local j = i % n + 1
		local side = vec.length(vec.sub(ring[j], ring[i]))
		local quad = { lifted(i, ring[i]), lifted(j, ring[j]), lifted(j, inner[j]), lifted(i, inner[i]) }
		local uv = { { 0, s }, { 0, s + side }, { band, s + side }, { band, s } }
		d:textured(shallow, quad, uv, { 0, 1, 0 })
		s += side
	end
end

return M
