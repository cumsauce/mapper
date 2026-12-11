-- How roads hold their shape: stubs and roundabouts, ramps, raised roads,
-- grades on hills, tunnels and bridges.
local t = require("test/shapes")

return {
	short_stubs_and_wide_roundabouts_hold_together = function()
		t.shape({
			{ op = "road", id = "a", preset = "avenue", points = { { -80, 0, 0 }, { 80, 0, 0 } } },
			{ op = "road", id = "b", points = { { 0, 0, -4 }, { 0, 0, 80 } } },
			{ op = "road", id = "c", preset = "avenue", points = { { -80, 0, 200 }, { 80, 0, 200 } } },
			{ op = "road", id = "d", preset = "avenue", points = { { 0, 0, 120 }, { 0, 0, 280 } } },
			{ op = "road_junction", at = { 0, 200 }, control = "roundabout" },
		})
		for _, mesh in generated.meshes() do
			for _, p in mesh.positions do
				for _, v in p do
					assert(v == v and math.abs(v) < math.huge, `{mesh.entity} has a point {t.show(p)}`)
				end
			end
		end
		-- The roundabout's turning lanes run on at least two circles.
		local radii, seen = {}, {}
		for _, lane in generated.data("lanes") or {} do
			if lane.turn ~= nil and #lane.points > 4 then
				local p = lane.points[#lane.points // 2 + 1]
				local r = math.floor(math.sqrt(p[1] ^ 2 + (p[3] - 200) ^ 2) * 2 + 0.5)
				if r < 80 and not seen[r] then
					seen[r] = true
					radii[#radii + 1] = r
				end
			end
		end
		assert(#radii >= 2, `lane circles (twice the radius): {t.show(radii)}`)
	end,

	a_ramp_pushes_the_sidewalk_aside = function()
		t.shape({
			{ op = "road", id = "a", preset = "street", points = { { -250, 0, 0 }, { 250, 0, 0 } } },
			{ op = "road", id = "b", points = { { 0, 6, -150 }, { 0, 6, 150 } } },
			{ op = "road_interchange", id = "x", highway = "a-1", cross = "b-1" },
		})
		local net = t.network()
		assert(#net.warnings == 0, t.show(net.warnings))
		local host
		for i, road in net.roads do
			if road.id == "a-1" then
				host = i
			end
		end
		assert(host, "no road a-1")
		local slip
		for _, road in net.roads do
			if road.slip and road.slip.host == host then
				slip = road.slip
				break
			end
		end
		assert(slip, "no slip lane joins a-1")
		-- Alongside the lane, no raised paving lies where cars now drive.
		local along = t.sample(host, slip.s + slip.way * 30)
		local lane = t.point(along, slip.side * (5.4 + 2), 0)
		for _, mesh in generated.meshes() do
			if t.starts(mesh.entity, "a-1") then
				for _, p in mesh.positions do
					local near = math.abs(p[1] - lane[1]) < 1.5 and math.abs(p[3] - lane[3]) < 1
					assert(not (near and p[2] > 0.05), `{mesh.entity} raised at {t.show(p)}`)
				end
			end
		end
	end,

	raised_roads_get_barriers_and_piers_clear_of_roads_below = function()
		t.shape({
			{ op = "road", id = "low", points = { { -100, 0, 0 }, { 100, 0, 0 } } },
			{ op = "road", id = "high", preset = "highway", points = { { 0, 8, -100 }, { 0, 8, 100 } } },
		})
		-- The built-in barrier, piers and lamps are defaults, not stand-ins.
		t.no_warnings()
		local made = false
		for _, e in generated.entities() do
			made = made or t.starts(e.id, "high-1#")
		end
		assert(made, "nothing generated for high-1")
		-- Concrete reaching near the ground from the high road stays off the low one.
		for _, mesh in generated.meshes() do
			if t.starts(mesh.entity, "high") then
				for _, p in mesh.positions do
					assert(
						not (p[2] < 5 and math.abs(p[3]) < 7 and math.abs(p[1]) < 8),
						`{mesh.entity} reaches the low road at {t.show(p)}`
					)
				end
			end
		end
	end,

	a_raised_road_stands_on_pier_columns_and_edges_on_barriers = function()
		t.shape({ { op = "road", id = "high", preset = "highway", points = { { -100, 8, 0 }, { 100, 8, 0 } } } })
		-- Columns reach down toward the ground, well under the deck.
		local low, deck = 0, 0
		for _, mesh in generated.meshes({ entity = "high-1" }) do
			for _, p in mesh.positions do
				if p[2] < 4 then
					low += 1
				end
				if p[2] > 8.5 and p[2] < 9.6 then
					deck += 1
				end
			end
		end
		assert(low > 0, "no pier columns under a road 8 m up")
		assert(deck > 0, "no barriers along a road 8 m up")
	end,

	a_draped_road_can_hold_a_gentle_grade = function()
		local points = { { -90, 0, 0 }, { -30, 0, 0 }, { 0, 0, 5 }, { 30, 0, 0 }, { 90, 0, 0 } }
		local function grade(limit)
			t.clear()
			t.shape({
				{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 200, 200 }, spacing = 4 },
				{ op = "terrain_sculpt", id = "land", mode = "raise", at = { 0, 0 }, radius = 60, amount = 20 },
				{ op = "road", id = "a", drape = true, max_grade = limit, points = points },
			})
			return t.max_grade(1)
		end
		local free = grade(nil)
		assert(free > 0.2, `undamped grade {free}`)
		local held = grade(0.08)
		assert(held < 0.1, `held grade {held}`)
	end,

	a_deep_road_tunnels_and_a_river_is_cut_and_bridged = function()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 200 }, spacing = 4 },
			{ op = "terrain_sculpt", id = "land", mode = "raise", at = { 0, 0 }, radius = 60, amount = 24 },
			{
				op = "river",
				id = "water",
				terrain = "land",
				width = 14,
				depth = 3,
				points = { { 80, -1, -95 }, { 80, -1, 95 } },
			},
			{ op = "road", id = "a", points = { { -110, 0, 0 }, { 60, 0, 0 }, { 80, 4, 0 }, { 100, 4, 0 } } },
			{ op = "road_conform", terrain = "land" },
		})
		local land = map.get("land")
		assert(land and land.kind.type == "terrain", "not a terrain")
		assert(#(land.kind.holes or {}) > 0, "no mouths")
		local low, high = math.huge, -math.huge
		for _, h in land.kind.heights do
			low, high = math.min(low, h), math.max(high, h)
		end
		assert(low < -2, `no river bed: lowest {low}`)
		-- The hill over the middle of the tunnel is untouched.
		assert(high > 20, `hill cut down to {high}`)
		t.no_warnings()
		local glow = false
		for _, e in generated.entities("mesh_patch") do
			glow = glow or e.kind.material == "glow:#ffdca0"
		end
		assert(glow, "no tunnel lights")
		generated.meshes()
	end,
	a_road_over_a_hollow_is_an_embankment_under_a_higher_bridge_height = function()
		local function under(bridge)
			local land, road = `land{bridge or 0}`, `a{bridge or 0}`
			t.shape({
				{ op = "terrain_create", id = land, center = { 0, 0, 0 }, size = { 200, 120 }, spacing = 4 },
				{ op = "terrain_sculpt", id = land, mode = "lower", at = { 0, 0 }, radius = 50, amount = 8 },
				{ op = "road", id = road, points = { { -90, 0, 0 }, { 90, 0, 0 } } },
				{ op = "road_conform", terrain = land, bridge = bridge },
			})
			return terrain.height(land, 0, 0)
		end
		local bridged = under(nil)
		assert(bridged < -7, `filled under a bridge: {bridged}`)
		local filled = under(10)
		assert(filled > -0.5, `no embankment: {filled}`)
	end,
	a_deep_road_cuts_through_under_a_higher_tunnel_depth = function()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 200 }, spacing = 4 },
			{ op = "terrain_sculpt", id = "land", mode = "raise", at = { 0, 0 }, radius = 60, amount = 24 },
			{ op = "road", id = "a", points = { { -110, 0, 0 }, { 110, 0, 0 } } },
			{ op = "road_conform", terrain = "land", tunnel = 40 },
		})
		local land = map.get("land")
		assert(#(land.kind.holes or {}) == 0, "opened mouths for a tunnel")
		local top = terrain.height("land", 0, 0)
		assert(top < 0.5, `the hill over the road stands at {top}`)
		for _, e in generated.entities("mesh_patch") do
			assert(e.kind.material ~= "glow:#ffdca0", "tunnel lights in a cutting")
		end
	end,
	a_graded_road_meets_its_intersections_at_their_height = function()
		-- A road climbing 6 m between two intersections, each with a 10 m
		-- setback: where each plate begins it stands at the plate's height
		-- (a vertical curve there left a step, terrain showing through).
		local ax = require("road/axis")
		local a = ax.new({ { 0, 0 }, { 50, 0 }, { 100, 0 } }, 30, 0)
		ax.grade(a, { 0, 2, 6 }, { 10, 10 })
		local head, tail = ax.sample(a, 10).y, ax.sample(a, a.length - 10).y
		assert(math.abs(head - 0) < 0.005, `the road starts at {head} by a plate at 0`)
		assert(math.abs(tail - 6) < 0.005, `the road ends at {tail} by a plate at 6`)
	end,
}
