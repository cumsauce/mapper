-- Keeps props clear of each other where a generator or op lays them out (a
-- ground's items, a street's furniture):
-- each kind takes a plan radius near the ground (below 2 m: trunks, seats,
-- bases) and one above it (canopies, lamp arms, roofs), and an item whose
-- radius in either layer meets a kept one's is left out. The first laid
-- wins, so an op lays what matters most first.
--
--   local spacing = require("spacing")
--   local s = spacing.new()
--   s.keep(kind, p, size) -> boolean   records p and returns true when clear
local v = require("vec")

local M = {}

-- {near the ground, above 2 m} in meters; 0 takes no room in that layer.
M.ROOM = {
	tree = { 0.4, 2.3 },
	lamp = { 0.2, 0.9 },
	bench = { 1.1, 0 },
	kiosk = { 1.8, 1.8 },
	bollard = { 0.2, 0 },
	planter = { 0.8, 0 },
	bin = { 0.3, 0 },
	hydrant = { 0.25, 0 },
	bus_stop = { 1.5, 1.5 },
	utility_pole = { 0.2, 0.6 },
	speed_sign = { 0.1, 0.4 },
}

-- Kept items are filed in square cells this wide, so a check looks only at
-- the cells near it, not at everything kept so far.
local CELL = 5

function M.new()
	local cells = {}
	-- The widest room kept, so a check knows how many cells to look across.
	local widest = 0
	local s = {}
	function s.keep(kind, p, size, force)
		local room = M.ROOM[kind]
		if kind == "fountain" or kind == "monument" then
			room = { (size or 3) + 0.5, (size or 3) + 0.5 }
		end
		if not room then
			return true
		end
		local cx, cz = math.floor(p[1] / CELL), math.floor(p[2] / CELL)
		if not force then
			local r = math.ceil((math.max(room[1], room[2]) + widest) / CELL)
			for i = cx - r, cx + r do
				for j = cz - r, cz + r do
					for _, o in cells[i * 65536 + j] or {} do
						local apart = v.length(v.sub(p, o.p))
						for layer = 1, 2 do
							if room[layer] > 0 and o.room[layer] > 0 and apart < room[layer] + o.room[layer] then
								return false
							end
						end
					end
				end
			end
		end
		local key = cx * 65536 + cz
		local cell = cells[key]
		if not cell then
			cell = {}
			cells[key] = cell
		end
		cell[#cell + 1] = { p = p, room = room }
		widest = math.max(widest, room[1], room[2])
		return true
	end
	return s
end

return M
