-- A garage's stair cores: enclosed switchback stairs from the ground to the
-- roof deck, with a door onto every deck they pass.
--
-- The corner core (about 3 by 6 m) stands against the outline where no
-- ramp, ramp approach or entry needs the room: in a front corner first,
-- then a back corner, then the middle of a side. Its doors onto the decks
-- are in its side facing the garage, at its landing; where its front or
-- outer side lies on the outline, a door there opens to the street at
-- ground level.
--
-- A split-level garage also gets a gap core between its ramps, spanning the
-- gap between the halves: each storey's landing opens onto the front half's
-- deck through its front wall, and its long half landing, half a storey up,
-- onto the back half's deck through its back wall.
--
-- Each adds itself to a ramp layout (building/garage_layouts): kept clear of
-- bays and columns, an opening in each deck for its flights, gaps in low
-- walls at its doors, its walls and flights in `draw`, its walk as `paths`
-- and `ports`. `lay.core` says where the corner core's street door is, for
-- the game data.
local C = require("interior/consts")
local P = require("interior/plan")
local S = require("interior/solids")
local shape = require("interior/shape")
local walks = require("interior/walks")
local layouts = require("building/garage_layouts")
local M = {}

local WALL = layouts.K.WALL
local overlap = layouts.overlap
-- The doors: clear width and height; the room kept before a deck door.
local DOOR, HEAD, BEFORE = 1.2, 2.2, 2.5

-- The walls of a core over the plan rectangle `r` from `base` to `top`,
-- with door openings: `doors.front`/`back` (at u) and `doors.left`/`right`
-- (at v) list {at, {y, ...}}: a door centred at `at` opening at each y.
local function walls(d, G, r, base, top, doors)
	local u0, u1, v0, v1 = r[1], r[2], r[3], r[4]
	local faces = {
		front = { along = "u", from = u0, to = u1, rect = function(a, b)
			return { a, b, v0, v0 + WALL }
		end },
		back = { along = "u", from = u0, to = u1, rect = function(a, b)
			return { a, b, v1 - WALL, v1 }
		end },
		left = { along = "v", from = v0 + WALL, to = v1 - WALL, rect = function(a, b)
			return { u0, u0 + WALL, a, b }
		end },
		right = { along = "v", from = v0 + WALL, to = v1 - WALL, rect = function(a, b)
			return { u1 - WALL, u1, a, b }
		end },
	}
	for _, name in ipairs({ "front", "back", "left", "right" }) do
		local face = faces[name]
		local list = doors[name] or {}
		table.sort(list, function(x, y)
			return x[1] < y[1]
		end)
		local from = face.from
		for _, door in ipairs(list) do
			local a, b = door[1] - DOOR / 2, door[1] + DOOR / 2
			if a > from then
				S.block(d, G.frame, G.concrete, face.rect(from, a), base, top)
			end
			-- Over each opening up to the next, and above the last.
			local ys = door[2]
			table.sort(ys)
			local low = base
			for _, y in ipairs(ys) do
				if y > low + 0.01 then
					S.block(d, G.frame, G.concrete, face.rect(a, b), low, y)
				end
				low = math.max(low, y + HEAD)
			end
			if top > low then
				S.block(d, G.frame, G.concrete, face.rect(a, b), low, top)
			end
			from = math.max(from, b)
		end
		if face.to > from then
			S.block(d, G.frame, G.concrete, face.rect(from, face.to), base, top)
		end
	end
	S.block(d, G.frame, G.concrete, r, top, top + 0.2)
end

