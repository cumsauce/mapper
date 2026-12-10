-- Polylines along a shore, for a waterfront's quay and promenade.
--
--   local shore = require("lot/shore")
--   shore.simplify(points, tolerance) -> points
--       Douglas-Peucker, kept apart where a point's [3] flag changes
--   shore.offset(points, by) -> points
--       a polyline (water on its right) moved `by` meters to its left, every
--       point of it `by` from the line: round at convex bends, trimmed where
--       the offsets of a concave bend cross
--   shore.within(points, ring) -> points?
--       the longest part of a polyline, its ends carried on 20 m, inside
--       the ring: its ends lie on the ring's outline
local v = require("vec")

local M = {}

-- Meters kept between the quay and the water, and the most stations.

local function douglas(points, first, last, tolerance, keep)
	local a, b = points[first], points[last]
	local ab = v.sub(b, a)
	local long = math.max(v.length(ab), 1e-9)
	local worst, at = 0, nil
	for i = first + 1, last - 1 do
		local d = math.abs(v.cross(ab, v.sub(points[i], a))) / long
		if d > worst then
			worst, at = d, i
		end
	end
	if at and worst > tolerance then
		douglas(points, first, at, tolerance, keep)
		douglas(points, at, last, tolerance, keep)
	else
		keep[first], keep[last] = true, true
	end
end

function M.simplify(edge, tolerance)
	local out = {}
	local i = 1
	while i <= #edge do
		local j = i
		while j < #edge and edge[j + 1][3] == edge[i][3] do
			j += 1
		end
		local keep = {}
		douglas(edge, i, j, tolerance, keep)
		for k = i, j do
			if keep[k] or k == i or k == j then
				out[#out + 1] = edge[k]
			end
		end
		i = j + 1
	end
	return out
end

-- A polyline with its first and last sides carried on `by` meters.
local function extended(points, by)
	local n = #points
	local out = table.clone(points)
	local d0 = v.unit(v.sub(points[1], points[2]))
	local d1 = v.unit(v.sub(points[n], points[n - 1]))
	out[1] = v.add(points[1], v.scale(d0, by))
	out[n] = v.add(points[n], v.scale(d1, by))
	return out
end

function M.within(points, ring)
	if #points < 2 then
		return nil
	end
	local line = extended(points, 20)
	-- Pieces of each side between its crossings of the ring, kept inside.
	local runs, run = {}, nil
	for i = 1, #line - 1 do
		local a, b = line[i], line[i + 1]
		local d = v.sub(b, a)
		local ts = { 0, 1 }
		for k = 1, #ring do
			local p, q = ring[k], ring[k % #ring + 1]
			local e = v.sub(q, p)
			local denom = v.cross(d, e)
			if math.abs(denom) > 1e-12 then
				local w = v.sub(p, a)
				local t, u = v.cross(w, e) / denom, v.cross(w, d) / denom
				if t > 0 and t < 1 and u >= 0 and u <= 1 then
					ts[#ts + 1] = t
				end
			end
		end
		table.sort(ts)
		for k = 1, #ts - 1 do
			local p = v.add(a, v.scale(d, ts[k]))
			local q = v.add(a, v.scale(d, ts[k + 1]))
			if v.length(v.sub(q, p)) > 1e-6 then
				if geo.inside(v.scale(v.add(p, q), 0.5), ring) then
					if run == nil then
						run = { p }
						runs[#runs + 1] = run
					end
					run[#run + 1] = q
				else
					run = nil
				end
			end
		end
	end
	local best, most = nil, 0
	for _, r in runs do
		local long = 0
		for i = 1, #r - 1 do
			long += v.length(v.sub(r[i + 1], r[i]))
		end
		if long > most then
			best, most = r, long
		end
	end
	return best
end

-- Where segments a-b and c-d cross: the point and its fraction along a-b.
local function crossing(a, b, c, d)
	local r, q = v.sub(b, a), v.sub(d, c)
	local denom = v.cross(r, q)
	if math.abs(denom) < 1e-12 then
		return nil
	end
	local w = v.sub(c, a)
	local t, u = v.cross(w, q) / denom, v.cross(w, r) / denom
	if t > 1e-9 and t < 1 - 1e-9 and u > 1e-9 and u < 1 - 1e-9 then
		return v.add(a, v.scale(r, t))
	end
	return nil
end

-- Degrees between the points of a round join.
local ROUND = 15

function M.offset(points, by)
	local n = #points
	if n < 2 or by == 0 then
		return table.clone(points)
	end
	local dirs, lefts = {}, {}
	for i = 1, n - 1 do
		dirs[i] = v.unit(v.sub(points[i + 1], points[i]))
		lefts[i] = v.scale(v.right(dirs[i]), -by)
	end
	local raw = { v.add(points[1], lefts[1]) }
	for i = 1, n - 2 do
		local p = points[i + 1]
		raw[#raw + 1] = v.add(p, lefts[i])
		-- Turning toward the water: the left side is the outside, so go
		-- round the corner; else the two offsets cross and are trimmed below.
		local turn = v.cross(dirs[i], dirs[i + 1])
		if turn > 1e-6 then
			local a0 = math.atan2(lefts[i][2], lefts[i][1])
			local a1 = math.atan2(lefts[i + 1][2], lefts[i + 1][1])
			local sweep = (a1 - a0) % (2 * math.pi)
			if sweep > math.pi then
				sweep -= 2 * math.pi
			end
			local steps = math.ceil(math.abs(math.deg(sweep)) / ROUND)
			local r = math.abs(by)
			for k = 1, steps - 1 do
				local a = a0 + sweep * k / steps
				raw[#raw + 1] = v.add(p, { math.cos(a) * r, math.sin(a) * r })
			end
		end
		raw[#raw + 1] = v.add(p, lefts[i + 1])
	end
	raw[#raw + 1] = v.add(points[n], lefts[n - 1])
	-- Cut out every loop: where a side crosses a later one, skip between.
	local cuts = 0
	local changed = true
	while changed and cuts < 200 do
		changed = false
		for i = 1, #raw - 3 do
			for j = #raw - 1, i + 2, -1 do
				local x = crossing(raw[i], raw[i + 1], raw[j], raw[j + 1])
				if x then
					local kept = {}
					for k = 1, i do
						kept[#kept + 1] = raw[k]
					end
					kept[#kept + 1] = x
					for k = j + 1, #raw do
						kept[#kept + 1] = raw[k]
					end
					raw = kept
					changed = true
					cuts += 1
					break
				end
			end
			if changed then
				break
			end
		end
	end
	local out = {}
	for _, p in raw do
		local last = out[#out]
		if last == nil or v.length(v.sub(p, last)) > 1e-4 then
			out[#out + 1] = p
		end
	end
	return out
end

return M
