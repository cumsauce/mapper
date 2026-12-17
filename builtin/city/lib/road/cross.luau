--[[
A road's cross section: its surface, verges and the slip lanes beside it.

Types ( V2 = {x, z}; Station and Axis as in road/axis.luau):

  Road    = {entity, from, to, profile, furniture, axis: Axis,
             setback = {head, tail}, slip: Slip?, branch: Slip?}
            entity is the road entity's JSON (only entity.id is read here);
            profile is its kind.profile table (RoadProfile fields).
  Slip    = {host, s, side, way, lane, taper, exit}
            host is the index of the road joined (not read here: slip_lane
            takes the host Road itself).
  Opening = {slip: Slip, wide, gap = {a, b} | nil}
  End     = "open" | "stop" | "yield" | "rail"
            (rail: the road meets a railway on the level: a stop line, no
            crosswalk)
  ends    = {End, End}                  (from end, to end)
  d       = a mesh builder from draw.new().

Functions:

  cross.section(road, ends, openings: {Opening}, d)
      the part of a road between its intersections: surface, kerbs and
      sidewalks, median, underside, sweeps and verge.
  cross.slip_lane(host: Road, ramp: Road, slip: Slip, d)
      the lane of a ramp alongside the road it joins.
  cross.slip_surface(road) -> material string
  (the driving surface and its baked marks are road/surface.surface_of)
  cross.verge(road, all: {Station}, d)
  cross.pocket(profile) -> -1 | 1 | nil      which turn lane approaches get
  cross.shift(opening, s) -> number          how far an opening pushes the edge out
  cross.slip_span(slip) -> {a, b}            host stations covered
  cross.width(profile) -> number

Constants: cross.DASHES = 9, cross.CROSSWALK = 3,
cross.STOP = 4.8, cross.DEPTH = 0.4 (same as kerb.DEPTH).
]]
local axis = require("road/axis")
local wear = require("road/wear")
local kerb = require("road/kerb")
local marks = require("road/marks")
local pgeo = require("road/profile_geo")
local surface = require("road/surface")
local pit = require("road/pit")

local M = {}

local point = axis.point
local KERB = kerb.KERB
local DEPTH = kerb.DEPTH
local DASHES = 9
local CROSSWALK = 3
local STOP = 4.8
local STEP = axis.STEP

M.DASHES = DASHES
M.CROSSWALK = CROSSWALK
M.STOP = STOP
M.DEPTH = DEPTH
M.width = pgeo.width
M.pocket = pgeo.pocket
M.shift = pgeo.shift
M.slip_span = pgeo.slip_span

local function clamp(v, lo, hi)
	if v < lo then
		return lo
	elseif v > hi then
		return hi
	end
	return v
end

local function right(d)
	return { -d[2], d[1] }
end

local function at(p, y)
	return { p[1], y, p[2] }
end

local function empty(list)
	return list == nil or next(list) == nil
end

function M.slip_surface(road)
	local profile = road.profile
	if not profile.markings or not marks.accepts(profile.asphalt) then
		return profile.asphalt
	end
	local width = pgeo.width(profile)
	local half = width / 2
	local sheet = marks.sheet(profile.asphalt)
	local dashed = marks.paint(profile.white, { -half + 0.1, -half + 0.24 }, { 0, 1e5 })
	dashed["repeat"] = { DASHES, 3, 0, 0 }
	local solid = marks.paint(profile.white, { half - 0.27, half - 0.13 }, { 0, 1e5 })
	sheet.recipe = {
		width = width,
		tracks = wear.lane(0),
		age = profile.weather,
		grain = profile.grain,
		wear = profile.wear,
		seed = bit32.bxor(geo.seed(road.entity.id), 7),
		marks = { dashed, solid },
	}
	return marks.material(sheet)
end

