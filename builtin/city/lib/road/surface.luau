-- The driving surface of a road with its marks baked into Sheet materials.
--
--   local surface = require("road/surface")
--   surface.surface_of(road, ends, openings, d)
--       lane lines, turn arrows, stop lines and crosswalks baked into the
--       textures, cut up where a stretch would hold more than 128 marks.
local axis = require("road/axis")
local wear = require("road/wear")
local kerb = require("road/kerb")
local marks = require("road/marks")
local pgeo = require("road/profile_geo")
local bus = require("road/bus")
local tram = require("road/tram")
local pit = require("road/pit")

local M = {}

local point = axis.point
local KERB = kerb.KERB
local DEPTH = kerb.DEPTH
local DASHES = 9
local CROSSWALK = 3
-- A mid-block crosswalk's stop lines stand this far from its stripes; lane
-- lines break this far either side of its middle.
local MID_STOP = 1
local MID_GAP = CROSSWALK / 2 + MID_STOP + 0.4 + 0.5
local STOP = 4.8
local STEP = axis.STEP

local function at(p, y)
	return { p[1], y, p[2] }
end

local function empty(list)
	return list == nil or next(list) == nil
end

local function rect(x, s)
	return { { x[1], s[1] }, { x[2], s[1] }, { x[2], s[2] }, { x[1], s[2] } }
end