-- An opening for the flights of a core whose shaft starts at {cu, cv} and
-- runs back to `back`, in every slab.
local function opening(lay, cu, cv, back)
	local hole = { cu, cu + C.SHAFT, cv + C.LANDING, back }
	for _, slab in ipairs(lay.slabs) do
		local holes = {}
		for i, h in ipairs(slab.holes) do
			holes[i] = h
		end
		holes[#holes + 1] = hole
		slab.holes = holes
	end
end

-- A gap `{from, to}` in the ground floor's low wall along plan edge `edge`
-- (1-based, meters along it from its first corner).
local function ground_gap(lay, edge, from, to)
	for _, fl in ipairs(lay.floors) do
		if fl.ground then
			local gaps = {}
			for k, list in pairs(fl.gaps or {}) do
				local copy = {}
				for i, g in ipairs(list) do
					copy[i] = g
				end
				gaps[k] = copy
			end
			local list = gaps[edge] or {}
			list[#list + 1] = { from, to }
			gaps[edge] = list
			fl.gaps = gaps
		end
	end
end

-- How far along p..q the point `at` lies, if it is on the segment.
local function v_along(p, q, at)
	local dx, dz = q[1] - p[1], q[2] - p[2]
	local len = math.sqrt(dx * dx + dz * dz)
	if len < 1e-6 then
		return nil
	end
	local t = ((at[1] - p[1]) * dx + (at[2] - p[2]) * dz) / len
	if t < 0 or t > len then
		return nil
	end
	return t
end

-- The plan edge (1-based) lying along u = `u` (or v = `v` when u is nil)
-- across the point `at`, and how far along it `at` is.
local function edge_at(G, u, v, at)
	local n = #G.plan
	for i = 1, n do
		local p, q = G.plan[i], G.plan[i % n + 1]
		local on
		if u then
			on = math.abs(p[1] - u) < 0.05 and math.abs(q[1] - u) < 0.05
		else
			on = math.abs(p[2] - v) < 0.05 and math.abs(q[2] - v) < 0.05
		end
		if on then
			local len = geo.length(p, q)
			local t = v_along(p, q, at)
			if t and t >= DOOR / 2 and t <= len - DOOR / 2 then
				return i, t
			end
		end
	end
	return nil
end

-- Where a corner core may stand, best first: rectangles {u0, u1, v0, v1}
-- with which side faces the garage ("left" or "right").
local function sites(G, width, depth)
	local b = G.b
	local out = {}
	local span = b[2] - b[1]
	local function add(u0, v0, inward)
		out[#out + 1] = { r = { u0, u0 + width, v0, v0 + depth }, inward = inward }
	end
	-- Front corners, then back corners, sliding along the wall.
	for _, v0 in ipairs({ b[3], b[4] - depth }) do
		local u = 0
		while u + width <= span / 2 + 1e-6 do
			add(b[1] + u, v0, "right")
			add(b[2] - width - u, v0, "left")
			u += 0.5
		end
	end
	-- The middles of the sides, sliding out from the middle.
	local middle = (b[3] + b[4] - depth) / 2
	local s = 0
	while middle - s >= b[3] do
		for _, v0 in ipairs({ middle - s, middle + s }) do
			if v0 >= b[3] and v0 + depth <= b[4] then
				add(b[1], v0, "right")
				add(b[2] - width, v0, "left")
			end
		end
		s += 1
	end
	return out
end

-- Adds a corner core to `lay` if one fits; whether it did.
function M.add(G, lay)
	local width = C.SHAFT + 2 * WALL
	local depth = math.max(6, P.stair_length(G.h) + 2 * WALL + 0.4)
	local keep = { G.entry }
	for _, r in ipairs(lay.clear) do
		keep[#keep + 1] = r
	end
	for _, r in ipairs(lay.blocks or {}) do
		keep[#keep + 1] = r
	end
	for _, band in ipairs(lay.full) do
		keep[#keep + 1] = { -1e9, 1e9, band[1], band[2] }
	end
	local chosen = nil
	for _, site in ipairs(sites(G, width, depth)) do
		local r = site.r
		local before = { r[2], r[2] + BEFORE, r[3], r[4] }
		if site.inward == "left" then
			before = { r[1] - BEFORE, r[1], r[3], r[4] }
		end
		local fits = shape.fits({ r[1] + 0.05, r[2] - 0.05, r[3] + 0.05, r[4] - 0.05 }, G.plan)
			and shape.fits(before, G.plan)
			-- In a split level, on the front half, whose decks are whole storeys.
			and (lay.gap == nil or r[4] <= lay.gap.g0)
		if fits then
			for _, k in ipairs(keep) do
				if overlap(r, k) or overlap(before, k) then
					fits = false
					break
				end
			end
		end
		if fits then
			chosen = site
			break
		end
	end
	if not chosen then
		return false
	end
	local r = chosen.r
	local u0, u1, v0, v1 = r[1], r[2], r[3], r[4]
	-- The shaft inside the walls; its flights start at the front.
	local cu, cv, back = u0 + WALL, v0 + WALL, v1 - WALL
	local um = (u0 + u1) / 2
	local dv = cv + C.LANDING / 2
	local landing = cu + C.FLIGHT / 2
	local levels = lay.levels
	local top = G.deck(levels) + 2.6
	local inward = chosen.inward
	local out = inward == "right" and u1 + 1 or u0 - 1
	local outer = inward == "right" and "left" or "right"

	lay.clear[#lay.clear + 1] = { u0 - 0.5, u1 + 0.5, v0 - 1, v1 + 0.5 }
	if inward == "right" then
		lay.clear[#lay.clear + 1] = { u1, u1 + BEFORE, v0, v1 }
	else
		lay.clear[#lay.clear + 1] = { u0 - BEFORE, u0, v0, v1 }
	end
	lay.blocks = lay.blocks or {}
	lay.blocks[#lay.blocks + 1] = r
	opening(lay, cu, cv, back)

	-- A deck door at every deck.
	local doors = { [inward] = { { dv, {} } } }
	for k = 0, levels do
		local y = G.deck(k)
		table.insert(doors[inward][1][2], y)
		lay.ports[#lay.ports + 1] = { out, dv, y }
		lay.paths[#lay.paths + 1] = { points = { { out, dv, y }, { landing, dv, y } }, kind = "deck", width = DOOR }
		if k < levels then
			local chain = walks.stair({ cu, cv }, back, y, G.deck(k + 1) - y)
			lay.paths[#lay.paths + 1] = { points = chain, kind = "stair", width = C.FLIGHT }
		end
	end
	-- A street door where the core's front or outer side is on the outline.
	local ground = G.deck(0)
	local street = nil
	local edge, t = edge_at(G, nil, v0, { um, v0 })
	if edge then
		doors.front = { { um, { G.base } } }
		ground_gap(lay, edge, t - DOOR / 2, t + DOOR / 2)
		lay.paths[#lay.paths + 1] = {
			points = { { um, dv, ground }, { landing, dv, ground } },
			kind = "deck",
			width = DOOR,
		}
		street = { door = { um, v0 }, out = { 0, -1 }, inside = { um, dv, ground }, outside = { um, v0 - 1.5, G.base } }
	else
		local wall_u = outer == "left" and u0 or u1
		local away = outer == "left" and -1 or 1
		edge, t = edge_at(G, wall_u, nil, { wall_u, dv })
		if edge then
			doors[outer] = { { dv, { G.base } } }
			ground_gap(lay, edge, t - DOOR / 2, t + DOOR / 2)
			street = {
				door = { wall_u, dv },
				out = { away, 0 },
				inside = { landing, dv, ground },
				outside = { wall_u + away * 1.5, dv, G.base },
			}
		end
	end
	if street then
		street.width = DOOR
		lay.core = street
	end

	local draw_rest = lay.draw
	function lay.draw(d)
		if draw_rest then
			draw_rest(d)
		end
		for k = 0, levels - 1 do
			S.flights(d, G.frame, { cu, cv }, G.deck(k), G.deck(k + 1) - G.deck(k), back)
		end
		walls(d, G, r, G.base, top, doors)
	end
	return true
end

-- Adds a core in a split level's gap, between its ramps, serving both
-- halves; whether one fits.
function M.add_gap(G, lay)
	local gap = lay.gap
	if not gap then
		return false
	end
	local width = C.SHAFT + 2 * WALL
	if gap.u1 - gap.u0 < width + 1 then
		return false
	end
	local um = (gap.u0 + gap.u1) / 2
	local u0, u1 = um - width / 2, um + width / 2
	local v0, v1 = gap.g0, gap.g1
	local cu, cv, back = u0 + WALL, v0 + WALL, v1 - WALL
	local levels = lay.levels
	local h = G.h
	local steps = math.ceil(h / 2 / C.RISE)
	if cv + C.LANDING + steps * C.TREAD + 1 > back then
		return false
	end
	local r = { u0, u1, v0, v1 }
	lay.blocks = lay.blocks or {}
	lay.blocks[#lay.blocks + 1] = r
	gap.doors[#gap.doors + 1] = { um - DOOR / 2, um + DOOR / 2 }
	local landing = cu + C.FLIGHT / 2
	local dv = cv + C.LANDING / 2
	local fronts, backs = {}, {}
	for k = 0, levels do
		local y = gap.front(k)
		fronts[#fronts + 1] = y
		-- Off the front deck through the front wall onto the landing.
		lay.ports[#lay.ports + 1] = { um, v0 - 1, y }
		lay.paths[#lay.paths + 1] = {
			points = { { um, v0 - 1, y }, { um, dv, y }, { landing, dv, y } },
			kind = "deck",
			width = DOOR,
		}
		if k < levels then
			local chain = walks.stair({ cu, cv }, back, y, gap.front(k + 1) - y)
			lay.paths[#lay.paths + 1] = { points = chain, kind = "stair", width = C.FLIGHT }
			-- From the half landing (the chain's fourth point) through the back
			-- wall onto the back half's deck.
			local half = chain[4]
			local yb = gap.back(k)
			backs[#backs + 1] = yb
			lay.ports[#lay.ports + 1] = { um, v1 + 1, yb }
			lay.paths[#lay.paths + 1] = {
				points = { { half[1], half[2], yb }, { um, half[2], yb }, { um, v1 + 1, yb } },
				kind = "deck",
				width = DOOR,
			}
		end
	end
	local top = gap.front(levels) + 2.6
	local doors = { front = { { um, fronts } }, back = { { um, backs } } }
	local draw_rest = lay.draw
	function lay.draw(d)
		if draw_rest then
			draw_rest(d)
		end
		for k = 0, levels - 1 do
			S.flights(d, G.frame, { cu, cv }, gap.front(k), gap.front(k + 1) - gap.front(k), back)
		end
		walls(d, G, r, G.base, top, doors)
	end
	return true
end

return M
