-- A garage's stair core: an enclosed switchback stair about 3 by 6 m in a
-- front corner, from the ground to the roof deck, a door from the street
-- in the front wall and a door onto every deck in its side facing the
-- garage. It goes where no ramp, entry or ramp approach needs the room,
-- and adds itself to a ramp layout (building/garage_layouts): kept clear
-- of bays and columns, an opening in each deck for the flights, a gap in
-- the ground floor's low wall at its street door, its walls and flights in
-- `draw`, and its walk as `paths` and `ports`. `lay.core` says where its
-- street door is, for the game data.
local C = require("interior/consts")
local P = require("interior/plan")
local S = require("interior/solids")
local shape = require("interior/shape")
local walks = require("interior/walks")
local layouts = require("building/garage_layouts")
local M = {}

local WALL = layouts.K.WALL
local overlap = layouts.overlap
-- The doors: clear width and height.
local DOOR, HEAD = 1.2, 2.2

-- Where the core stands: {u0, u1, v0, v1} against the front (v = 0), or nil.
local function site(G, lay, width, depth)
	local span = geo.length(G.plan[G.front + 1], G.plan[(G.front + 1) % G.n + 1])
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
	local function ok(u0)
		local r = { u0, u0 + width, 0, depth }
		if u0 < -1e-6 or u0 + width > span + 1e-6 then
			return false
		end
		if not shape.fits({ u0 + 0.05, u0 + width - 0.05, 0.05, depth - 0.05 }, G.plan) then
			return false
		end
		-- With room on the deck before its side doors.
		local before = { u0 + width, u0 + width + 2.5, 0, depth }
		if u0 + width / 2 > span / 2 then
			before = { u0 - 2.5, u0, 0, depth }
		end
		for _, k in ipairs(keep) do
			if overlap(r, k) or overlap(before, k) then
				return false
			end
		end
		return true
	end
	local u = 0
	while u + width <= span / 2 do
		if ok(u) then
			return { u, u + width, 0, depth }
		end
		local right = span - width - u
		if ok(right) then
			return { right, right + width, 0, depth }
		end
		u += 0.5
	end
	return nil
end

-- Adds a stair core to `lay` if one fits; whether it did.
function M.add(G, lay)
	local width = C.SHAFT + 2 * WALL
	local depth = math.max(6, P.stair_length(G.h) + 2 * WALL + 0.4)
	local r = site(G, lay, width, depth)
	if not r then
		return false
	end
	local u0, u1, v0, v1 = r[1], r[2], r[3], r[4]
	local span = geo.length(G.plan[G.front + 1], G.plan[(G.front + 1) % G.n + 1])
	local left = (u0 + u1) / 2 < span / 2
	-- The shaft inside the walls; its flights start at the front.
	local cu, cv, back = u0 + WALL, v0 + WALL, v1 - WALL
	local um = (u0 + u1) / 2
	local dv = cv + C.LANDING / 2
	-- The side facing the garage, and a point on the deck before its door.
	local side, out = { u1 - WALL, u1 }, u1 + 1
	if not left then
		side, out = { u0, u0 + WALL }, u0 - 1
	end
	local levels = lay.levels
	local top = G.deck(levels) + 2.6

	lay.clear[#lay.clear + 1] = { u0 - 0.5, u1 + 0.5, v0 - 1, v1 + 0.5 }
	if left then
		lay.clear[#lay.clear + 1] = { u1, u1 + 2.5, v0, v1 }
	else
		lay.clear[#lay.clear + 1] = { u0 - 2.5, u0, v0, v1 }
	end
	lay.blocks = lay.blocks or {}
	lay.blocks[#lay.blocks + 1] = r
	-- An opening in every deck above the ground for the flights.
	local opening = { cu, cu + C.SHAFT, cv + C.LANDING, back }
	for _, slab in ipairs(lay.slabs) do
		local holes = {}
		for i, h in ipairs(slab.holes) do
			holes[i] = h
		end
		holes[#holes + 1] = opening
		slab.holes = holes
	end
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
			local list = gaps[G.front + 1] or {}
			list[#list + 1] = { um - DOOR / 2, um + DOOR / 2 }
			gaps[G.front + 1] = list
			fl.gaps = gaps
		end
	end

	-- The walk: from the deck through the side door onto the landing, up
	-- each flight; from the street door to the ground landing.
	local landing = cu + C.FLIGHT / 2
	for k = 0, levels do
		local y = G.deck(k)
		lay.ports[#lay.ports + 1] = { out, dv, y }
		lay.paths[#lay.paths + 1] = { points = { { out, dv, y }, { landing, dv, y } }, kind = "deck", width = DOOR }
		if k < levels then
			local chain = walks.stair({ cu, cv }, back, y, G.deck(k + 1) - y)
			lay.paths[#lay.paths + 1] = { points = chain, kind = "stair", width = C.FLIGHT }
		end
	end
	lay.paths[#lay.paths + 1] = {
		points = { { um, dv, G.deck(0) }, { landing, dv, G.deck(0) } },
		kind = "deck",
		width = DOOR,
	}
	lay.core = { door = { um, 0 }, inside = { um, dv, G.deck(0) }, width = DOOR }

	local draw_rest = lay.draw
	function lay.draw(d)
		if draw_rest then
			draw_rest(d)
		end
		local frame, concrete = G.frame, G.concrete
		for k = 0, levels - 1 do
			S.flights(d, frame, { cu, cv }, G.deck(k), G.deck(k + 1) - G.deck(k), back)
		end
		local base = G.base
		-- The front, its street door; the back; the outer side.
		S.block(d, frame, concrete, { u0, um - DOOR / 2, v0, v0 + WALL }, base, top)
		S.block(d, frame, concrete, { um + DOOR / 2, u1, v0, v0 + WALL }, base, top)
		S.block(d, frame, concrete, { um - DOOR / 2, um + DOOR / 2, v0, v0 + WALL }, base + HEAD, top)
		S.block(d, frame, concrete, { u0, u1, v1 - WALL, v1 }, base, top)
		local far = { u0, u0 + WALL }
		if not left then
			far = { u1 - WALL, u1 }
		end
		S.block(d, frame, concrete, { far[1], far[2], v0 + WALL, v1 - WALL }, base, top)
		-- The side toward the garage, a door onto every deck.
		S.block(d, frame, concrete, { side[1], side[2], v0 + WALL, dv - DOOR / 2 }, base, top)
		S.block(d, frame, concrete, { side[1], side[2], dv + DOOR / 2, v1 - WALL }, base, top)
		for k = 0, levels do
			local from = G.deck(k) + HEAD
			local to = k < levels and G.deck(k + 1) or top
			if to > from then
				S.block(d, frame, concrete, { side[1], side[2], dv - DOOR / 2, dv + DOOR / 2 }, from, to)
			end
		end
		-- Its roof.
		S.block(d, frame, concrete, { u0, u1, v0, v1 }, top, top + 0.2)
	end
	return true
end

return M
