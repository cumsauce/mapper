-- Buildings: walkable interiors and the facade's setbacks, bands, slots and
-- mansards.
local t = require("test/shapes")

local function house(interior)
	map.put({
		id = "h",
		kind = {
			type = "building",
			interior = interior,
			footprint = { { -8, -7 }, { 8, -7 }, { 8, 7 }, { -8, 7 } },
			facade = { floors = 3, shopfront = false },
		},
	})
end

local function made(id)
	for _, e in generated.entities() do
		if e.id == id then
			return true
		end
	end
	return false
end

return {
	an_interior_is_walkable_and_a_blocked_room_is_reported = function()
		house({})
		t.no_warnings()
		assert(made("h#lamp2"), "no h#lamp2")
		generated.meshes()
		-- The written-out plan builds the same and can be edited.
		map.shape({ op = "building_interior", id = "h" })
		t.no_warnings("written-out plan")
		-- A wall with no door cuts the back off.
		house({ plans = { {
			walls = { { from = { 0.25, 5 }, to = { 15.75, 5 } } },
			rooms = { { 8, 2 }, { 8, 9 } },
		} } })
		local warnings = generated.warnings()
		assert(t.any_has(warnings, "[8.0, 9.0] cannot be walked to"), t.show(warnings))
		assert(t.any_has(warnings, "no stair"), t.show(warnings))
	end,

	setbacks_bands_slots_and_mansards_shape_a_building = function()
		map.put({ id = "rail", group = "rail", kind = { type = "brush", operation = "add", size = { 1, 1, 0.5 } } })
		map.put({
			id = "t",
			kind = {
				type = "building",
				-- An L, which gable and hip cannot cover.
				footprint = { { 0, 0 }, { 20, 0 }, { 20, 10 }, { 10, 10 }, { 10, 20 }, { 0, 20 } },
				facade = {
					floors = 8,
					roof_shape = "mansard",
					pilasters = 0.3,
					setbacks = { { floor = 5, inset = 2 } },
					bands = { { from = 7, wall = "#102030" } },
					slots = {
						balcony = { prefab = "rail", every = 2, floors = { 1, 2 } },
						door = { prefab = "rail" },
					},
				},
			},
		})
		t.no_warnings()
		assert(made("t#door/rail"), "no door from the rail group")
		local band = false
		for _, e in generated.entities() do
			band = band or t.starts(e.id, "t#b0-")
		end
		assert(band, "no t#b0- pieces")
		-- Four metres of ground floor, seven more floors, and the roof.
		local highest = 0
		for _, mesh in generated.meshes() do
			for _, p in mesh.positions do
				highest = math.max(highest, p[2])
			end
		end
		assert(math.abs(highest - (4 + 7 * 3.2 + 2)) < 0.1, `top at {highest}`)
	end,
}
