-- Draped heights for many points are the heights one point at a time.
local drape = require("drape")

return {
	heights_in_one_go_are_the_heights_one_by_one = function()
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 40, 40 }, spacing = 2 })
		map.shape({ op = "terrain_sculpt", id = "land", mode = "raise", at = { 3, 2 }, radius = 9, amount = 2 })
		-- A ring that runs off the terrain on one side.
		local ring = { { -8, -6 }, { 26, -6 }, { 26, 7 }, { -8, 7 } }
		local heights = { 0.4, 1.2, 0.9, 0.1 }
		local points = {}
		for x = -8, 26, 1.9 do
			for z = -6, 7, 1.1 do
				points[#points + 1] = { x, z }
			end
		end
		for _, ease in { 3, 0 } do
			local all = drape.heights(ring, heights, 0.1, ease, points)
			assert(#all == #points)
			for i, p in points do
				local one = drape.height(ring, heights, 0.1, ease, p)
				assert(all[i] == one, `at {p[1]}, {p[2]}: {all[i]} in one go, {one} alone`)
			end
		end
	end,

	indexed_pieces_share_their_points = function()
		local pieces = {
			{ { 0, 0 }, { 3, 0 }, { 0, 3 } },
			-- Shares a side, a hair off at one end.
			{ { 3.0002, 0 }, { 3, 3 }, { 0, 3 } },
			-- Two corners within a millimetre: no triangle left.
			{ { 3, 3 }, { 3.0003, 3 }, { 6, 6 } },
		}
		local points, indices = drape.indexed(pieces)
		assert(#points == 5, `{#points} points`)
		assert(table.concat(indices, " ") == "1 2 3 2 4 3", table.concat(indices, " "))
	end,
}
