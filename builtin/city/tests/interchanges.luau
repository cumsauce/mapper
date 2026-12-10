-- Interchanges: diamonds, cloverleafs, their ramps, weaves and exit signs.
local t = require("test/network")
local show = t.show

local function cloverleaf()
	t.shape({
		{ op = "road", id = "a", preset = "highway", points = { { -450, 0, 0 }, { 450, 0, 0 } } },
		{ op = "road", id = "b", preset = "highway", points = { { 0, 7, -450 }, { 0, 7, 450 } } },
		{ op = "road_interchange", id = "x", kind = "cloverleaf", highway = "a-1", cross = "b-1" },
	})
end

-- What each exit ramp's signs read, by ramp ID, and how many there are.
local function destinations()
	local network = require("road/network")
	local dress = require("road/dress")
	local net = network.new(require("ops/mapctx")())
	local out, n = {}, 0
	for _, road in net.roads do
		if road.branch or (road.slip and road.slip.exit) then
			out[road.id] = dress.destination(net, road)
			n += 1
		end
	end
	return out, n
end

-- Whether segments a-b and c-d cross in plan.
local function crosses(a, b, c, d)
	local function side(p, q, r)
		return (q[1] - p[1]) * (r[3] - p[3]) - (q[3] - p[3]) * (r[1] - p[1])
	end
	return side(a, b, c) * side(a, b, d) < 0 and side(c, d, a) * side(c, d, b) < 0
end

local function reading(named, text)
	return t.count(named, function(d)
		return d == text
	end)
end

