-- Mid-block crosswalks: stations along a long road, the walks that cross it
-- and the refuge islands standing in them.
local t = require("test/streets")
local network = require("road/network")
local walks = require("road/walks")
local midblock = require("road/midblock")

local function net()
	return network.new(require("ops/mapctx")())
end

-- A road along x with the profile, optionally crossed by a street at x = 0.
local function build(profile, crossed)
	local ops = {
		{ op = "road", id = "a", points = { { -200, 0, 0 }, { 200, 0, 0 } }, profile = profile },
	}
	if crossed then
		table.insert(ops, { op = "road", id = "b", points = { { 0, 0, -120 }, { 0, 0, 120 } } })
	end
	t.shape(ops)
end

local function clear()
	for _, e in map.list() do
		map.delete(e.id)
	end
end

local function none()
	local found = generated.coincident()
	assert(#found == 0, `{#found} coincident pairs: {found[1] and found[1].entity_a} {found[1] and found[1].entity_b}`)
end

-- Kerb-high vertices within 1.1 m of the road's centre line.
local function island_vertices()
	local n = 0
	for _, p in t.vertices(function()
		return true
	end) do
		if math.abs(p[3]) <= 1.1 and p[2] > 0.14 and p[2] < 0.16 then
			n += 1
		end
	end
	return n
end

local function total_vertices()
	local n = 0
	for _, m in generated.meshes() do
		n += #m.positions
	end
	return n
end

local function crossings()
	local n = 0
	for _, w in t.data("walks") do
		if w.kind == "crossing" then
			n += 1
		end
	end
	return n
end

return {
	stations_keep_their_spacing_and_clear_of_junctions = function()
		build({ midblock = { spacing = 60 } }, true)
		local n = net()
		local found = 0
		for _, road in n.roads do
			local list = walks.crosswalk(n, road).mid
			found += #list
			for i, s in list do
				if i > 1 then
					assert(math.abs(s - list[i - 1] - 60) < 1e-6, `spacing {s - list[i - 1]}`)
				end
				assert(s - road.setback[1] >= 30 - 1e-6, `{s} too near the start`)
				assert(road.axis.length - road.setback[2] - s >= 30 - 1e-6, `{s} too near the end`)
			end
		end
		assert(found >= 4, `{found} stations`)
	end,

	a_single_road_has_stations_at_half_spacing = function()
		build({ midblock = { spacing = 120 } }, false)
		local n = net()
		local road = n.roads[1]
		local list = midblock.stations(n, road)
		assert(#list == 3, `{#list} stations`)
		for i, s in list do
			local want = road.setback[1] + 60 + 120 * (i - 1)
			assert(math.abs(s - want) < 1e-6, `station {i} at {s}, wanted {want}`)
		end
	end,

	walks_cross_the_road_between_the_sidewalks = function()
		build({ midblock = { spacing = 120 } }, false)
		local n = net()
		local road = n.roads[1]
		local list = midblock.stations(n, road)
		local reach = math.abs(walks.line(road, 1))
		for _, s in list do
			local x = s - 200 -- the road runs from x = -200
			local joined = false
			for _, w in t.data("walks") do
				if w.kind == "crossing" and math.abs(w.a[1] - x) < 0.1 and math.abs(w.b[1] - x) < 0.1 then
					if math.abs(math.abs(w.a[3]) - reach) < 1 and math.abs(math.abs(w.b[3]) - reach) < 1 then
						if w.a[3] * w.b[3] < 0 then
							joined = true
						end
					end
				end
			end
			assert(joined, `no crossing walk at x = {x}`)
		end
		-- The sidewalks stay one connected piece.
		assert(t.pieces(t.data("walks")) == 1, `{t.pieces(t.data("walks"))} walk pieces`)
	end,

	a_wide_road_gets_islands_at_the_stations = function()
		local wide = { lanes_forward = 3, lanes_back = 3 }
		wide.midblock = { spacing = 120 }
		build(wide, false)
		local with = island_vertices()
		clear()
		wide.refuge = false
		build(wide, false)
		local without = island_vertices()
		assert(with - without >= 8 * 3, `{with} island vertices, {without} without refuge`)
		clear()
		wide.refuge = nil
		build(wide, false)
		none()
	end,

	a_narrow_street_has_no_islands = function()
		build({ midblock = { spacing = 120 } }, false)
		assert(island_vertices() == 0, `{island_vertices()} island vertices`)
	end,

	unset_changes_nothing = function()
		build({}, true)
		local plain, walked = total_vertices(), crossings()
		clear()
		build({ midblock = nil }, true)
		assert(total_vertices() == plain, "vertex count changed")
		assert(crossings() == walked, "walk crossings changed")
		for _, road in net().roads do
			assert(#walks.crosswalk(net(), road).mid == 0, "stations on a plain road")
		end
		clear()
		build({ midblock = { spacing = 60 } }, true)
		assert(crossings() > walked, "midblock added no crossing walks")
		none()
	end,

	roads_with_traffic_off_have_none = function()
		build({ traffic = false, midblock = { spacing = 60 } }, false)
		for _, road in net().roads do
			assert(#midblock.stations(net(), road) == 0)
		end
	end,
}
