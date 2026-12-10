-- Plantings: seeded, spaced, clear of roads and buildings, seated on the
-- ground, swappable for prefabs, and written by city_fill.
local t = require("test/common")
local places = require("test/places")
local presets = require("road/presets")

local SQUARE = { { -30, 0, -20 }, { 30, 0, -20 }, { 30, 0, 20 }, { -30, 0, 20 } }
local MIX = {
	{ style = "round", weight = 1, spacing = 8 },
	{ style = "bush", weight = 2, spacing = 3 },
}
local SPACING = { round = 8, bush = 3 }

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

local function apart(a, b)
	return math.sqrt((a.at[1] - b.at[1]) ^ 2 + (a.at[3] - b.at[3]) ^ 2)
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
	the_same_seed_gives_the_same_plants = function()
		planting("a", { outline = SQUARE, species = MIX, seed = 5 })
		planting("b", { outline = SQUARE, species = MIX, seed = 5 }, { transform = { translation = { 200, 0, 0 } } })
		planting("c", { outline = SQUARE, species = MIX, seed = 6 }, { transform = { translation = { 0, 0, 200 } } })
		t.no_warnings()
		local a, b, c = plants("a"), plants("b"), plants("c")
		assert(#a >= 20 and #a <= 400, `{#a} plants in 2400 m²`)
		assert(#a == #b, `{#a} and {#b} plants for one seed`)
		for i, p in a do
			local q = b[i]
			assert(math.abs(q.at[1] - 200 - p.at[1]) < 1e-3 and math.abs(q.at[3] - p.at[3]) < 1e-3, `plant {i} moved`)
			assert(q.style == p.style and math.abs(q.scale - p.scale) < 1e-6, `plant {i} changed`)
		end
		local same = #c == #a
		if same then
			for i, p in a do
				same = same and math.abs(c[i].at[1] - p.at[1]) < 1e-3
			end
		end
		assert(not same, "another seed planted the same")
		-- Both styles grow, each inside the outline.
		local seen = {}
		for _, p in a do
			seen[p.style] = true
			assert(math.abs(p.at[1]) <= 30 and math.abs(p.at[3]) <= 20, `a plant outside at {t.show(p.at)}`)
		end
		assert(seen.round and seen.bush, t.show(seen))
	end,

	plants_keep_their_spacing = function()
		planting("a", { outline = SQUARE, species = MIX, seed = 2 })
		local list = plants("a")
		assert(#list > 10, `{#list} plants`)
		for i = 1, #list do
			for j = i + 1, #list do
				local p, q = list[i], list[j]
				local least = (SPACING[p.style] + SPACING[q.style]) / 2
				assert(apart(p, q) >= least - 1e-3, `a {p.style} and a {q.style} {apart(p, q)} m apart`)
			end
		end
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

	a_prefab_replaces_the_placeholder = function()
		map.put({ id = "shrub", group = "shrub", kind = { type = "brush", operation = "add", size = { 1, 1, 1 } } })
		planting("p", { outline = SQUARE, species = { { style = "bush", spacing = 5, prefab = "shrub" } } })
		t.no_warnings()
		local list = plants("p")
		assert(#list > 5, `{#list} plants`)
		for _, p in list do
			assert(p.model == "shrub", `model {p.model}`)
		end
		local copies = 0
		for _, e in generated.entities() do
			if t.starts(e.id, "p#plant") and string.find(e.id, "/shrub", 1, true) then
				copies += 1
			end
		end
		assert(copies == #list, `{copies} copies of the shrub group for {#list} plants`)
	end,

	a_line_plants_a_slot_per_spacing_along_it = function()
		planting("h", { points = { { 0, 0, 5 }, { 20, 0, 5 } }, mix = "hedge", jitter = 0 })
		local list = plants("h")
		assert(#list == 20, `{#list} hedge sections on 20 m`)
		for _, p in list do
			assert(p.style == "hedge", p.style)
			assert(math.abs(p.heading - 90) < 1e-3, `heading {p.heading}`)
			assert(math.abs(p.at[3] - 5) < 1e-3, `off the line at {t.show(p.at)}`)
		end
	end,

	plants_stand_on_the_terrain = function()
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 120, 120 }, spacing = 4 })
		map.shape({ op = "terrain_noise", id = "land", amount = 6, feature = 30, seed = 2 })
		planting("p", { outline = SQUARE, species = MIX, seed = 3 })
		local list = plants("p")
		assert(#list > 10, `{#list} plants`)
		for _, p in list do
			local ground = terrain.ground(p.at[1], p.at[3])
			assert(ground and math.abs(p.at[2] - (ground - 0.05)) < 0.01, `a plant at {p.at[2]} over ground {ground}`)
		end
	end,

	a_hidden_planting_or_plants_false_plants_nothing = function()
		planting("p", { outline = SQUARE, species = MIX }, { hidden = true })
		assert(#plants("p") == 0, `{#plants("p")} plants from a hidden planting`)
		t.clear()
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
