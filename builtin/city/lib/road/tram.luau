-- Tram tracks: grooved rails in a road's innermost lanes, and the poles and
-- wires over them.
--
--   local tram = require("road/tram")
--   tram.GAUGE                                    standard gauge, 1.435 m
--   tram.tracks(profile, divide, median) -> {{center, travel}}
--       the middle of each track across the road, one in the innermost lane
--       each way that has lanes.
--   tram.marks(tracks, {from, to}) -> {Mark}      the grooved rails as paint
--   tram.rails_along(points: {V3}) -> {Mark}
--       the same rails along a track's middle line, as triangles in world
--       {x, z} (for surfaces whose UVs are world meters, such as floors).
--   tram.wire(d, a: V3, b: V3)                    a contact wire
--   tram.span(d, a: V3, b: V3)                    a span wire
--   tram.dropper(d, p: V3, top)                   a dropper from height `top`
--       down to the contact wire at p
--   tram.gantry(placer, owner, road, x: Station, id: (0|1) -> string) -> {V3}
--       `tram_pole`s both sides of the road at station x, ids id(side), a
--       span wire between them and droppers; the contact wire's point over
--       each track there.
--   tram.dress(net, road, placer)                 gantries along the road
--       and a contact wire over each track, run on to the road's ends where
--       trams go on across the junction (node.tram_legs of 2 or more, see
--       road/tram_junction; road/tram_poles holds them there).
--   tram.CONTACT, tram.SPAN                       contact and span wire heights
local ax = require("road/axis")
local marks = require("road/marks")
local pgeo = require("road/profile_geo")
local props = require("props")
local place = require("road/place")

local M = {}

M.GAUGE = 1.435
local STEEL = "#9c9a95"
local GROOVE = "#1d1c1b"
local WIRE = "#1b1b1b"
-- Contact wire height over the rails, and the span wires a little above.
local CONTACT = 5.8
local SPAN = 6.3
M.CONTACT = CONTACT
M.SPAN = SPAN

function M.on(profile)
	return profile.tram == true and profile.traffic ~= false
end

function M.tracks(profile, divide, median)
	local out = {}
	if not M.on(profile) then
		return out
	end
	local half_lane = profile.lane_width / 2
	if profile.lanes_forward > 0 then
		table.insert(out, { divide + median + half_lane, 1 })
	end
	if profile.lanes_back > 0 then
		table.insert(out, { divide - median - half_lane, -1 })
	end
	return out
end

-- A rail's head, or the groove on its inside.
local function rail(groove, x, s)
	local m
	if groove then
		m = marks.paint(GROOVE, x, s)
		m.height = -0.015
		m.roughness = 0.9
	else
		m = marks.paint(STEEL, x, s)
		m.metallic = 0.85
		m.roughness = 0.3
		m.height = 0.002
	end
	m.wears = false
	return m
end

