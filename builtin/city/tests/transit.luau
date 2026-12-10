-- Transit the roads publish: bus and tram stops and routes, and the barrier
-- arms of a level crossing.
local t = require("test/streets")
local road, show = t.road, t.show

local function contains(list, x)
	for _, y in list do
		if y == x then
			return true
		end
	end
	return false
end

return {
	a_bus_line_has_stops_and_a_route_along_its_lanes = function()
		t.shape({
			{ op = "road", id = "a", points = { { -300, 0, 0 }, { 300, 0, 0 } }, profile = { bus_lane = true } },
			{ op = "road", id = "b", points = { { 300, 0, 0 }, { 300, 0, 400 } }, profile = { bus_lane = true } },
		})
		local stops = t.data("stops")
		local bus = {}
		for _, s in stops do
			if s.kind == "bus" then
				table.insert(bus, s)
			end
		end
		assert(#bus >= 4, `{#bus} bus stops`)
		for _, s in bus do
			assert(type(s.platform) == "table", `no platform: {show(s)}`)
			assert(math.abs(s.side) == 1, `side {s.side}`)
		end
		local lines = {}
		for _, r in t.data("routes") do
			if r.kind == "bus" then
				table.insert(lines, r)
			end
		end
		assert(#lines == 1, `{#lines} bus routes`)
		local route = lines[1]
		assert(#route.stops == #bus, `route has {#route.stops} of {#bus} stops`)
		for _, s in bus do
			assert(contains(route.stops, s.id), `{s.id} not on the route`)
		end
		-- Out along both roads and back, through the bend.
		local path = route.path
		local long, north = 0, false
		for i, p in path do
			if i > 1 then
				local q = path[i - 1]
				long += math.sqrt((p[1] - q[1]) ^ 2 + (p[3] - q[3]) ^ 2)
			end
			north = north or p[3] > 350
		end
		assert(long > 1800, `route {long} m`)
		assert(north, "route misses the second road")
		-- Each stop lies on the route.
		local plan = {}
		for _, p in path do
			table.insert(plan, { p[1], p[3] })
		end
		for _, s in bus do
			local d = t.to_line({ s.at[1], s.at[3] }, plan)
			assert(d < 0.3, `{s.id} {d} m off the route`)
		end
		local report = t.report()
		assert(report.route_count == 1, `{report.route_count} routes`)
		assert(report.stop_count == #stops, `stop count {report.stop_count}`)
	end,

	tram_roads_get_stops_and_a_route = function()
		t.shape({
			{ op = "road", id = "t", preset = "tram", points = { { -400, 0, 0 }, { 400, 0, 0 } } },
			{
				op = "road",
				id = "s",
				preset = "tram",
				points = { { -100, 0, 100 }, { 100, 0, 100 } },
				profile = { tram_stops = 0 },
			},
		})
		local trams = {}
		for _, s in t.data("stops") do
			if s.kind == "tram" then
				table.insert(trams, s)
			end
		end
		-- Two each way along 800 m, none on the road that asks for none.
		assert(#trams == 4, `{#trams} tram stops`)
		for _, s in trams do
			assert(t.starts(s.road, "t"), `stop on {s.road}`)
		end
		local routed = false
		for _, r in t.data("routes") do
			routed = routed or (r.kind == "tram" and type(r.stops) == "table" and #r.stops == 4)
		end
		assert(routed, "no tram route through the four stops")
		-- A shelter stands at each.
		assert(t.count_containing(t.generated_ids(), "#tram_stop") >= 4, "no shelters")
	end,

	a_level_crossing_publishes_barrier_arms_to_turn = function()
		t.shape({
			{ op = "road", id = "r", preset = "rail", points = { { -80, 0, 0 }, { 80, 0, 0 } } },
			road("s", { { 0, 0, -80 }, { 0, 0, 80 } }),
		})
		local crossings = t.data("crossings")
		assert(#crossings == 1, `{#crossings} crossings`)
		local c = crossings[1]
		assert(#c.rails >= 1, "no rails")
		assert(#c.roads >= 1, "no roads")
		assert(#c.barriers == 2, `{#c.barriers} barriers`)
		assert(#c.lights == 2, `{#c.lights} lights`)
		local ids = t.generated_ids()
		for _, b in c.barriers do
			assert(contains(ids, b.entity), `no entity {b.entity}`)
			for _, piece in b.pieces do
				assert(contains(ids, piece), `no piece {piece}`)
			end
			local axis = b.axis
			local n = math.sqrt(axis[1] ^ 2 + axis[2] ^ 2 + axis[3] ^ 2)
			assert(math.abs(n - 1) < 1e-3, `axis length {n}`)
			-- The axis runs along the road (z), the boom swings across it.
			assert(math.abs(axis[3]) > 0.99, `axis {show(axis)}`)
			assert(b.up_deg == 90, `up {b.up_deg}`)
			assert(b.down_deg == 0, `down {b.down_deg}`)
			assert(b.length > 3, `length {b.length}`)
			-- The boom stands raised: drawn up from its pivot.
			assert(b.pivot[2] > 0.5, `pivot at {b.pivot[2]}`)
		end
		-- People cross the rails beside the road.
		local walked = false
		for _, w in t.data("walks") do
			walked = walked or (w.kind == "crossing" and w.owner == c.node)
		end
		assert(walked, "no walk across the rails")
	end,

	bus_stops_are_where_their_props_stand_and_not_in_a_tunnel = function()
		t.shape({
			{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 200 }, spacing = 4 },
			{ op = "terrain_sculpt", id = "land", mode = "raise", at = { 0, 0 }, radius = 60, amount = 24 },
			{
				op = "road",
				id = "a",
				points = { { -110, 0, 0 }, { 110, 0, 0 } },
				profile = { props = { bus_stop = { spacing = 20, asset = "stop.glb" } } },
			},
			{ op = "road_conform", terrain = "land" },
		})
		local stops = {}
		for _, s in t.data("stops") do
			if s.kind == "bus" then
				table.insert(stops, s)
			end
		end
		local placed = {}
		for _, e in generated.entities() do
			if t.has(e.id, "#bus_stop") then
				table.insert(placed, e.transform.translation)
			end
		end
		assert(#placed > 0, "no stops placed")
		assert(#stops == #placed, `{#stops} stops, {#placed} placed`)
		for _, s in stops do
			local at = s.at
			local found = false
			for _, p in placed do
				found = found or math.abs(p[1] - at[1]) < 0.01
			end
			assert(found, `stop {s.id} at {at[1]} has no prop`)
			-- None under the hill, where the road tunnels.
			assert(math.abs(at[1]) > 20, `stop at {at[1]} in the tunnel`)
		end
	end,
}
