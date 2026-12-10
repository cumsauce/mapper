-- The water's edge across a block, for a waterfront's quay. Points are taken
-- in a frame of two axes: `x` along `across` (square to the way to the
-- water) and `y` along `dir` (toward the water). The edge is a polyline with
-- one y for each x, so a ring can be cut by it like by a straight line.
--
--   local shore = require("lot/shore")
--   shore.edge(ring, dir, wet, keep, least) -> {{x, y, wet}}
--       the land's edge at stations across the ring, x falling (so the
--       water lies to the right running along it): 1.5 m short of the
--       water, or the ring's far side where the water does not reach in
--       (wet = false); never less than `least` past the ring's near side
--   shore.simplify(edge, tolerance) -> edge   Douglas-Peucker, per wet run
--   shore.clip(ring, dir, edge, offset, keep_above) -> ring
--       the part of the ring below the edge moved `offset` along y (or above)
--   shore.plan(dir, q) -> [x, z]               a frame point back on the plan
--   shore.runs(dir, edge) -> {{plan points}}   the wet runs, as plan polylines
local v = require("vec")

local M = {}

-- Meters kept between the quay and the water, and the most stations.
local SHORT, MOST = 1.5, 90

local function frame(dir, p)
	return { v.dot(p, v.right(dir)), v.dot(p, dir) }
end

function M.plan(dir, q)
	return v.add(v.scale(v.right(dir), q[1]), v.scale(dir, q[2]))
end

-- Where the line x = const crosses the ring: lowest and highest y, or nil.
local function span(pts, x)
	local low, high = nil, nil
	for i = 1, #pts do
		local a, b = pts[i], pts[i % #pts + 1]
		if (a[1] <= x and b[1] >= x) or (b[1] <= x and a[1] >= x) then
			local y
			if math.abs(b[1] - a[1]) < 1e-9 then
				y = { a[2], b[2] }
			else
				local t = (x - a[1]) / (b[1] - a[1])
				y = { a[2] + (b[2] - a[2]) * t }
			end
			for _, h in y do
				low = if low == nil then h else math.min(low, h)
				high = if high == nil then h else math.max(high, h)
			end
		end
	end
	return low, high
end

-- `wet(p)` tells whether a plan point is in the water; `keep` is how far
-- past the ring to look.
function M.edge(ring, dir, wet, keep, least)
	local pts = {}
	local x0, x1 = math.huge, -math.huge
	for i, p in ring do
		pts[i] = frame(dir, p)
		x0 = math.min(x0, pts[i][1])
		x1 = math.max(x1, pts[i][1])
	end
	local width = x1 - x0
	local count = math.clamp(math.ceil(width / 2), 2, MOST)
	local out = {}
	for k = 0, count do
		-- A hair inside the ring's ends, where the side has some length.
		local x = x1 - 0.05 - (width - 0.1) * k / count
		local low, high = span(pts, x)
		-- A sliver past a slanting corner says nothing about the water.
		if low and high - low >= least then
			local y, found = low, nil
			while y <= high + keep do
				if wet(M.plan(dir, { x, y })) then
					found = y
					break
				end
				y += 1
			end
			local edge, reaches = high, false
			if found then
				-- Narrow down to 5 cm between the last dry and the first wet.
				local dry = found - 1
				if dry >= low and not wet(M.plan(dir, { x, dry })) then
					local hit = found
					while hit - dry > 0.05 do
						local mid = (dry + hit) / 2
						if wet(M.plan(dir, { x, mid })) then
							hit = mid
						else
							dry = mid
						end
					end
					found = hit
				end
				if found - SHORT < high - 0.5 then
					edge, reaches = found - SHORT, true
				end
			end
			edge = math.max(edge, low + least)
			out[#out + 1] = { x, edge, reaches }
		end
	end
	return out
end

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

-- The edge's y at x (constant past its ends), moved by offset.
local function height(edge, x, offset)
	local n = #edge
	if x >= edge[1][1] then
		return edge[1][2] + offset
	end
	if x <= edge[n][1] then
		return edge[n][2] + offset
	end
	for i = 1, n - 1 do
		local a, b = edge[i], edge[i + 1]
		if x <= a[1] and x >= b[1] then
			local t = if a[1] - b[1] > 1e-9 then (a[1] - x) / (a[1] - b[1]) else 0
			return a[2] + (b[2] - a[2]) * t + offset
		end
	end
	return edge[n][2] + offset
end

function M.clip(ring, dir, edge, offset, keep_above)
	if #edge == 0 then
		return {}
	end
	local pts = {}
	for i, p in ring do
		pts[i] = frame(dir, p)
	end
	local function side(q)
		local d = q[2] - height(edge, q[1], offset)
		return if keep_above then d else -d
	end
	-- Start at a kept corner so every exit is followed by an entry.
	local first = nil
	for i, q in pts do
		if side(q) >= 0 then
			first = i
			break
		end
	end
	if first == nil then
		return {}
	end
	local n = #pts
	local out = {}
	local left = nil -- the x where the ring last left the kept side
	-- Back on the kept side at x: follow the edge from where the ring left.
	local function enter(x)
		local between = {}
		for _, e in edge do
			if (e[1] - left) * (e[1] - x) < 0 then
				between[#between + 1] = { e[1], e[2] + offset }
			end
		end
		table.sort(between, function(a, b)
			return math.abs(a[1] - left) < math.abs(b[1] - left)
		end)
		for _, q in between do
			out[#out + 1] = q
		end
	end
	for k = 0, n - 1 do
		local a = pts[(first - 1 + k) % n + 1]
		local b = pts[(first + k) % n + 1]
		-- Split the side where the edge bends, so it is straight on each piece.
		local cuts = { 0, 1 }
		if math.abs(b[1] - a[1]) > 1e-9 then
			for _, e in edge do
				local t = (e[1] - a[1]) / (b[1] - a[1])
				if t > 0 and t < 1 then
					cuts[#cuts + 1] = t
				end
			end
		end
		table.sort(cuts)
		for c = 1, #cuts - 1 do
			local p = { a[1] + (b[1] - a[1]) * cuts[c], a[2] + (b[2] - a[2]) * cuts[c] }
			local q = { a[1] + (b[1] - a[1]) * cuts[c + 1], a[2] + (b[2] - a[2]) * cuts[c + 1] }
			local dp, dq = side(p), side(q)
			if dp >= 0 then
				out[#out + 1] = p
			end
			if (dp >= 0) ~= (dq >= 0) then
				local t = dp / (dp - dq)
				local cross = { p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t }
				if dp >= 0 then
					out[#out + 1] = cross
					left = cross[1]
				else
					if left ~= nil then
						enter(cross[1])
					end
					out[#out + 1] = cross
					left = nil
				end
			end
		end
	end
	local plan = {}
	for _, q in out do
		local p = M.plan(dir, q)
		local last = plan[#plan]
		if last == nil or v.length(v.sub(p, last)) > 1e-4 then
			plan[#plan + 1] = p
		end
	end
	if #plan > 1 and v.length(v.sub(plan[1], plan[#plan])) <= 1e-4 then
		plan[#plan] = nil
	end
	return plan
end

function M.runs(dir, edge)
	local out, run = {}, nil
	for _, e in edge do
		if e[3] then
			run = run or {}
			run[#run + 1] = M.plan(dir, { e[1], e[2] })
		else
			if run and #run >= 2 then
				out[#out + 1] = run
			end
			run = nil
		end
	end
	if run and #run >= 2 then
		out[#out + 1] = run
	end
	return out
end

return M
