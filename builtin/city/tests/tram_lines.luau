-- Trams: tram lanes, rails, poles and wires along roads, across junctions
-- and round roundabouts.
local t = require("test/streets")
local road, show = t.road, t.show

local function tram(id, points)
	return { op = "road", id = id, preset = "tram", points = points }
end

local function within(v, lo, hi)
	return v >= lo and v < hi
end

local function any(list, keep)
	for _, x in list do
		if keep(x) then
			return true
		end
	end
	return false
end

return {
	a_tram_road_has_tram_lanes_and_wires = function()
		t.shape({
			tram("t", { { -100, 0, 0 }, { 100, 0, 0 } }),
			{ op = "road", id = "s", points = { { -100, 0, 60 }, { 100, 0, 60 } }, profile = { tram = true } },
		})
		-- The innermost lane each way of both roads.
		local n = t.flagged(t.data("lanes"), "tram")
		assert(n >= 4, `{n} tram lanes`)
		-- Span wires cross over the middle of each road between its poles.
		for _, case in { { "t-", 0 }, { "s-", 60 } } do
			local prefix, z = case[1], case[2]
			local wires = any(
				t.vertices(function(m)
					return t.starts(m.entity, prefix)
				end),
				function(p)
					return math.abs(p[3] - z) < 2 and within(p[2], 6.2, 6.4)
				end
			)
			assert(wires, `no wires over {prefix}`)
		end
		-- A road without trams has none.
		t.clear()
		t.shape({ road("a", { { -100, 0, 0 }, { 100, 0, 0 } }) })
		local none = t.flagged(t.data("lanes"), "tram")
		assert(none == 0, `{none} tram lanes on a plain road`)
	end,

	tram_rails_run_on_across_a_junction_of_tram_roads = function()
		t.shape({
			tram("a", { { -80, 0, 0 }, { 80, 0, 0 } }),
			tram("b", { { 0, 0, -80 }, { 0, 0, 80 } }),
		})
		local marks = t.junction_marks()
		-- Tracks 1.75 m either side of each road's middle, so rails from 1.03
		-- to 2.47 m out, straight through the middle of the junction both ways.
		local function rail(v)
			return within(math.abs(v), 0.95, 2.55)
		end
		-- A mark reaching across the middle along axis `k`, at a rail's offset.
		local function across(k)
			return any(marks, function(tri)
				local lo, hi = math.huge, -math.huge
				for _, p in tri do
					lo = math.min(lo, p[k])
					hi = math.max(hi, p[k])
				end
				return lo < -1 and hi > 1 and rail(tri[1][3 - k]) and rail(tri[2][3 - k]) and rail(tri[3][3 - k])
			end)
		end
		assert(across(1), `no rail across x in {#marks} marks`)
		assert(across(2), `no rail across z in {#marks} marks`)
		-- The contact wire runs on over the junction too, drawn with it.
		assert(
			any(t.node_vertices(), function(p)
				return within(p[2], 5.7, 5.9)
			end),
			"no contact wire over the junction"
		)
		-- A tram street ending at a street without trams keeps its rails out.
		t.clear()
		t.shape({
			tram("t", { { -80, 0, 0 }, { 0, 0, 0 } }),
			road("s", { { 0, 0, -80 }, { 0, 0, 80 } }),
		})
		local stray = t.junction_marks()
		assert(#stray == 0, `{#stray} rail marks at a plain junction`)
	end,

	tram_poles_stand_on_the_corners_of_a_tram_junction = function()
		t.shape({
			tram("a", { { -80, 0, 0 }, { 80, 0, 0 } }),
			tram("b", { { 0, 0, -80 }, { 0, 0, 80 } }),
		})
		local vertices = t.node_vertices()
		-- Pole tops (7 m over the curb), one on each corner, off both roads.
		local tops = {}
		for _, p in vertices do
			if within(p[2], 6.9, 7.4) then
				table.insert(tops, p)
			end
		end
		assert(#tops > 0, "no pole tops")
		local quadrants, n = {}, 0
		for _, p in tops do
			assert(math.abs(p[1]) > 3 and math.abs(p[3]) > 3, `pole top on a road at {p[1]}, {p[3]}`)
			local q = `{p[1] > 0}{p[3] > 0}`
			if not quadrants[q] then
				quadrants[q] = true
				n += 1
			end
		end
		assert(n == 4, `poles on {n} corners`)
		-- Span wires between them over the junction.
		assert(
			any(vertices, function(p)
				return within(p[2], 6.2, 6.4)
			end),
			"no span wires"
		)
		-- A street without trams has none at its junctions.
		t.clear()
		t.shape({
			road("a", { { -80, 0, 0 }, { 80, 0, 0 } }),
			road("b", { { 0, 0, -80 }, { 0, 0, 80 } }),
		})
		assert(not any(t.node_vertices(), function(p)
			return within(p[2], 6.9, 7.4)
		end), "poles at a plain junction")
	end,

	tram_rails_go_round_a_roundabout_of_tram_roads = function()
		t.shape({
			tram("a", { { -90, 0, 0 }, { 90, 0, 0 } }),
			tram("b", { { 0, 0, -90 }, { 0, 0, 90 } }),
			{ op = "road_junction", at = { 0, 0 }, control = "roundabout" },
		})
		local warnings = t.net().warnings
		for _, w in warnings do
			assert(not t.has(w, "tram"), show(warnings))
		end
		-- The island is 8 m and the ring 13 m, so the tram lanes' circle is
		-- 10.5 m round: rails on it all the way round.
		local marks = t.junction_marks()
		local function radius(p)
			return math.sqrt(p[1] * p[1] + p[2] * p[2])
		end
		local bins, n = {}, 0
		for _, tri in marks do
			local on = true
			for _, p in tri do
				on = on and math.abs(radius(p) - 10.5) < 0.9
			end
			if on then
				local bin = math.floor(math.deg(math.atan2(tri[1][2], tri[1][1])) / 10)
				if not bins[bin] then
					bins[bin] = true
					n += 1
				end
			end
		end
		assert(n >= 34, `rails in {n} 10-degree bins`)
		-- Rails run in from the legs too, outside the ring.
		assert(any(marks, function(tri)
			return radius(tri[1]) > 14 and radius(tri[2]) > 14 and radius(tri[3]) > 14
		end), "no rails on the legs")
		-- Wires over them, and poles on the island holding them.
		local vertices = t.node_vertices()
		assert(any(vertices, function(p)
			return within(p[2], 5.7, 5.9)
		end), "no contact wire")
		assert(any(vertices, function(p)
			return within(p[2], 6.9, 7.4) and math.sqrt(p[1] * p[1] + p[3] * p[3]) < 8
		end), "no poles on the island")
	end,
}
