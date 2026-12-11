-- An open-deck multi-storey car park on a building's footprint: a deck every
-- storey and one on the roof, columns on a grid, a low wall round each deck
-- instead of windows, painted bays, an entry in the longest wall at ground
-- level, and ramps from each deck to the next laid out by `garage.ramps`
-- (see building/garage_layouts): straight in one strip, switchback
-- (scissor) strips, split level, or a helix tower; `auto` picks the one
-- that fits the most bays.
local v = require("@std/vec")
local plinth = require("building/plinth")
local S = require("interior/solids")
local shape = require("interior/shape")
local layouts = require("building/garage_layouts")
local garage_data = require("building/garage_data")
local garage_core = require("building/garage_core")
local M = {}

local K = layouts.K
local SLAB, WALL, PARAPET = K.SLAB, K.WALL, K.PARAPET
local STALL, AISLE, COLUMN, LINE = K.STALL, K.AISLE, K.COLUMN, K.LINE
local overlap = layouts.overlap

local function lerp(a, b, t)
	return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t }
end

-- The part 0..1 of the edge a..c whose v lies in vlo..vhi (either nil for
-- no bound), or nil.
local function clip(a, c, vlo, vhi)
	if vlo == nil and vhi == nil then
		return { 0, 1 }
	end
	local lo, hi = vlo or -math.huge, vhi or math.huge
	local dv = c[2] - a[2]
	if math.abs(dv) < 1e-9 then
		if a[2] >= lo and a[2] <= hi then
			return { 0, 1 }
		end
		return nil
	end
	local t0, t1 = (lo - a[2]) / dv, (hi - a[2]) / dv
	if t0 > t1 then
		t0, t1 = t1, t0
	end
	t0, t1 = math.max(t0, 0), math.min(t1, 1)
	if t1 - t0 <= 0 then
		return nil
	end
	return { t0, t1 }
end

