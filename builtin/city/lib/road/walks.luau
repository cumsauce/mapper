-- Where people walk on the road network, as `walks` segments (see
-- docs/cities.md, "Game data"): sidewalk centre lines along each road side,
-- crosswalks at intersections, the sidewalk round each corner joining them,
-- footpaths and pedestrian streets along their axis, the ways across
-- rails at level crossings, across a dead end's road end and from a ramp's
-- sidewalks to its host's. Sidewalks follow the kerb's push round slip
-- lanes. Segments meet at shared endpoints.
--
--   local walks = require("road/walks")
--   walks.walks(net) -> {{a, b, width, kind, owner, signal?}}
--   walks.CROSS_AT                  crosswalk middle, meters into a road from its end
--   walks.crosswalk(net, road) -> {head?: s, tail?: s}   where its crosswalks lie
--   walks.line(road, side) -> offset, up    a sidewalk's centre line (side -1 or 1)
--   walks.mouths(net) -> by road index, where a ramp with sidewalks meets its
--                        host and where its inner sidewalk stops
local vec = require("vec")
local util = require("road/util")
local ax = require("road/axis")
local pgeo = require("road/profile_geo")
local network = require("road/network")
local place = require("road/place")

local add, sub, scale, right, length = vec.add, vec.sub, vec.scale, vec.right, vec.length
local PI, TAU = util.PI, util.TAU

local M = {}

-- The crosswalk runs from 0.8 m to 3.8 m into the road (road/surface).
M.CROSS_AT = 0.8 + 1.5
M.CROSS_WIDE = 3
local STOP = network.STOP

local function d3(a, b)
	local x, y, z = b[1] - a[1], b[2] - a[2], b[3] - a[3]
	return math.sqrt(x * x + y * y + z * z)
end

local function lerp3(a, b, t)
	return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t }
end

function M.line(road, side)
	local p = road.profile
	return side * (pgeo.width(p) / 2 + p.sidewalk / 2), p.curb_height
end

-- Where a road's crosswalks lie (stations along it), if it has them.
function M.crosswalk(net, road)
	local p = road.profile
	local out = {}
	if p.traffic == false or p.sidewalk <= 0 or road.slip then
		return out
	end
	local from, to = road.setback[1], road.axis.length - road.setback[2]
	if to - from < STOP * 2 then
		return out
	end
	local ends = network.ends(net, road)
	if ends[1] == "stop" or ends[1] == "yield" then
		out.head = from + M.CROSS_AT
	end
	if ends[2] == "stop" or ends[2] == "yield" then
		out.tail = to - M.CROSS_AT
	end
	return out
end

-- Where a leg's walk ends at its intersection, on the leg's side `k` (1 is
-- right of leg.d, which points away from the node): {p, width} or nil.
local function leg_end(net, leg, k)
	local road = net.roads[leg.road]
	local p = road.profile
	local s = if leg.e == 0 then road.setback[1] else road.axis.length - road.setback[2]
	local x = ax.sample(road.axis, s)
	if p.traffic == false then
		return { ax.point(x, 0, 0), pgeo.width(p) + 2 * p.sidewalk }
	end
	if p.sidewalk <= 0 or p.rail then
		return nil
	end
	local sgn = if leg.e == 0 then 1 else -1
	local offset, up = M.line(road, k * sgn)
	return { ax.point(x, offset, up), p.sidewalk }
end

-- How far `q` (V3) lies out from the host's axis on the slip's side.
-- Also the station along the host.
local function across(host, slip, q)
	local target = { q[1], q[3] }
	local s = slip.s
	for _ = 1, 6 do
		local x = ax.sample(host.axis, s)
		s = util.clamp(x.s + vec.dot(sub(target, x.p), x.d), 0, host.axis.length)
	end
	local x = ax.sample(host.axis, s)
	return vec.dot(sub(target, x.p), right(x.d)) * slip.side, s
end

