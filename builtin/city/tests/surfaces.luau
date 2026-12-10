-- Road surfaces are recipes over a few shared materials.
local t = require("test/network")

return {
	any_road_is_a_recipe_over_shared_materials = function()
		t.shape({
			{ op = "road", id = "a", preset = "boulevard", points = { { -150, 0, 0 }, { 150, 0, 0 } } },
			{ op = "road", id = "b", preset = "cobble", points = { { 0, 0, -150 }, { 0, 0, 150 } } },
			{ op = "road", id = "r", preset = "rail", points = { { -150, 0, 80 }, { -20, 0, 80 } } },
			{
				op = "road",
				id = "x",
				points = { { 20, 0, 90 }, { 150, 0, 90 } },
				profile = {
					layers = {
						{
							across = { -2, 2 },
							along = { 10, 30 },
							every_across = { 1, 0.3 },
							slant = 1,
							color = "#ffcc00",
						},
						{
							shape = "ellipse",
							across = { -0.4, 0.4 },
							along = { -6, -5.2 },
							material = "#222222",
							metallic = 1,
							height = -0.01,
						},
					},
					sweeps = { { across = 6, height = 1 } },
				},
			},
		})
		local surfaces = generated.surfaces(nil, { 0.3, 12 })
		assert(#surfaces > 0, "no procedural surfaces")
		local bytes, seen, custom = 0, {}, false
		for _, s in surfaces do
			for _, layer in s.layers do
				if not seen[layer.name] then
					seen[layer.name] = true
					bytes += layer.texels
				end
			end
			if string.sub(s.entity, 1, 1) == "x" and #s.layers == 2 then
				custom = true
			end
			for _, c in s.sample.color do
				assert(c == c and c >= 0 and c < math.huge, `color {c} on {s.entity}`)
			end
			local n = s.sample.normal
			local len = n[1] * n[1] + n[2] * n[2] + n[3] * n[3]
			assert(math.abs(len - 1) < 1e-3, `normal length {len} on {s.entity}`)
		end
		assert(custom, "the custom road is not two layers")
		-- Only the materials' own few texels, however many roads.
		assert(bytes < 4096, `{bytes} texel bytes`)
	end,
}
