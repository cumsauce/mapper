-- Filling blocks with districts, on flat ground and on hills.
local t = require("test/shapes")

-- The height of the ring `o` (plan points `{x, y, z}`) over a plan point,
-- as the ground draws it, or nil off it.
local surface = require("lot/plan").surface

local drawn_top = require("test/common").drawn_top

return {
	districts_fill_blocks_and_refill_replaces_them = function()
		for _, v in { -50, 50 } do
			map.shape({ op = "road", id = `x{v}`, points = { { -80, 0, v }, { 80, 0, v } } })
			map.shape({ op = "road", id = `z{v}`, points = { { v, 0, -80 }, { v, 0, 80 } } })
		end
		for _, district in { "downtown", "midtown", "houses", "industrial", "park", "parking" } do
			map.shape({ op = "city_fill", id = "d", district = district, lit = 0.4, seed = 3 })
			local buildings = #map.list("building")
			assert((buildings == 0) == (district == "park"), `{district}: {buildings} buildings`)
			t.no_warnings(district)
			generated.meshes()
		end
	end,

	city_fill_sinks_the_terrain_and_seats_buildings_on_plinths = function()
		t.hill_block()
		map.shape({ op = "city_fill", id = "m", district = "houses", seed = 4 })
		local worst, floating, buildings = -1e9, -1e9, 0
		local block = map.get("m-1").kind.outline
		for _, e in map.list("ground") do
			for _, p in e.kind.outline do
				worst = math.max(worst, terrain.ground(p[1], p[3]) - surface(e.kind.outline, p[1], p[3]))
			end
		end
		for _, e in map.list("building") do
			buildings += 1
			local foot = e.transform.translation[2] - (e.kind.plinth or 0)
			for _, p in e.kind.footprint do
				local at = surface(block, p[1], p[2])
				if at then
					floating = math.max(floating, foot - at)
				end
			end
		end
		assert(buildings > 3, `{buildings} buildings`)
		-- Terrain sits at least 0.2 m under every ground (sunk 0.35 m at its
		-- nodes; the outline, a point every 6 m, runs between them), and no
		-- building's plinth hovers.
		assert(worst < -0.2, `terrain {worst} m from a ground`)
		assert(floating < 0.05, `a building floats {floating} m`)
		-- Without sinking, the same hills poke through the ground.
		t.clear()
		t.hill_block()
		map.shape({ op = "city_fill", id = "m", district = "houses", seed = 4, level = false })
		local poke = t.worst_poke()
		assert(poke > 0.3, `unsunk terrain pokes {poke} m`)
	end,

	a_city_grid_builds_a_whole_hilly_town_in_one_op = function()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 440, 440 }, spacing = 4 },
			{ op = "terrain_noise", id = "land", amount = 16, feature = 140, seed = 5 },
			{
				op = "city_grid",
				id = "town",
				terrain = "land",
				lines = { 4, 4 },
				spacing = 80,
				max_grade = 0.08,
				main_x = { -40 },
				junction = "signals",
				seed = 2,
				lit = 0.4,
			},
		})
		local report = t.roads_report()
		assert(#report.blocks == 9, `{#report.blocks} blocks`)
		assert(#require("test/common").problems(report.warnings) == 0, t.show(report.warnings))
		local groups, kinds, buildings = {}, 0, 0
		for _, e in map.list("building") do
			buildings += 1
			if e.group and not groups[e.group] then
				groups[e.group] = true
				kinds += 1
			end
		end
		assert(buildings > 40, `{buildings} buildings`)
		assert(kinds >= 5, `{kinds} groups`)
		-- Not one ground has the terrain showing through it.
		local worst = t.worst_poke()
		assert(worst < 0, `terrain pokes {worst} m through a ground`)
	end,
	a_block_meets_its_sidewalk_along_a_street_over_a_crest = function()
		-- The north street rises 6 m to a crest between the corners: the
		-- block's ground follows it rather than spanning flat under it.
		map.shape({ op = "road", id = "n", points = { { -60, 0, -30 }, { 0, 6, -30 }, { 60, 0, -30 } } })
		map.shape({ op = "road", id = "s", points = { { -60, 0, 30 }, { 60, 0, 30 } } })
		map.shape({ op = "road", id = "w", points = { { -50, 0, -40 }, { -50, 0, 40 } } })
		map.shape({ op = "road", id = "e", points = { { 50, 0, -40 }, { 50, 0, 40 } } })
		map.shape({ op = "city_fill", id = "b", near = { 0, 0 }, district = "plaza", seed = 1, level = false })
		local block = map.get("b-1")
		local edge = -1e9
		for _, p in block.kind.outline do
			if math.abs(p[1]) < 20 and p[3] < 0 then
				edge = math.max(edge, p[3])
			end
		end
		assert(edge > -30, "no north edge")
		local walk = drawn_top("n", 0, edge - 0.4)
		local ground = drawn_top("b-1#", 0, edge + 0.4)
		assert(walk and ground, `walk {walk} ground {ground}`)
		assert(walk > 4, `the sidewalk at the crest stands at {walk}`)
		assert(math.abs(ground - walk) < 0.12, `the ground at {ground}, its sidewalk at {walk}`)
	end,
	houses_on_a_steep_street_stand_over_their_front_with_steps_down = function()
		local function y(x)
			return 0.15 * x
		end
		for _, z in { -30, 30 } do
			map.shape({ op = "road", id = `x{z}`, points = { { -70, y(-70), z }, { 70, y(70), z } } })
		end
		for _, x in { -50, 50 } do
			map.shape({ op = "road", id = `z{x}`, points = { { x, y(x), -45 }, { x, y(x), 45 } } })
		end
		map.shape({ op = "city_fill", id = "b", near = { 0, 0 }, district = "houses", seed = 2 })
		local block = map.get("b-1").kind.outline
		local houses, stepped = 0, 0
		for _, e in map.list("building") do
			local f = e.kind.facade
			if f.fittings and f.fittings.garage_door then
				continue
			end
			houses += 1
			local base = e.transform.translation[2]
			local a, b = e.kind.footprint[1], e.kind.footprint[2]
			for k = 0, 4 do
				local at = surface(block, a[1] + (b[1] - a[1]) * k / 4, a[2] + (b[2] - a[2]) * k / 4)
				if at then
					assert(at - base < 0.05, `{e.id}: the ground stands {at - base} m over its floor in front`)
				end
			end
			local p = f.porch
			if p and p.fall then
				stepped += 1
				assert(p.drop and p.drop > 0.25, `{e.id}: steps and no foundation`)
			end
		end
		assert(houses > 3, `{houses} houses`)
		assert(stepped > 0, "no house has steps down to the ground")
	end,
	buildings_step_up_a_steep_street_on_plinths = function()
		-- Two streets climb 8% east; the block between fills with midtown.
		local function y(x)
			return 0.08 * x
		end
		for _, z in { -30, 30 } do
			map.shape({ op = "road", id = `x{z}`, points = { { -70, y(-70), z }, { 70, y(70), z } } })
		end
		for _, x in { -50, 50 } do
			map.shape({ op = "road", id = `z{x}`, points = { { x, y(x), -45 }, { x, y(x), 45 } } })
		end
		map.shape({ op = "city_fill", id = "b", near = { 0, 0 }, district = "midtown", seed = 2 })
		local block = map.get("b-1").kind.outline
		local edge = {}
		for i, p in block do
			edge[i] = { p[1], 0, p[3] }
		end
		edge[#edge + 1] = edge[1]
		local buildings, buried, floating, widest = 0, -1e9, -1e9, 0
		for _, e in map.list("building") do
			buildings += 1
			local base = e.transform.translation[2]
			local fp = e.kind.footprint
			-- The front: the side whose middle is nearest the street.
			local front, near = nil, math.huge
			for i, a in fp do
				local b = fp[i % #fp + 1]
				local m = { (a[1] + b[1]) / 2, (a[2] + b[2]) / 2 }
				local d = geo.nearest(edge, m)
				if d < near then
					front, near = { a, b }, d
				end
			end
			local a, b = front[1], front[2]
			if math.abs(b[1] - a[1]) > math.abs(b[2] - a[2]) then
				widest = math.max(widest, math.abs(b[1] - a[1]))
			end
			-- Along the front the street is never far above the floor.
			for k = 0, 8 do
				local p = { a[1] + (b[1] - a[1]) * k / 8, a[2] + (b[2] - a[2]) * k / 8 }
				local at = surface(block, p[1], p[2])
				if at then
					buried = math.max(buried, at - base)
				end
			end
			-- Nowhere under it is the plinth's foot above the ground.
			local foot = base - (e.kind.plinth or 0)
			for _, p in fp do
				local at = surface(block, p[1], p[2])
				if at then
					floating = math.max(floating, foot - at)
				end
			end
		end
		assert(buildings > 8, `{buildings} buildings`)
		-- A lot's front climbs at most a meter: 12.5 m at 8%.
		assert(widest < 13, `a lot {widest} m wide along the climbing street`)
		assert(buried < 0.6, `a front buried {buried} m`)
		assert(floating < 0.02, `a plinth floats {floating} m`)
		t.no_warnings("steep midtown")
	end,
	a_draped_park_never_dips_under_a_bumpy_terrain = function()
		-- Noisy hills with the roads levelled through them: sharp bends at
		-- the levelling's edges that a coarser cut would chord under.
		t.hill_block()
		map.shape({ op = "city_fill", id = "p", near = { 0, 0 }, district = "park", seed = 2 })
		local worst = t.worst_drawn_poke()
		assert(worst < 0, `the terrain stands {worst} m over a drawn ground`)
	end,
}
