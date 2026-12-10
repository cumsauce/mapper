-- An open-deck multi-storey car park on a building's footprint: a deck every
-- storey and one on the roof, columns on a grid, a low wall round each deck
-- instead of windows, painted bays, an entry in the longest wall at ground
-- level, and straight ramps stacked along one side, each from one deck to
-- the next. A ramp starts and ends on level deck, so one drives off a ramp,
-- round the deck and onto the next ramp up.
local v = require("vec")
local S = require("interior/solids")
local shape = require("interior/shape")
local M = {}

local CONCRETE = "#8d8b85"
local SLAB = 0.3
local WALL = 0.2
local PARAPET = 1.1
-- Meters of ramp per meter of rise.
local GRADE = 7
-- Stall depth, and the aisle between two rows.
local STALL = 5
local AISLE = 6
local COLUMN = 0.5
local LINE = 0.1

local function overlap(a, b)
	return a[1] < b[2] and a[2] > b[1] and a[3] < b[4] and a[4] > b[3]
end

local function lerp(a, b, t)
	return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t }
end

-- Where the ramps go in the plan `plan` (inside `inner`, bounds `b`): a
-- strip `width` wide whose ramps run `run` with `approach` of level deck
-- before and after. Along u at the back first, then along v at the far side.
-- {axis, r0, s0, s1, approach} or nil.
local function place(inner, b, run, width)
	for _, approach in ipairs({ 6, 3 }) do
		for _, axis in ipairs({ "u", "v" }) do
			-- r runs along the ramp, s across it.
			local r_lo, r_hi, s_lo, s_hi = b[1], b[2], b[3], b[4]
			if axis == "v" then
				r_lo, r_hi, s_lo, s_hi = b[3], b[4], b[1], b[2]
			end
			local s = s_hi - WALL - 0.2 - width
			while s >= s_lo + WALL do
				local middle = (r_lo + r_hi - run) / 2
				local shift = 0
				while middle - shift >= r_lo or middle + shift <= r_hi do
					for _, r0 in ipairs({ middle - shift, middle + shift }) do
						local zone = { r0 - approach, r0 + run + approach, s, s + width }
						if axis == "v" then
							zone = { s, s + width, r0 - approach, r0 + run + approach }
						end
						if shape.fits(zone, inner) then
							return { axis = axis, r0 = r0, s0 = s, s1 = s + width, approach = approach }
						end
					end
					shift += 1
				end
				s -= 1
			end
		end
	end
	return nil
end

