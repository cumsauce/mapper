-- The `race_course` op: a start grid, evenly spaced checkpoints and the course
-- record along one or more roads, as ordinary entities in a group.
--   {"op": "race_course", "id": "gp", "road": "track-1", "checkpoints": 6, "laps": 3}
local ax = require("@city/road/axis")

local function fail(text)
	error(text, 0)
end

-- The roads named, in order: {road, from, to} with the course distance each covers.
local function resolve(ids)
	local net = require("@city/road/network").new(require("@city/ops/mapctx")())
	local found = {}
	for _, road in net.roads do
		found[road.id] = road
	end
	local out, at = {}, 0
	for _, id in ids do
		-- The `road` op's entity carries a `-1` suffix: take either spelling.
		local road = found[id] or found[`{id}-1`] or fail(`\`{id}\` is not a road between two intersections`)
		out[#out + 1] = { road = road, from = at, to = at + road.axis.length }
		at += road.axis.length
	end
	return out, at
end

-- The station `s` meters along the course.
local function station(legs, s)
	for i, leg in legs do
		if s <= leg.to or i == #legs then
			return ax.sample(leg.road.axis, math.clamp(s - leg.from, 0, leg.road.axis.length))
		end
	end
	return nil
end

-- Stretches of the course taken by stunt pieces already placed on it:
-- {from, to} in course meters. A kicker's air time counts too.
local AIR = 12
local function occupied(legs, length)
	local out = {}
	for _, e in map.find({ kind = "stunt" }) do
		local piece = e.kind.piece
		local t = e.transform.translation
		local best, at = 14, nil
		for s = 0, length, 2 do
			local st = station(legs, s)
			local d = math.sqrt((st.p[1] - t[1]) ^ 2 + (st.p[2] - t[3]) ^ 2)
			if d < best then
				best, at = d, s
			end
		end
		if at and piece then
			local reach = (piece.length or piece.width or 0) + (if piece.shape == "kicker" then AIR else 0)
			out[#out + 1] = { from = at - 1.5, to = at + reach + 1.5 }
		end
	end
	table.sort(out, function(a, b)
		return a.from < b.from
	end)
	return out
end

-- `s` moved on past any stretch it falls in.
local function clear(taken, s)
	for _, t in taken do
		if s >= t.from and s <= t.to then
			s = t.to
		end
	end
	return s
end

local function placed(st)
	return {
		translation = { st.p[1], st.y + st.lift, st.p[2] },
		rotation = { 0, math.atan2(st.d[1], st.d[2]), 0 },
		scale = { 1, 1, 1 },
	}
end

return function(args)
	local id = args.id or fail("give id")
	local ids = if type(args.road) == "table" then args.road else { args.road or fail("give road") }
	if #ids == 0 then
		fail("give road")
	end
	if map.has(id) or #map.find({ group = id }) > 0 then
		fail(`\`{id}\` is already in use`)
	end
	local count = args.checkpoints or 6
	local laps = args.laps or 3
	local cars = args.grid or 8
	if count < 1 then
		fail("a course needs at least one checkpoint")
	end
	local legs, length = resolve(ids)
	local roads = {}
	for _, leg in legs do
		roads[#roads + 1] = leg.road.id
	end

	local taken = occupied(legs, length)
	local parts = {}
	if cars > 0 then
		local columns, spacing, stagger = 2, 8, 2
		local rows = math.ceil(cars / columns)
		local front = (rows - 1) * spacing + stagger + 6
		if front + 12 > length / count then
			fail("the road is too short for the grid before the first checkpoint")
		end
		local st = station(legs, front)
		parts[#parts + 1] = {
			id = `{id}-grid`,
			name = `{id} grid`,
			group = id,
			transform = placed(st),
			kind = { type = "start_grid", slots = cars, columns = columns, spacing = spacing, stagger = stagger, tilt = math.clamp(st.tilt, -0.5, 0.5) },
		}
	end
	local names = {}
	if args.start_line ~= false then
		-- Just ahead of the grid's front row (or 6 m in without a grid).
		local ahead = if cars > 0 then math.ceil(cars / 2) * 8 + 5 else 6
		if ahead + 6 > length / count then
			fail("the road is too short for a start line before the first checkpoint")
		end
		local st = station(legs, clear(taken, ahead))
		local gate = `{id}-cp-0`
		names[1] = gate
		parts[#parts + 1] = {
			id = gate,
			name = `{id} start line`,
			group = id,
			transform = placed(st),
			kind = { type = "checkpoint", index = 0, start = true, width = args.width or 12, tilt = math.clamp(st.tilt, -0.5, 0.5) },
		}
	end
	for i = 1, count do
		local at = clear(taken, length * i / count)
		if at > length then
			fail(`checkpoint {i} cannot clear the stunt pieces before the road ends`)
		end
		local st = station(legs, at)
		local gate = `{id}-cp-{i}`
		names[#names + 1] = gate
		parts[#parts + 1] = {
			id = gate,
			name = `{id} checkpoint {i}`,
			group = id,
			transform = placed(st),
			kind = { type = "checkpoint", index = i, width = args.width or 12, lap = i == count, tilt = math.clamp(st.tilt, -0.5, 0.5) },
		}
	end
	parts[#parts + 1] = {
		id = `{id}-course`,
		name = `{id} course`,
		group = id,
		transform = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
		kind = { type = "race_course", laps = laps, checkpoints = names, roads = roads },
	}
	for _, part in parts do
		map.put(part)
	end
end