-- `ranges` less t0..t1.
local function subtract(ranges, t0, t1)
	local out = {}
	for _, r in ipairs(ranges) do
		if t1 <= r[1] or t0 >= r[2] then
			out[#out + 1] = r
		else
			if t0 > r[1] then
				out[#out + 1] = { r[1], t0 }
			end
			if t1 < r[2] then
				out[#out + 1] = { t1, r[2] }
			end
		end
	end
	return out
end

local function free(lay, r)
	for _, z in ipairs(lay.clear) do
		if overlap(r, z) then
			return false
		end
	end
	return true
end

-- Bays: rows of stalls facing aisles, a line each side of every stall,
-- drawn into `d` if given, and listed in `stalls` if given as {u, rv, side
-- (+1 when the aisle is toward +v), fl}. How many stalls there are.
local function bays(G, lay, d, stalls)
	local b, bay = G.b, G.bay
	local count = 0
	local function line(u, v0, v1, y)
		d:quad(G.paint, {
			G.frame.at(u - LINE / 2, v0, y),
			G.frame.at(u + LINE / 2, v0, y),
			G.frame.at(u + LINE / 2, v1, y),
			G.frame.at(u - LINE / 2, v1, y),
		}, { 0, 1, 0 })
	end
	local period = 2 * STALL + AISLE
	for _, fl in ipairs(lay.floors) do
		local y = fl.y + 0.01
		local start = b[3] + WALL + 0.1
		while start < b[4] do
			local rows = { start, start + STALL + AISLE }
			if fl.rows then
				-- The layout's rows, all at once.
				rows, start = fl.rows, math.huge
			end
			for ri, rv in ipairs(rows) do
				-- The first of a pair faces the aisle after it, the second
				-- the one before; a layout's rows say which way they face.
				local side = ri == 1 and 1 or -1
				if fl.rows then
					side = (fl.sides and fl.sides[ri]) or 1
				end
				local before = false
				local u = b[1] + WALL + 0.1
				while u + bay <= b[2] do
					local stall = { u, u + bay, rv, rv + STALL }
					local ok = shape.fits(stall, G.inner)
						and free(lay, stall)
						and not (fl.ground and overlap(stall, G.entry))
						and (fl.vlo == nil or rv >= fl.vlo)
						and (fl.vhi == nil or rv + STALL <= fl.vhi)
					if ok then
						count += 1
						if stalls then
							stalls[#stalls + 1] = { u = u, rv = rv, side = side, fl = fl }
						end
						if d then
							if not before then
								line(u, rv, rv + STALL, y)
							end
							line(u + bay, rv, rv + STALL, y)
						end
					end
					before = ok
					u += bay
				end
			end
			start += period
		end
	end
	return count
end
M.bays = bays

-- A deck: `ring` less the rectangles `holes` ({u0, u1, v0, v1}) from `low`
-- to `high`, its sides only round its outline and its openings, so no face
-- lies inside it where a wall or core could meet it.
local function deck(d, frame, material, ring, holes, low, high)
	local cut = {}
	for _, h in ipairs(holes) do
		cut[#cut + 1] = { { h[1], h[3] }, { h[2], h[3] }, { h[2], h[4] }, { h[1], h[4] } }
	end
	local rings = if #cut > 0 then geo.boolean({ ring }, cut, "difference") else geo.boolean({ ring }, {}, "union")
	local outers, inners = {}, {}
	for _, r in rings do
		if geo.area(r) > 0 then
			outers[#outers + 1] = r
		else
			inners[#inners + 1] = r
		end
	end
	for _, r in rings do
		local n = #r
		for i = 1, n do
			local a, b = r[i], r[i % n + 1]
			if v.length(v.sub(b, a)) > 1e-4 then
				local out = v.scale(v.right(v.unit(v.sub(b, a))), -1)
				d:quad(material, {
					frame.at(a[1], a[2], low),
					frame.at(b[1], b[2], low),
					frame.at(b[1], b[2], high),
					frame.at(a[1], a[2], high),
				}, frame.toward(out[1], out[2], 0))
			end
		end
	end
	for _, outer in outers do
		local mine, corners = {}, table.clone(outer)
		for _, h in inners do
			if geo.inside(h[1], outer) then
				mine[#mine + 1] = h
				for _, p in h do
					corners[#corners + 1] = p
				end
			end
		end
		for _, t in geo.fill(outer, mine) do
			local a, b, c = corners[t[1]], corners[t[2]], corners[t[3]]
			for _, side in { { high, 1 }, { low, -1 } } do
				local y = side[1]
				d:triangle(material, { frame.at(a[1], a[2], y), frame.at(b[1], b[2], y), frame.at(c[1], c[2], y) }, { 0, side[2], 0 })
			end
		end
	end
end

-- How far decks stand inside the outline.
local TUCK = 0.02

local function render(G, lay, facade, stalls)
	local d = draw.new()
	local frame, plan, b, n, concrete = G.frame, G.plan, G.b, G.n, G.concrete
	local top = G.deck(lay.levels)

	-- Decks: the ground whole, the others as the layout says, a little
	-- inside the outline, so their edges never lie on the outer walls.
	local decks = geo.inset(plan, TUCK) or plan
	deck(d, frame, concrete, decks, {}, G.base - 0.2, G.deck(0))
	for _, slab in ipairs(lay.slabs) do
		deck(d, frame, concrete, decks, slab.holes, slab.y - SLAB, slab.y)
	end

	if lay.draw then
		lay.draw(d)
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
				if shape.fits(r, G.inner) and not overlap(r, G.entry) and free(lay, r) then
					columns[#columns + 1] = r
				end
				cu += 3 * G.bay
			end
		end
		row += period
	end
	for _, st in ipairs(lay.storeys) do
		for _, r in ipairs(columns) do
			local cv = (r[3] + r[4]) / 2
			if (st.vlo == nil or cv >= st.vlo) and (st.vhi == nil or cv <= st.vhi) then
				S.block(d, frame, concrete, r, st.lo, st.hi - SLAB)
			end
		end
	end

	-- A wall round the outline from `low` to `high` over the parts `ranges`
	-- of edge i, with ends if `open`.
	local face = geo.inset(plan, WALL)
	local function wall(i, ranges, low, high, open)
		local a, c = plan[i], plan[i % n + 1]
		local ai, ci = a, c
		if face then
			ai, ci = face[i], face[i % n + 1]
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
	-- A low wall round every deck, open where the layout says.
	for _, fl in ipairs(lay.floors) do
		for i = 1, n do
			local a, c = plan[i], plan[i % n + 1]
			local len = v.length(v.sub(c, a))
			if len < 0.05 then
				continue
			end
			local part = clip(a, c, fl.vlo, fl.vhi)
			local ranges = {}
			if part then
				ranges = { part }
			end
			local cuts = fl.gaps and fl.gaps[i]
			if cuts then
				for _, cut in ipairs(cuts) do
					ranges = subtract(ranges, cut[1] / len, cut[2] / len)
				end
			end
			wall(i, ranges, fl.y, fl.y + PARAPET, cuts ~= nil)
		end
	end
	-- Bands of the outline with no deck, walled from the ground up.
	for _, band in ipairs(lay.full) do
		for i = 1, n do
			local a, c = plan[i], plan[i % n + 1]
			if v.length(v.sub(c, a)) < 0.05 then
				continue
			end
			local part = clip(a, c, band[1], band[2])
			if part then
				wall(i, { part }, G.base, top + PARAPET, false)
			end
		end
	end

	bays(G, lay, d, stalls)

	d:weather(G.id, facade.weather, 0, { G.paint })
	return d
end

-- `g` is the building's `garage` field, `ring` the footprint in the world,
-- wound with positive area; `col` collects the game data (building/data).
function M.build(ctx, e, facade, g, ring, col)
	local G = {
		id = e.id,
		h = g.floor_height or 3,
		levels = g.levels or facade.floors,
		width = g.ramp_width or 6,
		bay = g.bay or 2.5,
		paint = g.paint or "#e6e2d6",
		concrete = g.deck or K.CONCRETE,
		base = e.transform.translation[2],
	}
	local n = #ring
	G.n = n
	local front = geo.longest(ring) - 1
	G.front = front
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
	G.frame = frame
	local plan = {}
	for i, p in ipairs(ring) do
		local d = v.sub(p, o)
		plan[i] = { v.dot(d, along), v.dot(d, into) }
	end
	G.plan = plan
	local b = shape.bounds(plan)
	G.b = b
	G.inner = geo.inset(plan, WALL + 0.1) or plan
	function G.deck(k)
		if k == 0 then
			return G.base + 0.02
		end
		return G.base + k * G.h
	end
	G.run = G.h * K.GRADE
	-- The entry: a gap in the ground floor's wall in the middle of the front.
	local span = geo.length(ring[front + 1], ring[(front + 1) % n + 1])
	G.gap = { span / 2 - (G.width + 1) / 2, span / 2 + (G.width + 1) / 2 }
	G.entry = { G.gap[1] - 1, G.gap[2] + 1, -1e9, b[3] + STALL + AISLE + WALL + 0.5 }

	local which = g.ramps or "straight"
	local lay, why = nil, nil
	if which == "auto" then
		local most = -1
		for _, name in ipairs(layouts.ORDER) do
			local try = layouts[name](G)
			if try then
				local count = bays(G, try)
				if count > most then
					lay, most = try, count
				end
			end
		end
		why = "the footprint has no room for any ramp layout"
	else
		lay, why = layouts[which](G)
	end
	if not lay then
		ctx.out.warn(string.format("%s: %s, so the garage has one level", e.id, why))
		lay = layouts.none(G)
	end
	-- People climb a stair core in a corner or by a side, where there is
	-- room, and in a split level also one in the gap serving both halves.
	local cored = garage_core.add(G, lay, g.stair_core or "auto")
	local gapped = garage_core.add_gap(G, lay)
	if not (cored or gapped) then
		ctx.out.warn(string.format("%s: no room for a stair core: people walk the ramps", e.id))
	end
	local stalls = {}
	local d = render(G, lay, facade, stalls)
	plinth.draw(d, e, G.concrete, ring, G.base)
	d:emit(e.id, e.name, e.group, "all")
	if col then
		garage_data.publish(ctx, e, G, lay, stalls, ring, col)
	end
end

return M