-- Whether the straight walk from a to b (V3) keeps off the ramp's
-- carriageway and off the host's and its slip lane's.
local function clear(net, road, slip, a, b)
	local host = net.roads[slip.host]
	local half = pgeo.width(host.profile) / 2
	local opening = nil
	for _, o in network.openings(net, slip.host) do
		if o.slip == slip then
			opening = o
		end
	end
	local ramp_half = pgeo.width(road.profile) / 2 - 0.05
	local st = road.axis.stations
	for k = 0, 20 do
		local t = k / 20
		local q = { a[1] + (b[1] - a[1]) * t, a[3] + (b[3] - a[3]) * t }
		local out, s = across(host, slip, { q[1], 0, q[2] })
		local push = if opening then place.shift(opening, s) else 0
		if out > -half and out < half + push - 0.05 then
			return false
		end
		for j = 1, #st - 1 do
			local p0, p1 = st[j].p, st[j + 1].p
			local ab = sub(p1, p0)
			local u = util.clamp(vec.dot(sub(q, p0), ab) / math.max(vec.dot(ab, ab), 1e-9), 0, 1)
			if length(sub(q, add(p0, scale(ab, u)))) < ramp_half then
				return false
			end
		end
	end
	return true
end

-- Where each ramp with sidewalks meets its host: by road index, a list of
-- {slip, s (the ramp's end), at_end (the slip is at its `to` end), inner
-- (the side whose sidewalk lies nearer the host), cut (where the inner
-- sidewalk, going back from the end, first lies clear of the host's paving
-- and sidewalk; nil if nowhere)}.
function M.mouths(net)
	local out = {}
	for index, road in net.roads do
		local p = road.profile
		if p.sidewalk <= 0 or p.traffic == false then
			continue
		end
		local from, to = road.setback[1], road.axis.length - road.setback[2]
		if to - from < 0.05 then
			continue
		end
		for _, item in { { road.slip or false, to, true }, { road.branch or false, from, false } } do
			local slip, s, at_end = item[1], item[2], item[3]
			if not slip then
				continue
			end
			local host = net.roads[slip.host]
			local reach = pgeo.width(host.profile) / 2 + host.profile.sidewalk
			local function sidewalk_at(k, at)
				local offset, up = M.line(road, k)
				return ax.point(ax.sample(road.axis, at), offset, up)
			end
			local inner = if across(host, slip, sidewalk_at(-1, s)) < across(host, slip, sidewalk_at(1, s)) then -1 else 1
			local back = if at_end then -1 else 1
			local cut = nil
			local t = s
			while t >= from and t <= to do
				if across(host, slip, sidewalk_at(inner, t)) >= reach + 0.05 then
					cut = t
					break
				end
				t += back * 0.5
			end
			out[index] = out[index] or {}
			table.insert(out[index], { slip = slip, s = s, at_end = at_end, inner = inner, cut = cut })
		end
	end
	return out
end

-- Where a ramp's paving reaches the host's sidewalk walk line: the host
-- stations {a, b} over which any point across the ramp (its kerb lines and
-- between) lies on or inside the line, which a slip lane pushes out; with
-- half a meter's margin. The walk stops at a and goes on at b, so neither
-- end lies on the ramp. nil when the ramp is not found or never reaches it.
function M.edge_gap(net, index, o)
	local host = net.roads[index]
	local slip = o.slip
	local ramp = nil
	for _, r in net.roads do
		if r.slip == slip or r.branch == slip then
			ramp = r
		end
	end
	if not ramp then
		return nil
	end
	local half = pgeo.width(host.profile) / 2
	local line = half + host.profile.sidewalk / 2
	local wide = pgeo.width(ramp.profile) / 2
	local anchor = ax.sample(host.axis, slip.s).p
	local a0, a1 = ramp.setback[1], ramp.axis.length - ramp.setback[2]
	local steps = math.max(math.ceil((a1 - a0) / 0.5), 1)
	local lo, hi = nil, nil
	for k = 0, steps do
		local x = ax.sample(ramp.axis, a0 + (a1 - a0) * k / steps)
		if length(sub(x.p, anchor)) > 150 then
			continue
		end
		for _, f in { -1, -0.5, 0, 0.5, 1 } do
			local q = ax.point(x, f * wide, 0)
			local out, sh = across(host, slip, q)
			local hx = ax.sample(host.axis, sh)
			if math.abs(hx.y - q[2]) < 3 and out > -half and out < line + place.shift(o, sh) + 0.05 then
				lo = if lo == nil then sh else math.min(lo, sh)
				hi = if hi == nil then sh else math.max(hi, sh)
			end
		end
	end
	if lo == nil then
		return nil
	end
	return { lo - 0.5, hi + 0.5 }
end

function M.walks(net)
	local out = {}
	local seen = {}
	local function key(p)
		return string.format("%.2f,%.2f,%.2f", p[1], p[2], p[3])
	end
	local function seg(a, b, wide, kind, owner, signal)
		if d3(a, b) < 0.01 then
			return
		end
		-- The same piece twice (two footpaths meeting) once.
		local ka, kb = key(a), key(b)
		local k = if ka < kb then `{ka}|{kb}` else `{kb}|{ka}`
		if seen[k] then
			return
		end
		seen[k] = true
		table.insert(out, { a = a, b = b, width = wide, kind = kind, owner = owner, signal = signal })
	end
	local function chain(points, wide, kind, owner)
		for i = 1, #points - 1 do
			seg(points[i], points[i + 1], wide, kind, owner)
		end
	end
	-- Each road's sidewalk points by side, for ramps to join.
	local verts = {}
	local mouths = M.mouths(net)
	-- Along each road.
	for index, road in net.roads do
		verts[index] = { [-1] = {}, [1] = {} }
		local p = road.profile
		local from, to = road.setback[1], road.axis.length - road.setback[2]
		if to - from < 0.05 then
			continue
		end
		if p.traffic == false then
			local pts = {}
			for _, x in ax.span(road.axis, from, to) do
				table.insert(pts, ax.point(x, 0, 0))
			end
			chain(pts, pgeo.width(p) + 2 * p.sidewalk, "footpath", road.id)
			continue
		end
		if p.sidewalk <= 0 then
			continue
		end
		local cw = M.crosswalk(net, road)
		local openings = network.openings(net, index)
		for _, side in { -1, 1 } do
			local offset, up = M.line(road, side)
			-- Ramps' ways in cut the sidewalk; a crossing spans each cut.
			local gaps = {}
			for _, o in openings do
				if o.slip.side == side and o.gap then
					local g = M.edge_gap(net, index, o) or o.gap
					table.insert(gaps, { math.max(g[1], from), math.min(g[2], to) })
				end
			end
			table.sort(gaps, function(a, b)
				return a[1] < b[1]
			end)
			-- A ramp's inner sidewalk stops where it enters the host's paving.
			local lo, hi = from, to
			for _, m in mouths[index] or {} do
				if m.inner == side and m.cut then
					if m.at_end then
						hi = math.min(hi, m.cut)
					else
						lo = math.max(lo, m.cut)
					end
				end
			end
			if hi - lo < 0.05 then
				continue
			end
			local cuts = { lo }
			if cw.head and cw.head < to then
				table.insert(cuts, cw.head)
			end
			if cw.tail and cw.tail > from and cw.tail > (cw.head or from) then
				table.insert(cuts, cw.tail)
			end
			table.insert(cuts, hi)
			-- Round a slip lane the sidewalk is pushed out as the kerb is
			-- (road/cross): the station moved out by the push.
			local joining = {}
			for _, o in openings do
				if o.slip.side == side then
					table.insert(joining, o)
				end
			end
			local function pushed(x)
				local push = 0
				for _, o in joining do
					push = math.max(push, place.shift(o, x.s))
				end
				if push > 0 then
					local r = right(x.d)
					x.p = { x.p[1] + r[1] * side * push, x.p[2] + r[2] * side * push }
				end
				return ax.point(x, offset, up)
			end
			local function point_at(s)
				return pushed(ax.sample(road.axis, s))
			end
			-- Stations along [a, b]: every 3 m where a slip lane pushes.
			local function line_of(a, b)
				local slipping = false
				for _, o in joining do
					local sp = place.span(o.slip)
					if sp[2] > a and sp[1] < b then
						slipping = true
					end
				end
				local pts = {}
				if slipping then
					local steps = math.max(math.ceil((b - a) / 3), 1)
					for k = 0, steps do
						table.insert(pts, point_at(a + (b - a) * k / steps))
					end
				else
					for _, x in ax.span(road.axis, a, b) do
						table.insert(pts, pushed(x))
					end
				end
				return pts
			end
			for i = 1, #cuts - 1 do
				local a, b = cuts[i], cuts[i + 1]
				-- The pieces of [a, b] outside every gap.
				local start = a
				local pieces = {}
				for _, g in gaps do
					if g[2] <= start or g[1] >= b then
						continue
					end
					if g[1] - start > 0.05 then
						table.insert(pieces, { start, g[1] })
					end
					seg(point_at(math.max(g[1], start)), point_at(math.min(g[2], b)), p.sidewalk, "crossing", road.id)
					start = math.max(start, g[2])
				end
				if b - start > 0.05 then
					table.insert(pieces, { start, b })
				end
				for _, piece in pieces do
					local pts = line_of(piece[1], piece[2])
					for _, q in pts do
						table.insert(verts[index][side], q)
					end
					chain(pts, p.sidewalk, "sidewalk", road.id)
				end
			end
		end
		-- The crosswalks, between the sidewalks' centre lines.
		for e, s in { cw.head or false, cw.tail or false } do
			if not s then
				continue
			end
			local x = ax.sample(road.axis, s)
			local node = net.nodes[if e == 1 then road.from else road.to]
			local signal = if node and node.control == "signals" then node.id else nil
			local l, up = M.line(road, -1)
			local r = M.line(road, 1)
			seg(ax.point(x, l, up), ax.point(x, r, up), M.CROSS_WIDE, "crossing", road.id, signal)
		end
	end
	-- A ramp's sidewalks run on to the host road's sidewalk: the outer one
	-- from its end, beside the slip lane's pushed kerb; the inner one from
	-- where it meets the host's paving, before the ramp's carriageway
	-- reaches the host's sidewalk. Each joins the host's nearest sidewalk
	-- point on that side (within 30 m), so no join crosses the ramp's or
	-- the slip lane's paving.
	for index, list in mouths do
		local road = net.roads[index]
		local p = road.profile
		for _, m in list do
			for _, side in { -1, 1 } do
				local offset, up = M.line(road, side)
				local s = if side == m.inner and m.cut then m.cut else m.s
				local q = ax.point(ax.sample(road.axis, s), offset, up)
				-- The nearest host sidewalk point reached without crossing
				-- paving; else the nearest.
				local near = {}
				for _, v in verts[m.slip.host][m.slip.side] do
					local d = d3(q, v)
					if d < 30 then
						table.insert(near, { v, d })
					end
				end
				table.sort(near, function(x, y)
					return x[2] < y[2]
				end)
				local best = near[1] and near[1][1]
				for _, item in near do
					if clear(net, road, m.slip, q, item[1]) then
						best = item[1]
						break
					end
				end
				if best then
					seg(q, best, p.sidewalk, "sidewalk", road.id)
				end
			end
		end
	end
	-- Round each intersection's corners.
	for _, id in net.order do
		local node = net.nodes[id]
		local n = #node.legs
		local c = node.p
		local function arc(a, b, radius, sweep, wide)
			-- From a round to b at `radius` about the node, turning `sweep`
			-- (angles rising), the ends easing in from their own distance.
			local angle_a = math.atan2(a[3] - c[2], a[1] - c[1])
			local ra = length(sub({ a[1], a[3] }, c))
			local rb = length(sub({ b[1], b[3] }, c))
			local steps = math.max(math.ceil(sweep / 0.2), 2)
			local pts = { a }
			for k = 1, steps - 1 do
				local t = k / steps
				local w = math.sin(PI * t)
				local r = (1 - w) * (ra + (rb - ra) * t) + w * radius
				local ang = angle_a + sweep * t
				table.insert(pts, { c[1] + math.cos(ang) * r, a[2] + (b[2] - a[2]) * t, c[2] + math.sin(ang) * r })
			end
			table.insert(pts, b)
			chain(pts, wide, "sidewalk", id)
		end
		local function angle_of(p)
			return math.atan2(p[3] - c[2], p[1] - c[1])
		end
		if n == 1 then
			local leg = node.legs[1]
			if node.control == "turnaround" and node.bulb > leg.half + 0.5 then
				local a, b = leg_end(net, leg, 1), leg_end(net, leg, -1)
				if a and b and net.roads[leg.road].profile.traffic ~= false then
					local sweep = util.rem(angle_of(b[1]) - angle_of(a[1]), TAU)
					arc(a[1], b[1], node.bulb + leg.sidewalk / 2, sweep, a[2])
				end
			else
				-- A dead end: across the road's end between its sidewalks.
				local a, b = leg_end(net, leg, 1), leg_end(net, leg, -1)
				if a and b then
					seg(a[1], b[1], math.min(a[2], b[2]), "crossing", id)
				end
			end
			continue
		end
		if n < 2 then
			continue
		end
		local signal = if node.control == "signals" then id else nil
		if node.level_crossing then
			-- Over the rails, between road legs that face each other.
			for i = 1, n do
				for j = i + 1, n do
					local a, b = node.legs[i], node.legs[j]
					if a.rail or b.rail or vec.dot(a.d, b.d) > -0.7 then
						continue
					end
					for _, k in { -1, 1 } do
						local pa, pb = leg_end(net, a, k), leg_end(net, b, -k)
						if pa and pb then
							seg(pa[1], pb[1], math.min(pa[2], pb[2]), "crossing", id, signal)
						end
					end
				end
			end
		end
		for i = 1, n do
			local a, b = node.legs[i], node.legs[i % n + 1]
			local pa, pb = leg_end(net, a, 1), leg_end(net, b, -1)
			if not pa or not pb then
				continue
			end
			local wide = math.min(pa[2], pb[2])
			local theta = util.between(a.d, b.d)
			if node.control == "roundabout" and node.ring > 0 then
				local sweep = util.rem(angle_of(pb[1]) - angle_of(pa[1]), TAU)
				arc(pa[1], pb[1], node.ring + math.max(a.sidewalk, b.sidewalk) / 2, sweep, wide)
				continue
			end
			local bent = (theta >= 0.2 and theta < PI - 0.05) or (theta > PI + 0.05 and theta <= TAU - 0.2)
			if not bent then
				seg(pa[1], pb[1], wide, "sidewalk", id)
				continue
			end
			-- A curve through where the two centre lines meet.
			local wa = length(sub({ pa[1][1], pa[1][3] }, add(c, scale(a.d, vec.dot(sub({ pa[1][1], pa[1][3] }, c), a.d)))))
			local wb = length(sub({ pb[1][1], pb[1][3] }, add(c, scale(b.d, vec.dot(sub({ pb[1][1], pb[1][3] }, c), b.d)))))
			local m = util.meet(theta, wa, wb)
			local corner = add(add(c, scale(a.d, m[1])), scale(right(a.d), wa))
			local mid = { corner[1], (pa[1][2] + pb[1][2]) / 2, corner[2] }
			local pts = {}
			for k = 0, 6 do
				local t = k / 6
				if k == 0 then
					table.insert(pts, pa[1])
				elseif k == 6 then
					table.insert(pts, pb[1])
				else
					table.insert(pts, lerp3(lerp3(pa[1], mid, t), lerp3(mid, pb[1], t), t))
				end
			end
			chain(pts, wide, "sidewalk", id)
		end
	end
	return out
end

return M
