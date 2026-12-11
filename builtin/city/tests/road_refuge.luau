-- Pedestrian refuge islands in the crosswalks of wide roads.
local t = require("test/streets")

-- Kerb-high vertices within 1.1 m of the centre line (z = 0) of a road along x,
-- clear of the junction at x = 0: an island's tops and sides.
local function island_vertices()
	local n = 0
	for _, p in t.vertices(function()
		return true
	end) do
		if math.abs(p[3]) <= 1.1 and p[2] > 0.14 and p[2] < 0.16 and math.abs(p[1]) < 30 then
			n += 1
		end
	end
	return n
end

local function junction(profile)
	t.shape({
		{ op = "road", id = "a", points = { { -120, 0, 0 }, { 120, 0, 0 } }, profile = profile },
		{ op = "road", id = "b", points = { { 0, 0, -120 }, { 0, 0, 120 } } },
	})
end

local function none()
	local found = generated.coincident()
	assert(#found == 0, `{#found} coincident pairs: {found[1] and found[1].entity_a} {found[1] and found[1].entity_b}`)
end

return {
	a_wide_road_gets_islands_in_its_crosswalks = function()
		junction({ lanes_forward = 3, lanes_back = 3 })
		-- Two crosswalks (each side of the junction) on road a, 8 kerb tops each.
		assert(island_vertices() >= 16, `{island_vertices()} island vertices`)
		none()
	end,

	a_two_lane_street_has_none = function()
		junction({})
		assert(island_vertices() == 0, `{island_vertices()} island vertices`)
	end,

	a_road_with_a_median_has_none = function()
		-- A median has kerb tops of its own near the centre line: the same
		-- count with refuge on as off means no island was added.
		junction({ lanes_forward = 3, lanes_back = 3, median = 3, refuge = false })
		local plain = island_vertices()
		for _, e in map.list() do
			map.delete(e.id)
		end
		junction({ lanes_forward = 3, lanes_back = 3, median = 3 })
		assert(island_vertices() == plain, `{island_vertices()} vertices, {plain} without refuge`)
	end,

	refuge_false_turns_them_off = function()
		junction({ lanes_forward = 3, lanes_back = 3, refuge = false })
		assert(island_vertices() == 0, `{island_vertices()} island vertices`)
	end,

	islands_leave_no_coincident_faces = function()
		junction({ lanes_forward = 2, lanes_back = 2, parking = 2.5 })
		assert(island_vertices() >= 16, `{island_vertices()} island vertices`)
		none()
	end,
}
