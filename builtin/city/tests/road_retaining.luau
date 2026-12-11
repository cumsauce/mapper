-- Retaining walls: a road across a steep hillside is walled on the side the
-- ground falls away (fill) or climbs (cut); flat ground and the default get
-- none; nothing the walls draw z-fights.
local t = require("test/shapes")

local ROAD = { { -60, 0, 0 }, { 60, 0, 0 } }

local function hillside(mode, retaining)
	t.clear()
	t.shape({
		{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 200, 200 }, spacing = 4 },
		{ op = "terrain_sculpt", id = "land", mode = mode, at = { 0, 30 }, radius = 40, amount = 14 },
		{ op = "road", id = "a", points = ROAD, profile = { retaining = retaining } },
	})
end

local function runs()
	local retaining = require("road/retaining")
	return retaining.runs(require("road/network").new(require("ops/mapctx")()).roads[1])
end

local function sides(list)
	local out = {}
	for _, run in list do
		out[run.side] = run
	end
	return out
end

return {
	a_fill_is_walled_on_the_low_side = function()
		hillside("lower", { height = 1 })
		-- The ground drops away to +Z (the road's right).
		assert(terrain.ground(0, 12) < -1.5, `ground {terrain.ground(0, 12)}`)
		local found = sides(runs())
		local run = found[1]
		assert(run, "no wall on the downhill side")
		assert(run.fill, "a fill is walled as a fill")
		assert(found[-1] == nil, "a wall on the uphill side of a hollow")
		for _, s in run.stations do
			assert(s.top > s.bottom + 0.9 and s.top - s.bottom <= 6.8, `wall {s.bottom} to {s.top}`)
		end
		local pieces = #generated.meshes({ entity = "a-1" })
		assert(pieces > 0, "the road draws nothing")
	end,

	a_cut_is_walled_on_the_high_side = function()
		hillside("raise", { height = 1 })
		assert(terrain.ground(0, 12) > 1.5, `ground {terrain.ground(0, 12)}`)
		local found = sides(runs())
		assert(found[1] and not found[1].fill, "no cut wall on the uphill side")
		assert(found[-1] == nil, "a wall where the ground is level")
	end,

	flat_ground_and_the_default_have_no_walls = function()
		hillside("lower", nil)
		assert(#runs() == 0, "walls by default")
		hillside("lower", false)
		assert(#runs() == 0, "walls when off")
		t.clear()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 200, 200 }, spacing = 4 },
			{ op = "road", id = "a", points = ROAD, profile = { retaining = true } },
		})
		assert(#runs() == 0, "walls on flat ground")
	end,

	a_wall_is_no_taller_than_its_cap = function()
		hillside("lower", { height = 1, max = 2 })
		for _, run in runs() do
			for _, s in run.stations do
				assert(s.top - s.bottom <= 2 + 0.15 + 0.31, `wall {s.top - s.bottom} m`)
			end
		end
	end,

	walls_do_not_z_fight = function()
		-- The road alone over a sculpted hill may already have a pair; the
		-- walls must add none.
		for _, mode in { "lower", "raise" } do
			hillside(mode, false)
			local before = #generated.coincident()
			hillside(mode, true)
			local found = generated.coincident()
			assert(#found <= before, `{mode}: walls add {#found - before} coincident pairs`)
		end
	end,
}
