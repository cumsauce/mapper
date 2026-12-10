-- The walks roads publish: sidewalks and crossings, one connected piece,
-- signal walk phases, and where a ramp's sidewalks join their host's.
local t = require("test/streets")
local road, show = t.road, t.show

-- A street `a` along x (5.4 m half width, 2.5 m sidewalks) with a one-lane
-- on-ramp, 2 m sidewalks, from a side street joining it at x = 40 on +z.
-- Returns the host road's ID.
local function ramp_city()
	t.shape({
		{ op = "road", id = "a", preset = "street", points = { { -200, 0, 0 }, { 200, 0, 0 } } },
		road("c", { { 0, 0, 60 }, { 0, 0, 120 } }),
	})
	local node, host
	for _, e in map.list("road_node") do
		if math.abs(e.transform.translation[3] - 60) < 0.5 then
			node = e.id
		end
	end
	for _, e in map.list("road") do
		if t.starts(e.id, "a") then
			host = e.id
		end
	end
	assert(node and host, "no node or host")
	map.put({
		id = "ramp",
		name = "On ramp",
		kind = {
			type = "road",
			from = node,
			to = host,
			radius = 60,
			spiral = 20,
			profile = { lanes_forward = 1, lanes_back = 0, sidewalk = 2 },
			merge = { at = { 40, 0, 7.6 }, lane = 30, taper = 20 },
		},
	})
	return host
end

-- The ramp's axis in plan, as the network sees it.
local function ramp_line()
	for _, r in t.net().roads do
		if r.id == "ramp" then
			local out = {}
			for _, x in r.axis.stations do
				table.insert(out, { x.p[1], x.p[2] })
			end
			return out
		end
	end
	error("no ramp in the network")
end

-- On the slip lane beside the host: full 3.2 m wide for 30 m from the merge
-- at x = 40, then tapering over 20 m.
local function on_slip(q)
	local slip = 0
	if q[1] >= 40 and q[1] < 90 then
		slip = 3.2 * (1 - math.clamp((q[1] - 70) / 20, 0, 1))
	end
	return q[2] > 5.45 and q[2] < 5.4 + slip - 0.05
end

