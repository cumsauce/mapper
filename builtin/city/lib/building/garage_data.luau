-- A garage's game data: its `buildings` entry, every bay as `parking`, and
-- `walks` over it: the entry as a "door", "deck" segments along each
-- deck's aisles joined to each other and to the ramps by the shortest
-- straight links that stay on the deck, and the ramps' own paths (see the
-- layout fields in building/garage_layouts). Also the helix tower that
-- stands outside the plan, checked against the other buildings.
local v = require("@std/vec")
local data = require("building/data")
local layouts = require("building/garage_layouts")
local presets = require("road/presets")
local M = {}

local K = layouts.K
local STALL, AISLE = K.STALL, K.AISLE
-- Sample spacing when checking that a link stays on its deck.
local STEP = 0.5

local function inside_rect(p, r, by)
	return p[1] > r[1] + by and p[1] < r[2] - by and p[2] > r[3] + by and p[2] < r[4] - by
end

-- What one deck is for the walk: a test of whether a plan point is on it.
local function deck(G, lay, fl)
	local holes = {}
	if not fl.ground then
		for _, slab in ipairs(lay.slabs) do
			if math.abs(slab.y - fl.y) < 1e-3 then
				holes = slab.holes
			end
		end
	end
	return function(p)
		if (fl.vlo and p[2] < fl.vlo - 0.1) or (fl.vhi and p[2] > fl.vhi + 0.1) then
			return false
		end
		if not geo.inside(p, G.plan) then
			return false
		end
		for _, h in ipairs(holes) do
			if inside_rect(p, h, 0.05) then
				return false
			end
		end
		for _, h in ipairs(lay.blocks or {}) do
			if inside_rect(p, h, 0.05) then
				return false
			end
		end
		return true
	end
end

-- Whether the straight line a..b stays on a deck.
local function stays(on, a, b)
	local n = math.max(1, math.ceil(v.length(v.sub(b, a)) / STEP))
	for i = 0, n do
		local t = i / n
		if not on({ a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t }) then
			return false
		end
	end
	return true
end

