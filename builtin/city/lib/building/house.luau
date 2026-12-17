-- A house's extras, in plain stand-in geometry, for the building generator.
--
--   local house = require("building/house")
--   house.porch(d, facade, door)
--       facade.porch = {width, depth, roof, posts[, deck]} at the main door:
--       a deck just under the threshold, a step in front of the door, posts
--       at the front corners and at most 2.8 m apart, and a shed roof
--       sloping down from the wall. `door` = {at = [x, y, z] (the door's
--       foot), outward, along ([x, z] units), left, right (meters of wall
--       from the door's centre to each end), ceiling (the ground floor's
--       height over at[2])}. The porch is centred on the door and kept
--       0.1 m inside the wall's ends. On a slope `drop` carries the deck's
--       foundation down that far and `fall` runs steps down that far from
--       its front; an `open` porch is a stoop: no roof or posts.
--   house.chimney(ctx, built, e, crown, roof, facade)
--       when facade.chimney and the roof is a gable or hip over four
--       corners (`crown`, plan points, the eaves at height `roof`): the
--       generic `chimney` art on the ridge, a quarter of the way in from
--       one end and 0.5 m to one side, its base just under the lowest roof
--       point beneath it.
--
-- Faces stand 0.01 m off the house wall, so none lies in its plane.
local v = require("@std/vec")
local place = require("lot/place")
local art = require("@std/art")

local M = {}

local DECK = "#9a8f80"
local OFF = 0.01

function M.porch(d, facade, door)
	local p = facade.porch
	if not p or p.depth <= 0.3 or p.width <= 0.6 then
		return
	end
	local base = { door.at[1], door.at[3] }
	local y = door.at[2]
	local along, out = door.along, door.outward
	local function at(u, o)
		return v.add(base, v.add(v.scale(along, u), v.scale(out, o)))
	end
	-- Its span along the wall, from u0 to u1 about the door's centre.
	local width = math.min(p.width, door.left + door.right - 0.2)
	if width <= 0.6 then
		return
	end
	local shift = math.clamp(0, -door.left + 0.1 + width / 2, door.right - 0.1 - width / 2)
	local u0, u1 = shift - width / 2, shift + width / 2
	local depth = p.depth
	local deck_top = y + 0.02

	-- The deck, from just off the wall out to its depth.
	place.block(d, p.deck or DECK, v.at(at(shift, OFF + (depth - OFF) / 2), y - 0.25), out, { width, 0.27, depth - OFF })
	local step = math.min(1.4, width)
	local su = math.clamp(0, u0 + step / 2, u1 - step / 2)
	local fall, drop = p.fall or 0, math.max(p.drop or 0, p.fall or 0)
	if drop > 0.25 then
		local foot = y - drop - 0.3
		place.block(d, p.deck or DECK, v.at(at(shift, OFF + (depth - OFF) / 2), foot), out, { width, y - 0.25 - foot, depth - OFF })
	end
	if fall > 0.25 then
		-- Steps from the deck down to the ground, each solid to below it.
		local count = math.min(math.ceil(fall / 0.19), 40)
		local rise, tread = fall / count, 0.28
		local foot = y - drop - 0.3
		for k = 1, count - 1 do
			local top = y - rise * k
			place.block(d, p.deck or DECK, v.at(at(su, depth + OFF + tread * (k - 0.5)), foot), out, { step, top - foot, tread })
		end
	else
		-- A step in front of the door.
		place.block(d, p.deck or DECK, v.at(at(su, depth + OFF + 0.175), deck_top - 0.4), out, { step, 0.2, 0.35 })
	end
	if p.open then
		return
	end

	-- The roof: its top from the wall at ceiling - 0.15 down to the front
	-- at ceiling - 0.55, 0.15 m thick, overhanging the front and the sides
	-- (as far as the wall reaches).
	local front = depth + 0.25
	local top0, top1 = y + door.ceiling - 0.15, y + door.ceiling - 0.55
	local thick = 0.15
	local function top(o)
		return top0 + (top1 - top0) * (o - OFF) / (front - OFF)
	end
	local r0 = math.max(u0 - 0.25, -door.left)
	local r1 = math.min(u1 + 0.25, door.right)
	local a0, a1, b0, b1 = at(r0, OFF), at(r1, OFF), at(r0, front), at(r1, front)
	local slope = (top0 - top1) / (front - OFF)
	local normal = { out[1] * slope, 1, out[2] * slope }
	d:quad(p.roof, { v.at(a0, top0), v.at(a1, top0), v.at(b1, top1), v.at(b0, top1) }, normal)
	d:quad(p.roof, { v.at(a0, top0 - thick), v.at(a1, top0 - thick), v.at(b1, top1 - thick), v.at(b0, top1 - thick) }, { -normal[1], -1, -normal[3] })
	d:quad(p.roof, { v.at(b0, top1 - thick), v.at(b1, top1 - thick), v.at(b1, top1), v.at(b0, top1) }, { out[1], 0, out[2] })
	d:quad(p.roof, { v.at(a0, top0 - thick), v.at(b0, top1 - thick), v.at(b0, top1), v.at(a0, top0) }, { -along[1], 0, -along[2] })
	d:quad(p.roof, { v.at(a1, top0 - thick), v.at(b1, top1 - thick), v.at(b1, top1), v.at(a1, top0) }, { along[1], 0, along[2] })

	-- Posts at the front corners and between, up into the roof.
	local post = 0.16
	local o = depth - post / 2 - 0.04
	local from, to = u0 + post / 2 + 0.04, u1 - post / 2 - 0.04
	local gaps = math.max(1, math.ceil((to - from) / 2.8))
	local height = top(o) - thick + 0.05 - deck_top
	if height > 0.5 then
		for k = 0, gaps do
			local u = from + (to - from) * k / gaps
			place.block(d, p.posts, v.at(at(u, o), deck_top), out, { post, height, post })
		end
	end