-- `g` is the building's `garage` field, `ring` the footprint in the world,
-- wound with positive area.
function M.build(ctx, e, facade, g, ring)
	local h = g.floor_height or 3
	local levels = g.levels or facade.floors
	local width = g.ramp_width or 6
	local bay = g.bay or 2.5
	local paint = g.paint or "#e6e2d6"
	local concrete = g.deck or CONCRETE
	local base = e.transform.translation[2]
	local n = #ring
	local front = geo.longest(ring) - 1
	-- u along the front wall, v inward.
	local o = ring[front + 1]
	local along = v.unit(v.sub(ring[(front + 1) % n + 1], o))
	local into = v.right(along)
	local frame = {}
	function frame.at(u, w, y)
		local p = v.add(o, v.add(v.scale(along, u), v.scale(into, w)))
		return { p[1], y, p[2] }
	end
	function frame.toward(u, w, y)
		local p = v.add(v.scale(along, u), v.scale(into, w))
		return { p[1], y, p[2] }
	end
	local plan = {}
	for i, p in ipairs(ring) do
		local d = v.sub(p, o)
		plan[i] = { v.dot(d, along), v.dot(d, into) }
	end
	local b = shape.bounds(plan)
	local inner = geo.inset(plan, WALL + 0.1) or plan
	local d = draw.new()
	local function deck(k)
		if k == 0 then
			return base + 0.02
		end
		return base + k * h
	end
	local run = h * GRADE
	local ramp = place(inner, b, run, width)
	if not ramp then
		ctx.out.warn(
			string.format(
				"%s: the footprint has no room for a %.0f m ramp %.0f m wide with level deck at each end, so the garage has one level",
				e.id,
				run,
				width
			)
		)
		levels = 1
	end
	-- A rectangle given along and across the ramps, in the plan.
	local function rs(r0, r1, s0, s1)
		if ramp.axis == "u" then
			return { r0, r1, s0, s1 }
		end
		return { s0, s1, r0, r1 }
	end
	local strip, zone = nil, nil
	if ramp then
		strip = rs(ramp.r0, ramp.r0 + run, ramp.s0, ramp.s1)
		zone = rs(ramp.r0 - ramp.approach, ramp.r0 + run + ramp.approach, ramp.s0 - 1, ramp.s1 + 1)
	end
	-- The entry: a gap in the ground floor's wall in the middle of the front.
	local span = geo.length(ring[front + 1], ring[(front + 1) % n + 1])
	local gap = { span / 2 - (width + 1) / 2, span / 2 + (width + 1) / 2 }
	local entry = { gap[1] - 1, gap[2] + 1, -1e9, b[3] + STALL + AISLE + WALL + 0.5 }
	local top = deck(levels)

	-- Decks: the ground whole, the others round the ramps' strip.
	for _, q in ipairs(shape.pieces(plan, {})) do
		S.prism(d, frame, concrete, q, base - 0.2, deck(0))
	end
	for k = 1, levels do
		local holes = {}
		if strip then
			holes = { strip }
		end
		for _, q in ipairs(shape.pieces(plan, holes)) do
			S.prism(d, frame, concrete, q, deck(k) - SLAB, deck(k))
		end
	end

	-- Ramps, the walls along their strip, and one across its foot on the roof.
	if ramp then
		local function p(r, s, y)
			local r_, s_ = r, s
			if ramp.axis == "v" then
				r_, s_ = s, r
			end
			return frame.at(r_, s_, y)
		end
		local function dir(r, s, y)
			if ramp.axis == "v" then
				return frame.toward(s, r, y)
			end
			return frame.toward(r, s, y)
		end
		local r0, r1, s0, s1 = ramp.r0, ramp.r0 + run, ramp.s0, ramp.s1
		for k = 0, levels - 1 do
			local y0, y1 = deck(k), deck(k + 1)
			local t = { p(r0, s0, y0), p(r1, s0, y1), p(r1, s1, y1), p(r0, s1, y0) }
			local u = { p(r0, s0, y0 - SLAB), p(r1, s0, y1 - SLAB), p(r1, s1, y1 - SLAB), p(r0, s1, y0 - SLAB) }
			local up = dir(-(y1 - y0) / run, 0, 1)
			d:quad(concrete, t, up)
			d:quad(concrete, u, { -up[1], -up[2], -up[3] })
			d:quad(concrete, { t[1], t[2], u[2], u[1] }, dir(0, -1, 0))
			d:quad(concrete, { t[4], t[3], u[3], u[4] }, dir(0, 1, 0))
			d:quad(concrete, { t[1], t[4], u[4], u[1] }, dir(-1, 0, 0))
			d:quad(concrete, { t[2], t[3], u[3], u[2] }, dir(1, 0, 0))
		end
		for _, side in ipairs({ { s0 - WALL, s0 }, { s1, s1 + WALL } }) do
			S.block(d, frame, concrete, rs(r0, r1, side[1], side[2]), base, top + PARAPET)
		end
		S.block(d, frame, concrete, rs(r0 - WALL, r0, s0 - WALL, s1 + WALL), top, top + PARAPET)
	end

	-- Columns on a grid, clear of the ramps, the entry and the aisles.
	local columns = {}
	local period = 2 * STALL + AISLE
	local row = b[3] + WALL + 0.4
	while row < b[4] do
		for _, cv in ipairs({ row, row + period - 0.8 }) do
			local cu = b[1] + WALL + 0.4
			while cu < b[2] do
				local r = { cu - COLUMN / 2, cu + COLUMN / 2, cv - COLUMN / 2, cv + COLUMN / 2 }
				if shape.fits(r, inner) and not overlap(r, entry) and not (zone and overlap(r, zone)) then
					columns[#columns + 1] = r
				end
				cu += 3 * bay
			end
		end
		row += period
	end
	for k = 0, levels - 1 do
		for _, r in ipairs(columns) do
			S.block(d, frame, concrete, r, deck(k), deck(k + 1) - SLAB)
		end
	end

	-- A low wall round every deck, open at the entry on the ground.
	local face = geo.inset(plan, WALL)
	for k = 0, levels do
		local low = deck(k)
		local high = low + PARAPET
		for i = 1, n do
			local a, c = plan[i], plan[i % n + 1]
			local ai, ci = a, c
			if face then
				ai, ci = face[i], face[i % n + 1]
			end
			local len = v.length(v.sub(c, a))
			if len < 0.05 then
				continue
			end
			local ranges = { { 0, 1 } }
			local open = k == 0 and i == front + 1
			if open then
				ranges = { { 0, gap[1] / len }, { gap[2] / len, 1 } }
			end
			local way = v.unit(v.sub(c, a))
			local out = v.scale(v.right(way), -1)
			for _, range in ipairs(ranges) do
				if range[2] - range[1] < 1e-3 then
					continue
				end
				local A, B = lerp(a, c, range[1]), lerp(a, c, range[2])
				local Ai, Bi = lerp(ai, ci, range[1]), lerp(ai, ci, range[2])
				local function at(q, y)
					return frame.at(q[1], q[2], y)
				end
				d:quad(facade.wall, { at(A, low), at(B, low), at(B, high), at(A, high) }, frame.toward(out[1], out[2], 0))
				d:quad(facade.wall, { at(Ai, low), at(Bi, low), at(Bi, high), at(Ai, high) }, frame.toward(-out[1], -out[2], 0))
				d:quad(facade.trim, { at(A, high), at(B, high), at(Bi, high), at(Ai, high) }, { 0, 1, 0 })
				if open then
					d:quad(facade.wall, { at(A, low), at(Ai, low), at(Ai, high), at(A, high) }, frame.toward(-way[1], -way[2], 0))
					d:quad(facade.wall, { at(B, low), at(Bi, low), at(Bi, high), at(B, high) }, frame.toward(way[1], way[2], 0))
				end
			end
		end
	end

	-- Bays: rows of stalls facing aisles, a line each side of every stall.
	local function line(u, v0, v1, y)
		d:quad(paint, {
			frame.at(u - LINE / 2, v0, y),
			frame.at(u + LINE / 2, v0, y),
			frame.at(u + LINE / 2, v1, y),
			frame.at(u - LINE / 2, v1, y),
		}, { 0, 1, 0 })
	end
	for k = 0, levels do
		local y = deck(k) + 0.01
		local start = b[3] + WALL + 0.1
		while start < b[4] do
			for _, rv in ipairs({ start, start + STALL + AISLE }) do
				local before = false
				local u = b[1] + WALL + 0.1
				while u + bay <= b[2] do
					local stall = { u, u + bay, rv, rv + STALL }
					local ok = shape.fits(stall, inner)
						and not (zone and overlap(stall, zone))
						and not (k == 0 and overlap(stall, entry))
					if ok then
						if not before then
							line(u, rv, rv + STALL, y)
						end
						line(u + bay, rv, rv + STALL, y)
					end
					before = ok
					u += bay
				end
			end
			start += period
		end
	end

	d:weather(e.id, facade.weather, 0, { paint })
	d:emit(e.id, e.name, e.group, "all")
end

return M
