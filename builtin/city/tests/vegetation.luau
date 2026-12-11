-- City and the nature plugin's plantings: plants keep clear of roads,
-- buildings and paths as city's keep_clear.json declares, city's mixes and
-- water.json, and plantings written by city_fill. Plantings on their own are
-- tested in builtin/nature/tests.
local t = require("test/common")
local places = require("test/places")
local presets = require("road/presets")

local MIX = {
	{ style = "round", weight = 1, spacing = 8 },
	{ style = "bush", weight = 2, spacing = 3 },
}

local function planting(id, kind, extra)
	local e = { id = id, kind = kind }
	kind.type = "planting"
	for key, v in extra or {} do
		e[key] = v
	end
	map.put(e)
end

-- The published plants of one planting (or of every one).
local function plants(owner)
	local out = {}
	for _, p in generated.data("plants") or {} do
		if owner == nil or p.owner == owner then
			out[#out + 1] = p
		end
	end
	return out
end

local function plan(p)
	return { p.at[1], p.at[3] }
end

-- Every road's drawn axis and half width with its sidewalks.
local function road_bands()
	local out = {}
	for _, road in t.network().roads do
		local line = {}
		for _, st in road.axis.stations do
			line[#line + 1] = st.p
		end
		out[#out + 1] = { line = line, half = presets.width(road.profile) / 2 + road.profile.sidewalk }
	end
	return out
end

local function off_roads(list, bands, context)
	for _, p in list do
		for _, band in bands do
			local gap = t.to_line(plan(p), band.line)
			assert(gap > band.half, `{context}: a {p.style} {gap} m from a road's axis (half {band.half})`)
		end
	end
end

return {
	nothing_grows_on_a_turnaround_or_in_water_or_parking = function()
		map.shape({ op = "road", id = "r", points = { { -80, 0, 0 }, { 0, 0, 0 } } })
		local road = map.get(t.network().roads[1].id)
		local node = map.get(road.kind.to)
		node.kind.control = "turnaround"
		map.put(node)
		local water = { { 20, 0, -40 }, { 45, 0, -40 }, { 45, 0, -10 }, { 20, 0, -10 } }
		local parking = { { 20, 0, 10 }, { 45, 0, 10 }, { 45, 0, 40 }, { 20, 0, 40 } }
		map.put({ id = "pond", kind = { type = "ground", outline = water, surface = "water" } })
		map.put({ id = "lot", kind = { type = "ground", outline = parking, surface = "parking" } })
		local outline = { { -50, 0, -45 }, { 50, 0, -45 }, { 50, 0, 45 }, { -50, 0, 45 } }
		planting("p", { outline = outline, species = MIX, seed = 1 })
		local list = plants("p")
		assert(#list > 20, `{#list} plants`)
		off_roads(list, road_bands(), "planting")
		local bulb = { node.transform.translation[1], node.transform.translation[3] }
		for _, p in list do
			local q = plan(p)
			assert(math.sqrt((q[1] - bulb[1]) ^ 2 + (q[2] - bulb[2]) ^ 2) > 13, `a {p.style} in the turnaround at {t.show(p.at)}`)
			for _, ring in { water, parking } do
				local flat = {}
				for i, c in ring do
					flat[i] = { c[1], c[3] }
				end
				assert(not geo.inside(q, flat), `a {p.style} in water or parking at {t.show(p.at)}`)
			end
		end
	end,

	a_river_fills_with_a_water_ground = function()
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 200, 200 }, spacing = 4 })
		map.shape({ op = "river", id = "water", terrain = "land", width = 14, depth = 3, points = { { 0, -1, -95 }, { 0, -1, 95 } } })
		local water = map.get("water")
		assert(water and water.kind.type == "ground" and water.kind.surface == "water", t.show(water and water.kind))
		assert(#water.kind.outline == 4, `{#water.kind.outline} corners`)
	end,

	nothing_grows_on_a_road_or_in_a_building = function()
		map.shape({ op = "road", id = "r", points = { { -80, 0, 0 }, { 80, 0, 0 } } })
		local footprint = { { 10, 8 }, { 24, 8 }, { 24, 18 }, { 10, 18 } }
		map.put({ id = "house", kind = { type = "building", footprint = footprint } })
		local outline = { { -50, 0, -40 }, { 50, 0, -40 }, { 50, 0, 40 }, { -50, 0, 40 } }
		planting("p", { outline = outline, species = MIX, seed = 1 })
		t.no_warnings()
		local list = plants("p")
		assert(#list > 20, `{#list} plants`)
		off_roads(list, road_bands(), "planting")
		for _, p in list do
			assert(not geo.inside(plan(p), footprint), `a {p.style} in the house at {t.show(p.at)}`)
		end
	end,

	plants_false_plants_nothing = function()
		places.block(50)
		places.fill("park", { plants = false })
		local count = #map.list("planting")
		assert(count == 0, `{count} plantings with plants false`)
		assert(#plants() == 0, "plants without plantings")
	end,

	a_filled_park_gets_trees_and_bushes_off_its_paths = function()
		places.block(50)
		places.fill("park")
		t.no_warnings()
		local owners, walks = {}, {}
		for _, e in map.list("planting") do
			owners[e.id] = true
		end
		assert(next(owners) ~= nil, "no planting in the park")
		for _, e in map.list("ground") do
			for _, w in e.kind.walks or {} do
				walks[#walks + 1] = w
			end
		end
		assert(#walks >= 4, `{#walks} park paths`)
		local list, styles = {}, {}
		for _, p in plants() do
			if owners[p.owner] then
				list[#list + 1] = p
				styles[p.style] = (styles[p.style] or 0) + 1
			end
		end
		assert(#list >= 20, `{#list} plants in the park`)
		assert((styles.round or 0) + (styles.conifer or 0) > 0 and (styles.bush or 0) > 0, t.show(styles))
		off_roads(list, road_bands(), "park")
		for _, p in list do
			for _, w in walks do
				local gap = t.to_line(plan(p), w.points)
				assert(gap > w.width / 2, `a {p.style} {gap} m from a path`)
			end
		end
	end,

	house_yards_get_hedges_and_trees = function()
		places.block(50)
		places.fill("houses")
		t.no_warnings()
		local lines, areas = 0, 0
		for _, e in map.list("planting") do
			if e.kind.points then
				lines += 1
			else
				areas += 1
			end
		end
		assert(lines > 0 and areas > 0, `{lines} hedges and {areas} yard plantings`)
		assert(#plants() > 0, "nothing grows in the yards")
	end,

	a_street_tree_takes_a_catalogue_style = function()
		map.shape({
			op = "road",
			id = "a",
			preset = "avenue",
			points = { { -60, 0, 0 }, { 60, 0, 0 } },
			profile = { props = { tree = { plant = "conifer" } } },
		})
		t.no_warnings()
		local found = #generated.meshes({ material = "#2f4f35" })
		assert(found > 0, "no conifer foliage along the avenue")
	end,
}
