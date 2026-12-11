-- Retaining walls: where the ground beside a road stands more than
-- `profile.retaining.height` above or below the road's edge, a wall of stone
-- boxes holds it, with a coping on top. On the low side of a fill it runs from
-- the road's edge level down to the ground; on the high side of a cut it runs
-- from the road's level up to the ground. Off unless `profile.retaining` is
-- `true` or a table.
--
--   local retaining = require("road/retaining")
--   retaining.settings(road) -> {height, max, color} or nil
--   retaining.runs(road) -> {Run}       Run = {side (-1|1), fill: bool,
--                                       stations: {{x: Station, bottom, top}}}
--   retaining.walls(road, d)            draw them into `d`
--
-- The ground is read beside the wall, `LOOK` meters out from the road's
-- edge, so it is the natural slope (or the graded one, after road_conform).
local ax = require("road/axis")
local pgeo = require("road/profile_geo")

local M = {}

-- Defaults: the drop a wall starts at, the tallest a wall is, its colour.
M.HEIGHT = 1.5
M.MAX = 6
M.COLOR = "#85817a"
-- Wall thickness and how far its inner face stands off the road's edge, so
-- no face of it lies in the kerb's or the verge's plane.
M.GAP = 0.05
M.THICK = 0.4
-- The coping: how much wider each side of the wall, and how thick.
M.OVER = 0.03
M.CAP = 0.15
-- How far a wall's foot is buried in the ground, and how far out the ground
-- is read.
M.BURY = 0.3
M.LOOK = 0.5
-- Meters between stations.
M.STEP = 2

function M.settings(road)
	local r = road.profile.retaining
	if not r then
		return nil
	end
	local o = if type(r) == "table" then r else {}
	return {
		height = math.max(o.height or M.HEIGHT, 0.3),
		max = math.max(o.max or M.MAX, 0.5),
		color = o.color or M.COLOR,
	}
end

-- Meters from the axis to the outside of the road's paving, verge included.
local function edge_of(profile)
	local e = pgeo.width(profile) / 2 + profile.sidewalk
	if profile.shoulder and profile.shoulder > 0 then
		e += profile.shoulder * 1.6
	end
	return e
end

local function ground(x, offset)
	local p = ax.point(x, offset, 0)
	return terrain.ground(p[1], p[3]), p[2]
end

function M.runs(road)
	local set = M.settings(road)
	local out = {}
	if not set then
		return out
	end
	local from = road.setback[1]
	local to = road.axis.length - road.setback[2]
	if to - from < M.STEP then
		return out
	end
	local edge = edge_of(road.profile)
	local steps = math.max(math.ceil((to - from) / M.STEP), 1)
	for _, side in { -1, 1 } do
		local run = nil
		for i = 0, steps do
			local x = ax.sample(road.axis, from + (to - from) * i / steps)
			local g = ground(x, side * (edge + M.THICK / 2 + M.LOOK))
			local _, y_edge = ground(x, side * edge)
			local drop = if g then y_edge - g else 0
			if not g or math.abs(drop) <= set.height then
				run = nil
				continue
			end
			local fill = drop > 0
			local top, bottom
			if fill then
				top = y_edge + M.CAP
				bottom = math.max(g - M.BURY, top - set.max - M.BURY)
			else
				top = math.min(g, y_edge + set.max) + M.CAP
				bottom = y_edge - M.BURY
			end
			-- A change from fill to cut starts a new run.
			if not run or run.fill ~= fill then
				run = { side = side, fill = fill, stations = {} }
				table.insert(out, run)
			end
			table.insert(run.stations, { x = x, bottom = bottom, top = top })
		end
	end
	-- A single station is no wall.
	local kept = {}
	for _, run in out do
		if #run.stations >= 2 then
			table.insert(kept, run)
		end
	end
	return kept
end

local function sub(a, b)
	return { a[1] - b[1], a[2] - b[2], a[3] - b[3] }
end

-- A quad with its corners wound so that it faces away from `centre`.
local function face(d, color, a, b, c, e, centre)
	local u, v = sub(b, a), sub(c, a)
	local n = { u[2] * v[3] - u[3] * v[2], u[3] * v[1] - u[1] * v[3], u[1] * v[2] - u[2] * v[1] }
	local len = math.sqrt(n[1] * n[1] + n[2] * n[2] + n[3] * n[3])
	if len < 1e-9 then
		return
	end
	n = { n[1] / len, n[2] / len, n[3] / len }
	local out = sub(a, centre)
	if n[1] * out[1] + n[2] * out[2] + n[3] * out[3] < 0 then
		d:quad(color, { e, c, b, a }, { -n[1], -n[2], -n[3] })
	else
		d:quad(color, { a, b, c, e }, n)
	end
end

-- One prism between two cross sections {in_bottom, out_bottom, out_top,
-- in_top}. `parts` names the faces to draw: inner, outer, top, bottom, start,
-- finish.
local function prism(d, color, A, B, parts)
	local centre = { 0, 0, 0 }
	for _, s in { A, B } do
		for _, p in s do
			for k = 1, 3 do
				centre[k] += p[k] / 8
			end
		end
	end
	if parts.inner then
		face(d, color, A[1], A[4], B[4], B[1], centre)
	end
	if parts.outer then
		face(d, color, A[2], A[3], B[3], B[2], centre)
	end
	if parts.top then
		face(d, color, A[4], A[3], B[3], B[4], centre)
	end
	if parts.bottom then
		face(d, color, A[1], A[2], B[2], B[1], centre)
	end
	if parts.start then
		face(d, color, A[1], A[2], A[3], A[4], centre)
	end
	if parts.finish then
		face(d, color, B[1], B[2], B[3], B[4], centre)
	end
end

-- The cross section at a station between two offsets and two heights.
local function section(x, side, near, far, low, high)
	local function at(offset, y)
		local p = ax.point(x, side * offset, 0)
		return { p[1], y, p[3] }
	end
	return { at(near, low), at(far, low), at(far, high), at(near, high) }
end

function M.walls(road, d)
	local set = M.settings(road)
	if not set then
		return
	end
	local edge = edge_of(road.profile)
	local wall_in = edge + M.GAP
	local wall_out = wall_in + M.THICK
	local cap_in, cap_out = wall_in - M.OVER, wall_out + M.OVER
	for _, run in M.runs(road) do
		local n = #run.stations
		for i = 1, n - 1 do
			local a, b = run.stations[i], run.stations[i + 1]
			local ends = { start = i == 1, finish = i == n - 1 }
			local wall = { inner = true, outer = true, start = ends.start, finish = ends.finish }
			local cap = { inner = true, outer = true, top = true, bottom = true, start = ends.start, finish = ends.finish }
			local function cut(s)
				return section(s.x, run.side, wall_in, wall_out, s.bottom, s.top - M.CAP)
			end
			local function crown(s)
				return section(s.x, run.side, cap_in, cap_out, s.top - M.CAP, s.top)
			end
			prism(d, set.color, cut(a), cut(b), wall)
			prism(d, set.color, crown(a), crown(b), cap)
		end
	end
end

return M