end

-- Plan [x, z] of a ring point given as [x, z] or [x, y, z].
local function flat(q)
	return if #q >= 3 then { q[1], q[3] } else { q[1], q[2] }
end

function M.chimney(ctx, built, e, crown, roof, facade)
	if not facade.chimney or #crown ~= 4 then
		return
	end
	if facade.roof_shape ~= "gable" and facade.roof_shape ~= "hip" then
		return
	end
	local rh = facade.roof_height or 0
	if rh <= 0 then
		return
	end
	local ring = {}
	for i, q in crown do
		ring[i] = flat(q)
	end
	-- As lib/building/roof's pitched: the ridge between the short sides'
	-- middles, a hip's pulled in from each end.
	local function side(i)
		return v.length(v.sub(ring[(i + 1) % 4 + 1], ring[i + 1]))
	end
	local first = (side(0) + side(2) >= side(1) + side(3)) and 0 or 1
	local c = {}
	for i = 0, 3 do
		c[i + 1] = ring[(i + first) % 4 + 1]
	end
	local a, b = v.scale(v.add(c[4], c[1]), 0.5), v.scale(v.add(c[2], c[3]), 0.5)
	local long = v.length(v.sub(b, a))
	local half = v.length(v.sub(c[2], c[3])) / 2
	if long < 1 or half < 0.5 then
		return
	end
	local along = v.unit(v.sub(b, a))
	local across = v.right(along)
	local inset = 0
	if facade.roof_shape == "hip" then
		inset = math.min(half, long * 0.45)
	end
	-- The roof's height over a plan point.
	local function surface(q)
		local rel = v.sub(q, a)
		local x, s = v.dot(rel, along), math.abs(v.dot(rel, across))
		local h = 1 - s / half
		if inset > 0 then
			h = math.min(h, math.min(x, long - x) / inset)
		end
		return roof + rh * math.max(0, h)
	end

	local seed = math.floor(geo.seed(e.id .. "/chimney"))
	local t = inset + (long - 2 * inset) * 0.25
	if seed % 2 == 1 then
		t = long - t
	end
	local sign = if (seed // 2) % 2 == 1 then 1 else -1
	local centre = v.add(a, v.add(v.scale(along, t), v.scale(across, 0.5 * sign)))
	local size = art.size("chimney")
	local low = math.huge
	for _, k in { { -1, -1 }, { 1, -1 }, { 1, 1 }, { -1, 1 } } do
		local q = v.add(centre, v.add(v.scale(across, k[1] * size[1] / 2), v.scale(along, k[2] * size[3] / 2)))
		low = math.min(low, surface(q))
	end
	art.stand_in(ctx, built, "chimney", e.id .. "#ch", v.at(centre, low - 0.1), along, e.group)
end

return M
