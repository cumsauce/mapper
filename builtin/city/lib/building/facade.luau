-- The facade of a building, with the usual value for whatever it leaves out
--.
local DEFAULTS = {
	weather = 0.35,
	roof_shape = "flat",
	roof_height = 2,
	lit = 0,
	clutter = false,
	pilasters = 0,
	floors = 4,
	floor_height = 3.2,
	ground_height = 4,
	bay = 3,
	window_width = 1.4,
	window_height = 1.7,
	sill = 0.9,
	recess = 0.2,
	shopfront = true,
	parapet = 0.8,
	wall = "#b8a28c",
	ground = "#7d746b",
	trim = "#d8d2c6",
	glass = "#35495c",
	door = "#4a3328",
	roof = "#55524d",
}

local M = {}

function M.resolve(given)
	local facade = {}
	for k, x in pairs(DEFAULTS) do
		facade[k] = x
	end
	for k, x in pairs(given or {}) do
		facade[k] = x
	end
	facade.slots = facade.slots or {}
	facade.setbacks = facade.setbacks or {}
	facade.bands = facade.bands or {}
	facade.fittings = facade.fittings or {}
	return facade
end

return M
