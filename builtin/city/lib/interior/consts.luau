-- Sizes and materials of the inside of a building.
return {
	-- Thickness of the outer walls, and of the ones inside.
	SHELL = 0.25,
	WALL = 0.12,
	SLAB = 0.2,
	-- Doors and corridors are wider than a code minimum.
	DOOR = { 1.2, 2.3 },
	CORRIDOR = 1.8,
	-- One flight of the stair, the two together, and its landings.
	FLIGHT = 1.25,
	SHAFT = 1.25 * 2 + 0.1,
	LANDING = 1.3,
	TREAD = 0.28,
	RISE = 0.18,
	-- How wide a body the walk check carries.
	BODY = 0.3,
	FLOOR = "#8a7a66",
	PLASTER = "#d9d5cb",
	STEP = "#77726a",
	RAIL = "#4d4033",
	WOOD = "#8c6a48",
}
