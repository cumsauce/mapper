-- What buildings, stunts and road markings draw.
local t = require("test/network")
local road = t.road

return {
	a_building_has_floors_and_a_roof = function()
		map.put({
			id = "tower",
			name = "tower",
			kind = {
				type = "building",
				footprint = { { 0, 0 }, { 12, 0 }, { 12, 6 }, { 6, 6 }, { 6, 12 }, { 0, 12 } },
				facade = { floors = 3 },
			},
		})
		local meshes = generated.meshes()
		assert(#meshes > 0, "no meshes")
		for _, m in meshes do
			assert(m.entity == "tower", `a mesh of {m.entity}`)
		end
		local top = t.top(meshes)
		assert(math.abs(top - (4 + 2 * 3.2 + 0.8)) < 1e-3, `top at {top}`)
	end,

	markings_are_textures_not_geometry = function()
		t.shape({
			road("a", { { -60, 0, 0 }, { 60, 0, 0 } }),
			road("b", { { 0, 0, -60 }, { 0, 0, 60 } }),
		})
		local meshes = generated.meshes()
		-- Nothing floats over the asphalt. Kerb chips stop well above this.
		for _, m in meshes do
			for _, p in m.positions do
				assert(not (p[2] >= 0.001 and p[2] < 0.03), `{m.entity} floats at {p[2]}`)
			end
		end
		local marked = t.count(meshes, function(m)
			local mat = m.material
			return mat ~= nil
				and string.sub(mat, 1, 8) == "surface:"
				and string.find(mat, '"marks":[{', 1, true) ~= nil
		end)
		assert(marked > 0, "no surface carries marks")
	end,

	stunts_and_dirt_roads_build = function()
		map.shape({ op = "road", id = "d", preset = "dirt", points = { { 0, 0, 0 }, { 60, 0, 0 } } })
		local pieces = {
			{ shape = "kicker", width = 6, length = 10, height = 3 },
			{ shape = "loop", width = 6, radius = 8 },
			{ shape = "corkscrew", width = 6, length = 40, radius = 5, turns = 1 },
			{ shape = "half_pipe", length = 20, radius = 4, flat = 6 },
		}
		for i, piece in pieces do
			map.put({ id = `s{i - 1}`, name = "Stunt", kind = { type = "stunt", piece = piece } })
		end
		local dirt = t.count(generated.meshes(), function(m)
			return string.sub(m.entity, 1, 1) == "d"
		end)
		assert(dirt > 0, "the dirt road draws nothing")
		for i = 0, 3 do
			assert(#generated.meshes({ entity = `s{i}` }) > 0, `s{i} draws nothing`)
		end
		local top = t.top(generated.meshes({ entity = "s1" }))
		assert(math.abs(top - 16.3) < 0.5, `loop top at {top}`)
	end,
}