function M.slip_lane(host, ramp, slip, d)
	local half = pgeo.width(host.profile) / 2
	local wide = pgeo.width(ramp.profile)
	local total = slip.lane + slip.taper
	local count = math.ceil(total / STEP)
	local function at_u(u)
		local x = axis.sample(host.axis, slip.s + slip.way * u)
		local w = wide * (1 - clamp((u - slip.lane) / slip.taper, 0, 1))
		local r = right(x.d)
		local function pt(offset)
			return { x.p[1] + r[1] * slip.side * offset, x.p[2] + r[2] * slip.side * offset }
		end
		return x.y, pt(half), pt(half + w), r
	end
	local material = M.slip_surface(ramp)
	-- The outer edge is the sheet's right.
	local inner, outer = wide / 2, -wide / 2
	if slip.side > 0 then
		inner, outer = -wide / 2, wide / 2
	end
	local function v(k)
		return (total * k) / count
	end
	for i = 0, count - 1 do
		local ay, a1, a2 = at_u(v(i))
		local by, b1, b2 = at_u(v(i + 1))
		d:textured(
			material,
			{ at(a1, ay), at(b1, by), at(b2, by), at(a2, ay) },
			{ { inner, v(i) }, { inner, v(i + 1) }, { outer, v(i + 1) }, { outer, v(i) } },
			{ 0, 1, 0 }
		)
	end
	-- A road with a sidewalk walls the lane's outer side itself.
	if host.profile.sidewalk > 0 then
		return
	end
	local line = {}
	for i = 0, count do
		local u = v(i)
		local y, _, p2, r = at_u(u)
		table.insert(line, { s = u, p = at(p2, y), out = { r[1] * slip.side, r[2] * slip.side }, low = y - DEPTH })
	end
	kerb.fringe(
		d,
		{ ramp.profile.asphalt, ramp.profile.curb },
		line,
		ramp.profile.weather,
		bit32.bxor(geo.seed(ramp.entity.id), 9)
	)
end

