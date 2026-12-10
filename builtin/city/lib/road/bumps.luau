-- Speed humps: solid humps across the carriageway every `profile.speed_bumps`
-- meters, kept clear of the road's ends, painted with chevrons.
--
--   local bumps = require("road/bumps")
--   bumps.HIGH, bumps.LONG, bumps.CLEAR
--   bumps.places(road) -> {s}           where the humps' middles are
--   bumps.bumps(road, d)                draw them into `d`
local ax = require("road/axis")
local marks = require("road/marks")
local pgeo = require("road/profile_geo")

local M = {}

M.HIGH = 0.08
M.LONG = 3.5
-- Distance kept from either end of the road (its intersections).
M.CLEAR = 15
-- Closest humps may be.
M.LEAST = 10
-- Slices along a hump.
local SLICES = 8

function M.places(road)
	local every = road.profile.speed_bumps or 0
	local out = {}
	if every <= 0 then
		return out
	end
	every = math.max(every, M.LEAST)
	local from = road.setback[1] + M.CLEAR
	local to = road.axis.length - road.setback[2] - M.CLEAR
	if to < from then
		return out
	end
	-- Centered in the stretch they may take.
	local count = math.floor((to - from) / every) + 1
	local s = from + ((to - from) - (count - 1) * every) / 2
	for k = 0, count - 1 do
		table.insert(out, s + k * every)
	end
	return out
end

-- The hump's height `u` (0 to 1) along it: a smooth rise and fall.
local function rise(u)
	return M.HIGH * (0.5 - 0.5 * math.cos(u * 2 * math.pi))
end

local function material(road)
	local profile = road.profile
	if not marks.accepts(profile.asphalt) then
		return profile.asphalt, false
	end
	local half = pgeo.width(profile) / 2
	local list = {}
	-- White triangles pointing the way traffic goes on each side.
	local x = -half + 0.5
	while x + 0.6 <= half - 0.3 do
		local middle = x + 0.3
		local travel = if middle >= pgeo.divide_of(profile, half, profile.median / 2) then 1 else -1
		local s0 = M.LONG / 2 - travel * 0.45
		local s1 = M.LONG / 2 + travel * 0.45
		local m = marks.paint(profile.white, { x, x + 0.6 }, { math.min(s0, s1), math.max(s0, s1) })
		m.kind = marks.TRIANGLE
		m.rect = { x, s0, x + 0.6, s0 }
		m["repeat"] = { middle, s1, 0, 0 }
		table.insert(list, m)
		x += 1.2
	end
	local sheet = marks.sheet(profile.asphalt)
	sheet.recipe = {
		width = half * 2,
		age = profile.weather,
		grain = profile.grain,
		wear = profile.wear,
		seed = bit32.bxor(geo.seed(road.entity.id), 21),
		marks = list,
	}
	return marks.material(sheet), true
end

function M.bumps(road, d)
	local places = M.places(road)
	if #places == 0 then
		return
	end
	local profile = road.profile
	local half = pgeo.width(profile) / 2
	local surface = material(road)
	local P = ax.point
	for _, middle in places do
		local stations = {}
		for k = 0, SLICES do
			local u = k / SLICES
			table.insert(stations, { u = u, x = ax.sample(road.axis, middle - M.LONG / 2 + u * M.LONG) })
		end
		for k = 1, SLICES do
			local a, b = stations[k], stations[k + 1]
			local ha, hb = rise(a.u), rise(b.u)
			local va, vb = a.u * M.LONG, b.u * M.LONG
			-- The top, sloping up then down: its normal leans back then ahead.
			local slope = (hb - ha) / math.max(vb - va, 1e-4)
			local dir = a.x.d
			local n = { -dir[1] * slope, 1, -dir[2] * slope }
			d:textured(surface, {
				P(a.x, -half, ha),
				P(b.x, -half, hb),
				P(b.x, half, hb),
				P(a.x, half, ha),
			}, { { -half, va }, { -half, vb }, { half, vb }, { half, va } }, n)
			-- The ends against the curbs.
			for _, side in { -1, 1 } do
				local r = { -dir[2] * side, 0, dir[1] * side }
				d:quad(profile.asphalt, {
					P(a.x, side * half, 0),
					P(b.x, side * half, 0),
					P(b.x, side * half, hb),
					P(a.x, side * half, ha),
				}, r)
			end
		end
	end
end

return M
