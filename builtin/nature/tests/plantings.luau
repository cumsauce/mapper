-- Plantings on their own (nature and std only): seeded, spaced, seated on
-- the terrain, swappable for prefabs, along lines, and named mixes.
local t = require("test/common")
local planting, plants = t.planting, t.plants

local SQUARE = { { -30, 0, -20 }, { 30, 0, -20 }, { 30, 0, 20 }, { -30, 0, 20 } }
local MIX = {
	{ style = "round", weight = 1, spacing = 8 },
	{ style = "bush", weight = 2, spacing = 3 },
}
local SPACING = { round = 8, bush = 3 }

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
				assert(t.apart(p, q) >= least - 1e-3, `a {p.style} and a {q.style} {t.apart(p, q)} m apart`)
			end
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

	a_placeholder_is_a_nature_piece = function()
		planting("p", { outline = SQUARE, species = { { style = "conifer", spacing = 6 } }, seed = 1 })
		local list = plants("p")
		assert(#list > 5, `{#list} plants`)
		for _, p in list do
			assert(t.starts(p.model, "nature/plant/conifer/"), `model {p.model}`)
		end
	end,

	a_line_plants_a_slot_per_spacing_along_it = function()
		planting("h", { points = { { 0, 0, 5 }, { 20, 0, 5 } }, species = { { style = "hedge", size = { 1, 1 } } }, jitter = 0 })
		local list = plants("h")
		assert(#list == 20, `{#list} hedge sections on 20 m`)
		for _, p in list do
			assert(p.style == "hedge", p.style)
			-- A section is long along its own X, which lies along the line.
			assert(math.abs(p.heading) < 1e-3, `heading {p.heading}`)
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

	a_hidden_planting_plants_nothing = function()
		planting("p", { outline = SQUARE, species = MIX }, { hidden = true })
		assert(#plants("p") == 0, `{#plants("p")} plants from a hidden planting`)
	end,

	nature_mixes_woods_and_meadow = function()
		planting("w", { outline = SQUARE, mix = "woods", seed = 4 })
		planting("m", { outline = SQUARE, mix = "meadow", seed = 4, limit = 400 }, { transform = { translation = { 200, 0, 0 } } })
		t.no_warnings()
		local woods, meadow = {}, {}
		for _, p in plants("w") do
			woods[p.style] = (woods[p.style] or 0) + 1
		end
		for _, p in plants("m") do
			meadow[p.style] = (meadow[p.style] or 0) + 1
		end
		assert((woods.conifer or 0) > 0 and (woods.round or 0) > 0 and (woods.bush or 0) > 0, t.show(woods))
		assert((meadow.grass or 0) > 0 and meadow.round == nil and meadow.conifer == nil, t.show(meadow))
	end,

	no_mix_plants_woods_and_an_unknown_mix_warns = function()
		planting("d", { outline = SQUARE, seed = 4 })
		t.no_warnings()
		local seen = {}
		for _, p in plants("d") do
			seen[p.style] = true
		end
		assert(seen.conifer and not seen.grass, t.show(seen))
		planting("x", { outline = SQUARE, mix = "no-such-mix", seed = 4 }, { transform = { translation = { 200, 0, 0 } } })
		local warned = false
		for _, w in generated.warnings() do
			warned = warned or string.find(w, "no-such-mix", 1, true) ~= nil
		end
		assert(warned, "no warning for an unknown mix")
		assert(#plants("x") > 0, "an unknown mix planted nothing")
	end,
}