-- The pieces of the line a..b that stay on a deck.
local function runs(on, a, b)
	local n = math.max(1, math.ceil(v.length(v.sub(b, a)) / STEP))
	local out, first, last = {}, nil, nil
	for i = 0, n do
		local t = i / n
		local p = { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t }
		if on(p) then
			first = first or p
			last = p
		else
			if first and last ~= first then
				out[#out + 1] = { first, last }
			end
			first, last = nil, nil
		end
	end
	if first and last ~= first then
		out[#out + 1] = { first, last }
	end
	return out
end

-- The aisle each stall is driven into from: its v, by stall.
local function aisle_of(s)
	if s.side > 0 then
		return s.rv + STALL + AISLE / 2
	end
	return s.rv - AISLE / 2
end

-- Polygons a and b (plan rings) overlap.
local function overlaps(a, b)
	for _, p in ipairs(a) do
		if geo.inside(p, b) then
			return true
		end
	end
	for _, p in ipairs(b) do
		if geo.inside(p, a) then
			return true
		end
	end
	for i = 1, #a do
		local p, q = a[i], a[i % #a + 1]
		for j = 1, #b do
			local r, s = b[j], b[j % #b + 1]
			local pq, rs = v.sub(q, p), v.sub(s, r)
			local d1, d2 = v.cross(pq, v.sub(r, p)), v.cross(pq, v.sub(s, p))
			local d3, d4 = v.cross(rs, v.sub(p, r)), v.cross(rs, v.sub(q, r))
			if d1 * d2 < 0 and d3 * d4 < 0 then
				return true
			end
		end
	end
	return false
end

-- How far the segment a..b comes to the segment c..d.
local function apart(a, b, c, d)
	local function to(p, x, y)
		local xy = v.sub(y, x)
		local l2 = v.dot(xy, xy)
		local t = 0
		if l2 > 1e-12 then
			t = math.clamp(v.dot(v.sub(p, x), xy) / l2, 0, 1)
		end
		return v.length(v.sub(p, v.add(x, v.scale(xy, t))))
	end
	local ab, cd = v.sub(b, a), v.sub(d, c)
	local d1, d2 = v.cross(ab, v.sub(c, a)), v.cross(ab, v.sub(d, a))
	local d3, d4 = v.cross(cd, v.sub(a, c)), v.cross(cd, v.sub(b, c))
	if d1 * d2 < 0 and d3 * d4 < 0 then
		return 0
	end
	return math.min(to(a, c, d), to(b, c, d), to(c, a, b), to(d, a, b))
end

-- Whether a road's axis `points` with `half` its width each side comes
-- onto the polygon `ring`.
local function under_road(ring, points, half)
	for i = 1, #points - 1 do
		local a, b = points[i], points[i + 1]
		if geo.inside(a, ring) or geo.inside(b, ring) then
			return true
		end
		for j = 1, #ring do
			if apart(a, b, ring[j], ring[j % #ring + 1]) < half then
				return true
			end
		end
	end
	return false
end

-- A road's centre line in plan, from its from node through its via points
-- to its to node, curved as the road generator curves it, and half its
-- width with sidewalks; nil when its ends are not nodes (a merge).
local function road_axis(ctx, k)
	local points = {}
	local first = type(k.from) == "string" and ctx.get(k.from)
	local last = type(k.to) == "string" and ctx.get(k.to)
	if not (first and last and first.kind.type == "road_node" and last.kind.type == "road_node") then
		return nil
	end
	local a = first.transform.translation
	points[1] = { a[1], a[3] }
	for _, p in ipairs(k.via or {}) do
		points[#points + 1] = { p[1], p[3] }
	end
	local b = last.transform.translation
	points[#points + 1] = { b[1], b[3] }
	local profile = presets.profile(k.profile)
	local half = presets.width(profile) / 2 + (profile.sidewalk or 0)
	-- The centre line as the road generator lays it (curve.new through the
	-- same points), every 2 m; the plain polyline if it cannot be laid.
	local ok, axis = pcall(curve.new, points, k.radius or 30, k.spiral or 0)
	if not ok or type(axis) ~= "table" or not axis.length then
		return points, half
	end
	local line = {}
	local n = math.max(1, math.ceil(axis.length / 2))
	for i = 0, n do
		local st = curve.sample(axis, axis.length * i / n)
		line[#line + 1] = { st.p[1], st.p[2] }
	end
	return line, half
end

-- The helix tower outside the plan, in the world; warns when it overlaps
-- another building, a road (its axis and width, roughly) or a ground other
-- than the one the garage stands on, or leaves that one. This reads every
-- entity, so only such a garage's result depends on the rest of the map.
local function tower(ctx, e, G, r, ring_of_garage)
	local corners = { { r[1], r[3] }, { r[2], r[3] }, { r[2], r[4] }, { r[1], r[4] } }
	local ring, shrunk = {}, {}
	local mu, mv = (r[1] + r[2]) / 2, (r[3] + r[4]) / 2
	for i, q in ipairs(corners) do
		local p = G.frame.at(q[1], q[2], 0)
		ring[i] = { p[1], p[3] }
		-- A hair inside, so a neighbour it only touches is not reported.
		local s = G.frame.at(q[1] + (mu - q[1]) * 0.01, q[2] + (mv - q[2]) * 0.01, 0)
		shrunk[i] = { s[1], s[3] }
	end
	for _, other in ipairs(ctx.entities()) do
		local k = other.kind
		if other.id ~= e.id and not other.hidden and type(k) == "table" and type(k.footprint) == "table" then
			local outline = {}
			for i, p in ipairs(k.footprint) do
				local q = geo.transform({ p[1], 0, p[2] }, other.transform)
				outline[i] = { q[1], q[3] }
			end
			if #outline >= 3 and overlaps(shrunk, outline) then
				ctx.out.warn(
					string.format("%s: the helix tower outside the garage overlaps %s; move one or pick other ramps", e.id, other.id)
				)
			end
		elseif other.id ~= e.id and not other.hidden and type(k) == "table" and k.type == "road" then
			local points, half = road_axis(ctx, k)
			if points and under_road(shrunk, points, half) then
				ctx.out.warn(
					string.format("%s: the helix tower outside the garage overlaps road %s; move one or pick other ramps", e.id, other.id)
				)
			end
		elseif not other.hidden and type(k) == "table" and k.type == "ground" and type(k.outline) == "table" then
			local outline = {}
			for i, p in ipairs(k.outline) do
				local q = geo.transform(p, other.transform)
				outline[i] = { q[1], q[3] }
			end
			if #outline >= 3 then
				local middle = { 0, 0 }
				for _, p in ipairs(ring_of_garage) do
					middle = v.add(middle, v.scale(p, 1 / #ring_of_garage))
				end
				if geo.inside(middle, outline) then
					local off = false
					for _, p in ipairs(shrunk) do
						if not geo.inside(p, outline) then
							off = true
						end
					end
					if off then
						ctx.out.warn(
							string.format("%s: the helix tower outside the garage stands partly off its ground %s", e.id, other.id)
						)
					end
				elseif overlaps(shrunk, outline) then
					ctx.out.warn(
						string.format("%s: the helix tower outside the garage overlaps ground %s; move one or pick other ramps", e.id, other.id)
					)
				end
			end
		end
	end
	local out = {}
	for i, p in ipairs(ring) do
		out[i] = { math.floor(p[1] * 1000 + 0.5) / 1000, math.floor(p[2] * 1000 + 0.5) / 1000 }
	end
	return out
end

function M.publish(ctx, e, G, lay, stalls, ring, col)
	local frame = G.frame
	local function world(p)
		return frame.at(p[1], p[2], p[3])
	end
	-- Deck indexes by height, from 0 at the ground.
	local heights = {}
	for _, fl in ipairs(lay.floors) do
		local known = false
		for _, y in ipairs(heights) do
			if math.abs(y - fl.y) < 1e-3 then
				known = true
			end
		end
		if not known then
			heights[#heights + 1] = fl.y
		end
	end
	table.sort(heights)
	local function level(y)
		local best, far = 0, math.huge
		for i, h in ipairs(heights) do
			if math.abs(h - y) < far then
				best, far = i - 1, math.abs(h - y)
			end
		end
		return best
	end

	-- The entry: a gap in the middle of the front wall (v = 0).
	local span = geo.length(ring[G.front + 1], ring[(G.front + 1) % G.n + 1])
	local gate = span / 2
	local outward = frame.toward(0, -1, 0)
	local entry_at = frame.at(gate, 0, G.base)
	local inside = { gate, 1, G.deck(0) }
	data.walk(col, world(inside), frame.at(gate, -1.5, G.base), G.width + 1, "door", 0)

	-- Bays, and the aisles they are driven into from.
	local aisles = {}
	for _, s in ipairs(stalls) do
		local fl = s.fl
		local av = aisle_of(s)
		local mu = s.u + G.bay / 2
		data.bay(
			col,
			frame.at(mu, s.rv + STALL / 2, fl.y),
			{ frame.toward(0, -s.side, 0)[1], frame.toward(0, -s.side, 0)[3] },
			{ G.bay, STALL },
			level(fl.y),
			frame.at(mu, av, fl.y)
		)
		local key = string.format("%.3f/%.2f", fl.y, av)
		local a = aisles[key]
		if not a then
			a = { fl = fl, v = av, u0 = math.huge, u1 = -math.huge }
			aisles[key] = a
		end
		a.u0, a.u1 = math.min(a.u0, s.u), math.max(a.u1, s.u + G.bay)
	end

	-- Each deck: its aisles, and links joining them, the ramps and the entry
	-- into one walk (shortest first, each kept on the deck).
	for _, fl in ipairs(lay.floors) do
		local on = deck(G, lay, fl)
		local lv = level(fl.y)
		local nodes, parent = {}, {}
		local function node(p)
			for i, q in ipairs(nodes) do
				if math.abs(q[1] - p[1]) < 0.01 and math.abs(q[2] - p[2]) < 0.01 then
					return i
				end
			end
			nodes[#nodes + 1] = { p[1], p[2] }
			parent[#nodes] = #nodes
			return #nodes
		end
		local function root(i)
			while parent[i] ~= i do
				parent[i] = parent[parent[i]]
				i = parent[i]
			end
			return i
		end
		local function join(i, j)
			parent[root(i)] = root(j)
		end
		local keys = {}
		for key in pairs(aisles) do
			keys[#keys + 1] = key
		end
		table.sort(keys)
		for _, key in ipairs(keys) do
			local a = aisles[key]
			if a.fl == fl then
				for _, run in ipairs(runs(on, { a.u0, a.v }, { a.u1, a.v })) do
					local i, j = node(run[1]), node(run[2])
					join(i, j)
					data.walk(col, world({ run[1][1], run[1][2], fl.y }), world({ run[2][1], run[2][2], fl.y }), AISLE, "deck", lv)
				end
			end
		end
		for _, p in ipairs(lay.ports) do
			if math.abs(p[3] - fl.y) < 1e-3 and on({ p[1], p[2] }) then
				node(p)
			end
		end
		if fl.ground then
			node(inside)
		end
		local pairs_ = {}
		for i = 1, #nodes do
			for j = i + 1, #nodes do
				pairs_[#pairs_ + 1] = { i, j, v.length(v.sub(nodes[i], nodes[j])) }
			end
		end
		table.sort(pairs_, function(x, y)
			if x[3] ~= y[3] then
				return x[3] < y[3]
			end
			if x[1] ~= y[1] then
				return x[1] < y[1]
			end
			return x[2] < y[2]
		end)
		for _, pr in ipairs(pairs_) do
			local i, j = pr[1], pr[2]
			if root(i) ~= root(j) and stays(on, nodes[i], nodes[j]) then
				join(i, j)
				local a, b = nodes[i], nodes[j]
				data.walk(col, world({ a[1], a[2], fl.y }), world({ b[1], b[2], fl.y }), 3, "deck", lv)
			end
		end
	end

	-- The ramps, and the helix tower's doors.
	for _, path in ipairs(lay.paths) do
		local points = {}
		for i, p in ipairs(path.points) do
			points[i] = world(p)
		end
		local width = path.width or (path.kind == "ramp" and G.width or 3)
		data.chain(col, points, width, path.kind, level(path.points[1][3]))
	end

	local entry = data.entry(e, ring, G.base, G.deck(lay.levels) - G.base, lay.levels + 1)
	entry.use = "garage"
	data.door(entry, entry_at, { outward[1], outward[3] }, "garage", G.width + 1)
	entry.garage = { levels = #heights, bays = #stalls, entry = data.point(entry_at) }
	-- People's ways in to the stair cores.
	for _, core in ipairs(lay.street_doors or {}) do
		local at = frame.at(core.door[1], core.door[2], G.base)
		local facing = frame.toward(core.out[1], core.out[2], 0)
		data.door(entry, at, { facing[1], facing[3] }, "service", core.width)
		data.walk(col, world(core.inside), world(core.outside), core.width, "door", 0)
	end
	if lay.tower then
		entry.garage.tower = tower(ctx, e, G, lay.tower, ring)
	end
	col.buildings[#col.buildings + 1] = entry
end

return M