return {
	a_diamond_interchange_has_four_ramps = function()
		t.shape({
			{ op = "road", id = "hw", preset = "highway", points = { { -300, 0, 0 }, { 300, 0, 0 } } },
			{ op = "road", id = "over", points = { { 0, 7, -150 }, { 0, 7, 150 } } },
			{ op = "road_interchange", id = "x", highway = "hw-1", cross = "over-1" },
			{ op = "terrain_create", id = "land", center = { 0, -0.4, 0 }, size = { 600, 300 }, spacing = 4 },
			{ op = "road_conform", terrain = "land" },
		})
		local net = t.network()
		assert(#net.warnings == 0, show(net.warnings))
		local ramps, exits = 0, 0
		for _, ramp in net.roads do
			if not ramp.slip then
				continue
			end
			ramps += 1
			if ramp.slip.exit then
				exits += 1
			end
			-- Down from the bridge to the highway.
			local s = ramp.stations
			assert(math.abs(s[1].y - 7) < 0.2, `{ramp.id} starts at {s[1].y}`)
			assert(math.abs(s[#s].y) < 0.2, `{ramp.id} ends at {s[#s].y}`)
			assert(ramp.max_grade < 0.12, `{ramp.id} grade {ramp.max_grade}`)
		end
		assert(ramps == 4, `{ramps} ramps`)
		assert(exits == 2, `{exits} exits`)
		local merging = t.count(t.lanes(), function(l)
			return string.sub(l.on, 1, 1) == "x" and l.beside ~= nil
		end)
		assert(merging > 0, "no ramp lane runs beside another")
		assert(#generated.meshes() > 0, "no meshes")
	end,

	exit_signs_name_where_the_exit_goes = function()
		t.shape({
			{ op = "road", id = "hw", preset = "highway", points = { { -300, 0, 0 }, { 300, 0, 0 } } },
			{ op = "road", id = "over", name = "Mill Lane", points = { { 0, 7, -150 }, { 0, 7, 150 } } },
			{ op = "road_interchange", id = "x", highway = "hw-1", cross = "over-1" },
		})
		local named, n = destinations()
		assert(n == 2, `{n} exits: {show(named)}`)
		assert(reading(named, "Mill Lane") == 2, show(named))
		assert(#generated.meshes() > 0, "no meshes")
		-- A ramp may say what it likes.
		local ramp
		for id in named do
			if ramp == nil or id < ramp then
				ramp = id
			end
		end
		local entity = map.get(ramp)
		assert(entity and entity.kind.merge, `{ramp} has no merge`)
		map.patch(ramp, { kind = { merge = { sign = "Town Centre" } } })
		local again = destinations()
		assert(again[ramp] == "Town Centre", `{ramp} reads {again[ramp]}`)
		-- Unnamed highways read their IDs.
		for _, e in map.list() do
			map.delete(e.id)
		end
		cloverleaf()
		named, n = destinations()
		assert(n == 8, `{n} exits`)
		assert(reading(named, "a") == 4, show(named))
		assert(reading(named, "b") == 4, show(named))
	end,

	a_cloverleaf_joins_two_highways = function()
		cloverleaf()
		local net = t.network()
		assert(#net.warnings == 0, show(net.warnings))
		local ramps = 0
		for _, ramp in net.roads do
			if ramp.branch then
				ramps += 1
				assert(ramp.branch.host ~= ramp.slip.host, `{ramp.id} leaves and joins road {ramp.slip.host}`)
				assert(ramp.max_grade < 0.12, `{ramp.id} grade {ramp.max_grade}`)
			end
		end
		assert(ramps == 8, `{ramps} ramps`)
		local beside = t.count(t.lanes(), function(l)
			return l.leaves ~= nil and l.beside ~= nil
		end)
		assert(beside == 8, `{beside} exit lanes beside the road`)
		assert(#generated.meshes() > 0, "no meshes")
	end,

	a_cloverleaf_loop_weaves_into_the_next_loops_exit = function()
		cloverleaf()
		local net = t.network()
		local lanes = t.lanes()
		local function lane_of(id)
			for _, l in lanes do
				if l.on == id then
					return l
				end
			end
			error(`no lane on {id}`)
		end
		local ramps = {}
		for _, r in net.roads do
			if r.branch then
				table.insert(ramps, r)
			end
		end
		local function offset(host, s, p)
			local x = t.sample(host, s)
			return (p[1] - x.p[1]) * -x.d[2] + (p[3] - x.p[2]) * x.d[1]
		end
		local function width(u, lane, taper)
			return 1 - math.clamp((u - lane) / taper, 0, 1)
		end
		local weaves = 0
		for _, joins in ramps do
			local m = joins.slip
			-- The next exit downstream on the same side of the same road.
			local leaves, nearest = nil, math.huge
			for _, r in ramps do
				local b = r.branch
				if b.host == m.host and b.side == m.side and (b.s - m.s) * m.side > 0 then
					local d = math.abs(b.s - m.s)
					if d < nearest then
						leaves, nearest = r, d
					end
				end
			end
			if not leaves then
				continue
			end
			local b = leaves.branch
			local length = math.abs(b.s - m.s)
			-- Clear of the crossing road, and long enough to change lanes in.
			assert(length > 100, `{joins.id}: weave of {length} m`)
			-- One lane all the way: never narrower than a full lane, and the two
			-- ramps' lanes overlap for no more than a taper.
			local overlap = 0
			for k = 0, 200 do
				local u = length * k / 200
				local a, c = width(u, m.lane, m.taper), width(length - u, b.lane, b.taper)
				assert(math.max(a, c) > 0.999, `{joins.id}: lane narrows to {math.max(a, c)} at {u} m`)
				if a > 1e-3 and c > 1e-3 then
					overlap += length / 200
				end
			end
			assert(overlap <= 2, `{joins.id}: lanes overlap for {overlap} m`)
			-- The loop's lane ends and the exit's starts the same way out.
			local into, out = lane_of(joins.id), lane_of(leaves.id)
			local o1 = offset(m.host, m.s, into.points[#into.points])
			local o2 = offset(b.host, b.s, out.points[1])
			assert(math.abs(o1 - o2) < 0.05, `{joins.id}: offsets {o1} and {o2}`)
			assert(o1 * m.side > 12, `{joins.id}: {o1} m out`)
			-- Neither ramp's lane crosses the other's, or the road's at its height.
			local host = net.roads[m.host]
			local others = {}
			for _, l in lanes do
				if l.on == host.id then
					table.insert(others, l)
				end
			end
			table.insert(others, into)
			table.insert(others, out)
			for _, pair in { { joins.id, into }, { leaves.id, out } } do
				local name, ramp = pair[1], pair[2]
				local p = ramp.points
				for i = 1, #p - 1 do
					for _, l in others do
						if l == ramp then
							continue
						end
						local q = l.points
						for j = 1, #q - 1 do
							local near = math.abs(p[i][2] - q[j][2]) < 1
							assert(
								not (near and crosses(p[i], p[i + 1], q[j], q[j + 1])),
								`{name}'s lane crosses {l.on}'s`
							)
						end
					end
				end
			end
			weaves += 1
		end
		assert(weaves == 4, `{weaves} weaves`)
	end,
}
