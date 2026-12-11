-- Sand for a `ground` of surface `sand` (a beach): a warm, matt procedural
-- sheet with low wind ripples as relief and a scatter of darker grains and
-- shell bits. Built from the generic paint sheet (see src/procedural.rs) as
-- lib/surface_water is; UVs count meters.
--
--   local sand = require("@nature/surface_sand")
--   sand.material(seed) -> string   the paint material's name
local M = {}

M.COLOR = "#cdb88f"

local WIDE = 1e5

local function mark(kind, color, height, roughness, every, slant)
	local m = {
		kind = kind,
		rect = { -WIDE, WIDE, -WIDE, WIDE },
		color = color,
		height = height,
		roughness = roughness,
		metallic = 0,
		slot = -1,
		slant = slant or 0,
		wears = false,
	}
	m["repeat"] = every
	return m
end

function M.material(seed)
	local marks = {
		-- Wind ripples: long low stripes a little slanted, two sets.
		mark(0, { 0.62, 0.55, 0.42, 0.25 }, 0.006, 0.95, { 0, 0, 0.55, 0.2 }, 0.35),
		mark(0, { 0.78, 0.7, 0.55, 0.15 }, 0.003, 0.95, { 0, 0, 0.9, 0.3 }, -0.2),
		-- Darker grains and pale shell bits.
		mark(1, { 0.45, 0.4, 0.33, 0.5 }, 0.002, 0.9, { 0.7, 0.05, 0.9, 0.04 }, 0.6),
		mark(1, { 0.93, 0.9, 0.84, 0.6 }, 0.004, 0.6, { 2.3, 0.07, 1.9, 0.05 }, -0.4),
	}
	return paint.material({
		materials = { M.COLOR },
		recipe = { age = 0, grain = 0.8, seed = seed, marks = marks },
	})
end

return M
