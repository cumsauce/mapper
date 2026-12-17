-- The road network as the city ops edit it: drawing roads into it, finding
-- and adding intersections, and splitting roads where something now meets
-- them. Reads and writes the live map through `map`; heavy loops are the
-- generic `geo`, `curve` and `terrain` natives.
--
--   local net = require("ops/net")
--   net.CLEAR                    roads this far apart in height cross without meeting
--   net.flat(p)                  {x, y, z} -> {x, z}
--   net.unused(base)             the first free `base-N`
--   net.path(id)                 a road's control points, or nil
--   net.blocks()                 ground the roads enclose: {corners, area_m2, y, roads}
--   net.paths()                  every road joining two intersections: {id, entity, points}
--   net.node_near(p, snap)       the nearest intersection within snap, or nil
--   net.add_node(base, p)        a new intersection `base-node-N` at p
--   net.split(id, snap)          cuts roads running through intersection `id`
--   net.cut(entity, points, t, id, snap)
--                                cuts one road at intersection `id`, `t` along it
--   net.hosts(entity)            the roads a ramp hangs off
--   net.rehost(old, pieces)      points ramps on road `old` to the nearest piece
--   net.crossing(a0, a1, b0, b1) fractions along two segments where they cross, or nil
--   net.along(points, from, toward, distance)
--                                the point that far along a path from its point
--                                nearest `from`, heading `toward`, or nil
--   net.draw(road)               adds a road through points; see below
--   net.fitting(points, most, spiral)
--                                the largest curve radius up to `most` that fits every bend
--   net.list(t)                  t, or nil when empty (Luau cannot tell [] from {})
local v = require("@std/vec")
local util = require("road/util")
local query = require("ops/query")

local M = {}

M.path, M.paths, M.blocks = query.path, query.paths, query.blocks

M.CLEAR = 3

local function flat(p)
	return { p[1], p[3] }
end
M.flat = flat

local function dist(a, b)
	return v.length(v.sub(a, b))
end

local function lerp3(a, b, t)
	return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t }
end
M.lerp3 = lerp3

function M.list(t)
	if t == nil or next(t) == nil then
		return nil
	end
	return t
end

