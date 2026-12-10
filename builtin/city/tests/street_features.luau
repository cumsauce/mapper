-- Road features: bus lanes, speed bumps, level crossings, turnarounds,
-- footpaths and pedestrian streets, street parking and the kerbs' far level.
local t = require("test/streets")
local road, show = t.road, t.show

return {
	bus_lanes_are_marked_in_the_lanes = function()
		t.shape({ { op = "road", id = "a", points = { { -100, 0, 0 }, { 100, 0, 0 } }, profile = { bus_lane = true } } })
		-- The one lane each way of a street is its bus lane.
		local n = t.flagged(t.data("lanes"), "bus")
		assert(n == 2, `{n} bus lanes`)
		-- A width adds a lane that wide each way, outside the traffic lanes.
		t.clear()
		t.shape({ { op = "road", id = "a", points = { { -100, 0, 0 }, { 100, 0, 0 } }, profile = { bus_lane = 3.5 } } })
		local lanes = t.data("lanes")
		local bus = {}
		for _, l in lanes do
			if l.bus == true then
				table.insert(bus, l)
			end
		end
		assert(#bus == 2, `{#bus} bus lanes`)
		-- Street: 6.4 m of lanes, 2.2 m parking each side, plus 3.5 m each side.
		local width = t.report().roads[1].width_m
		assert(math.abs(width - 17.8) < 0.01, `width {width}`)
		for _, lane in bus do
			local z = math.abs(lane.points[1][3])
			assert(math.abs(z - (8.9 - 2.2 - 1.75)) < 0.05, `bus lane at {z}`)
		end
		-- Two traffic lanes and two bus lanes along the road; the rest are the
		-- turns back at its dead ends.
		local along = 0
		for _, l in lanes do
			if l.turn == nil then
				along += 1
			end
		end
		assert(along == 4, `{along} lanes along`)
	end,

	speed_bumps_rise_between_intersections_but_not_near_them = function()
		-- The humps' tops are shader surfaces spanning curb to curb (5.4 m
		-- out), so their corners stand at the curbs; the kerbs are plain colors.
		local function raised()
			local out = {}
			for _, m in generated.meshes({ material = "surface:" }) do
				if t.starts(m.entity, "a-") then
					for _, p in m.positions do
						if math.abs(p[3]) < 5.5 and p[2] >= 0.05 and p[2] < 0.085 then
							table.insert(out, p)
						end
					end
				end
			end
			return out
		end
		t.shape({ { op = "road", id = "a", points = { { -100, 0, 0 }, { 100, 0, 0 } }, profile = { speed_bumps = 40 } } })
		local humps = raised()
		assert(#humps > 0, "no humps")
		for _, p in humps do
			assert(math.abs(p[1]) < 100 - 14, `hump at {p[1]}`)
		end
		-- Several of them, about 40 m apart.
		local middles, n = {}, 0
		for _, p in humps do
			local m = math.round(p[1] / 10)
			if not middles[m] then
				middles[m] = true
				n += 1
			end
		end
		assert(n >= 4, `{n} humps`)
		-- Off by default.
		t.clear()
		t.shape({ road("a", { { -100, 0, 0 }, { 100, 0, 0 } }) })
		assert(#raised() == 0, "humps on a plain road")
	end,

	a_railway_crosses_a_road_on_the_level = function()
		t.shape({
			{ op = "road", id = "r", preset = "rail", points = { { -80, 0, 0 }, { 80, 0, 0 } } },
			-- Models of their own, so that each stands as an entity to count.
			{
				op = "road",
				id = "s",
				points = { { 0, 0, -80 }, { 0, 0, 80 } },
				profile = { props = { crossbuck = { asset = "crossbuck.glb" }, rail_barrier = { asset = "barrier.glb" } } },
			},
		})
		local four = false
		for _, d in t.degrees(t.net()) do
			four = four or d == 4
		end
		assert(four, "no four-way node")
		local ids = t.generated_ids()
		-- A crossbuck and a half barrier on each road approach, none for trains.
		local crossbucks = t.count_containing(ids, "#crossbuck")
		assert(crossbucks == 2, `{crossbucks} crossbucks`)
		local barriers = t.count_containing(ids, "#rail_barrier")
		assert(barriers == 2, `{barriers} barriers`)
		-- Road lanes go on across; tracks only to tracks.
		local lanes = t.data("lanes")
		local through, rail = false, false
		for i, lane in lanes do
			for _, next in lane.next do
				local to = lanes[next + 1]
				assert((lane.rail == true) == (to.rail == true), `lane {i} -> {next}: rail {lane.rail} to {to.rail}`)
			end
			through = through or (lane.rail ~= true and lane.turn == "through")
			rail = rail or lane.rail == true
		end
		assert(through, "no road lane through")
		assert(rail, "no track")
		local level = false
		for _, n in t.report().intersections do
			level = level or n.level_crossing == true
		end
		assert(level, "no level crossing")
	end,

	a_turnaround_loops_its_lanes_round_a_bulb = function()
		t.shape({
			road("a", { { 0, 0, 0 }, { 80, 0, 0 } }),
			{ op = "road_junction", at = { 80, 0 }, control = "turnaround" },
		})
		local net = t.net()
		assert(#net.warnings == 0, show(net.warnings))
		-- The lane back round the bulb reaches well past the node.
		local far = -math.huge
		for _, l in t.data("lanes") do
			if l.turn == "u_turn" then
				for _, p in l.points do
					far = math.max(far, p[1])
				end
			end
		end
		assert(far > 86, `reaches {far}`)
		-- The bulb is wider than the road and its sidewalks.
		local wide = t.vertices(function()
			return true
		end)
		local found = false
		for _, p in wide do
			found = found or (p[1] > 75 and math.abs(p[3]) > 10)
		end
		assert(found, "no bulb")
		-- A turnaround where roads go on is drawn as an intersection, and said so.
		t.clear()
		t.shape({
			road("a", { { -80, 0, 0 }, { 80, 0, 0 } }),
			road("b", { { 0, 0, -80 }, { 0, 0, 80 } }),
			{ op = "road_junction", at = { 0, 0 }, control = "turnaround" },
		})
		local warned = false
		local warnings = t.net().warnings
		for _, w in warnings do
			warned = warned or t.has(w, "turnaround")
		end
		assert(warned, show(warnings))
	end,

	footpaths_and_pedestrian_streets_carry_no_traffic = function()
		t.shape({
			{ op = "road", id = "f", preset = "footpath", points = { { -60, 0, 0 }, { 60, 0, 0 } } },
			{ op = "road", id = "p", preset = "pedestrian", points = { { -60, 0, 50 }, { 60, 0, 50 } } },
		})
		assert(#t.data("lanes") == 0, "lanes on footways")
		local roads = t.report().roads
		local widths = { roads[1].width_m, roads[2].width_m }
		assert(math.abs(widths[1] - 2.5) < 0.01 or math.abs(widths[2] - 2.5) < 0.01, show(widths))
		-- Bollards (0.9 m) across its ends keep cars off the pedestrian
		-- street; the footpath is too narrow for a car and has none.
		local function posts(prefix, z, reach)
			for _, p in t.vertices(function(m)
				return t.starts(m.entity, prefix)
			end) do
				if math.abs(p[3] - z) < reach and math.abs(p[2] - 0.9) < 0.02 then
					return true
				end
			end
			return false
		end
		assert(posts("p-", 50, 2.5), "no bollards on the pedestrian street")
		assert(not posts("f-", 0, 1.2), "bollards on the footpath")
		-- A footpath meeting a street leaves the street's lanes as they were.
		t.clear()
		t.shape({
			road("s", { { -80, 0, 0 }, { 80, 0, 0 } }),
			{ op = "road", id = "f", preset = "footpath", points = { { 0, 0, -60 }, { 0, 0, 60 } } },
		})
		local lanes = t.data("lanes")
		assert(#lanes > 0, "no lanes")
		for _, l in lanes do
			assert(not t.starts(l.on, "f-") or t.has(l.on, "node"), `lane on {l.on}`)
		end
	end,

	a_parking_street_has_bays_off_its_lanes = function()
		t.shape({ { op = "road", id = "a", preset = "street", points = { { -100, 0, 0 }, { 100, 0, 0 } } } })
		local bays = t.data("parking")
		assert(#bays > 40, `{#bays} bays`)
		for _, bay in bays do
			assert(bay.kind == "street", bay.kind)
			local at, access = bay.at, bay.access
			-- In the parking lane (2.2 m inside the 5.4 m curb), reached from
			-- the traffic lane beside it.
			assert(math.abs(math.abs(at[3]) - (5.4 - 1.1)) < 0.05, `bay at {at[3]}`)
			assert(math.abs(math.abs(access[3]) - 1.6) < 0.05, `access at {access[3]}`)
			assert(math.sign(at[3]) == math.sign(access[3]), "access across the road")
			assert(math.abs(math.abs(bay.heading) - 90) < 1, `heading {bay.heading}`)
		end
		local bays_counted = t.report().bay_count
		assert(bays_counted > 40, `bay count {bays_counted}`)
		-- A street without parking has none.
		t.clear()
		t.shape({ { op = "road", id = "a", preset = "avenue", points = { { -100, 0, 0 }, { 100, 0, 0 } } } })
		assert(#t.data("parking") == 0, "bays on an avenue")
	end,

	kerbs_have_a_plain_far_level = function()
		t.shape({
			road("a", { { -80, 0, 0 }, { 80, 0, 0 } }),
			road("b", { { 0, 0, -80 }, { 0, 0, 80 } }),
		})
		local near_kerb, far_level, near, far = false, false, 0, 0
		for _, e in generated.entities("mesh_patch") do
			local n = #e.kind.indices // 3
			if e.kind.detail == "near" then
				near += n
				near_kerb = near_kerb or (t.starts(e.id, "a-") and t.has(e.id, "#kerb#"))
			elseif e.kind.detail == "far" then
				far += n
				far_level = far_level or (t.starts(e.id, "a-") and t.has(e.id, "#far-"))
			end
		end
		assert(near_kerb, "no near kerb")
		assert(far_level, "no far level")
		-- The stand-in is much lighter than the stones.
		assert(far * 4 < near, `far {far} near {near}`)
		-- Close up the stones are drawn and the stand-in is not.
		for _, m in generated.meshes() do
			assert(m.detail ~= "far", `far mesh {m.entity} drawn close up`)
		end
	end,
}
