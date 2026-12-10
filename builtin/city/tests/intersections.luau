-- Intersections: crossings, grade separation, blocks, roundabouts and turn lanes.
local t = require("test/network")
local road, show = t.road, t.show

local function radius(p)
	return math.sqrt(p[1] * p[1] + p[3] * p[3])
end

local function heading(a, b)
	return math.atan2(b[3] - a[3], b[1] - a[1])
end

return {
	crossing_roads_share_an_intersection = function()
		t.shape({
			road("a", { { -50, 0, 0 }, { 50, 0, 0 } }),
			road("b", { { 0, 0, -50 }, { 0, 0, 50 } }),
		})
		local net = t.network()
		assert(#net.roads == 4, `{#net.roads} roads`)
		assert(#net.nodes == 5, `{#net.nodes} nodes`)
		assert(table.find(net.nodes, 4), `degrees {show(net.nodes)}`)
		assert(#net.warnings == 0, show(net.warnings))
		-- Street half width 5.4 plus a 5 m curb return.
		for _, r in net.roads do
			local cut = math.max(r.setback[1], r.setback[2])
			assert(math.abs(cut - 10.4) < 0.01, `{r.id} cut back {cut}`)
		end
		-- Every way in turns three ways out.
		local threes = t.count(t.lanes(), function(l)
			return #l.next == 3
		end)
		assert(threes == 4, `{threes} lanes turn three ways`)
		assert(#generated.meshes() > 0, "no meshes")
	end,

	a_high_road_passes_over = function()
		t.shape({
			road("a", { { -50, 0, 0 }, { 50, 0, 0 } }),
			road("b", { { 0, 6, -50 }, { 0, 6, 50 } }),
		})
		local n = #t.network().roads
		assert(n == 2, `{n} roads`)
	end,

	roads_enclose_blocks = function()
		t.shape({
			road("n", { { -60, 0, -40 }, { 60, 0, -40 } }),
			road("s", { { -60, 0, 40 }, { 60, 0, 40 } }),
			road("w", { { -40, 0, -60 }, { -40, 0, 60 } }),
			road("e", { { 40, 0, -60 }, { 40, 0, 60 } }),
		})
		local blocks = require("ops/net").blocks()
		assert(#blocks == 1, `{#blocks} blocks`)
		-- 80 m square less the half width and sidewalk of each side.
		local side = 80 - 2 * (5.4 + 2.5)
		assert(math.abs(blocks[1].area_m2 - side * side) < 1, `area {blocks[1].area_m2}, not {side * side}`)
	end,

	a_roundabout_turns_traffic_one_way = function()
		t.shape({
			road("a", { { -60, 0, 0 }, { 60, 0, 0 } }),
			road("b", { { 0, 0, -60 }, { 0, 0, 60 } }),
			{ op = "road_junction", at = { 0, 0 }, control = "roundabout" },
		})
		local net = t.network()
		assert(#net.warnings == 0, show(net.warnings))
		-- Every path across turns the same way round the island.
		local turning = 0
		for _, lane in t.lanes() do
			if lane.turn ~= nil then
				turning += 1
				local p = lane.points
				for i = 2, #p - 2 do
					local a, b = p[i], p[i + 1]
					assert(a[1] * b[3] - a[3] * b[1] < 0, show(p))
				end
			end
		end
		assert(turning > 0, "no turning lanes")
		assert(#generated.meshes() > 0, "no meshes")
	end,

	a_wide_roundabout_keeps_each_lane_on_its_circle_until_its_exit = function()
		t.shape({
			{ op = "road", id = "a", preset = "avenue", points = { { -90, 0, 0 }, { 90, 0, 0 } } },
			{ op = "road", id = "b", preset = "avenue", points = { { 0, 0, -90 }, { 0, 0, 90 } } },
			{ op = "road_junction", at = { 0, 0 }, control = "roundabout" },
		})
		local circles, ncircles, checked = {}, 0, 0
		for _, lane in t.lanes() do
			if lane.turn == nil or radius(lane.points[1]) >= 30 then
				continue
			end
			local r = {}
			for i, p in lane.points do
				r[i] = radius(p)
			end
			-- The circle: the longest run of points at one radius.
			local best, at, run = 0, 1, 0
			for i = 2, #r do
				run = if math.abs(r[i] - r[i - 1]) < 1e-3 then run + 1 else 0
				if run > best then
					best, at = run, i
				end
			end
			local first, last = at - best, at
			assert(best >= 2, `no circle: {show(r)}`)
			local key = math.round(r[first] * 10)
			if not circles[key] then
				circles[key] = true
				ncircles += 1
			end
			-- Straight in to the circle, nowhere else at that radius, then out.
			for i = 2, first do
				assert(r[i] <= r[i - 1] + 1e-3, `in: {show(r)}`)
			end
			for i = last + 1, #r do
				assert(r[i] >= r[i - 1] - 1e-3, `out: {show(r)}`)
			end
			-- A smooth way: no corner sharper than 25 degrees between steps.
			local p = lane.points
			for i = 1, #p - 2 do
				local turn = (heading(p[i + 1], p[i + 2]) - heading(p[i], p[i + 1]) + math.pi) % (2 * math.pi)
					- math.pi
				assert(math.abs(turn) < 0.44, `corner of {turn} in {show(p)}`)
			end
			checked += 1
		end
		assert(checked >= 12, `{checked} lanes checked`)
		assert(ncircles >= 2, `{ncircles} circle`)
	end,

	turn_lanes_take_the_turns = function()
		t.shape({
			{ op = "road", id = "a", preset = "boulevard", points = { { -120, 0, 0 }, { 120, 0, 0 } } },
			{ op = "road", id = "b", preset = "boulevard", points = { { 0, 0, -120 }, { 0, 0, 120 } } },
			{ op = "road_junction", at = { 0, 0 }, control = "signals" },
		})
		local lanes = t.lanes()
		local pockets = 0
		for _, l in lanes do
			if l.turn == "left" and l.beside ~= nil then
				pockets += 1
				assert(#l.next > 0, "a pocket leads nowhere")
				for _, n in l.next do
					local turn = t.lane(lanes, n).turn
					assert(turn == "left", `a left pocket leads to a {turn} turn`)
				end
			end
		end
		assert(pockets == 4, `{pockets} left pockets`)
		local signals = generated.data("signals")
		assert(#signals == 1, `{#signals} signals`)
		local phases = signals[1].phases
		assert(#phases[1] == 2 and #phases[2] == 2, `phases {show(phases)}`)
	end,
}
