-- The `plant` and `river` ops with only nature and std in use.
local t = require("test/common")

return {
	plant_writes_one_planting_over_an_outline_or_along_a_line = function()
		map.shape({ op = "plant", id = "grove", outline = { { 0, 0 }, { 40, 0 }, { 40, 30 }, { 0, 30 } }, mix = "woods" })
		map.shape({ op = "plant", id = "row", points = { { 0, -10 }, { 30, -10 } }, mix = "meadow", jitter = 0 })
		local grove, row = map.get("grove"), map.get("row")
		assert(grove and grove.kind.type == "planting" and #grove.kind.outline == 4, t.show(grove))
		assert(row and row.kind.type == "planting" and #row.kind.points == 2, t.show(row))
		t.no_warnings()
		assert(#t.plants("grove") > 10, `{#t.plants("grove")} plants in the grove`)
		assert(#t.plants("row") > 0, "nothing along the row")
		-- Again with the same id replaces it.
		map.shape({ op = "plant", id = "grove", outline = { { 0, 0 }, { 10, 0 }, { 10, 10 } }, mix = "woods" })
		assert(#map.get("grove").kind.outline == 3, "not replaced")
	end,

	plant_on_takes_any_entity_with_an_outline = function()
		map.shape({ op = "plant", id = "a", outline = { { 0, 0 }, { 40, 0 }, { 40, 30 }, { 0, 30 } }, mix = "meadow" })
		map.shape({ op = "plant", id = "b", on = "a", mix = "woods" })
		local b = map.get("b")
		assert(b and #b.kind.outline == 4 and b.kind.mix == "woods", t.show(b))
		local ok, err = pcall(map.shape, { op = "plant", id = "c", on = "nothing-here" })
		assert(not ok and string.find(tostring(err), "outline", 1, true), tostring(err))
	end,

	river_cuts_its_bed = function()
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 200, 200 }, spacing = 4 })
		map.shape({
			op = "river",
			id = "water",
			terrain = "land",
			width = 14,
			depth = 3,
			points = { { 0, -1, -95 }, { 0, -1, 95 } },
		})
		local low = math.huge
		for _, h in map.get("land").kind.heights do
			low = math.min(low, h)
		end
		assert(low < -2, `no river bed: lowest {low}`)
		local ok = pcall(map.shape, { op = "river", id = "water", terrain = "land", width = 1, depth = 3, points = {} })
		assert(not ok, "a bad river was cut")
	end,
}