return {
	two_crossing_roads_walk_as_one_piece_with_signalled_crossings = function()
		t.shape({
			road("a", { { -100, 0, 0 }, { 100, 0, 0 } }),
			road("b", { { 0, 0, -100 }, { 0, 0, 100 } }),
			{ op = "road_junction", at = { 0, 0 }, control = "signals" },
		})
		local walks = t.data("walks")
		assert(#walks > 0, "no walks")
		-- A crosswalk over each of the four arms, governed by the signals.
		local crossings = 0
		for _, w in walks do
			if w.kind == "crossing" and type(w.signal) == "string" then
				crossings += 1
			end
			assert(w.width > 0, `width {w.width}`)
		end
		assert(crossings == 4, `{crossings} signalled crossings`)
		-- Sidewalks along both sides of every arm, round the corners and over
		-- the crosswalks: one piece.
		local pieces = t.pieces(walks)
		assert(pieces == 1, `{pieces} pieces`)
		-- The signals keep their phases and gain timings and walk phases.
		local signals = t.data("signals")
		assert(#signals == 1, `{#signals} signals`)
		local s = signals[1]
		assert(#s.phases == 2, `{#s.phases} phases`)
		assert(#s.timings == 2, `{#s.timings} timings`)
		local total = 0
		for _, tm in s.timings do
			total += tm.seconds + tm.amber + tm.red
		end
		assert(math.abs(s.cycle - total) < 1e-6, `cycle {s.cycle} of {total}`)
		assert(#s.walk == 4, `{#s.walk} walk phases`)
		for _, w in s.walk do
			-- People cross a road while its own traffic waits (phases count from 0).
			local own = s.phases[w.phase + 1]
			for _, id in own do
				assert(id ~= w.crossing, `{w.crossing} walks in its own phase`)
			end
			assert(w.seconds >= 7, `walk {w.seconds} s`)
		end
		local report = t.report()
		assert(report.walk_count == #walks, `walk count {report.walk_count} of {#walks}`)
		-- Those four and one across each of the four dead ends.
		assert(report.crossing_count == 8, `{report.crossing_count} crossings`)
	end,

	a_dead_end_street_walks_as_one_piece = function()
		t.shape({ road("a", { { -100, 0, 0 }, { 100, 0, 0 } }) })
		local walks = t.data("walks")
		-- Each end joins its two sidewalks across the road.
		local across = 0
		for _, w in walks do
			if w.kind == "crossing" then
				across += 1
				local a, b = w.a, w.b
				assert(math.abs(a[1] - b[1]) < 0.01 and a[3] * b[3] < 0, `crossing {show(w)}`)
			end
		end
		assert(across == 2, `{across} crossings`)
		local pieces = t.pieces(walks)
		assert(pieces == 1, `{pieces} pieces`)
	end,

	a_ramp_sidewalk_joins_its_host_and_the_host_sidewalk_bends_round_the_slip_lane = function()
		local host = ramp_city()
		local walks = t.data("walks")
		-- The ramp's sidewalks run on into the host's: one piece in all.
		local ramps, pushed = false, false
		for _, w in walks do
			ramps = ramps or w.owner == "ramp"
			-- Beside the slip lane the host's sidewalk is pushed out past its
			-- usual line (5.4 m half width + 1.25 m).
			if w.owner == host and w.kind == "sidewalk" and w.a[3] > 7.5 and w.a[3] < 10.5 then
				pushed = true
			end
		end
		assert(ramps, "no ramp walks")
		local pieces = t.pieces(walks)
		assert(pieces == 1, `{pieces} pieces`)
		assert(pushed, "host sidewalk not pushed out")
	end,

	a_ramp_sidewalk_keeps_off_the_carriageways_where_it_joins = function()
		local host = ramp_city()
		local ramp = ramp_line()
		-- Within the ramp's 3.2 m carriageway.
		local function on_ramp(q)
			return t.to_line(ramp, q) < 1.55
		end
		-- The host's carriageway, and the slip lane beside it.
		local function on_host(q)
			return math.abs(q[2]) < 5.35 or on_slip(q)
		end
		local walks = t.data("walks")
		-- The ramp's walks, and the host's sidewalk on the ramp's side near it
		-- (its crossing over the ramp's mouth aside).
		local checked = 0
		for _, w in walks do
			local a, b = w.a, w.b
			local west = math.min(a[1], b[1])
			local near = w.owner == "ramp"
				or (w.owner == host and w.kind == "sidewalk" and a[3] > 0 and west >= -60 and west < 100)
			if near then
				checked += 1
				for k = 0, 20 do
					local s = k / 20
					local q = { a[1] + (b[1] - a[1]) * s, a[3] + (b[3] - a[3]) * s }
					assert(not on_ramp(q) and not on_host(q), `{q[1]}, {q[2]} on paving: {show(w)}`)
				end
			end
		end
		assert(checked > 0, "no walks checked")
		-- And still one piece.
		local pieces = t.pieces(walks)
		assert(pieces == 1, `{pieces} pieces`)
	end,

	the_drawn_sidewalk_and_its_walk_stop_together_clear_of_the_ramp = function()
		local host = ramp_city()
		local ramp = ramp_line()
		local function near(p)
			return p[2] > 0.1 and p[3] > 5.3 and p[3] < 12 and p[1] > -60 and p[1] < 100
		end
		local xs = {}
		for _, mesh in generated.meshes({ entity = host }) do
			local ps = mesh.positions
			for i = 1, #mesh.indices, 3 do
				local v = { ps[mesh.indices[i] + 1], ps[mesh.indices[i + 1] + 1], ps[mesh.indices[i + 2] + 1] }
				if near(v[1]) and near(v[2]) and near(v[3]) then
					local c = { (v[1][1] + v[2][1] + v[3][1]) / 3, (v[1][3] + v[2][3] + v[3][3]) / 3 }
					-- No raised paving of the host's over the ramp or its slip lane.
					assert(t.to_line(ramp, c) >= 1.55 and not on_slip(c), `{mesh.entity} over paving at {c[1]}, {c[2]}`)
					for _, p in v do
						table.insert(xs, p[1])
					end
				end
			end
		end
		-- The drawn sidewalk's cut: the widest stretch with none of it.
		table.sort(xs)
		local lo, hi = 0, 0
		for i = 1, #xs - 1 do
			if xs[i + 1] - xs[i] > hi - lo then
				lo, hi = xs[i], xs[i + 1]
			end
		end
		assert(hi - lo > 5, `cut {lo}..{hi}`)
		-- The walk's crossing over the ramp's mouth spans the same cut.
		local cut
		for _, w in t.data("walks") do
			if w.owner == host and w.kind == "crossing" and w.a[3] > 0 then
				cut = w
				break
			end
		end
		assert(cut, "no crossing over the ramp's mouth")
		local a, b = math.min(cut.a[1], cut.b[1]), math.max(cut.a[1], cut.b[1])
		assert(math.abs(a - lo) < 0.1 and math.abs(b - hi) < 0.1, `walk {a}..{b}, drawn {lo}..{hi}`)
	end,
}
