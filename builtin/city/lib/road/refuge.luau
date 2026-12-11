-- Pedestrian refuge islands: where a crosswalk crosses a wide road that has
-- no median, a low island stands in the middle of it so walkers cross one
-- direction at a time. It is two kerbed boxes with a flush cut-through
-- between them for wheelchairs and prams, along the crosswalk.
--
--   local refuge = require("road/refuge")
--   refuge.places(net, road) -> {{s, offset}}  crosswalk station (junction or
--                                              mid-block) and the
--                                              island's centre across the road
--   refuge.refuge(net, road, d)                draw them into `d`
--
-- `profile.refuge` (default true) switches them off when false. A road with
-- a median, a tram or a railway, or fewer than 4 lanes and under 12 m between
-- kerbs, has none. Walk segments are unchanged: the crosswalk already runs
-- straight through the island's cut.
local ax = require("road/axis")
local pgeo = require("road/profile_geo")
local walks = require("road/walks")

local M = {}

-- Carriageways wider than this, or with at least this many lanes, get them.
M.WIDE = 12
M.LANES = 4
-- The island's size along the road, across it, and the cut-through's width.
M.LONG = 2.6
M.ACROSS = 2
M.CUT = 1.5
-- The cut lies this far over the road (clear of its surface and the paint).
M.FLUSH = 0.01

local function sub3(a, b)
	return { a[1] - b[1], a[2] - b[2], a[3] - b[3] }
end

local function cross3(a, b)
	return { a[2] * b[3] - a[3] * b[2], a[3] * b[1] - a[1] * b[3], a[1] * b[2] - a[2] * b[1] }
end

-- A quad whose normal points away from `inside`.
local function face(d, color, pts, inside)
	local n = cross3(sub3(pts[2], pts[1]), sub3(pts[3], pts[2]))
	local mid = { 0, 0, 0 }
	for _, p in pts do
		for k = 1, 3 do
			mid[k] += p[k] / 4
		end
	end
	local out = sub3(mid, inside)
	if n[1] * out[1] + n[2] * out[2] + n[3] * out[3] < 0 then
		pts = { pts[4], pts[3], pts[2], pts[1] }
		n = { -n[1], -n[2], -n[3] }
	end
	local len = math.sqrt(n[1] ^ 2 + n[2] ^ 2 + n[3] ^ 2)
	if len < 1e-9 then
		return
	end
	d:quad(color, pts, { n[1] / len, n[2] / len, n[3] / len })
end

-- Whether a road's crosswalks are refuged.
function M.on(road)
	local p = road.profile
	if p.refuge == false or p.traffic == false or p.rail or p.tram then
		return false
	end
	if p.median > 0 or p.sidewalk <= 0 or p.curb_height < 0.02 then
		return false
	end
	return (p.lanes_back + p.lanes_forward) >= M.LANES or pgeo.width(p) > M.WIDE
end

function M.places(net, road)
	local out = {}
	if not M.on(road) or road.slip then
		return out
	end
	local p = road.profile
	local half = pgeo.width(p) / 2
	-- Where the directions part; a one-way road's lanes are halved.
	local centre = 0
	if p.lanes_back > 0 and p.lanes_forward > 0 then
		centre = pgeo.divide_of(p, half, 0)
	end
	local cw = walks.crosswalk(net, road)
	for _, s in { cw.head or false, cw.tail or false } do
		if s then
			table.insert(out, { s = s, offset = centre })
		end
	end
	for _, s in cw.mid do
		table.insert(out, { s = s, offset = centre })
	end
	return out
end

function M.refuge(net, road, d)
	local p = road.profile
	local color = p.curb
	local top = p.curb_height
	for _, place in M.places(net, road) do
		local function P(a, o, up)
			return ax.point(ax.sample(road.axis, place.s + a), place.offset + o, up)
		end
		local hl, ho, hc = M.LONG / 2, M.ACROSS / 2, M.CUT / 2
		-- The kerbed halves either side of the cut.
		for _, side in { -1, 1 } do
			local a0, a1 = if side < 0 then -hl else hc, if side < 0 then -hc else hl
			local mid = P((a0 + a1) / 2, 0, top / 2)
			local function c(i, j, k)
				return P(if i == 0 then a0 else a1, if j == 0 then -ho else ho, if k == 0 then 0 else top)
			end
			face(d, color, { c(0, 0, 1), c(1, 0, 1), c(1, 1, 1), c(0, 1, 1) }, mid)
			for _, i in { 0, 1 } do
				face(d, color, { c(i, 0, 0), c(i, 1, 0), c(i, 1, 1), c(i, 0, 1) }, mid)
			end
			for _, j in { 0, 1 } do
				face(d, color, { c(0, j, 0), c(1, j, 0), c(1, j, 1), c(0, j, 1) }, mid)
			end
		end
		-- The flush cut-through: a paved strip just over the road.
		local f = M.FLUSH
		face(d, p.paving, {
			P(-hc, -ho, f),
			P(hc, -ho, f),
			P(hc, ho, f),
			P(-hc, ho, f),
		}, P(0, 0, -1))
	end
end

return M
