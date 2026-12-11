-- Nothing the city draws z-fights: no two faces facing the same way lie in
-- one plane and overlap (`generated.coincident`).
local places = require("test/places")

local IDENTITY = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } }

local function building(id, footprint, facade)
	map.put({
		id = id,
		name = id,
		transform = IDENTITY,
		kind = { type = "building", footprint = footprint, facade = facade },
	})
end

local function none(context)
	local found = generated.coincident()
	if #found > 0 then
		local c = found[1]
		error(
			`{context}: {#found} pairs coincide, the most {c.entity_a} ({c.material_a}) and {c.entity_b} ({c.material_b}): {c.area_m2} m² near ({c.at[1]}, {c.at[2]}, {c.at[3]}) facing ({c.facing[1]}, {c.facing[2]}, {c.facing[3]})`
		)
	end
end

return {
	-- A yard outline closing with an edge of a few millimetres (as block
	-- backs can) stands one post at that corner, not two.
	a_fence_post_stands_once_on_a_tiny_edge = function()
		local outline = {
			{ 0, 0.14, 0 }, { 0.2, 0.14, 0 }, { 0.2, 0.14, 5 }, { -8, 0.14, 5 },
			{ -8, 0.14, -0.003 }, { 0, 0.14, -0.003 },
		}
		map.put({
			id = "yard",
			name = "yard",
			transform = IDENTITY,
			kind = { type = "ground", outline = outline, surface = "grass", fence = 1.7, lift = 0.14 },
		})
		none("a fenced yard with a 3 mm edge")
	end,

	-- A back yard from a town: a 3 cm jog, then a 20 cm edge.
	a_fence_post_does_not_meet_a_rail_at_a_jog = function()
		local outline = { { 6.406, 0.14, 0.018 }, { 9.243, 0.14, 0.018 }, { 9.243, 0.14, 5.126 }, { 9.243, 0.14, 10.234 }, { 9.243, 0.14, 15.342 }, { 9.213, 0.14, 15.342 }, { 9.213, 0.14, 15.542 }, { 4.797, 0.14, 15.542 }, { 0.381, 0.14, 15.542 }, { 0.381, 0.14, 10.334 }, { 0.381, 0.14, 5.126 }, { 0.381, 0.14, -0.082 }, { 3.393, 0.14, -0.082 }, { 6.406, 0.14, -0.082 } }
		map.put({
			id = "yard",
			name = "yard",
			transform = IDENTITY,
			kind = { type = "ground", outline = outline, surface = "grass", fence = 1.74, lift = 0.14 },
		})
		none("a fenced yard with a 3 cm jog")
	end,

	neighbouring_buildings_of_one_height_do_not_z_fight = function()
		building("a", { { 0, 0 }, { 10, 0 }, { 10, 8 }, { 0, 8 } })
		building("b", { { 10, 0 }, { 20, 0 }, { 20, 8 }, { 10, 8 } })
		none("two buildings side by side")
	end,

	a_low_building_beside_a_tall_one_does_not_z_fight = function()
		building("low", { { 0, 0 }, { 10, 0 }, { 10, 8 }, { 0, 8 } }, { floors = 2 })
		building("tall", { { 10, 0 }, { 22, 0 }, { 22, 9 }, { 10, 9 } }, { floors = 5 })
		none("a low and a tall building")
	end,

	-- Cornices overhang 0.12 m: in a narrow gap they stop short.
	buildings_a_hand_apart_do_not_z_fight = function()
		building("a", { { 0, 0 }, { 10, 0 }, { 10, 8 }, { 0, 8 } })
		building("b", { { 10.1, 0 }, { 20, 0 }, { 20, 8 }, { 10.1, 8 } })
		none("two buildings 10 cm apart")
	end,

	-- The deep one's side wall is shared only part way.
	a_shallow_building_beside_a_deep_one_does_not_z_fight = function()
		building("a", { { 0, 0 }, { 10, 0 }, { 10, 8 }, { 0, 8 } }, { floors = 4 })
		building("b", { { 10, 0 }, { 20, 0 }, { 20, 16 }, { 10, 16 } }, { floors = 4 })
		none("a shallow and a deep building")
	end,

	-- Lots a lot splitter left overlapping by 2 cm: one gives way.
	overlapping_footprints_do_not_z_fight = function()
		building("a", { { 0, 0 }, { 10, 0 }, { 10, 8.02 }, { 0, 8.02 } })
		building("b", { { 0, 8 }, { 10, 8 }, { 10, 16 }, { 0, 16 } })
		none("footprints overlapping by 2 cm")
	end,

	-- Each district's block, its roads and lamps.
	a_downtown_block_does_not_z_fight = function()
		places.block(50)
		places.fill("downtown")
		none("downtown")
	end,

	a_midtown_block_does_not_z_fight = function()
		places.block(50)
		places.fill("midtown")
		none("midtown")
	end,

	a_houses_block_does_not_z_fight = function()
		places.block(50)
		places.fill("houses")
		none("houses")
	end,

	a_industrial_block_does_not_z_fight = function()
		places.block(50)
		places.fill("industrial")
		none("industrial")
	end,

	a_park_block_does_not_z_fight = function()
		places.block(50)
		places.fill("park")
		none("park")
	end,

	a_parking_block_does_not_z_fight = function()
		places.block(50)
		places.fill("parking")
		none("parking")
	end,

	a_plaza_block_does_not_z_fight = function()
		places.block(50)
		places.fill("plaza")
		none("plaza")
	end,

	a_suburb_block_does_not_z_fight = function()
		places.block(50)
		places.fill("suburb")
		none("suburb")
	end,

	a_beach_marina_does_not_z_fight = function()
		places.block(50)
		places.water("pond", places.circle(22))
		places.fill("waterfront", { shore = "beach", jetties = 15, marina = true })
		none("a beach marina round a pond")
	end,
}