-- Where the two directions divide, left to right.
function M.section(road, ends, openings, d)
	local profile = road.profile
	local ax = road.axis
	local from, to = road.setback[1], ax.length - road.setback[2]
	if (to - from) < 0.05 then
		return
	end
	local all = axis.span(ax, from, to)
	local half = pgeo.width(profile) / 2
	local curb = profile.curb_height
	local id = road.entity.id
	for _, side in { -1, 1 } do
		local edge = half * side
		local outer = (half + profile.sidewalk) * side
		local joining = {}
		for _, o in openings do
			if o.slip.side == side then
				table.insert(joining, o)
			end
		end
		local seed = bit32.bxor(geo.seed(id), if side > 0 then 1 else 2)
		-- A sidewalk stops where a ramp's way in crosses it, and the plain
		-- edge also where a slip lane takes it over.
		local gaps = {}
		for _, o in joining do
			if o.gap then
				table.insert(gaps, o.gap)
			end
		end
		if profile.sidewalk == 0 then
			for _, o in joining do
				table.insert(gaps, pgeo.slip_span(o.slip))
			end
		end
		table.sort(gaps, function(a, b)
			return a[1] < b[1]
		end)
		table.insert(gaps, { to, to })
		local start = from
		for _, gap in gaps do
			local a, b = start, math.min(gap[1], to)
			start = math.max(start, gap[2])
			if (b - a) >= 0.3 then
				-- The edge moves out round a slip lane.
				local stations = axis.span(ax, a, b)
				local slipping = false
				for _, o in joining do
					local span = pgeo.slip_span(o.slip)
					if span[2] > a and span[1] < b then
						slipping = true
					end
				end
				if slipping then
					local steps = math.ceil((b - a) / 3)
					stations = {}
					for i = 0, steps do
						local x = axis.sample(ax, a + (b - a) * i / steps)
						local push = 0
						for _, o in joining do
							push = math.max(push, M.shift(o, x.s))
						end
						local r = right(x.d)
						x.p = { x.p[1] + r[1] * side * push, x.p[2] + r[2] * side * push }
						table.insert(stations, x)
					end
				end
				if profile.sidewalk >= 2 * KERB then
					local dips = {}
					-- Curbs drop to crosswalks (none before a level crossing).
					if ends[1] ~= "open" and ends[1] ~= "rail" then
						local a0 = from + 0.8
						table.insert(dips, { a0, a0 + CROSSWALK })
					end
					if ends[2] ~= "open" and ends[2] ~= "rail" then
						local b0 = to - 0.8
						table.insert(dips, { b0 - CROSSWALK, b0 })
					end
					kerb.paved(d, profile, seed, stations, { edge, outer }, side, true, dips)
				elseif profile.sidewalk > 0 then
					kerb.strip(d, profile.paving, stations, { edge, outer }, curb)
					kerb.face(d, profile.curb, stations, edge, { 0, curb }, -side)
					kerb.face(d, profile.curb, stations, outer, { -DEPTH, curb }, side)
				elseif profile.shoulder > 0 then
					kerb.face(d, profile.curb, stations, outer, { -DEPTH, 0 }, side)
				else
					local line = {}
					for _, x in stations do
						local r = right(x.d)
						table.insert(line, {
							s = x.s,
							p = point(x, outer, 0),
							out = { r[1] * side, r[2] * side },
							low = x.y - DEPTH,
						})
					end
					kerb.fringe(d, { profile.asphalt, profile.curb }, line, profile.weather, seed)
				end
			end
		end
	end
	-- Underside, seen from below a bridge.
	local out = half + profile.sidewalk
	local function under(x, o)
		local r = right(x.d)
		return { x.p[1] + r[1] * o, x.y - DEPTH, x.p[2] + r[2] * o }
	end
	-- Not over a pit cut in the road: it opens to the road's surface.
	local pits = pit.of(profile, ax.length)
	for _, piece in pit.cut(pits, all[1].s, all[#all].s) do
		local spans = if piece[3] then pit.outside(piece[3], out) else { { -out, out } }
		local stations = axis.span(ax, piece[1], piece[2])
		for k = 1, #stations - 1 do
			local w0, w1 = stations[k], stations[k + 1]
			for _, x in spans do
				d:quad(profile.curb, { under(w0, x[1]), under(w1, x[1]), under(w1, x[2]), under(w0, x[2]) }, { 0, -1, 0 })
			end
		end
	end
	local crossings = { ends[1] ~= "open", ends[2] ~= "open" }
	local pocket = pgeo.pocket(profile)
	if pocket and not ((to - from) > (profile.turn_lane + 2 * STOP)) then
		pocket = nil
	end
	-- How much of the road before each end the turn lane takes.
	local function taken(e)
		if ends[e] == "stop" and pocket then
			return profile.turn_lane
		end
		return 0
	end
	local median = profile.median / 2
	local divide = pgeo.divide_of(profile, half, median)
	if profile.median > 0 then
		local function cut(e)
			local turning = if pocket == -1 then taken(e) else 0
			return if crossings[e] then (STOP + turning) else 0
		end
		local island = axis.span(ax, from + cut(1), math.max(to - cut(2), from))
		if island[#island].s > (island[1].s + 0.5) then
			local left, rightward = divide - median, divide + median
			if median >= 2 * KERB then
				local seed = geo.seed(id)
				kerb.paved(d, profile, bit32.bxor(seed, 3), island, { left, divide }, 1, false, {})
				kerb.paved(d, profile, bit32.bxor(seed, 4), island, { rightward, divide }, -1, false, {})
			else
				kerb.strip(d, profile.paving, island, { left, rightward }, curb)
				kerb.face(d, profile.curb, island, left, { 0, curb }, -1)
				kerb.face(d, profile.curb, island, rightward, { 0, curb }, 1)
			end
		end
	end
	surface.surface_of(road, ends, openings, d)
	marks.sweeps(road, d)
	if profile.shoulder > 0 then
		M.verge(road, all, d)
	end
end

-- Gravel beside the road, breaking up into scattered stones over the ground.
function M.verge(road, all, d)
	local profile = road.profile
	local half = (pgeo.width(profile) / 2) + profile.sidewalk
	local wide = half + (profile.shoulder * 1.6)
	local material = profile.curb
	if marks.accepts(profile.curb) then
		local sheet = marks.sheet(profile.curb)
		sheet.recipe = {
			age = profile.weather,
			grain = math.max(profile.grain, 0.6),
			seed = bit32.bxor(geo.seed(road.entity.id), 13),
			feather = { half + (profile.shoulder * 0.25), wide },
		}
		material = marks.material(sheet)
	end
	local from, to = all[1].s, all[#all].s
	local steps = math.max(math.ceil((to - from) / 2), 1)
	local points = {}
	for i = 0, steps do
		table.insert(points, axis.sample(road.axis, from + (to - from) * i / steps))
	end
	for k = 1, #points - 1 do
		local w0, w1 = points[k], points[k + 1]
		for _, side in { -1, 1 } do
			d:textured(material, {
				point(w0, side * half, 0),
				point(w1, side * half, 0),
				point(w1, side * wide, -0.08),
				point(w0, side * wide, -0.08),
			}, {
				{ side * half, w0.s },
				{ side * half, w1.s },
				{ side * wide, w1.s },
				{ side * wide, w0.s },
			}, { 0, 1, 0 })
		end
	end
end

return M
