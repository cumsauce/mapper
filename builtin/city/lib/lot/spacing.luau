-- Keeps a ground's items clear of each other where an op lays them out:
-- each kind takes a plan radius near the ground (below 2 m: trunks, seats,
-- bases) and one above it (canopies, lamp arms, roofs), and an item whose
-- radius in either layer meets a kept one's is left out. The first laid
-- wins, so an op lays what matters most first.
--
--   local spacing = require("lot/spacing")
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
}

function M.new()
	local kept = {}
	local s = {}
	function s.keep(kind, p, size)
		local room = M.ROOM[kind]
		if kind == "fountain" or kind == "monument" then
			room = { (size or 3) + 0.5, (size or 3) + 0.5 }
		end
		if not room then
			return true
		end
		for _, o in kept do
			local apart = v.length(v.sub(p, o.p))
			for layer = 1, 2 do
				if room[layer] > 0 and o.room[layer] > 0 and apart < room[layer] + o.room[layer] then
					return false
				end
			end
		end
		kept[#kept + 1] = { p = p, room = room }
		return true
	end
	return s
end

return M