-- The driving surface, with lane lines, turn arrows, stop lines and
-- crosswalks baked into its textures.
function M.surface_of(road, ends, openings, d)
	local profile = road.profile
	local ax = road.axis
	local from, to = road.setback[1], ax.length - road.setback[2]
	local width = pgeo.width(profile)
	local half = width / 2
	local plain = not profile.markings
		and profile.ruts == 0
		and profile.grain == 0
		and profile.weather == 0
		and empty(profile.layers)
		and not bus.on(profile)
		and not tram.on(profile)
	local pits = pit.of(profile, ax.length)
	if plain or not marks.accepts(profile.asphalt) then
		for _, piece in pit.cut(pits, from, to) do
			local ranges = if piece[3] then pit.outside(piece[3], half) else { { -half, half } }
			for _, range in ranges do
				kerb.strip(d, profile.asphalt, axis.span(ax, piece[1], piece[2]), range, 0)
			end
		end
		pit.draw(d, ax, pits)
		return
	end
	local crossings = { ends[1] ~= "open", ends[2] ~= "open" }
	local pocket = pgeo.pocket(profile)
	if pocket and not ((to - from) > (profile.turn_lane + 2 * STOP)) then
		pocket = nil
	end
	local function taken(e)
		if ends[e] == "stop" and pocket then
			return profile.turn_lane
		end
		return 0
	end
	local median = profile.median / 2
	local divide = pgeo.divide_of(profile, half, median)
	-- Lines stop short of crosswalks.
	local lines_from = if crossings[1] then (from + STOP) else from
	local lines_to = if crossings[2] then (to - STOP) else to
	-- Color, offset, width and whether dashed.
	local lines = {}
	-- Polygons of {offset, s} that appear once.
	local polys = {}
	local white, yellow = profile.white, profile.yellow
	if profile.markings then
		local two_way = profile.lanes_back > 0 and profile.lanes_forward > 0
		if two_way and profile.median == 0 then
			table.insert(lines, { yellow, divide - 0.12, 0.1, false })
			table.insert(lines, { yellow, divide + 0.12, 0.1, false })
		end
		for _, pair in { { profile.lanes_back, -1 }, { profile.lanes_forward, 1 } } do
			local count, side = pair[1], pair[2]
			for lane = 1, count - 1 do
				local offset = divide + side * (median + (lane * profile.lane_width))
				table.insert(lines, { white, offset, 0.12, true })
			end
		end
		for _, side in { -1, 1 } do
			local inset = pgeo.inset(profile)
			local offset = side * (half - math.max(inset, 0.25))
			table.insert(lines, { white, offset, 0.12, false })
			if profile.bike > 0 and profile.parking > 0 then
				table.insert(lines, { white, side * (half - profile.parking), 0.12, false })
			end
			-- An added bus lane is lined on its curb side too.
			if pgeo.bus_width(profile) > 0 then
				local outside = profile.parking + profile.bike
				table.insert(lines, { white, side * (half - math.max(outside, 0.25)), 0.12, false })
			end
		end
		for e = 1, 2 do
			local function along(x)
				return if e == 1 then (from + x) else (to - x)
			end
			local function span(a, b)
				local p, q = along(a), along(b)
				return { math.min(p, q), math.max(p, q) }
			end
			-- Arriving traffic runs backward at the start, forward at the end.
			local travel = if e == 2 then 1 else -1
			if pocket and taken(e) > 0 then
				local bend = pocket
				local length = taken(e)
				local center
				if bend < 0 then
					for _, c in { { yellow, divide - travel * median }, { white, divide + travel * median } } do
						local x = c[2]
						table.insert(polys, { c[1], rect({ x - 0.06, x + 0.06 }, span(STOP, STOP + length)) })
					end
					center = divide
				else
					center = travel * (half - (profile.parking / 2))
				end
				local tail = along(STOP + 7)
				-- The arrow's own frame: ahead, and out to the turn.
				local function p(ahead, out)
					return { center + travel * bend * (out), tail + travel * (ahead) }
				end
				for _, ring in {
					{ p(0, -0.1), p(2, -0.1), p(2, 0.1), p(0, 0.1) },
					{ p(1.7, 0.1), p(2, 0.1), p(2, 0.6), p(1.7, 0.6) },
					{ p(1.45, 0.5), p(2.25, 0.5), p(1.85, 1.1) },
				} do
					table.insert(polys, { white, ring })
				end
			end
			if crossings[e] and not ((to - from) < STOP * 2) then
				-- No crosswalk before a level crossing.
				local offset = -half + 0.4
				while ends[e] ~= "rail" and (offset + 0.5) <= (half - 0.3) do
					local zebra = span(0.8, 0.8 + CROSSWALK)
					table.insert(polys, { white, rect({ offset, offset + 0.5 }, zebra) })
					offset = offset + 1
				end
				-- Across the lanes that arrive here, bus lanes too.
				local inset = profile.parking + profile.bike
				local across
				if e == 2 then
					across = { divide + median, half - inset }
				else
					across = { -half + inset, divide - median }
				end
				if (across[2] - across[1]) > 0.5 then
					if ends[e] == "stop" or ends[e] == "rail" then
						table.insert(polys, { white, rect(across, span(STOP - 0.4, STOP)) })
					else
						-- Give way: a dashed line where the circle begins.
						local x = across[1]
						while x < across[2] do
							local dash = { x, math.min(x + 0.5, across[2]) }
							table.insert(polys, { white, rect(dash, span(0.1, 0.45)) })
							x = x + 0.9
						end
					end
				end
			end
		end
		-- Mid-block crosswalks (road/midblock, set by the network): the same
		-- stripes across the carriageway, 3 m long about each station.
		for _, s in road.mid or {} do
			local zebra = { s - CROSSWALK / 2, s + CROSSWALK / 2 }
			local offset = -half + 0.4
			while (offset + 0.5) <= (half - 0.3) do
				table.insert(polys, { white, rect({ offset, offset + 0.5 }, zebra) })
				offset = offset + 1
			end
			-- A stop line across each direction's lanes, before the stripes.
			local inset = profile.parking + profile.bike
			if profile.lanes_forward > 0 then
				local across = { divide + median, half - inset }
				if (across[2] - across[1]) > 0.5 then
					table.insert(polys, { white, rect(across, { zebra[1] - MID_STOP - 0.4, zebra[1] - MID_STOP }) })
				end
			end
			if profile.lanes_back > 0 then
				local across = { -half + inset, divide - median }
				if (across[2] - across[1]) > 0.5 then
					table.insert(polys, { white, rect(across, { zebra[2] + MID_STOP, zebra[2] + MID_STOP + 0.4 }) })
				end
			end
		end
	end
	-- Where traffic runs.
	local lanes = {}
	for _, pair in { { profile.lanes_back, -1 }, { profile.lanes_forward, 1 } } do
		local count, side = pair[1], pair[2]
		for lane = 0, count - 1 do
			table.insert(lanes, divide + side * (median + ((lane + 0.5) * profile.lane_width)))
		end
	end
	local sheet = marks.sheet(profile.asphalt)
	local all = {}
	local edge_at = half - math.max(pgeo.inset(profile), 0.25)
	local kerb_at = half - math.max(profile.parking + profile.bike, 0.25)
	for _, line in lines do
		local color, offset, w, dashed = line[1], line[2], line[3], line[4]
		local x = { offset - (w / 2), offset + (w / 2) }
		local side = if offset >= 0 then 1 else -1
		local edge = not dashed
			and (math.abs(math.abs(offset) - edge_at) < 0.01 or math.abs(math.abs(offset) - kerb_at) < 0.01)
		-- Edge lines break where slip lanes join.
		local gaps = {}
		if edge then
			for _, o in openings do
				if o.slip.side == side then
					table.insert(gaps, pgeo.slip_span(o.slip))
				end
			end
		end
		-- Every line stops short of a mid-block crosswalk and its stop lines.
		for _, m in road.mid or {} do
			table.insert(gaps, { m - MID_GAP, m + MID_GAP })
		end
		table.sort(gaps, function(a, b)
			return a[1] < b[1]
		end)
		table.insert(gaps, { lines_to, lines_to })
		local s = lines_from
		for _, gap in gaps do
			local stop = math.min(gap[1], lines_to)
			if stop > s then
				local mark = marks.paint(color, x, { s, stop })
				if dashed then
					mark["repeat"] = { DASHES, 3, 0, 0 }
				end
				table.insert(all, mark)
			end
			s = math.max(s, gap[2])
		end
	end
	for _, poly in polys do
		local color, ring = poly[1], poly[2]
		-- Marks are rectangles or triangles.
		local function range(k)
			local lo, hi = math.huge, -math.huge
			for _, q in ring do
				lo, hi = math.min(lo, q[k]), math.max(hi, q[k])
			end
			return { lo, hi }
		end
		local mark = marks.paint(color, range(1), range(2))
		if #ring == 3 then
			mark.kind = marks.TRIANGLE
			mark.rect = { ring[1][1], ring[1][2], ring[2][1], ring[2][2] }
			mark["repeat"] = { ring[3][1], ring[3][2], 0, 0 }
		end
		table.insert(all, mark)
	end
	-- Bus lanes go under the lines; tram rails over them.
	if profile.markings then
		local painted = {}
		for _, m in bus.marks(profile, bus.spans(profile, half, divide, median), { lines_from, lines_to }) do
			table.insert(painted, m)
		end
		for _, m in all do
			table.insert(painted, m)
		end
		all = painted
	end
	for _, m in tram.marks(tram.tracks(profile, divide, median), { from, to }) do
		table.insert(all, m)
	end
	for _, m in marks.layers(profile, ax.length, sheet) do
		table.insert(all, m)
	end
	if profile.dressing and profile.markings and profile.sidewalk > 0 then
		for _, m in marks.ironwork(profile, lanes, { lines_from, lines_to }) do
			table.insert(all, m)
		end
	end
	local recipe = {
		width = width,
		tracks = if profile.traffic_marks
			then wear.lanes(lanes, profile.ruts)
			elseif profile.traffic == false then wear.walk(width)
			else {},
		age = profile.weather,
		grain = profile.grain,
		wear = profile.wear,
		upright = false,
		seed = geo.seed(road.entity.id),
	}
	-- A surface holds so many layers; a long road with more is cut up.
	local spans = { { from, to } }
	local parts = {}
	while #spans > 0 do
		local piece = table.remove(spans)
		local a, b = piece[1], piece[2]
		local here = {}
		for _, m in all do
			local s0, s1
			if m.kind == marks.TRIANGLE then
				local r, q = m.rect, m["repeat"]
				s0 = math.min(r[2], r[4], q[2])
				s1 = math.max(r[2], r[4], q[2])
			else
				s0, s1 = m.rect[3], m.rect[4]
			end
			if s1 > a and s0 < b then
				table.insert(here, m)
			end
		end
		if #here > marks.MARKS and (b - a) > 4 then
			local middle = (a + b) / 2
			table.insert(spans, { a, middle })
			table.insert(spans, { middle, b })
		else
			table.insert(parts, { a, b, here })
		end
	end
	for _, part in parts do
		local a, b, here = part[1], part[2], part[3]
		local piece = { materials = sheet.materials, recipe = table.clone(recipe) }
		piece.recipe.marks = here
		local material = marks.material(piece)
		-- Where a pit lies the surface is left out over it.
		for _, cut in pit.cut(pits, a, b) do
			local ranges = if cut[3] then pit.outside(cut[3], half) else { { -half, half } }
			local pairs_ = axis.span(ax, cut[1], cut[2])
			for _, range in ranges do
				local x0, x1 = range[1], range[2]
				for k = 1, #pairs_ - 1 do
					local p0, p1 = pairs_[k], pairs_[k + 1]
					d:textured(material, {
						point(p0, x0, 0),
						point(p1, x0, 0),
						point(p1, x1, 0),
						point(p0, x1, 0),
					}, {
						{ x0, p0.s },
						{ x0, p1.s },
						{ x1, p1.s },
						{ x1, p0.s },
					}, { 0, 1, 0 })
				end
			end
		end
	end
	pit.draw(d, ax, pits)
end

return M