-- A profile with its empty lists and maps left out (they read back as the
-- schema's defaults), since Luau cannot tell [] from {}.
function M.clean(profile)
	local out = {}
	for k, x in profile do
		out[k] = x
	end
	for _, k in { "props", "layers", "sweeps", "pits" } do
		out[k] = M.list(out[k])
	end
	return out
end

function M.fail(text)
	error(text, 0)
end

function M.unused(base)
	local n = 1
	while map.has(`{base}-{n}`) do
		n += 1
	end
	return `{base}-{n}`
end

function M.node_near(p, snap)
	local best, nearest = nil, nil
	for _, e in map.list("road_node") do
		local at = e.transform.translation
		local d = dist(flat(at), flat(p))
		if d <= snap and math.abs(at[2] - p[2]) < M.CLEAR and (nearest == nil or d < nearest) then
			best, nearest = e.id, d
		end
	end
	return best
end

function M.add_node(base, p)
	local id = M.unused(`{base}-node`)
	map.put({
		id = id,
		name = "Intersection",
		transform = { translation = { p[1], p[2], p[3] } },
		kind = { type = "road_node" },
	})
	return id
end

-- A deep copy. Empty tables are shared, not copied, so the host's empty
-- lists stay lists (Luau cannot tell [] from {}).
local function copy(t)
	if type(t) ~= "table" or next(t) == nil then
		return t
	end
	local out = {}
	for k, x in t do
		out[k] = copy(x)
	end
	return out
end
M.copy = copy

-- The largest curve radius (at most `most`) that fits a curve at every bend
-- between [x, y, z] points: each side's tangent runs, together, no longer
-- than it. `spiral` is the spiral length as a share of the radius.
function M.fitting(points, most, spiral)
	local function turn(i)
		if i <= 1 or i >= #points then
			return 0
		end
		local a = { points[i][1] - points[i - 1][1], points[i][3] - points[i - 1][3] }
		local b = { points[i + 1][1] - points[i][1], points[i + 1][3] - points[i][3] }
		local cos = (a[1] * b[1] + a[2] * b[2]) / math.max(math.sqrt((a[1] ^ 2 + a[2] ^ 2) * (b[1] ^ 2 + b[2] ^ 2)), 1e-6)
		local t = math.tan(math.acos(math.clamp(cos, -1, 1)) / 2)
		-- A spiral (a share of the radius) adds about half its length.
		return if t > 1e-3 then t + spiral / 2 else 0
	end
	local r = most
	for i = 1, #points - 1 do
		local need = turn(i) + turn(i + 1)
		if need > 1e-4 then
			local run = geo.length({ points[i][1], points[i][3] }, { points[i + 1][1], points[i + 1][3] })
			r = math.min(r, 0.7 * run / need)
		end
	end
	r = math.max(r, 4)
	-- Checked against the alignment itself.
	if r < most or #points > 2 then
		local plan = {}
		for i, p in points do
			plan[i] = { p[1], p[3] }
		end
		for _ = 1, 8 do
			local ok, a = pcall(curve.new, plan, r, spiral * r)
			if not ok or a.min_radius >= r * 0.99 or r <= 4 then
				break
			end
			r = math.max(a.min_radius * 0.97, 4)
		end
	end
	return r
end

-- Cuts `entity`, a road through `points`, in two at intersection `id`, which
-- lies `t` along it (segment plus fraction, from 0). Points within `snap` (or 0.4 of the
-- radius) of the intersection go, and a piece takes the radius that fits. The first piece keeps the road's ID; returns the
-- second's. Ramps hanging off the road move to the piece nearest them.
function M.cut(entity, points, t, id, snap)
	local at = map.get(id).transform.translation
	local cut = math.floor(t) -- the segment, counted from 0
	-- A bend nearer the new end than this has no room for its curve.
	local room = math.max(snap, (entity.kind.radius or 0) * 0.4)
	local function keep(p)
		return dist(flat(p), flat(at)) > room
	end
	local before, after = {}, {}
	for i = 2, cut + 1 do
		if keep(points[i]) then
			before[#before + 1] = points[i]
		end
	end
	for i = cut + 2, #points - 1 do
		if keep(points[i]) then
			after[#after + 1] = points[i]
		end
	end
	local first, second = copy(entity), copy(entity)
	second.id = M.unused(entity.id)
	first.kind.to = id
	first.kind.via = M.list(before)
	second.kind.from = id
	second.kind.via = M.list(after)
	-- A piece whose bends now sit nearer its ends takes the curve that fits.
	local radius = entity.kind.radius
	if radius and radius > 0 then
		local share = (entity.kind.spiral or 0) / radius
		for _, piece in { { first, points[1], before, at }, { second, at, after, points[#points] } } do
			local pts = { piece[2] }
			for _, p in piece[3] do
				pts[#pts + 1] = p
			end
			pts[#pts + 1] = piece[4]
			local fits = M.fitting(pts, radius, share)
			if fits < radius then
				piece[1].kind.radius = fits
				piece[1].kind.spiral = share * fits
			end
		end
	end
	map.put(first)
	map.put(second)
	M.rehost(entity.id, { first.id, second.id })
	return second.id
end

function M.split(id, snap)
	local at = map.get(id).transform.translation
	local through = {}
	for _, road in M.paths() do
		local kind = road.entity.kind
		local points = road.points
		local d, t, q = geo.nearest(points, flat(at))
		local ends = dist(flat(points[1]), flat(q)) <= snap or dist(flat(points[#points]), flat(q)) <= snap
		if kind.from ~= id and kind.to ~= id and d <= snap and not ends and math.abs(q[2] - at[2]) < M.CLEAR then
			through[#through + 1] = { entity = road.entity, points = points, t = t }
		end
	end
	for _, road in through do
		M.cut(road.entity, road.points, road.t, id, snap)
	end
end

-- The roads a ramp hangs off: the one it joins (`to`) and, for a ramp
-- between two roads, the one it leaves (`from`).
function M.hosts(entity)
	local k = entity.kind
	if not k.merge then
		return {}
	end
	local out = { k.to }
	if k.merge.leaves then
		out[2] = k.from
	end
	return out
end

-- Points ramps that name road `old` to whichever road in `pieces` lies
-- nearest where they meet it.
function M.rehost(old, pieces)
	local function nearest(p)
		local best, near = pieces[1], nil
		for _, id in pieces do
			local points = M.path(id)
			if points then
				local d = geo.nearest(points, { p[1], p[3] })
				if near == nil or d < near then
					best, near = id, d
				end
			end
		end
		return best
	end
	for _, e in map.list("road") do
		local k = e.kind
		if k.merge then
			local changed = false
			if k.to == old then
				k.to = nearest(k.merge.at)
				changed = true
			end
			if k.merge.leaves and k.from == old then
				k.from = nearest(k.merge.leaves)
				changed = true
			end
			if changed then
				map.put(e)
			end
		end
	end
end

function M.crossing(a0, a1, b0, b1)
	local r, s = v.sub(a1, a0), v.sub(b1, b0)
	local denom = v.cross(r, s)
	if math.abs(denom) < 1e-6 then
		return nil
	end
	local q = v.sub(b0, a0)
	local t, u = v.cross(q, s) / denom, v.cross(q, r) / denom
	if t >= 0 and t <= 1 and u >= 0 and u <= 1 then
		return t, u
	end
	return nil
end

-- Moves heights until no step is steeper than `limit`, sharing each excess
-- between its two ends so cut balances fill.
local function ease(points, limit, fixed)
	local last = #points
	local function held(i)
		return (i == 1 and fixed[1]) or (i == last and fixed[2])
	end
	for _ = 1, 2000 do
		local moved = false
		for i = 1, last - 1 do
			local rise = points[i + 1][2] - points[i][2]
			local run = dist(flat(points[i + 1]), flat(points[i]))
			local excess = math.abs(rise) - limit * run
			if not (excess <= 0.01 or (held(i) and held(i + 1))) then
				local share = 0.5
				if held(i) then
					share = 0
				elseif held(i + 1) then
					share = 1
				end
				local sign = if rise > 0 then 1 elseif rise < 0 then -1 else 0
				points[i][2] += excess * share * sign
				points[i + 1][2] -= excess * (1 - share) * sign
				moved = true
			end
		end
		if not moved then
			break
		end
	end
end

local function same(a, b)
	return a[1] == b[1] and a[2] == b[2] and a[3] == b[3]
end

-- Adds a road through `road.points`, meeting the roads and intersections it
-- crosses or ends on. `road` has id, points, profile (a full profile), radius,
-- spiral, furniture, snap, drape and max_grade (nil to follow the ground).
-- Its pieces are `id-N`, unless `first` names an ID for the first piece.
function M.draw(road)
	if #road.points < 2 then
		M.fail("a road needs at least two points")
	end
	if not road.first and (map.has(road.id) or map.has(`{road.id}-1`)) then
		M.fail(`\`{road.id}\` is already in use`)
	end
	local points = {}
	for i, p in road.points do
		points[i] = { p[1], p[2], p[3] }
	end
	if road.drape then
		for _, p in points do
			p[2] = terrain.ground(p[1], p[3]) or p[2]
		end
	end
	local snap = math.max(road.snap, 0.1)
	if road.max_grade then
		-- Ends already meeting something keep its height.
		local function held(p)
			if M.node_near(p, snap) then
				return true
			end
			for _, other in M.paths() do
				if geo.nearest(other.points, flat(p)) <= snap then
					return true
				end
			end
			return false
		end
		ease(points, road.max_grade * 0.95, { held(points[1]), held(points[#points]) })
	end
	local paths = M.paths()
	-- Stops along the new road: segment plus fraction (from 0), and the point.
	local stops = {}
	for _, i in { 1, #points } do
		local p = points[i]
		local onto, nearest = nil, nil
		for _, other in paths do
			local d, _, q = geo.nearest(other.points, flat(p))
			if d <= snap and math.abs(q[2] - p[2]) < M.CLEAR and (nearest == nil or d < nearest) then
				onto, nearest = q, d
			end
		end
		local node = M.node_near(p, snap)
		if node then
			local t = map.get(node).transform.translation
			p = { t[1], t[2], t[3] }
		elseif onto then
			p = onto
		end
		points[i] = p
		stops[#stops + 1] = { s = i - 1, p = p }
	end
	for _, other in paths do
		local o = other.points
		for i = 1, #points - 1 do
			local w0, w1 = points[i], points[i + 1]
			for j = 1, #o - 1 do
				local t, u = M.crossing(flat(w0), flat(w1), flat(o[j]), flat(o[j + 1]))
				if t then
					local mine = w0[2] + (w1[2] - w0[2]) * t
					local theirs = o[j][2] + (o[j + 1][2] - o[j][2]) * u
					if math.abs(mine - theirs) < M.CLEAR then
						stops[#stops + 1] = { s = i - 1 + t, p = lerp3(o[j], o[j + 1], u) }
					end
				end
			end
		end
	end
	-- Existing intersections the new road runs over.
	for _, e in map.list("road_node") do
		local p = e.transform.translation
		local d, t, q = geo.nearest(points, flat(p))
		if d <= snap and math.abs(q[2] - p[2]) < M.CLEAR then
			stops[#stops + 1] = { s = t, p = p }
		end
	end
	util.sort(stops, function(a, b)
		return a.s < b.s
	end)
	local ends = { stops[1].p, stops[#stops].p }
	local kept = {}
	for _, stop in stops do
		local ok = true
		for _, e in ends do
			if not (same(stop.p, e) or dist(flat(stop.p), flat(e)) > snap) then
				ok = false
			end
		end
		if ok then
			kept[#kept + 1] = stop
		end
	end
	stops = {}
	for _, stop in kept do
		local last = stops[#stops]
		if not (last and dist(flat(last.p), flat(stop.p)) <= snap) then
			stops[#stops + 1] = stop
		end
	end
	local ids = {}
	for n, stop in stops do
		local id = M.node_near(stop.p, snap) or M.add_node(road.id, stop.p)
		M.split(id, snap)
		ids[n] = id
	end
	local first = road.first
	-- As in M.cut: bends this near an end have no room, and each piece takes
	-- the curve that fits.
	local room = math.max(snap, (road.radius or 0) * 0.4)
	local share = if road.radius and road.radius > 0 then (road.spiral or 0) / road.radius else 0
	for n = 1, #stops - 1 do
		if ids[n] ~= ids[n + 1] then
			local from, to = stops[n].s, stops[n + 1].s
			local via = {}
			for i, p in points do
				local s = i - 1
				if s > from and s < to and dist(flat(p), flat(stops[n].p)) > room and dist(flat(p), flat(stops[n + 1].p)) > room then
					via[#via + 1] = p
				end
			end
			local radius, spiral = road.radius, road.spiral
			if radius and radius > 0 then
				local pts = { stops[n].p }
				for _, p in via do
					pts[#pts + 1] = p
				end
				pts[#pts + 1] = stops[n + 1].p
				local fits = M.fitting(pts, radius, share)
				if fits < radius then
					radius, spiral = fits, share * fits
				end
			end
			local piece = first or M.unused(road.id)
			first = nil
			map.put({
				id = piece,
				name = road.name or "Road",
				kind = {
					type = "road",
					from = ids[n],
					to = ids[n + 1],
					via = M.list(via),
					profile = M.clean(road.profile),
					radius = radius,
					spiral = spiral,
					furniture = M.list(road.furniture),
				},
			})
		end
	end
end

function M.along(points, from, toward, distance)
	local _, t, here = geo.nearest(points, from)
	local cut = math.floor(t)
	local ahead, behind = {}, {}
	for i = cut + 2, #points do
		ahead[#ahead + 1] = points[i]
	end
	for i = cut + 1, 1, -1 do
		behind[#behind + 1] = points[i]
	end
	local way = nil
	for _, candidate in { ahead, behind } do
		local first = candidate[1]
		if first and v.dot(v.sub(flat(first), from), toward) > 0 then
			way = candidate
			break
		end
	end
	if not way then
		return nil
	end
	local left = distance
	for _, next_ in way do
		local step = dist(flat(next_), flat(here))
		if step >= left then
			return lerp3(here, next_, left / math.max(step, 1e-6))
		end
		left -= step
		here = next_
	end
	return nil
end

return M