-- Each rail of a track: {offset from the track's middle, half width, groove}.
local PARTS = {}
for _, side in { -1, 1 } do
	local x = side * M.GAUGE / 2
	table.insert(PARTS, { x, 0.035, false })
	table.insert(PARTS, { x - side * 0.05, 0.015, true })
end

function M.marks(tracks, range)
	local out = {}
	local from, to = range[1], range[2]
	if to - from < 0.1 then
		return out
	end
	for _, track in tracks do
		for _, part in PARTS do
			local x = track[1] + part[1]
			table.insert(out, rail(part[3], { x - part[2], x + part[2] }, { from, to }))
		end
	end
	return out
end

function M.rails_along(points)
	local out = {}
	local n = #points
	if n < 2 then
		return out
	end
	-- Each point's right, square to the line through its neighbours.
	local normals = {}
	for k = 1, n do
		local a, b = points[math.max(k - 1, 1)], points[math.min(k + 1, n)]
		local dx, dz = b[1] - a[1], b[3] - a[3]
		local l = math.max(math.sqrt(dx * dx + dz * dz), 1e-6)
		normals[k] = { -dz / l, dx / l }
	end
	local function corner(j, off)
		local p, r = points[j], normals[j]
		return { p[1] + r[1] * off, p[3] + r[2] * off }
	end
	for k = 1, n - 1 do
		for _, part in PARTS do
			local o, w = part[1], part[2]
			local a, b = corner(k, o - w), corner(k + 1, o - w)
			local c, d = corner(k + 1, o + w), corner(k, o + w)
			for _, tri in { { a, b, c }, { a, c, d } } do
				local m = rail(part[3], { 0, 0 }, { 0, 0 })
				m.kind = marks.TRIANGLE
				m.rect = { tri[1][1], tri[1][2], tri[2][1], tri[2][2] }
				m["repeat"] = { tri[3][1], tri[3][2], 0, 0 }
				table.insert(out, m)
			end
		end
	end
	return out
end

local function thin(d, a, b, up)
	-- A wire as a narrow ribbon seen from above and below.
	local dx, dz = b[1] - a[1], b[3] - a[3]
	local l = math.sqrt(dx * dx + dz * dz)
	if l < 1e-3 then
		return
	end
	local w = 0.015
	local n = { -dz / l * w, dx / l * w }
	local p = {
		{ a[1] - n[1], a[2], a[3] - n[2] },
		{ b[1] - n[1], b[2], b[3] - n[2] },
		{ b[1] + n[1], b[2], b[3] + n[2] },
		{ a[1] + n[1], a[2], a[3] + n[2] },
	}
	d:quad(WIRE, p, { 0, 1, 0 })
	d:quad(WIRE, { p[4], p[3], p[2], p[1] }, { 0, -1, 0 })
	local s = { a[1], a[2] + up, a[3] }
	local e = { b[1], b[2] + up, b[3] }
	d:quad(WIRE, { a, b, e, s }, { n[1], 0, n[2] })
end

function M.wire(d, a, b)
	thin(d, a, b, 0.02)
end

function M.span(d, a, b)
	thin(d, a, b, 0.03)
end

function M.dropper(d, p, top)
	thin(d, p, { p[1] + 0.03, p[2], p[3] }, top - p[2])
end

function M.gantry(placer, owner, road, x, id)
	local profile = road.profile
	local half = pgeo.width(profile) / 2
	local median = profile.median / 2
	local divide = pgeo.divide_of(profile, half, median)
	local up = if profile.sidewalk > 0 then profile.curb_height else 0
	local out = if profile.sidewalk > 0 then 0.45 else 0.6
	local feet = {}
	for _, side in { -1, 1 } do
		local base = ax.point(x, side * (half + out), up)
		local facing = { x.d[2] * side, -x.d[1] * side }
		placer:stand(owner, profile, "tram_pole", id(place.bit(side)), base, facing)
		feet[side] = base
	end
	local a, b = feet[-1], feet[1]
	local d = placer.drawing
	thin(d, { a[1], x.y + SPAN, a[3] }, { b[1], x.y + SPAN, b[3] }, 0.03)
	local wires = {}
	for k, track in M.tracks(profile, divide, median) do
		wires[k] = ax.point(x, track[1], CONTACT)
		-- A dropper from the span wire to the contact wire.
		local top = ax.point(x, track[1], SPAN - 0.02)
		thin(d, { top[1], wires[k][2], top[3] }, { top[1] + x.d[1] * 0.03, wires[k][2], top[3] + x.d[2] * 0.03 }, SPAN - CONTACT)
	end
	return wires
end

function M.dress(net, road, placer)
	local profile = road.profile
	if not M.on(profile) then
		return
	end
	local every = props.spacing(profile, "tram_pole")
	if not every then
		return
	end
	local axis, owner = road.axis, road.entity
	local from, to = road.setback[1], axis.length - road.setback[2]
	if to - from < 2 then
		return
	end
	local half = pgeo.width(profile) / 2
	local median = profile.median / 2
	local divide = pgeo.divide_of(profile, half, median)
	local tracks = M.tracks(profile, divide, median)
	local d = placer.drawing
	local last, first = nil, nil
	local s = from + math.min(every / 2, (to - from) / 2)
	local n = 0
	while s < to and n < 2000 do
		local x = ax.sample(axis, s)
		local wires = M.gantry(placer, owner, road, x, function(bit)
			return `{owner.id}#tram_pole{bit}-{n}`
		end)
		if last then
			for k in tracks do
				thin(d, last[k], wires[k], 0.02)
			end
		end
		last = wires
		first = first or wires
		s += math.max(every, 5)
		n += 1
	end
	-- Where trams go on across a junction, the wires run on to it.
	for e, id in { road.from, road.to } do
		local node = net.nodes[id]
		local held = if e == 1 then first else last
		if not node or not held or (node.tram_legs or 0) < 2 then
			continue
		end
		local x = ax.sample(axis, if e == 1 then from else to)
		for k, track in tracks do
			thin(d, held[k], ax.point(x, track[1], CONTACT), 0.02)
		end
	end
end

return M
