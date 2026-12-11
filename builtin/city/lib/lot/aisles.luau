-- The aisles of a surface car park, as walks (kind "aisle") on the plan: one
-- down the middle of each aisle between bay rows, and one across the lot at
-- its middle joining them, each running to the lot's edge (its streets).
-- Cut where a quad of `blocked` (a car park building) stands, and joined to
-- each point of `doors` (a building's entry) by a short aisle. Each segment
-- of `fronts` (a building's front, 1.5 m out, where its doors' walks end) is
-- an aisle too, split at the doors on it. Segments meet
-- exactly where they cross. The rows are laid out as lot.luau paints them.
--
--   local aisles = require("lot/aisles")
--   aisles.BAY, aisles.DEEP, aisles.ROWS   bay width and depth, the repeat of
--                                           two rows and an aisle
--   aisles.frame(ring) -> along, into, origin   the lot's grain (longest side)
--   aisles.walks(ring, blocked, doors, fronts) -> {Walk}?   plan points, nil if none
local v = require("@std/vec")

local M = {}

M.BAY, M.DEEP, M.ROWS = 2.6, 5, 16
local WIDTH = 6

function M.frame(ring)
	local n = #ring
	local long = geo.longest(ring)
	local along = v.unit(v.sub(ring[long % n + 1], ring[long]))
	local sign = if geo.area(ring) < 0 then -1 else 1
	return along, v.scale(v.right(along), sign), ring[long]
end

-- Where the line p0 + t * d (t from 0 to 1) is inside the polygon `poly`:
-- sorted {t0, t1} intervals.
local function inside_spans(poly, p0, d)
	local ts = {}
	local n = #poly
	for i = 1, n do
		local a, b = poly[i], poly[i % n + 1]
		local e = v.sub(b, a)
		local denom = v.cross(d, e)
		if math.abs(denom) > 1e-12 then
			local q = v.sub(a, p0)
			local t, u = v.cross(q, e) / denom, v.cross(q, d) / denom
			if u >= 0 and u < 1 then
				ts[#ts + 1] = t
			end
		end
	end
	table.sort(ts)
	local out = {}
	for i = 1, #ts - 1, 2 do
		out[#out + 1] = { ts[i], ts[i + 1] }
	end
	return out
end

-- Intervals `spans` less the intervals `cut`.
local function subtract(spans, cut)
	local out = spans
	for _, c in cut do
		local next_ = {}
		for _, s in out do
			if c[2] <= s[1] or c[1] >= s[2] then
				next_[#next_ + 1] = s
			else
				if c[1] > s[1] then
					next_[#next_ + 1] = { s[1], c[1] }
				end
				if c[2] < s[2] then
					next_[#next_ + 1] = { c[2], s[2] }
				end
			end
		end
		out = next_
	end
	return out
end

local function nearest_on(a, b, p)
	local ab = v.sub(b, a)
	local t = math.clamp(v.dot(v.sub(p, a), ab) / math.max(v.dot(ab, ab), 1e-12), 0, 1)
	return v.add(a, v.scale(ab, t)), t
end

function M.walks(ring, blocked, doors, fronts)
	local along, into, origin = M.frame(ring)
	local function world(u, w)
		return v.add(origin, v.add(v.scale(along, u), v.scale(into, w)))
	end
	local low, high, deep = math.huge, -math.huge, 0
	for _, p in ring do
		local r = v.sub(p, origin)
		low = math.min(low, v.dot(r, along))
		high = math.max(high, v.dot(r, along))
		deep = math.max(deep, v.dot(r, into))
	end
	if high - low < 1 or deep < 1 then
		return nil
	end
	-- A line's parts inside the lot and clear of `blocked`, as u or w spans.
	local function spans(p0, d)
		local found = inside_spans(ring, p0, d)
		local cut = {}
		for _, quad in blocked or {} do
			for _, s in inside_spans(quad, p0, d) do
				cut[#cut + 1] = s
			end
		end
		return subtract(found, cut)
	end
	local reach = (high - low) + deep + 10
	local u0, w0 = low - 5, -5
	-- Aisles along the grain, at the middle of each aisle band.
	local rows = {}
	local w = 0.5 + 2 * M.DEEP + (M.ROWS - 2 * M.DEEP) / 2
	while w < deep and #rows < 100 do
		local list = {}
		for _, s in spans(world(u0, w), v.scale(along, reach)) do
			list[#list + 1] = { u0 + s[1] * reach, u0 + s[2] * reach }
		end
		rows[#rows + 1] = { w = w, spans = list }
		w += M.ROWS
	end
	-- One across the middle of the lot.
	local mid = (low + high) / 2
	local across = {}
	for _, s in spans(world(mid, w0), v.scale(into, reach)) do
		across[#across + 1] = { w0 + s[1] * reach, w0 + s[2] * reach }
	end
	local function contains(list, x)
		for _, s in list do
			if x > s[1] + 1e-6 and x < s[2] - 1e-6 then
				return true
			end
		end
		return false
	end
	-- Pieces of every line, split where another crosses it.
	local pieces = {}
	local function add(a, b)
		if v.length(v.sub(b, a)) > 0.3 then
			pieces[#pieces + 1] = { a, b }
		end
	end
	for _, row in rows do
		for _, s in row.spans do
			if contains({ s }, mid) and contains(across, row.w) then
				add(world(s[1], row.w), world(mid, row.w))
				add(world(mid, row.w), world(s[2], row.w))
			else
				add(world(s[1], row.w), world(s[2], row.w))
			end
		end
	end
	for _, s in across do
		local stops = { s[1] }
		for _, row in rows do
			if row.w > s[1] and row.w < s[2] and contains(row.spans, mid) then
				stops[#stops + 1] = row.w
			end
		end
		stops[#stops + 1] = s[2]
		table.sort(stops)
		for i = 1, #stops - 1 do
			add(world(mid, stops[i]), world(mid, stops[i + 1]))
		end
	end
	-- Each door joined to the nearest point of an aisle, which is split there.
	for _, door in doors or {} do
		local best, near, at = nil, nil, nil
		for i, piece in pieces do
			local q = nearest_on(piece[1], piece[2], door)
			local d = v.length(v.sub(q, door))
			if near == nil or d < near then
				best, near, at = i, d, q
			end
		end
		if best then
			local piece = pieces[best]
			if v.length(v.sub(at, piece[1])) > 0.3 and v.length(v.sub(at, piece[2])) > 0.3 then
				pieces[best] = { piece[1], at }
				pieces[#pieces + 1] = { at, piece[2] }
			elseif v.length(v.sub(at, piece[1])) <= 0.3 then
				at = piece[1]
			else
				at = piece[2]
			end
			add(at, door)
		end
	end
	-- Along each front, through the doors on it.
	for _, front in fronts or {} do
		local stops = { { 0, front[1] }, { 1, front[2] } }
		for _, door in doors or {} do
			local q, t = nearest_on(front[1], front[2], door)
			if v.length(v.sub(q, door)) < 0.01 and t > 0 and t < 1 then
				stops[#stops + 1] = { t, door }
			end
		end
		table.sort(stops, function(a, b)
			return a[1] < b[1]
		end)
		for i = 1, #stops - 1 do
			add(stops[i][2], stops[i + 1][2])
		end
	end
	if #pieces == 0 then
		return nil
	end
	local out = {}
	for i, piece in pieces do
		out[i] = { points = { piece[1], piece[2] }, width = WIDTH, kind = "aisle" }
	end
	return out
end

return M
